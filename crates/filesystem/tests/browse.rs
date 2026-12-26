//! Exercises the browser against real directories created for each test.
#![cfg(windows)]
#![expect(clippy::unwrap_used, reason = "panicking is how a test helper fails")]

use std::{fs, os::windows::ffi::OsStringExt, path::Path, process::Command, sync::Arc};

use nexus_filesystem::{Browser, Found};
use nexus_shared_types::{
    DirectoryPage, EntryIdsRequest, EntryKind, EntryRef, ErrorCode, ListRequest, LocateRequest,
    Location, NexusError, OpenRequest, PageRequest, Selection, SortDirection, SortKey, ViewOptions,
};

const VIEW: ViewOptions = ViewOptions {
    sort: SortKey::Name,
    direction: SortDirection::Ascending,
    show_hidden: false,
    filter: String::new(),
};

fn request(location: Location, page_size: u32) -> ListRequest {
    ListRequest {
        request_id: "test".into(),
        location,
        view: VIEW,
        page_size,
    }
}

fn at(path: &Path) -> Location {
    Location::Path {
        path: path.to_str().unwrap().into(),
    }
}

fn list(browser: &Browser, path: &Path) -> Result<DirectoryPage, NexusError> {
    browser.list(&request(at(path), 200))
}

fn entry_ref(page: &DirectoryPage, name: &str) -> EntryRef {
    let entry = page.entries.iter().find(|e| e.name == name).unwrap();
    EntryRef {
        listing_id: page.listing_id,
        entry_id: entry.id,
    }
}

fn names(page: &DirectoryPage) -> Vec<&str> {
    page.entries.iter().map(|e| e.name.as_str()).collect()
}

fn open(entry: EntryRef) -> OpenRequest {
    OpenRequest {
        entry,
        allow_hydration: false,
    }
}

fn run(program: &str, args: &[&str]) {
    let output = Command::new(program).args(args).output().unwrap();
    assert!(output.status.success(), "{program} {args:?}: {output:?}");
}

#[test]
fn lists_real_metadata() {
    let dir = tempfile::tempdir().unwrap();
    fs::write(dir.path().join("Résumé 数据.PDF"), b"12345").unwrap();
    fs::create_dir(dir.path().join("folder.d")).unwrap();

    let page = list(&Browser::default(), dir.path()).unwrap();

    assert_eq!(names(&page), ["folder.d", "Résumé 数据.PDF"]);
    let folder = &page.entries[0];
    assert_eq!((folder.kind, folder.size), (EntryKind::Directory, None));
    assert_eq!(folder.extension, "");
    let file = &page.entries[1];
    assert_eq!((file.kind, file.size), (EntryKind::File, Some(5)));
    assert_eq!(file.extension, "pdf");
    let age = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap()
        .as_millis() as i64
        - file.modified_ms.unwrap();
    assert!((-2_000..60_000).contains(&age), "{age}");
}

#[test]
fn empty_folder_is_a_success() {
    let dir = tempfile::tempdir().unwrap();
    let page = list(&Browser::default(), dir.path()).unwrap();
    assert_eq!((page.total, page.entries.len()), (0, 0));
}

#[test]
fn pages_cover_every_entry_exactly_once() {
    let dir = tempfile::tempdir().unwrap();
    for i in 0..25 {
        fs::write(dir.path().join(format!("f{i}")), b"").unwrap();
    }
    let browser = Browser::default();
    let first = browser.list(&request(at(dir.path()), 10)).unwrap();
    let mut seen: Vec<String> = first.entries.iter().map(|e| e.name.clone()).collect();
    for offset in [10, 20, 30] {
        let page = browser
            .page(&PageRequest {
                listing_id: first.listing_id,
                view: VIEW,
                offset,
                page_size: 10,
            })
            .unwrap();
        assert_eq!((page.offset, page.total), (offset, 25));
        seen.extend(page.entries.iter().map(|e| e.name.clone()));
    }
    let expected: Vec<String> = (0..25).map(|i| format!("f{i}")).collect();
    assert_eq!(seen, expected);
}

