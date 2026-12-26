use std::{
    collections::{HashMap, HashSet, VecDeque},
    ffi::OsString,
    fs,
    os::windows::fs::MetadataExt,
    path::{Path, PathBuf},
    sync::{Arc, Mutex, MutexGuard, PoisonError},
};

use nexus_shared_types::{
    DirectoryPage, Entry, EntryIdsRequest, EntryKind, EntryPosition, EntryRef, ErrorCode,
    FileSource, ListRequest, LocateRequest, Location, LocationInfo, NexusError, OpenRequest,
    PageRequest, Selection, ViewOptions,
};

use crate::{
    path,
    scan::{self, CancelFlag, RawEntry, Snapshot},
    view,
};

const MAX_PAGE_SIZE: u32 = 500;
const MAX_LISTINGS: usize = 16;
/// Entries kept across all listings; the newest listing is always kept.
const MAX_CACHED_ENTRIES: usize = 500_000;
const MAX_REQUEST_ID_LENGTH: usize = 64;
/// Longer than any file name, so a longer filter cannot match.
const MAX_FILTER_LENGTH: usize = 1024;
const MAX_EARLY_CANCELLATIONS: usize = 64;
const MAX_LOCATED_NAMES: usize = 10_000;

/// A validated file, ready to be handed to the Windows shell.
#[derive(Debug, PartialEq, Eq)]
pub struct OpenTarget {
    pub path: PathBuf,
}

/// A listed item the user wants to act on. Not yet compared with the disk.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Target {
    pub path: PathBuf,
    pub directory: bool,
    /// Creation time when the folder was read.
    pub created: u64,
}

/// A listed file whose content is on this computer.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LocalFile {
    pub id: u32,
    pub path: PathBuf,
    pub size: u64,
    pub modified_ms: Option<i64>,
}

/// An item that was found without listing its folder.
#[derive(Clone, Debug)]
pub struct Found {
    pub folder: Arc<Path>,
    pub name: OsString,
    pub attributes: u32,
    pub link: bool,
    pub size: u64,
    pub modified_ms: Option<i64>,
    pub created: u64,
    /// Found by its text, not by its name.
    pub in_text: bool,
    /// Where it was downloaded from, if that is known and of interest.
    pub source: Option<FileSource>,
    /// Files of one group have the same content.
    pub group: Option<u32>,
}

struct Listing {
    id: u64,
    snapshot: Snapshot,
    hidden: u32,
    /// Display order for the most recently requested view.
    order: Mutex<Option<(ViewOptions, Arc<[u32]>)>>,
}

impl Listing {
    fn order(&self, view: &ViewOptions) -> Arc<[u32]> {
        let mut cached = lock(&self.order);
        if let Some((_, order)) = cached.as_ref().filter(|(v, _)| v == view) {
            return Arc::clone(order);
        }
        let order: Arc<[u32]> = view::arrange(&self.snapshot.entries, view).into();
        *cached = Some((view.clone(), Arc::clone(&order)));
        order
    }

    fn page(&self, view: &ViewOptions, offset: u32, page_size: u32) -> DirectoryPage {
        let order = self.order(view);
        let entries = order
            .iter()
            .skip(offset as usize)
            .take(page_size.clamp(1, MAX_PAGE_SIZE) as usize)
            .map(|&id| to_entry(id, &self.snapshot.entries[id as usize]))
            .collect();
        DirectoryPage {
            listing_id: self.id,
            location: match &self.snapshot.path {
                Some(path) => path::describe(path),
                None => LocationInfo {
                    path: String::new(),
                    name: "Search results".to_owned(),
                    segments: Vec::new(),
                },
            },
            offset,
            total: count(order.len()),
            hidden_count: if view.show_hidden { 0 } else { self.hidden },
            unreadable_count: self.snapshot.unreadable,
            entries,
        }
    }
}

#[derive(Default)]
struct State {
    last_id: u64,
    /// Oldest first.
    listings: VecDeque<Arc<Listing>>,
    running: HashMap<String, CancelFlag>,
    /// Cancellations that overtook the request they refer to.
    cancelled_early: VecDeque<String>,
}

