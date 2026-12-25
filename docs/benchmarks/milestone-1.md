# Milestone 1 measurements

Measured on 2026-12-26 with release builds. These are results from one machine, not guarantees.

**Machine:** Windows 11 Home (build 26300), Intel Core i7-11800H, 16 GB RAM, NTFS. Antivirus and power mode were not controlled.

## Directory listing in the engine

`cargo run --release -p nexus-filesystem --example measure_listing`, 40 runs per row, warm filesystem cache.

| Files | First page p50 | First page p95 | Re-sort p50 | Re-sort p95 |
|---|---|---|---|---|
| 100 | 0.12 ms | 0.23 ms | 0.03 ms | 0.03 ms |
| 1,000 | 0.89 ms | 1.06 ms | 0.25 ms | 0.29 ms |
| 10,000 | 10.60 ms | 11.37 ms | 3.51 ms | 3.67 ms |
| 50,000 | 56.57 ms | 62.32 ms | 22.32 ms | 23.74 ms |

## Application

| Measurement | Result |
|---|---|
| `C:\Windows\System32` (4,759 visible items), first page including IPC, 20 runs | p50 5.1 ms, p95 6.0 ms |
| Scripted scroll through 20,000 files, 240 frames | p50 7.0 ms, p95 7.0 ms, longest 7.8 ms |
| Private working set, app and WebView2 processes, one sample | 191 MB |

The IPC figure excludes rendering.

## Not measured

Launch time, cold filesystem cache, network drives, idle CPU use, and the search and indexing targets in system.md, which have no implementation yet.