#[test]
fn page_size_is_bounded() {
    let dir = tempfile::tempdir().unwrap();
    for i in 0..510 {
        fs::write(dir.path().join(i.to_string()), b"").unwrap();
    }
    let browser = Browser::default();
    let page = browser.list(&request(at(dir.path()), u32::MAX)).unwrap();
    assert_eq!((page.entries.len(), page.total), (500, 510));
    let page = browser.list(&request(at(dir.path()), 0)).unwrap();
    assert_eq!(page.entries.len(), 1);
}

#[test]
fn resorting_keeps_entry_identity() {
    let dir = tempfile::tempdir().unwrap();
    fs::write(dir.path().join("a"), b"").unwrap();
    fs::write(dir.path().join("b"), b"long").unwrap();
    let browser = Browser::default();
    let by_name = list(&browser, dir.path()).unwrap();
    let by_size = browser
        .page(&PageRequest {
            listing_id: by_name.listing_id,
            view: ViewOptions {
                sort: SortKey::Size,
                direction: SortDirection::Descending,
                show_hidden: false,
                filter: String::new(),
            },
            offset: 0,
            page_size: 10,
        })
        .unwrap();
    assert_eq!(names(&by_size), ["b", "a"]);
    assert_eq!(entry_ref(&by_name, "a"), entry_ref(&by_size, "a"));
}

#[test]
fn hidden_entries_are_counted_not_silently_dropped() {
    let dir = tempfile::tempdir().unwrap();
    let hidden = dir.path().join("hidden");
    fs::write(&hidden, b"").unwrap();
    run("attrib", &["+h", hidden.to_str().unwrap()]);
    let page = list(&Browser::default(), dir.path()).unwrap();
    assert_eq!((page.total, page.hidden_count), (0, 1));
}

#[test]
fn reports_missing_folder_file_and_denied_folder_distinctly() {
    let dir = tempfile::tempdir().unwrap();
    let browser = Browser::default();
    let code = |path: &Path| list(&browser, path).unwrap_err().code;

    assert_eq!(code(&dir.path().join("missing")), ErrorCode::NotFound);

    let file = dir.path().join("file.txt");
    fs::write(&file, b"").unwrap();
    assert_eq!(code(&file), ErrorCode::NotADirectory);

    let denied = dir.path().join("denied");
    fs::create_dir(&denied).unwrap();
    let denied_text = denied.to_str().unwrap();
    // *S-1-1-0 is Everyone, independent of the Windows display language.
    run("icacls", &[denied_text, "/deny", "*S-1-1-0:(RD)"]);
    let denied_code = list(&browser, &denied).map(|_| ()).map_err(|e| e.code);
    run("icacls", &[denied_text, "/remove:d", "*S-1-1-0"]);
    assert_eq!(denied_code, Err(ErrorCode::AccessDenied));
}

#[test]
fn unmounted_drive_is_not_an_empty_folder() {
    let unused = ('D'..='Z')
        .rev()
        .map(|letter| format!("{letter}:\\"))
        .find(|root| !Path::new(root).exists())
        .unwrap();
    let error = list(&Browser::default(), Path::new(&unused)).unwrap_err();
    assert_eq!(error.code, ErrorCode::NotFound);
}

#[test]
fn junction_is_a_link_and_is_entered_only_on_request() {
    let dir = tempfile::tempdir().unwrap();
    let target = dir.path().join("target");
    fs::create_dir(&target).unwrap();
    fs::write(target.join("inside.txt"), b"").unwrap();
    let junction = dir.path().join("junction");
    run(
        "cmd",
        &[
            "/C",
            "mklink",
            "/J",
            junction.to_str().unwrap(),
            target.to_str().unwrap(),
        ],
    );
    let browser = Browser::default();
    let page = list(&browser, dir.path()).unwrap();
    let entry = page.entries.iter().find(|e| e.name == "junction").unwrap();
    assert_eq!((entry.kind, entry.link), (EntryKind::Directory, true));

    let entered = browser
        .list(&request(
            Location::Entry {
                entry: entry_ref(&page, "junction"),
            },
            10,
        ))
        .unwrap();
    assert_eq!(names(&entered), ["inside.txt"]);
}

