use std::cmp::Ordering;

use nexus_shared_types::{SortDirection, SortKey, ViewOptions};

use crate::{natural, scan::RawEntry};

/// Returns indices into `entries` in display order, folders first.
pub fn arrange(entries: &[RawEntry], view: &ViewOptions) -> Vec<u32> {
    let filter = view.filter.trim().to_lowercase();
    let mut order: Vec<u32> = (0u32..)
        .zip(entries)
        .filter(|(_, entry)| view.show_hidden || !entry.is_hidden())
        .filter(|(_, entry)| filter.is_empty() || entry.sort_name.contains(&filter))
        .map(|(index, _)| index)
        .collect();
    // Search results are already in order of relevance.
    if view.sort == SortKey::Relevance {
        if view.direction == SortDirection::Descending {
            order.reverse();
        }
        return order;
    }
    order.sort_unstable_by(|&a, &b| {
        compare(&entries[a as usize], &entries[b as usize], view).then(a.cmp(&b))
    });
    order
}

fn compare(a: &RawEntry, b: &RawEntry, view: &ViewOptions) -> Ordering {
    let directed = |order: Ordering| match view.direction {
        SortDirection::Ascending => order,
        SortDirection::Descending => order.reverse(),
    };
    let by_name = || natural::compare(&a.sort_name, &b.sort_name);
    let by_key = || match view.sort {
        SortKey::Relevance => Ordering::Equal,
        SortKey::Name => directed(by_name()),
        SortKey::Modified => match (a.modified_ms, b.modified_ms) {
            (Some(a), Some(b)) => directed(a.cmp(&b)),
            // Unknown dates stay last whichever way the column is sorted.
            (a, b) => b.is_some().cmp(&a.is_some()),
        },
        SortKey::Type => directed(a.extension.cmp(&b.extension)),
        // Folder sizes are unknown, so folders keep their name order.
        SortKey::Size if a.is_directory() => Ordering::Equal,
        SortKey::Size => directed(a.size.cmp(&b.size)),
    };
    b.is_directory()
        .cmp(&a.is_directory())
        .then_with(by_key)
        .then_with(by_name)
}

#[cfg(test)]
mod tests {
    use nexus_shared_types::{SortDirection, SortKey};

    use super::*;

    const DIRECTORY: u32 = 0x10;
    const HIDDEN: u32 = 0x2;

    fn entry(name: &str, attributes: u32, size: u64, modified: Option<i64>) -> RawEntry {
        RawEntry {
            name: name.into(),
            sort_name: name.to_lowercase(),
            extension: name.rsplit_once('.').map_or("", |(_, e)| e).to_lowercase(),
            attributes,
            link: false,
            size,
            modified_ms: modified,
            created: 0,
            folder: None,
            in_text: false,
            source: None,
            group: None,
        }
    }

    fn names(entries: &[RawEntry], sort: SortKey, direction: SortDirection) -> Vec<&str> {
        let view = ViewOptions {
            sort,
            direction,
            show_hidden: false,
            filter: String::new(),
        };
        arrange(entries, &view)
            .into_iter()
            .map(|i| entries[i as usize].name.to_str().unwrap())
            .collect()
    }

    fn sample() -> Vec<RawEntry> {
        vec![
            entry("b10.txt", 0, 5, Some(30)),
            entry("Zoo", DIRECTORY, 0, Some(10)),
            entry("B2.txt", 0, 50, None),
            entry("a.pdf", 0, 20, Some(20)),
            entry("apps", DIRECTORY, 0, Some(40)),
            entry("secret", HIDDEN, 1, Some(1)),
        ]
    }

    #[test]
    fn folders_stay_first_in_both_directions() {
        let entries = sample();
        assert_eq!(
            names(&entries, SortKey::Name, SortDirection::Ascending),
            ["apps", "Zoo", "a.pdf", "B2.txt", "b10.txt"]
        );
        assert_eq!(
            names(&entries, SortKey::Name, SortDirection::Descending),
            ["Zoo", "apps", "b10.txt", "B2.txt", "a.pdf"]
        );
    }

    #[test]
    fn size_and_type_order_files() {
        let entries = sample();
        assert_eq!(
            names(&entries, SortKey::Size, SortDirection::Descending)[2..],
            ["B2.txt", "a.pdf", "b10.txt"]
        );
        assert_eq!(
            names(&entries, SortKey::Type, SortDirection::Ascending)[2..],
            ["a.pdf", "B2.txt", "b10.txt"]
        );
    }

    #[test]
    fn unknown_dates_sort_last_in_both_directions() {
        let entries = sample();
        for direction in [SortDirection::Ascending, SortDirection::Descending] {
            assert_eq!(
                names(&entries, SortKey::Modified, direction).last(),
                Some(&"B2.txt")
            );
        }
    }

    #[test]
    fn hidden_entries_appear_only_when_requested() {
        let entries = sample();
        let view = ViewOptions {
            sort: SortKey::Name,
            direction: SortDirection::Ascending,
            show_hidden: true,
            filter: String::new(),
        };
        assert_eq!(arrange(&entries, &view).len(), 6);
    }

    #[test]
    fn filter_matches_any_part_of_the_name_and_ignores_case() {
        let entries = sample();
        let matches = |filter: &str| {
            let view = ViewOptions {
                sort: SortKey::Name,
                direction: SortDirection::Ascending,
                show_hidden: false,
                filter: filter.into(),
            };
            arrange(&entries, &view).len()
        };
        assert_eq!(matches(" B "), 2);
        assert_eq!(matches(".TXT"), 2);
        assert_eq!(matches("secret"), 0, "hidden entries stay hidden");
        assert_eq!(matches("*"), 0, "there are no wildcards");
        assert_eq!(matches("  "), 5);
    }
}
