use std::{
    cmp::Reverse,
    collections::{HashMap, HashSet},
    num::NonZero,
    thread,
};

use nexus_filesystem::{CancelFlag, filetime_from_ms};
use nexus_search::{Matcher, Query, Range, is_tool_name};
use nexus_shared_types::NexusError;

use crate::tree::{NONE, Record, Tree};
use crate::{FileKey, Known, TextMatch};

/// Below this, starting threads costs more than it saves.
const MIN_PER_THREAD: usize = 50_000;
const MAX_THREADS: usize = 8;
/// How many records are compared between looks at the cancel flag.
const CANCEL_INTERVAL: usize = 8192;

#[derive(Debug, Default)]
pub struct Matches {
    /// The best matches, best first.
    /// Whether the text was what matched, and not the name.
    pub slots: Vec<(u32, bool)>,
    pub total: usize,
    /// Matches that are left out because they belong to programs.
    pub tool_files: usize,
    pub similar: bool,
}

/// Matches by text come after all matches by name.
const IN_TEXT: u8 = u8::MAX - 1;
/// Added for files of programs, so that they come after the user's own files
/// that match in the same way: by name or by text.
const NAMED_TOOL: u8 = 4;
const TOOL_IN_TEXT: u8 = 1;

/// What happens to files that belong to programs.
#[derive(Clone, Copy, PartialEq, Eq)]
enum ToolFiles {
    /// They are asked for, so they are like all others.
    Listed,
    /// They have the name that is searched for, but are rarely what is meant.
    Last,
    /// Nothing but a date, type or size speaks for them.
    Counted,
}

/// Better matches are smaller: how the name matches, then the newest. For
/// matches by text, how well the text matches.
type Hit = (u8, Reverse<i64>, u32);

/// Where to search, and how much to return.
pub struct Limits<'a> {
    /// The item must be inside every one of these folders.
    pub scopes: &'a [u32],
    /// Folders that programs are installed in.
    pub programs: &'a [u32],
    pub results: usize,
}

struct Search<'a> {
    tree: &'a Tree,
    query: &'a Query,
    matcher: Matcher,
    /// Dates in the units of the records.
    modified: Range<i64>,
    created: Range<i64>,
    /// ".pdf" for "pdf".
    endings: Vec<String>,
    /// The item must be inside every one of these folders.
    scopes: &'a [u32],
    similar: bool,
    /// How well the text of these files matches. The best is the first.
    texts: HashMap<TextMatch, i64>,
    /// The files known to be from each source of the query.
    from: &'a [HashSet<FileKey>],
    tool_files: ToolFiles,
    programs: &'a [u32],
}

/// Remembers answers that depend only on the folder an item is in.
#[derive(Default)]
struct Folders {
    allowed: HashMap<u32, bool>,
    source: HashMap<u32, bool>,
    tool: HashMap<u32, bool>,
}

fn file_times(range: Range<i64>) -> Range<i64> {
    Range {
        start: range.start.map(filetime_from_ms),
        end: range.end.map(filetime_from_ms),
    }
}

fn in_period(range: &Range<i64>, time: i64) -> bool {
    // An unknown time is not evidence of anything.
    range.is_open() || (time != 0 && range.contains(time))
}

/// Whether this item itself, wherever it is, belongs to a program.
pub fn is_tool(tree: &Tree, programs: &[u32], slot: u32, record: &Record) -> bool {
    // Roots were chosen by the user.
    if record.parent == NONE {
        return false;
    }
    let directory = record.is_directory();
    let name = tree.lower_name(record);
    is_tool_name(name, directory)
        || (directory && programs.contains(&slot))
        // People use this name too. Cargo leaves a tag in its folders.
        || (directory
            && name == "target"
            && tree
                .children(slot)
                .filter_map(|child| tree.get(child))
                .any(|child| tree.lower_name(child) == "cachedir.tag"))
}

/// Whether the folder or one that it is in belongs to a program.
fn is_in_tool(tree: &Tree, programs: &[u32], folder: u32) -> bool {
    let mut current = folder;
    while let Some(record) = tree.get(current) {
        if is_tool(tree, programs, current, record) {
            return true;
        }
        current = record.parent;
    }
    false
}