#[test]
fn paths_beyond_max_path_are_browsable() {
    let dir = tempfile::tempdir().unwrap();
    let mut path = dir.path().to_path_buf();
    for _ in 0..8 {
        path.push("d".repeat(50));
    }
    fs::create_dir_all(&path).unwrap();
    fs::write(path.join("deep.txt"), b"").unwrap();
    assert!(path.as_os_str().len() > 260);
    assert_eq!(
        names(&list(&Browser::default(), &path).unwrap()),
        ["deep.txt"]
    );
}

#[test]
fn entry_with_invalid_unicode_resolves_to_its_exact_name() {
    let dir = tempfile::tempdir().unwrap();
    // "x" followed by an unpaired surrogate, which NTFS allows.
    let name = std::ffi::OsString::from_wide(&[0x78, 0xD800]);
    fs::create_dir(dir.path().join(&name)).unwrap();
    fs::write(dir.path().join(&name).join("ok"), b"").unwrap();
    let browser = Browser::default();
    let page = list(&browser, dir.path()).unwrap();
    let entered = browser
        .list(&request(
            Location::Entry {
                entry: EntryRef {
                    listing_id: page.listing_id,
                    entry_id: page.entries[0].id,
                },
            },
            10,
        ))
        .unwrap();
    assert_eq!(names(&entered), ["ok"]);
}

#[test]
fn cancelling_before_the_request_arrives_still_cancels_it() {
    let dir = tempfile::tempdir().unwrap();
    let browser = Browser::default();
    browser.cancel("test");
    assert_eq!(
        list(&browser, dir.path()).unwrap_err().code,
        ErrorCode::Cancelled
    );
    assert!(list(&browser, dir.path()).is_ok(), "applies only once");
}

#[test]
fn old_listings_expire_instead_of_growing_without_bound() {
    let dir = tempfile::tempdir().unwrap();
    let browser = Browser::default();
    let first = list(&browser, dir.path()).unwrap();
    for _ in 0..50 {
        list(&browser, dir.path()).unwrap();
    }
    let error = browser
        .page(&PageRequest {
            listing_id: first.listing_id,
            view: VIEW,
            offset: 0,
            page_size: 10,
        })
        .unwrap_err();
    assert_eq!(error.code, ErrorCode::StaleEntry);
}

#[test]
fn open_target_revalidates_against_the_live_filesystem() {
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("note.txt");
    fs::write(&file, b"").unwrap();
    let browser = Browser::default();
    let page = list(&browser, dir.path()).unwrap();
    let entry = entry_ref(&page, "note.txt");

    assert_eq!(browser.open_target(&open(entry)).unwrap().path, file);

    fs::remove_file(&file).unwrap();
    assert_eq!(
        browser.open_target(&open(entry)).unwrap_err().code,
        ErrorCode::NotFound
    );
    fs::create_dir(&file).unwrap();
    assert_eq!(
        browser.open_target(&open(entry)).unwrap_err().code,
        ErrorCode::StaleEntry
    );
}

#[test]
fn open_target_refuses_names_win32_would_redirect() {
    let dir = tempfile::tempdir().unwrap();
    let decoy = dir.path().join("report");
    fs::write(&decoy, b"").unwrap();
    // Only a verbatim path can create a name with a trailing dot.
    let verbatim = format!(r"\\?\{}\report.", dir.path().display());
    fs::write(&verbatim, b"").unwrap();
    let browser = Browser::default();
    let page = list(&browser, dir.path()).unwrap();
    let result = browser.open_target(&open(entry_ref(&page, "report.")));
    fs::remove_file(&verbatim).unwrap();
    assert_eq!(result.unwrap_err().code, ErrorCode::Unsupported);
}