/// Owns recent directory snapshots and serves bounded pages from them.
///
/// Calls block on disk access and must not run on the UI thread.
#[derive(Default)]
pub struct Browser {
    state: Mutex<State>,
}

impl Browser {
    /// Reads a directory from disk and returns its first page.
    pub fn list(&self, request: &ListRequest) -> Result<DirectoryPage, NexusError> {
        check(&request.view)?;
        let cancel = self.begin(&request.request_id)?;
        let result = self
            .resolve(&request.location)
            .and_then(|path| scan::scan(&path, &cancel));
        lock(&self.state).running.remove(&request.request_id);

        let listing = self.store(result?);
        Ok(listing.page(&request.view, 0, request.page_size))
    }

    /// Runs a search that can be cancelled like a listing, and keeps what it
    /// found so that it can be paged, sorted and acted on in the same way.
    pub fn list_found(
        &self,
        request_id: &str,
        view: &ViewOptions,
        page_size: u32,
        search: impl FnOnce(&CancelFlag) -> Result<Vec<Found>, NexusError>,
    ) -> Result<DirectoryPage, NexusError> {
        check(view)?;
        let cancel = self.begin(request_id)?;
        let result = search(&cancel);
        lock(&self.state).running.remove(request_id);
        let entries = result?.into_iter().map(|found| RawEntry {
            sort_name: found.name.to_string_lossy().to_lowercase(),
            extension: scan::extension(&found.name, found.attributes),
            name: found.name,
            attributes: found.attributes,
            link: found.link,
            size: found.size,
            modified_ms: found.modified_ms,
            created: found.created,
            folder: Some(found.folder),
            in_text: found.in_text,
            source: found.source,
            group: found.group,
        });
        let listing = self.store(Snapshot {
            path: None,
            entries: entries.collect(),
            unreadable: 0,
        });
        Ok(listing.page(view, 0, page_size))
    }

    /// Returns part of an earlier listing without reading the disk again.
    pub fn page(&self, request: &PageRequest) -> Result<DirectoryPage, NexusError> {
        check(&request.view)?;
        let listing = self.listing(request.listing_id)?;
        Ok(listing.page(&request.view, request.offset, request.page_size))
    }

    pub fn cancel(&self, request_id: &str) {
        if request_id.len() > MAX_REQUEST_ID_LENGTH {
            return;
        }
        let mut state = lock(&self.state);
        if let Some(flag) = state.running.get(request_id) {
            flag.cancel();
            return;
        }
        if state.cancelled_early.len() == MAX_EARLY_CANCELLATIONS {
            state.cancelled_early.pop_front();
        }
        state.cancelled_early.push_back(request_id.to_owned());
    }

    /// Checks a file against the live filesystem before it is opened.
    pub fn open_target(&self, request: &OpenRequest) -> Result<OpenTarget, NexusError> {
        let (path, was_directory) = self.entry_path(request.entry)?;
        let metadata = fs::symlink_metadata(&path).map_err(|e| NexusError::from_io(&e))?;
        let attributes = metadata.file_attributes();
        if scan::is_directory(attributes) != was_directory {
            return Err(stale());
        }
        if was_directory {
            return Err(NexusError::new(
                ErrorCode::Unsupported,
                "Folders are opened inside Nexus.",
            ));
        }
        if scan::is_cloud_only(attributes) && !request.allow_hydration {
            return Err(NexusError::new(
                ErrorCode::HydrationRequired,
                "This file is stored online and must be downloaded first.",
            ));
        }
        Ok(OpenTarget { path })
    }

    /// The exact folder a listing was read from.
    pub fn folder(&self, listing_id: u64) -> Result<PathBuf, NexusError> {
        let path = self.listing(listing_id)?.snapshot.path.clone();
        path.ok_or_else(|| {
            NexusError::new(
                ErrorCode::Unsupported,
                "Open a folder first. Search results are not a place.",
            )
        })
    }