impl Search<'_> {
    fn rank(&self, record: &Record, folders: &mut Folders) -> Option<(u8, i64)> {
        // Roots are locations, not results.
        if !record.is_live() || record.parent == NONE {
            return None;
        }
        let query = self.query;
        if !in_period(&self.modified, record.modified) || !in_period(&self.created, record.created)
        {
            return None;
        }
        let directory = record.is_directory();
        if (query.files_only && directory)
            || (!query.size.is_open() && (directory || !query.size.contains(record.size)))
        {
            return None;
        }
        let name = self.tree.lower_name(record);
        let typed = query.kinds != 0 || !self.endings.is_empty();
        if typed
            && query.kinds & record.kind.bit() == 0
            && (directory || !self.endings.iter().any(|ending| name.ends_with(ending)))
        {
            return None;
        }
        let rank = if self.similar {
            (self.matcher.is_similar(name).then_some(0)?, record.modified)
        } else if let Some(rank) = self.matcher.rank(name) {
            (rank, record.modified)
        } else if !self.texts.is_empty() && !directory && !self.matcher.is_excluded(name) {
            let version = TextMatch {
                file_id: record.file_id,
                created: record.created,
                size: record.size,
                modified: record.modified,
            };
            (IN_TEXT, *self.texts.get(&version)?)
        } else {
            return None;
        };
        let key = (record.file_id, record.created);
        let is_from = |(position, source): (usize, &nexus_search::From)| {
            name.contains(&source.hint)
                || self
                    .from
                    .get(position)
                    .is_some_and(|files| files.contains(&key))
        };
        if !query.sources.iter().enumerate().all(is_from)
            && !self.folder_has_source(record.parent, folders)
        {
            return None;
        }
        self.is_allowed(record.parent, folders).then_some(rank)
    }

    fn folder_has_source(&self, folder: u32, folders: &mut Folders) -> bool {
        if let Some(&known) = folders.source.get(&folder) {
            return known;
        }
        let mut current = folder;
        let mut found = vec![false; self.query.sources.len()];
        while let Some(record) = self.tree.get(current) {
            let name = self.tree.lower_name(record);
            for (found, source) in found.iter_mut().zip(&self.query.sources) {
                *found |= name.contains(&source.hint);
            }
            current = record.parent;
        }
        let result = found.into_iter().all(|found| found);
        folders.source.insert(folder, result);
        result
    }

    /// Whether the folder is in every scope and on a connected drive.
    fn is_allowed(&self, folder: u32, folders: &mut Folders) -> bool {
        if self.scopes.is_empty() && self.tree.offline.is_empty() {
            return true;
        }
        if let Some(&known) = folders.allowed.get(&folder) {
            return known;
        }
        let mut seen = 0;
        let mut current = folder;
        let mut connected = true;
        while let Some(record) = self.tree.get(current) {
            seen += self.scopes.iter().filter(|&&s| s == current).count();
            connected &= !self.tree.offline.contains(&current);
            current = record.parent;
        }
        let result = connected && seen == self.scopes.len();
        folders.allowed.insert(folder, result);
        result
    }

    fn belongs_to_tool(&self, slot: u32, record: &Record, folders: &mut Folders) -> bool {
        *folders
            .tool
            .entry(record.parent)
            .or_insert_with(|| is_in_tool(self.tree, self.programs, record.parent))
            || is_tool(self.tree, self.programs, slot, record)
    }

    /// The matches, and how many more belong to programs.
    fn part(&self, first: usize, records: &[Record], cancel: &CancelFlag) -> (Vec<Hit>, usize) {
        let mut hits = Vec::new();
        let mut tool_files = 0;
        let mut folders = Folders::default();
        for (chunk, records) in records.chunks(CANCEL_INTERVAL).enumerate() {
            if cancel.check().is_err() {
                return (hits, tool_files);
            }
            let first = first + chunk * CANCEL_INTERVAL;
            for (index, record) in records.iter().enumerate() {
                let Some((mut rank, order)) = self.rank(record, &mut folders) else {
                    continue;
                };
                let slot = (first + index) as u32;
                if self.tool_files != ToolFiles::Listed
                    && self.belongs_to_tool(slot, record, &mut folders)
                {
                    if self.tool_files == ToolFiles::Counted {
                        tool_files += 1;
                        continue;
                    }
                    rank += if rank == IN_TEXT {
                        TOOL_IN_TEXT
                    } else {
                        NAMED_TOOL
                    };
                }
                hits.push((rank, Reverse(order), slot));
            }
        }
        (hits, tool_files)
    }

    fn run(&self, cancel: &CancelFlag) -> Result<(Vec<Hit>, usize), NexusError> {
        let records = self.tree.records();
        let threads = thread::available_parallelism()
            .map_or(1, NonZero::get)
            .min(MAX_THREADS)
            .min(records.len() / MIN_PER_THREAD + 1);
        let size = records.len().div_ceil(threads).max(1);
        let (hits, tool_files) = thread::scope(|scope| {
            let parts: Vec<_> = records
                .chunks(size)
                .enumerate()
                .map(|(i, part)| scope.spawn(move || self.part(i * size, part, cancel)))
                .collect();
            // A panic in a part would be a bug; it must not hide as "no match".
            let mut all = (Vec::new(), 0);
            for part in parts {
                let (hits, tool_files) =
                    part.join().unwrap_or_else(|e| std::panic::resume_unwind(e));
                all.0.extend(hits);
                all.1 += tool_files;
            }
            all
        });
        cancel.check()?;
        Ok((hits, tool_files))
    }
}

/// Compares every record with the query and keeps the best.
pub fn run(
    tree: &Tree,
    query: &Query,
    known: &Known,
    limits: &Limits,
    cancel: &CancelFlag,
) -> Result<Matches, NexusError> {
    let &Limits {
        scopes,
        programs,
        results: limit,
    } = limits;
    if query.is_empty() {
        return Ok(Matches::default());
    }
    let mut search = Search {
        tree,
        query,
        matcher: Matcher::new(&query.terms, &query.excluded),
        modified: file_times(query.modified),
        created: file_times(query.created),
        endings: query.extensions.iter().map(|e| format!(".{e}")).collect(),
        scopes,
        similar: false,
        tool_files: if query.tool_files
            || scopes
                .iter()
                .any(|&scope| is_in_tool(tree, programs, scope))
        {
            ToolFiles::Listed
        } else if query.terms.is_empty() {
            ToolFiles::Counted
        } else {
            ToolFiles::Last
        },
        programs,
        from: &known.sources,
        texts: known
            .texts
            .iter()
            .copied()
            .zip((0..).map(|i: i64| -i))
            .collect(),
    };
    let (mut hits, mut tool_files) = search.run(cancel)?;
    if hits.is_empty() && search.matcher.can_be_similar() {
        search.similar = true;
        (hits, tool_files) = search.run(cancel)?;
    }
    let total = hits.len();
    if total > limit {
        hits.select_nth_unstable(limit);
        hits.truncate(limit);
    }
    hits.sort_unstable();
    Ok(Matches {
        slots: hits
            .into_iter()
            .map(|(rank, _, slot)| (slot, rank >= IN_TEXT))
            .collect(),
        total,
        tool_files,
        similar: search.similar && total > 0,
    })
}