#[test]
fn forged_entry_references_are_rejected() {
    let dir = tempfile::tempdir().unwrap();
    let browser = Browser::default();
    let page = list(&browser, dir.path()).unwrap();
    for (listing_id, entry_id) in [(page.listing_id, 99), (9_999, 0)] {
        let error = browser
            .open_target(&open(EntryRef {
                listing_id,
                entry_id,
            }))
            .unwrap_err();
        assert_eq!(error.code, ErrorCode::StaleEntry);
    }
}

#[test]
fn oversized_filter_is_rejected() {
    let dir = tempfile::tempdir().unwrap();
    let mut oversized = request(at(dir.path()), 10);
    oversized.view.filter = "x".repeat(2_000);
    let error = Browser::default().list(&oversized).unwrap_err();
    assert_eq!(error.code, ErrorCode::Unsupported);
}

#[test]
fn a_range_of_the_view_becomes_exact_targets() {
    let dir = tempfile::tempdir().unwrap();
    for name in ["c.txt", "a.txt", "b.txt"] {
        fs::write(dir.path().join(name), "").unwrap();
    }
    let browser = Browser::default();
    let page = list(&browser, dir.path()).unwrap();
    let mut ids = browser
        .entry_ids(&EntryIdsRequest {
            listing_id: page.listing_id,
            view: VIEW,
            start: 1,
            end: 99,
        })
        .unwrap();
    ids.push(ids[0]);
    let targets = browser
        .targets(&Selection {
            listing_id: page.listing_id,
            entry_ids: ids,
        })
        .unwrap();
    let paths: Vec<_> = targets.iter().map(|t| t.path.clone()).collect();
    assert_eq!(paths, [dir.path().join("b.txt"), dir.path().join("c.txt")]);
    assert!(targets.iter().all(|t| t.created != 0 && !t.directory));
    assert_eq!(browser.folder(page.listing_id).unwrap(), dir.path());

    let unknown = Selection {
        listing_id: page.listing_id,
        entry_ids: vec![99],
    };
    assert_eq!(
        browser.targets(&unknown).unwrap_err().code,
        ErrorCode::StaleEntry
    );
}

#[test]
fn locates_names_in_the_current_order() {
    let dir = tempfile::tempdir().unwrap();
    for name in ["c.txt", "a.txt", "b.txt"] {
        fs::write(dir.path().join(name), "").unwrap();
    }
    let browser = Browser::default();
    let page = list(&browser, dir.path()).unwrap();
    let found = browser
        .locate(&LocateRequest {
            listing_id: page.listing_id,
            view: VIEW,
            names: vec!["b.txt".into(), "missing".into()],
        })
        .unwrap();
    assert_eq!(found.len(), 1);
    assert_eq!(found[0].index, 1);
    assert_eq!(found[0].id, page.entries[1].id);
}

fn found(folder: &Path, name: &str, directory: bool) -> Found {
    Found {
        folder: Arc::from(folder),
        name: name.into(),
        attributes: if directory { 0x10 } else { 0x20 },
        link: false,
        size: 1,
        modified_ms: Some(1),
        created: 7,
        in_text: false,
        source: None,
        group: None,
    }
}