    /// Resolves entries to exact paths, each at most once, in display order
    /// of the identifiers given. Items inside another given item are left out:
    /// whatever happens to the folder happens to them.
    pub fn targets(&self, selection: &Selection) -> Result<Vec<Target>, NexusError> {
        let listing = self.listing(selection.listing_id)?;
        let mut seen = HashSet::new();
        let mut targets = selection
            .entry_ids
            .iter()
            .filter(|&&id| seen.insert(id))
            .map(|&id| target(&listing, id))
            .collect::<Result<Vec<_>, _>>()?;
        if listing.snapshot.path.is_none() {
            let folders: HashSet<PathBuf> = targets
                .iter()
                .filter(|target| target.directory)
                .map(|target| target.path.clone())
                .collect();
            targets.retain(|target| {
                let mut above = target.path.ancestors().skip(1);
                !above.any(|folder| folders.contains(folder))
            });
        }
        Ok(targets)
    }

    /// Those of the entries that are files and can be read without a download,
    /// in the order given.
    pub fn local_files(&self, listing_id: u64, ids: &[u32]) -> Result<Vec<LocalFile>, NexusError> {
        let listing = self.listing(listing_id)?;
        let local = |&id: &u32| {
            let raw = listing.snapshot.entries.get(id as usize)?;
            let elsewhere = raw.link || scan::is_cloud_only(raw.attributes);
            if raw.is_directory() || elsewhere {
                return None;
            }
            Some(LocalFile {
                id,
                path: target(&listing, id).ok()?.path,
                size: raw.size,
                modified_ms: raw.modified_ms,
            })
        };
        Ok(ids.iter().filter_map(local).collect())
    }

    pub fn entry_ids(&self, request: &EntryIdsRequest) -> Result<Vec<u32>, NexusError> {
        check(&request.view)?;
        let order = self.listing(request.listing_id)?.order(&request.view);
        let end = (request.end as usize).min(order.len());
        let start = (request.start as usize).min(end);
        Ok(order[start..end].to_vec())
    }

    /// Every shown copy except the oldest of each group, which may be hidden.
    pub fn extra_copies(
        &self,
        listing_id: u64,
        view: &ViewOptions,
    ) -> Result<Vec<u32>, NexusError> {
        check(view)?;
        let listing = self.listing(listing_id)?;
        let entries = &listing.snapshot.entries;
        let mut oldest: HashMap<u32, u32> = HashMap::new();
        for (id, entry) in (0..).zip(entries) {
            let Some(group) = entry.group else { continue };
            let kept = oldest.entry(group).or_insert(id);
            if entry.created < entries[*kept as usize].created {
                *kept = id;
            }
        }
        let is_extra = |id: &u32| {
            let group = entries[*id as usize].group;
            group.is_some_and(|group| oldest.get(&group) != Some(id))
        };
        Ok(listing
            .order(view)
            .iter()
            .copied()
            .filter(is_extra)
            .collect())
    }

    /// How many groups of equal files a selection has every copy of.
    pub fn whole_groups(&self, selection: &Selection) -> Result<u32, NexusError> {
        let listing = self.listing(selection.listing_id)?;
        let entries = &listing.snapshot.entries;
        let chosen: HashSet<u32> = selection.entry_ids.iter().copied().collect();
        let mut left: HashMap<u32, bool> = HashMap::new();
        for (id, entry) in (0..).zip(entries) {
            if let Some(group) = entry.group {
                *left.entry(group).or_default() |= !chosen.contains(&id);
            }
        }
        Ok(count(left.into_values().filter(|&left| !left).count()))
    }

    /// Finds entries by name. Names that are not in the view are left out.
    pub fn locate(&self, request: &LocateRequest) -> Result<Vec<EntryPosition>, NexusError> {
        check(&request.view)?;
        if request.names.len() > MAX_LOCATED_NAMES {
            return Err(NexusError::new(ErrorCode::Unsupported, "Too many names."));
        }
        let listing = self.listing(request.listing_id)?;
        let names: HashSet<&str> = request.names.iter().map(String::as_str).collect();
        Ok(listing
            .order(&request.view)
            .iter()
            .zip(0..)
            .filter(|&(&id, _)| {
                let name = listing.snapshot.entries[id as usize].name.to_string_lossy();
                names.contains(name.as_ref())
            })
            .map(|(&id, index)| EntryPosition { id, index })
            .collect())
    }

