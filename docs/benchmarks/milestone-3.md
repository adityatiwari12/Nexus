# Milestone 3 measurements

Measured on 2026-12-26 with release builds on the machine described in [milestone-1.md](milestone-1.md). These are results from one machine, not guarantees.

## Search in the engine

`cargo run --release -p nexus-index --example measure_search`: 1,000,000 synthetic entries, 60 runs per query, times in milliseconds. The targets in [system.md](../../system.md) are p95 ≤ 20 ms for selective names and ≤ 50 ms for selective filters.

| Search | Matches | p50 | p95 | p99 |
|---|---|---|---|---|
| zebra | 43 | 3.1 | 4.4 | 5.2 |
| invoice 2025 | 17 | 3.7 | 5.1 | 5.4 |
| images from last month | 2,567 | 6.4 | 7.2 | 7.6 |
| documents larger than 40 MB modified in 2025 | 12,298 | 19.1 | 22.1 | 23.0 |
| report | 72,349 | 22.6 | 25.9 | 27.1 |
| pdf | 77,003 | 19.6 | 23.3 | 24.4 |
| e | 862,478 | 38.6 | 41.3 | 42.4 |
| quarterly zebra (nothing, similar spellings tried) | 0 | 11.1 | 15.1 | 15.5 |
| no such name anywhere (nothing, similar spellings tried) | 0 | 14.1 | 19.6 | 19.8 |
| budgte zebra (found by similar spelling) | 4 | 38.4 | 60.7 | 62.4 |

Loading the saved index took 701 ms and does not hold up the window. The index takes 66 bytes per entry on disk. The benchmark process used 92 MB of private memory.

## Application

A folder with 50,012 files, driven through the real window at 1100 × 700.

| Measurement | Result |
|---|---|
| New search text to painted results, including IPC, 40 runs | p50 15.2 ms, p95 17.8 ms, longest 18.5 ms |
| File created by another program until it shows in the results, 30 runs | p50 885 ms, p95 920 ms, longest 927 ms |
| Folder made searchable until its last file is found, one run, warm cache | 0.15 s |

The interface looks up results at most once a second while files change.

## Not measured

Scans with a cold filesystem cache, memory of the whole application at a million entries, idle CPU use, bursts of many thousands of changes, and removable drives.
