use std::{
    collections::{HashMap, HashSet},
    ffi::{OsStr, OsString},
    path::PathBuf,
};

use nexus_platform_win::DirectoryItem;
use nexus_search::Kind;

/// No record: the parent of a root, or the end of a list.
pub const NONE: u32 = u32::MAX;
/// Bounds memory. Folders whose items no longer fit count as unreadable.
const MAX_ITEMS: usize = 10_000_000;
/// Names left behind by changes are reclaimed beyond this size.
const MIN_WASTE: usize = 1 << 20;

/// In the tree and findable.
const LIVE: u8 = 1;
/// Kept for a moment in case the folder turns up elsewhere.
const DETACHED: u8 = 2;

/// One file or folder. Kept small, because there can be millions.
#[derive(Clone, Copy, Debug)]
pub struct Record {
    pub file_id: u64,
    pub size: u64,
    /// Times are in 100-nanosecond intervals since 1601, zero when unknown.
    pub modified: i64,
    pub created: i64,
    pub parent: u32,
    pub attributes: u32,
    /// Changes when the slot is given to another item.
    pub generation: u32,
    name: u32,
    first_child: u32,
    next_sibling: u32,
    name_length: u16,
    /// Zero if the name is already lowercase.
    lower_length: u16,
    pub kind: Kind,
    pub link: bool,
    flags: u8,
}

impl Record {
    pub fn is_live(&self) -> bool {
        self.flags == LIVE
    }

    pub fn is_directory(&self) -> bool {
        nexus_filesystem::is_directory(self.attributes)
    }

    /// Folders behind links belong to another place.
    pub fn has_contents(&self) -> bool {
        self.is_directory() && !self.link
    }
}

/// A row as it is saved.
pub struct Row {
    pub slot: u32,
    pub parent: Option<u32>,
    pub item: DirectoryItem,
}

/// What reading a folder changed.
#[derive(Debug, Default)]
pub struct Applied {
    /// Slots whose saved row is out of date.
    pub changed: Vec<u32>,
    /// Folders that were not here before. Their contents are unknown.
    pub new_folders: Vec<u32>,
    /// All folders directly inside, including the new ones.
    pub folders: Vec<u32>,
    /// Change in the number of items below the root.
    pub difference: i64,
    /// Some items did not fit.
    pub truncated: bool,
}

/// All indexed items. A slot names an item until it is removed; children are
/// linked lists through the records.
#[derive(Default)]
pub struct Tree {
    records: Vec<Record>,
    /// Every name, each followed by its lowercase form if that differs.
    names: String,
    wasted: usize,
    free: Vec<u32>,
    /// Names that are not valid Unicode, exactly.
    exact: HashMap<u32, OsString>,
    /// Folders that disappeared, by file identifier.
    detached: HashMap<u64, u32>,
    /// Roots that cannot be reached now.
    pub offline: Vec<u32>,
}

impl Tree {
    pub fn records(&self) -> &[Record] {
        &self.records
    }

    pub fn live(&self, slot: u32, generation: u32) -> bool {
        self.get(slot)
            .is_some_and(|r| r.is_live() && r.generation == generation)
    }

    pub fn get(&self, slot: u32) -> Option<&Record> {
        self.records.get(slot as usize)
    }

    fn at(&self, slot: u32) -> &Record {
        &self.records[slot as usize]
    }

    fn at_mut(&mut self, slot: u32) -> &mut Record {
        &mut self.records[slot as usize]
    }

    /// For display and matching; unpaired surrogates are replaced.
    pub fn name(&self, record: &Record) -> &str {
        let start = record.name as usize;
        &self.names[start..start + usize::from(record.name_length)]
    }

    pub fn lower_name(&self, record: &Record) -> &str {
        if record.lower_length == 0 {
            return self.name(record);
        }
        let start = record.name as usize + usize::from(record.name_length);
        &self.names[start..start + usize::from(record.lower_length)]
    }

