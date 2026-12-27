//! What takes up space, as far as the index knows.

use std::{cmp::Reverse, collections::HashMap, path::Path};

use nexus_filesystem::{Found, is_cloud_only};
use nexus_search::Kind;
use nexus_shared_types::{StorageItem, StorageReport};

use crate::{
    found, locate,
    query::is_tool,
    tree::{Record, Tree},
};

/// Nobody reads further, and the rest is counted.
const MAX_ITEMS: usize = 200;
/// Documents, pictures and videos. Programs need their copies of code and
/// libraries where they are, so listing those only invites damage.
const COMPARED: u16 = Kind::Pdf.bit()
    | Kind::Text.bit()
    | Kind::Spreadsheet.bit()
    | Kind::Presentation.bit()
    | Kind::Image.bit()
    | Kind::Video.bit();

#[derive(Clone, Copy, Default)]
struct Total {
    bytes: u64,
    files: u32,
}

/// What a file takes up on this computer.
fn stored(record: &Record) -> u64 {
    if is_cloud_only(record.attributes) {
        0
    } else {
        record.size
    }
}

/// The item, unless it is gone or on a drive that is not connected.
fn reachable(tree: &Tree, slot: u32) -> Option<&Record> {
    let record = tree.get(slot).filter(|record| record.is_live())?;
    (!tree.offline.contains(&slot)).then_some(record)
}

fn total(tree: &Tree, slot: u32) -> Total {
    let mut sum = Total::default();
    let mut waiting = vec![slot];
    while let Some(slot) = waiting.pop() {
        let Some(record) = reachable(tree, slot) else {
            continue;
        };
        if record.is_directory() {
            waiting.extend(tree.children(slot));
        } else {
            sum.bytes += stored(record);
            sum.files += 1;
        }
    }
    sum
}

pub fn report(tree: &Tree, folder: Option<&Path>) -> Option<StorageReport> {
    let slot = match folder {
        Some(path) => Some(locate(tree, path)?),
        None => None,
    };
    let inside: Vec<u32> = match slot {
        Some(slot) => tree.children(slot).collect(),
        None => tree.roots(),
    };
    let mut items: Vec<(u32, Total)> = inside
        .into_iter()
        .map(|item| (item, total(tree, item)))
        .collect();
    let bytes = items.iter().map(|(_, total)| total.bytes).sum();
    let files = items.iter().map(|(_, total)| total.files).sum();
    items.sort_by_key(|(_, total)| Reverse((total.bytes, total.files)));
    let left_out = items.len().saturating_sub(MAX_ITEMS);
    items.truncate(MAX_ITEMS);
    let shown = |slot: u32| tree.path(slot).display().to_string();
    Some(StorageReport {
        path: slot.map(shown),
        parent: slot
            .and_then(|slot| tree.get(slot))
            .filter(|record| tree.get(record.parent).is_some())
            .map(|record| shown(record.parent)),
        bytes,
        files,
        items: items
            .into_iter()
            .filter_map(|(slot, total)| {
                let record = tree.get(slot)?;
                Some(StorageItem {
                    name: tree.name(record).to_owned(),
                    path: shown(slot),
                    directory: record.is_directory(),
                    bytes: total.bytes,
                    files: total.files,
                })
            })
            .collect(),
        left_out: u32::try_from(left_out).unwrap_or(u32::MAX),
    })
}

pub fn same_size(
    tree: &Tree,
    programs: &[u32],
    folder: Option<&Path>,
    least: u64,
) -> Option<Vec<Vec<Found>>> {
    let mut waiting = match folder {
        Some(path) => vec![locate(tree, path)?],
        None => tree.roots(),
    };
    let mut sizes: HashMap<u64, Vec<u32>> = HashMap::new();
    while let Some(slot) = waiting.pop() {
        let Some(record) = reachable(tree, slot) else {
            continue;
        };
        if record.is_directory() {
            // The folder that was asked for counts, whatever it is.
            waiting.extend(tree.children(slot).filter(|&child| {
                tree.get(child)
                    .is_some_and(|record| !is_tool(tree, programs, child, record))
            }));
        } else if COMPARED & record.kind.bit() != 0
            && !record.link
            && record.size >= least
            && !is_cloud_only(record.attributes)
        {
            sizes.entry(record.size).or_default().push(slot);
        }
    }
    let mut groups: Vec<(u64, Vec<u32>)> = sizes
        .into_iter()
        .filter(|(_, slots)| slots.len() > 1)
        .collect();
    groups.sort_unstable_by_key(|&(size, _)| Reverse(size));
    let mut folders = HashMap::new();
    let mut files = |slots: Vec<u32>| {
        slots
            .into_iter()
            .map(|slot| found(tree, slot, &mut folders))
            .collect()
    };
    Some(groups.into_iter().map(|(_, slots)| files(slots)).collect())
}