#[test]
fn search_results_can_be_sorted_opened_and_selected_like_a_folder() {
    let dir = tempfile::tempdir().unwrap();
    let sub = dir.path().join("sub");
    fs::create_dir(&sub).unwrap();
    fs::write(sub.join("z.txt"), "").unwrap();
    let browser = Browser::default();
    let relevance = ViewOptions {
        sort: SortKey::Relevance,
        ..VIEW
    };
    let page = browser
        .list_found("s", &relevance, 200, |_| {
            Ok(vec![
                found(&sub, "z.txt", false),
                found(dir.path(), "sub", true),
                found(dir.path(), "a.txt", false),
            ])
        })
        .unwrap();
    assert_eq!(
        names(&page),
        ["z.txt", "sub", "a.txt"],
        "as they were found"
    );
    assert_eq!(page.entries[0].folder.as_deref(), sub.to_str());
    let sorted = browser
        .page(&PageRequest {
            listing_id: page.listing_id,
            view: VIEW,
            offset: 0,
            page_size: 10,
        })
        .unwrap();
    assert_eq!(names(&sorted), ["sub", "a.txt", "z.txt"]);

    let target = browser
        .open_target(&open(entry_ref(&page, "z.txt")))
        .unwrap();
    assert_eq!(target.path, sub.join("z.txt"));
    let inside = browser
        .list(&request(
            Location::Entry {
                entry: entry_ref(&page, "sub"),
            },
            10,
        ))
        .unwrap();
    assert_eq!(names(&inside), ["z.txt"]);

    // What is inside a selected folder is not acted on a second time.
    let selection = Selection {
        listing_id: page.listing_id,
        entry_ids: page.entries.iter().map(|e| e.id).collect(),
    };
    let targets = browser.targets(&selection).unwrap();
    let paths: Vec<_> = targets.iter().map(|t| t.path.clone()).collect();
    assert_eq!(paths, [sub, dir.path().join("a.txt")]);
    assert_eq!(
        browser.folder(page.listing_id).unwrap_err().code,
        ErrorCode::Unsupported
    );
}

#[test]
fn a_search_can_be_cancelled_before_it_starts() {
    let browser = Browser::default();
    browser.cancel("s");
    let result = browser.list_found("s", &VIEW, 10, |cancel| {
        cancel.check()?;
        Ok(Vec::new())
    });
    assert_eq!(result.unwrap_err().code, ErrorCode::Cancelled);
}

#[test]
fn extra_copies_never_include_the_oldest_of_a_group() {
    let dir = tempfile::tempdir().unwrap();
    let browser = Browser::default();
    let copy = |name: &str, created, group| Found {
        created,
        group: Some(group),
        ..found(dir.path(), name, false)
    };
    let view = ViewOptions {
        sort: SortKey::Relevance,
        ..VIEW
    };
    let page = browser
        .list_found("d", &view, 200, |_| {
            Ok(vec![
                copy("new.txt", 9, 0),
                copy("old.txt", 3, 0),
                copy("middle.txt", 5, 0),
                copy("x.png", 5, 1),
                copy("y.png", 5, 1),
            ])
        })
        .unwrap();
    let id = page.listing_id;
    assert_eq!(browser.extra_copies(id, &view).unwrap(), [0, 2, 4]);
    // The oldest stays the oldest when a filter hides it.
    let filtered = ViewOptions {
        filter: "new".into(),
        ..view
    };
    assert_eq!(browser.extra_copies(id, &filtered).unwrap(), [0]);

    let whole = |entry_ids: &[u32]| {
        browser
            .whole_groups(&Selection {
                listing_id: id,
                entry_ids: entry_ids.to_vec(),
            })
            .unwrap()
    };
    assert_eq!(whole(&[0, 2, 4]), 0);
    assert_eq!(whole(&[0, 1, 2, 4]), 1);
    assert_eq!(whole(&[0, 1, 2, 3, 4]), 2);
}

#[test]
fn tells_which_entries_are_local_files() {
    let dir = tempfile::tempdir().unwrap();
    fs::write(dir.path().join("a.jpg"), b"12345").unwrap();
    fs::write(dir.path().join("b.jpg"), b"1").unwrap();
    fs::create_dir(dir.path().join("folder")).unwrap();
    let browser = Browser::default();
    let page = list(&browser, dir.path()).unwrap();
    let id = |name| entry_ref(&page, name).entry_id;

    let ids = [id("b.jpg"), 99, id("folder"), id("a.jpg")];
    let files = browser.local_files(page.listing_id, &ids).unwrap();

    let found: Vec<_> = files.iter().map(|file| (file.id, file.size)).collect();
    assert_eq!(found, [(id("b.jpg"), 1), (id("a.jpg"), 5)]);
    assert!(files[1].path.ends_with("a.jpg") && files[1].modified_ms.is_some());
}
