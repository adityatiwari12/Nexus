# 1. Serve directory listings from engine-side snapshots

Status: accepted, 2026-12-26

## Context

Folders can hold tens of thousands of entries. The interface needs any part of a sorted folder quickly, without holding the whole folder in JavaScript. It must also refer to files whose names cannot be represented as text, because NTFS permits unpaired UTF-16 surrogates.

## Decision

- `list_directory` reads one directory level into an engine-side snapshot and returns the first page plus a listing ID.
- `list_page` returns any other part of that snapshot by offset, in any sort order, without reading the disk. This replaces the opaque cursor proposed in system.md: a virtualized list jumps to arbitrary positions, which a forward-only cursor cannot serve.
- Entries are identified by listing ID and entry ID. Entry IDs do not change when sorting. The engine resolves them to the exact native name, so displayed names are never used to build a path for opening.
- The engine keeps at most 16 listings and 500,000 entries in total, and always keeps the newest listing. An expired listing returns `STALE_ENTRY`, and the interface reads the folder again.
- The interface keeps at most 40 pages of 200 entries.
- Before opening a file, the engine checks that it still exists and is still a file.

## Consequences

- Sorting needs the complete directory, so the first page waits for full enumeration.
- A snapshot does not notice later changes. Until file watching exists, users refresh with F5.
- Cancellation is checked between entries. A single blocked Windows call, for example to an unreachable server, cannot be interrupted; its result is discarded.