    /// The name Windows knows the item by.
    pub fn exact_name(&self, slot: u32) -> OsString {
        self.exact
            .get(&slot)
            .cloned()
            .unwrap_or_else(|| self.name(self.at(slot)).into())
    }

    pub fn path(&self, slot: u32) -> PathBuf {
        let mut above = Vec::new();
        let mut current = slot;
        while current != NONE {
            above.push(current);
            current = self.at(current).parent;
        }
        above
            .into_iter()
            .rev()
            .map(|slot| self.exact_name(slot))
            .collect()
    }

    pub fn root_of(&self, mut slot: u32) -> u32 {
        while self.at(slot).parent != NONE {
            slot = self.at(slot).parent;
        }
        slot
    }

    pub fn children(&self, folder: u32) -> impl Iterator<Item = u32> {
        let mut next = self.at(folder).first_child;
        std::iter::from_fn(move || {
            let current = next;
            (current != NONE).then(|| {
                next = self.at(current).next_sibling;
                current
            })
        })
    }

    /// Known folders of a root that have one of these file identifiers.
    pub fn folders_with(&self, root: u32, ids: &HashSet<u64>) -> Vec<u32> {
        (0..)
            .zip(&self.records)
            .filter(|(_, r)| r.is_live() && r.has_contents() && ids.contains(&r.file_id))
            .map(|(slot, _)| slot)
            .filter(|&slot| slot != root && self.root_of(slot) == root)
            .collect()
    }

