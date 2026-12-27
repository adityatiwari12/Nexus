# 4. Search index

Status: accepted, 2026-12-26

## Context

Search has to answer while the user types, over a million files, without administrator rights and without reading files the user did not choose. A search that silently misses files is worse than a slow one.

## Decision

`crates/index` follows folders and answers searches. `crates/search` turns text into filters and knows nothing about files or Windows.

- **Nothing is indexed until the user chooses folders.** The choices are kept in `search-locations.json`, apart from the index, so a damaged index can be rebuilt without asking again.
- **Searches scan a compact tree in memory**, in parallel on at most 8 threads. An entry takes 64 bytes plus its name. A scan has no worst case by query shape: any substring, date or size costs about the same. SQLite (`index.db`) is only the saved copy of that tree, written in batches. FTS5 was the alternative in [system.md](../../system.md). It was not needed to meet the target, so it was not measured.
- **There is one algorithm for every change:** read a folder and make its children match the disk. The first scan, the check at startup, periodic checks, watcher events and lost events all use it, so a missed event can only delay a result, never corrupt the tree.
- **Moves are recognized** by file identifier and creation time, so a moved folder does not have to be scanned as new.
- **Watching uses `ReadDirectoryChangesW`**, one per chosen folder on a fixed drive. A watcher would stop a removable drive from being ejected, so those are checked every 30 minutes instead. Watched folders are checked every 6 hours, or through the change journal where there is one ([ADR 5](0005-change-journal.md)).
- **Coverage is part of the answer.** The interface says when folders are still being read, cannot be read or are not connected, and when the folder being searched is not searchable. Results from disconnected drives are left out.
- **Left out:** hidden items, the Windows folder, Nexus's own data, folders the user excluded, and whatever is behind links. Network folders are refused.
- **The search text is the only state.** A chip points at the words it came from, and changing or removing it edits those words. What the parser assumed is therefore always visible, and a saved search is just text.
- **Tool files are indexed but step back.** These are names that start with a dot, everything in such folders, in `node_modules`, `bower_components`, `site-packages` and `__pycache__`, in a `target` folder that Cargo tagged, and where programs are installed or keep shared data: `Program Files`, `ProgramData` and `Public\Roaming`. A search without a name leaves them out, counts them and offers to list them. A search with a name lists them after the user's own files. A search limited to a tool folder treats them like all others. The choice is part of the search text (`including tool files`), so it has a chip and stays with a saved search. Size says nothing about whose file it is, so small files are not left out.
- **Home shows only `my files`:** documents, pictures, videos, audio, archives and installers. It is a type like any other in the search text. Logs, settings and code change all the time without the user, so they are not news. At most three files of one folder are shown while other folders have some, so that unpacking an archive does not push out everything else.
- **Similar spellings are tried only when nothing matches exactly**, and the interface says so.
- **Results are an ordinary listing**, so opening, renaming and deleting use the same checks as in a folder. At most the 10,000 best matches can be browsed. The count is always complete, and tool files that are left out are counted separately.
- **One running copy saves the index.** A second copy keeps its own in memory.

## Consequences and limits

- The index in memory grows with the number of files: 92 MB for the engine alone at a million entries.
- Only names, dates, sizes and types are searched. Text in files and words in folder paths are not.
- Nexus does not yet record where a file was downloaded from or when. "Downloaded last week" uses the modified date, and "from WhatsApp" is a guess from names. The chips say so.
- Accents matter: `resume` does not find `résumé`.
- Dates in search text are read in English, with the day before the month where a numeric date is ambiguous.
- `index.db` holds file names and is not encrypted. It is protected by the permissions of the user's profile.
- An external disk that Windows reports as fixed is watched, which can keep it from being ejected while Nexus runs.
- No search history is kept. Saved searches are stored with the interface preferences.