    fn begin(&self, request_id: &str) -> Result<CancelFlag, NexusError> {
        if request_id.is_empty() || request_id.len() > MAX_REQUEST_ID_LENGTH {
            return Err(NexusError::new(
                ErrorCode::Unsupported,
                "The request identifier is not valid.",
            ));
        }
        let flag = CancelFlag::default();
        let mut state = lock(&self.state);
        if let Some(index) = state.cancelled_early.iter().position(|id| id == request_id) {
            state.cancelled_early.remove(index);
            flag.cancel();
        }
        state.running.insert(request_id.to_owned(), flag.clone());
        Ok(flag)
    }

    /// The folder a location names, without checking that it exists.
    pub fn resolve(&self, location: &Location) -> Result<PathBuf, NexusError> {
        match location {
            Location::Path { path } => path::parse_user_path(path),
            Location::Entry { entry } => Ok(self.entry_path(*entry)?.0),
        }
    }

    /// The exact path of a listed entry, and whether it was a directory.
    fn entry_path(&self, entry: EntryRef) -> Result<(PathBuf, bool), NexusError> {
        let listing = self.listing(entry.listing_id)?;
        let target = target(&listing, entry.entry_id)?;
        Ok((target.path, target.directory))
    }

    fn listing(&self, id: u64) -> Result<Arc<Listing>, NexusError> {
        let state = lock(&self.state);
        let found = state.listings.iter().find(|listing| listing.id == id);
        found.cloned().ok_or_else(stale)
    }

    fn store(&self, snapshot: Snapshot) -> Arc<Listing> {
        let hidden = count(snapshot.entries.iter().filter(|e| e.is_hidden()).count());
        let mut state = lock(&self.state);
        state.last_id += 1;
        let listing = Arc::new(Listing {
            id: state.last_id,
            snapshot,
            hidden,
            order: Mutex::new(None),
        });
        state.listings.push_back(Arc::clone(&listing));
        while state.listings.len() > 1
            && (state.listings.len() > MAX_LISTINGS
                || cached_entries(&state.listings) > MAX_CACHED_ENTRIES)
        {
            state.listings.pop_front();
        }
        listing
    }
}

fn target(listing: &Listing, id: u32) -> Result<Target, NexusError> {
    let raw = listing
        .snapshot
        .entries
        .get(id as usize)
        .ok_or_else(stale)?;
    if path::is_ambiguous_name(&raw.name.to_string_lossy()) {
        return Err(NexusError::new(
            ErrorCode::Unsupported,
            "Windows could use a different item because this name is reserved or ends with a \
             dot or space.",
        ));
    }
    let folder = raw.folder.as_deref().or(listing.snapshot.path.as_deref());
    Ok(Target {
        path: folder.ok_or_else(stale)?.join(&raw.name),
        directory: raw.is_directory(),
        created: raw.created,
    })
}

fn check(view: &ViewOptions) -> Result<(), NexusError> {
    if view.filter.len() > MAX_FILTER_LENGTH {
        return Err(NexusError::new(
            ErrorCode::Unsupported,
            "This filter is too long.",
        ));
    }
    Ok(())
}

fn cached_entries(listings: &VecDeque<Arc<Listing>>) -> usize {
    listings.iter().map(|l| l.snapshot.entries.len()).sum()
}

/// A panic while holding a lock cannot leave this state inconsistent.
fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

fn count(value: usize) -> u32 {
    u32::try_from(value).unwrap_or(u32::MAX)
}

fn stale() -> NexusError {
    NexusError::new(
        ErrorCode::StaleEntry,
        "This folder has changed. Refresh it and try again.",
    )
}

fn to_entry(id: u32, raw: &RawEntry) -> Entry {
    let directory = raw.is_directory();
    Entry {
        id,
        name: raw.name.to_string_lossy().into_owned(),
        folder: raw.folder.as_ref().map(|f| f.display().to_string()),
        kind: if directory {
            EntryKind::Directory
        } else {
            EntryKind::File
        },
        extension: raw.extension.clone(),
        size: (!directory).then_some(raw.size),
        modified_ms: raw.modified_ms,
        hidden: raw.is_hidden(),
        link: raw.link,
        cloud_only: scan::is_cloud_only(raw.attributes),
        in_text: raw.in_text,
        source: raw.source.clone(),
        group: raw.group,
    }
}