    /// Follows names below a folder, ignoring case as Windows does.
    pub fn find<'a>(&self, from: u32, names: impl Iterator<Item = &'a OsStr>) -> Option<u32> {
        let mut current = from;
        for name in names {
            let lower = name.to_string_lossy().to_lowercase();
            current = self
                .children(current)
                .find(|&child| self.lower_name(self.at(child)) == lower)?;
        }
        Some(current)
    }

    fn write_name(&mut self, slot: u32, name: &OsStr) {
        let shown = name.to_string_lossy();
        let lower = shown.to_lowercase();
        if name.to_str().is_none() {
            self.exact.insert(slot, name.to_owned());
        } else if !self.exact.is_empty() {
            self.exact.remove(&slot);
        }
        // Windows limits names to 255 units; only root paths can be longer,
        // and they are limited to 32,767.
        let start = u32::try_from(self.names.len()).unwrap_or(0);
        let differs = lower != shown;
        self.names.push_str(&shown);
        if differs {
            self.names.push_str(&lower);
        }
        let record = self.at_mut(slot);
        record.name = start;
        record.name_length = u16::try_from(shown.len()).unwrap_or(0);
        record.lower_length = if differs {
            u16::try_from(lower.len()).unwrap_or(0)
        } else {
            0
        };
        record.kind = if nexus_filesystem::is_directory(record.attributes) {
            Kind::Folder
        } else {
            Kind::of_file(&lower)
        };
    }

    fn release_name(&mut self, slot: u32) {
        let record = self.at(slot);
        self.wasted += usize::from(record.name_length) + usize::from(record.lower_length);
    }

    fn fill(&mut self, slot: u32, item: &DirectoryItem) {
        let record = self.at_mut(slot);
        record.file_id = item.file_id;
        record.size = item.size;
        record.modified = item.modified;
        record.created = item.created;
        record.attributes = item.attributes;
        record.link = item.link;
    }

    fn insert(&mut self, parent: u32, item: &DirectoryItem) -> u32 {
        let empty = Record {
            file_id: 0,
            size: 0,
            modified: 0,
            created: 0,
            parent,
            attributes: 0,
            generation: 0,
            name: 0,
            first_child: NONE,
            next_sibling: NONE,
            name_length: 0,
            lower_length: 0,
            kind: Kind::Other,
            link: false,
            flags: LIVE,
        };
        let slot = match self.free.pop() {
            Some(slot) => {
                let generation = self.at(slot).generation;
                *self.at_mut(slot) = Record {
                    generation,
                    ..empty
                };
                slot
            }
            None => {
                self.records.push(empty);
                // `MAX_ITEMS` keeps this far below the limit.
                (self.records.len() - 1) as u32
            }
        };
        self.fill(slot, item);
        self.write_name(slot, &item.name);
        self.link(slot, parent);
        slot
    }

    fn link(&mut self, slot: u32, parent: u32) {
        self.at_mut(slot).parent = parent;
        if parent != NONE {
            self.at_mut(slot).next_sibling = self.at(parent).first_child;
            self.at_mut(parent).first_child = slot;
        }
    }

    /// Adds a root, whose name is its full path.
    pub fn insert_root(&mut self, path: &OsStr) -> u32 {
        const DIRECTORY: u32 = 0x10;
        self.insert(
            NONE,
            &DirectoryItem {
                name: path.to_owned(),
                file_id: 0,
                attributes: DIRECTORY,
                link: false,
                size: 0,
                modified: 0,
                created: 0,
            },
        )
    }

    /// The item and everything below it.
    fn subtree(&self, slot: u32) -> Vec<u32> {
        let mut all = vec![slot];
        let mut next = 0;
        while next < all.len() {
            all.extend(self.children(all[next]));
            next += 1;
        }
        all
    }

    /// Frees an item that is no longer in its parent's list, with everything
    /// below it. Returns the freed slots.
    fn release(&mut self, slot: u32) -> Vec<u32> {
        let all = self.subtree(slot);
        for &slot in &all {
            self.release_name(slot);
            self.exact.remove(&slot);
            let record = self.at_mut(slot);
            record.flags = 0;
            record.generation = record.generation.wrapping_add(1);
            record.first_child = NONE;
            self.free.push(slot);
        }
        all
    }

    /// Removes an item and everything below it.
    pub fn remove(&mut self, slot: u32) -> Vec<u32> {
        let parent = self.at(slot).parent;
        if parent != NONE {
            let kept: Vec<u32> = self.children(parent).filter(|&c| c != slot).collect();
            self.set_children(parent, &kept);
        }
        self.release(slot)
    }

    fn set_children(&mut self, folder: u32, children: &[u32]) {
        let mut next = NONE;
        for &child in children.iter().rev() {
            self.at_mut(child).next_sibling = next;
            next = child;
        }
        self.at_mut(folder).first_child = next;
    }

    /// Makes the children of `folder` match what was read from the disk.
    pub fn apply(&mut self, folder: u32, items: &[DirectoryItem]) -> Applied {
        let mut applied = Applied::default();
        let mut missing: HashMap<&str, u32> = HashMap::new();
        for child in self.children(folder) {
            missing.insert(self.name(self.at(child)), child);
        }
        // Decide everything before changing anything the map borrows.
        let planned: Vec<Option<u32>> = items
            .iter()
            .map(|item| {
                let name = item.name.to_string_lossy();
                let &slot = missing.get(name.as_ref())?;
                let known = self.at(slot);
                // Another folder under the same name has other contents.
                let same = known.is_directory() == nexus_filesystem::is_directory(item.attributes)
                    && known.link == item.link
                    && (!known.is_directory() || known.file_id == item.file_id);
                if same {
                    missing.remove(name.as_ref())
                } else {
                    None
                }
            })
            .collect();
        let missing: Vec<u32> = missing.into_values().collect();

        for slot in missing {
            // Forgotten below if the folder does not turn up somewhere else.
            if self.at(slot).has_contents() {
                let all = self.subtree(slot);
                applied.difference -= all.len() as i64;
                for slot in all {
                    self.at_mut(slot).flags = DETACHED;
                }
                let id = self.at(slot).file_id;
                if let Some(older) = self.detached.insert(id, slot) {
                    applied.changed.extend(self.release(older));
                }
            } else {
                applied.difference -= 1;
                applied.changed.extend(self.release(slot));
            }
        }

        let mut children = Vec::with_capacity(items.len());
        for (item, known) in items.iter().zip(planned) {
            if let Some(slot) = known {
                let record = self.at(slot);
                if (record.size, record.modified, record.created)
                    != (item.size, item.modified, item.created)
                    || (record.attributes, record.file_id) != (item.attributes, item.file_id)
                {
                    self.fill(slot, item);
                    applied.changed.push(slot);
                }
                children.push(slot);
                continue;
            }
            if let Some(slot) = self.reattach(item) {
                applied.difference += self.revive(slot) as i64;
                self.at_mut(slot).parent = folder;
                applied.changed.push(slot);
                applied.new_folders.push(slot);
                children.push(slot);
                continue;
            }
            if self.records.len() - self.free.len() >= MAX_ITEMS {
                applied.truncated = true;
                break;
            }
            let slot = self.insert(NONE, item);
            self.at_mut(slot).parent = folder;
            applied.difference += 1;
            applied.changed.push(slot);
            if self.at(slot).has_contents() {
                applied.new_folders.push(slot);
            }
            children.push(slot);
        }
        self.set_children(folder, &children);
        applied.folders = children
            .into_iter()
            .filter(|&slot| self.at(slot).has_contents())
            .collect();
        self.compact();
        applied
    }

    /// Finds the detached folder that `item` is, under its new name.
    fn reattach(&mut self, item: &DirectoryItem) -> Option<u32> {
        if item.link || !nexus_filesystem::is_directory(item.attributes) {
            return None;
        }
        let &slot = self.detached.get(&item.file_id)?;
        if item.file_id == 0 || self.at(slot).created != item.created {
            return None;
        }
        self.detached.remove(&item.file_id);
        self.release_name(slot);
        self.fill(slot, item);
        self.write_name(slot, &item.name);
        Some(slot)
    }

    fn revive(&mut self, slot: u32) -> usize {
        let all = self.subtree(slot);
        for &slot in &all {
            self.at_mut(slot).flags = LIVE;
        }
        all.len()
    }

    pub fn has_detached(&self) -> bool {
        !self.detached.is_empty()
    }

    /// Forgets folders that did not turn up anywhere.
    pub fn forget_detached(&mut self) -> Vec<u32> {
        let slots: Vec<u32> = self.detached.drain().map(|(_, slot)| slot).collect();
        slots
            .into_iter()
            .flat_map(|slot| self.release(slot))
            .collect()
    }

    fn compact(&mut self) {
        if self.wasted < MIN_WASTE || self.wasted < self.names.len() / 2 {
            return;
        }
        let mut names = String::with_capacity(self.names.len() - self.wasted);
        for record in &mut self.records {
            if record.flags == 0 {
                continue;
            }
            let start = record.name as usize;
            let length = usize::from(record.name_length) + usize::from(record.lower_length);
            record.name = names.len() as u32;
            names.push_str(&self.names[start..start + length]);
        }
        self.names = names;
        self.wasted = 0;
    }

    /// The saved form of a slot, or `None` if nothing should be saved.
    /// Detached folders keep their old row until they are found or forgotten.
    pub fn row(&self, slot: u32) -> Option<Row> {
        let record = self.get(slot).filter(|r| r.flags != 0)?;
        Some(Row {
            slot,
            parent: (record.parent != NONE).then_some(record.parent),
            item: DirectoryItem {
                name: self.exact_name(slot),
                file_id: record.file_id,
                attributes: record.attributes,
                link: record.link,
                size: record.size,
                modified: record.modified,
                created: record.created,
            },
        })
    }

    /// Rebuilds a tree from rows in the order of their slots. Rows that are not
    /// connected to a root are dropped, and their slots returned.
    pub fn restore(rows: impl Iterator<Item = Row>) -> (Self, Vec<u32>) {
        let mut tree = Self::default();
        for row in rows {
            // Rows are few compared to slots only in a damaged file.
            if row.slot as usize >= MAX_ITEMS * 2 {
                break;
            }
            while tree.records.len() < row.slot as usize {
                let gap = tree.records.len() as u32;
                let filler = tree.insert_root(OsStr::new(""));
                debug_assert_eq!(filler, gap);
                tree.at_mut(gap).flags = 0;
            }
            let slot = tree.insert(NONE, &row.item);
            // Not linked yet: the parent may come later.
            tree.at_mut(slot).parent = row.parent.unwrap_or(NONE);
            if row.parent.is_some() {
                tree.at_mut(slot).flags = DETACHED;
            }
        }
        for slot in 0..tree.records.len() as u32 {
            let Record { parent, flags, .. } = *tree.at(slot);
            let valid = tree
                .get(parent)
                .is_some_and(|p| p.flags != 0 && p.has_contents());
            if flags == DETACHED && valid {
                tree.link(slot, parent);
            }
        }
        let roots: Vec<u32> = (0..tree.records.len() as u32)
            .filter(|&slot| tree.at(slot).flags == LIVE)
            .collect();
        for root in roots {
            tree.revive(root);
        }
        let mut dropped = Vec::new();
        for slot in 0..tree.records.len() as u32 {
            if tree.at(slot).flags == DETACHED {
                tree.release_name(slot);
                dropped.push(slot);
            }
            if tree.at(slot).flags != LIVE {
                tree.at_mut(slot).flags = 0;
                tree.at_mut(slot).first_child = NONE;
                tree.free.push(slot);
            }
        }
        (tree, dropped)
    }

    pub fn roots(&self) -> Vec<u32> {
        (0..self.records.len() as u32)
            .filter(|&slot| self.at(slot).is_live() && self.at(slot).parent == NONE)
            .collect()
    }

    /// Items below a root, without the root.
    pub fn count_below(&self, slot: u32) -> usize {
        self.subtree(slot).len() - 1
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const DIRECTORY: u32 = 0x10;

    fn item(name: &str, id: u64, attributes: u32) -> DirectoryItem {
        DirectoryItem {
            name: name.into(),
            file_id: id,
            attributes,
            link: false,
            size: id,
            modified: 1,
            created: 1,
        }
    }

    fn file(name: &str, id: u64) -> DirectoryItem {
        item(name, id, 0)
    }

    fn folder(name: &str, id: u64) -> DirectoryItem {
        item(name, id, DIRECTORY)
    }

    /// Every findable path, sorted.
    fn paths(tree: &Tree) -> Vec<String> {
        let mut all: Vec<String> = (0..tree.records.len() as u32)
            .filter(|&slot| tree.at(slot).is_live() && tree.at(slot).parent != NONE)
            .map(|slot| tree.path(slot).to_string_lossy()[3..].to_owned())
            .collect();
        all.sort();
        all
    }

    fn sample() -> (Tree, u32, u32) {
        let mut tree = Tree::default();
        let root = tree.insert_root(OsStr::new(r"C:\"));
        let applied = tree.apply(root, &[folder("Work", 1), file("a.txt", 2)]);
        assert_eq!((applied.difference, applied.new_folders.len()), (2, 1));
        let work = applied.new_folders[0];
        tree.apply(work, &[file("Report.PDF", 3), folder("Old", 4)]);
        (tree, root, work)
    }

    #[test]
    fn applying_the_same_folder_again_changes_nothing() {
        let (mut tree, root, _) = sample();
        let again = tree.apply(root, &[file("a.txt", 2), folder("Work", 1)]);
        assert!(again.changed.is_empty() && again.new_folders.is_empty());
        assert_eq!((again.difference, again.folders.len()), (0, 1));
        assert_eq!(
            paths(&tree),
            ["Work", r"Work\Old", r"Work\Report.PDF", "a.txt"]
        );
    }

    #[test]
    fn a_renamed_folder_keeps_its_contents_and_slot() {
        let (mut tree, root, work) = sample();
        let applied = tree.apply(root, &[folder("Projects", 1), file("a.txt", 2)]);
        assert_eq!(
            (applied.difference, &*applied.new_folders),
            (0, &[work][..])
        );
        assert!(!tree.has_detached());
        assert_eq!(
            paths(&tree),
            ["Projects", r"Projects\Old", r"Projects\Report.PDF", "a.txt"]
        );
    }

    #[test]
    fn a_folder_moved_elsewhere_is_found_again() {
        let (mut tree, root, work) = sample();
        let old = tree.find(work, [OsStr::new("OLD")].into_iter()).unwrap();
        tree.apply(old, &[file("deep.txt", 9)]);
        // Its former place is read first.
        assert_eq!(tree.apply(work, &[file("Report.PDF", 3)]).difference, -2);
        assert_eq!(paths(&tree), ["Work", r"Work\Report.PDF", "a.txt"]);
        let items = [folder("Work", 1), file("a.txt", 2), folder("Old", 4)];
        assert_eq!(tree.apply(root, &items).difference, 2);
        assert!(paths(&tree).contains(&r"Old\deep.txt".to_owned()));
    }

    #[test]
    fn deleted_folders_are_hidden_at_once_and_then_forgotten() {
        let (mut tree, root, work) = sample();
        let generation = tree.at(work).generation;
        assert_eq!(tree.apply(root, &[file("a.txt", 2)]).difference, -3);
        assert_eq!(paths(&tree), ["a.txt"]);
        assert_eq!(tree.forget_detached().len(), 3);
        // The slot is used again, but old references to it are refused.
        for id in 10..14 {
            let name = format!("{id}");
            let mut items = vec![file("a.txt", 2)];
            items.push(file(&name, id));
            tree.apply(root, &items);
        }
        assert!(!tree.live(work, generation));
        assert!(tree.records.len() <= 6);
    }

    #[test]
    fn a_new_folder_under_an_old_name_does_not_keep_the_contents() {
        let (mut tree, root, _) = sample();
        let applied = tree.apply(root, &[folder("Work", 77), file("a.txt", 2)]);
        assert_eq!(applied.new_folders.len(), 1);
        assert_eq!(paths(&tree), ["Work", "a.txt"]);
    }

    #[test]
    fn names_that_are_not_unicode_stay_exact() {
        use std::os::windows::ffi::OsStringExt;
        let mut tree = Tree::default();
        let root = tree.insert_root(OsStr::new(r"C:\"));
        let name = OsString::from_wide(&[0x61, 0xd800]);
        let odd = DirectoryItem {
            name: name.clone(),
            ..file("", 5)
        };
        let slot = tree.apply(root, &[odd]).changed[0];
        assert_eq!(tree.path(slot).file_name(), Some(&*name));
        let (restored, _) = Tree::restore((0..2).filter_map(|slot| tree.row(slot)));
        assert_eq!(restored.exact_name(slot), name);
    }

    #[test]
    fn restoring_keeps_slots_and_drops_disconnected_rows() {
        let (mut tree, root, work) = sample();
        tree.apply(root, &[folder("Work", 1)]);
        let slots = tree.records.len() as u32;
        let rows = || (0..slots).filter_map(|slot| tree.row(slot));
        let (restored, dropped) = Tree::restore(rows());
        assert_eq!(paths(&restored), paths(&tree));
        assert!(dropped.is_empty());
        assert_eq!(restored.path(work), tree.path(work));

        let (damaged, dropped) = Tree::restore(rows().filter(|row| row.slot != work));
        assert_eq!((paths(&damaged).len(), dropped.len()), (0, 2));
        // Items that contain each other must not hang or appear.
        let cycle = rows().map(|mut row| {
            if row.slot == work {
                row.parent = Some(work);
            }
            row
        });
        assert!(paths(&Tree::restore(cycle).0).is_empty());
    }

    #[test]
    fn space_of_old_names_is_reclaimed() {
        let mut tree = Tree::default();
        let root = tree.insert_root(OsStr::new(r"C:\"));
        for round in 0..40 {
            let items: Vec<_> = (0..500)
                .map(|i| file(&format!("{round} {i} {}", "X".repeat(100)), i))
                .collect();
            tree.apply(root, &items);
        }
        assert!(tree.names.len() < 3 * MIN_WASTE, "{}", tree.names.len());
        assert_eq!(tree.count_below(root), 500);
        assert!(paths(&tree).iter().all(|path| path.starts_with("39 ")));
    }
}
