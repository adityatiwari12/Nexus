# 9. What takes up space, and files with copies

Status: accepted, 2026-12-26

## Context

Reading a whole drive to show sizes is slow, and comparing every file with every other is slower. Deleting a file because it was wrongly taken for a copy loses data.

## Decision

**Storage** adds up what the search index knows, so it covers the places the user made searchable and opens at once. Nexus doesn't scan anything else for it.

**Duplicates** (`crates/duplicates`) runs only when the user starts it, on a thread with low priority, and can be stopped:

1. PDFs, documents, spreadsheets, presentations, images and videos of the same size are grouped, from the index. Files below 100 KB are left out: they are many and take up little.
2. In each group, 16 KB from the beginning and the end are compared.
3. Files that are still the same are read completely and compared by their BLAKE3 hash.

Everything else is left out, and so are tool files, as [search](0004-search-index.md) defines them. Projects and programs each need their own copy of a library, so listing those hid the copies people care about and invited them to break something.

Not read at all: files that are stored online only, links, and other names of the same file (hard links), because deleting one of those frees nothing. A file that changed meanwhile drops out.

**Nothing is deleted by itself.** "Select extra copies" selects all but one file of each group, and the user can change the selection. The files then go to the Recycle Bin like any others, and Nexus asks before a selection holds every copy of a file.

## Consequences and limits

- Sizes are those of the content, not the space on the drive, so compressed files count in full. A file with several hard links counts once for each name.
- The list holds at most 10,000 files. The groups that waste the most come first.
- The interface compares all searchable places, not a single folder.
