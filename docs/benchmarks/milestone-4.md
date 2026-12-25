# Milestone 4 measurements

Measured on 2026-12-26 with release builds, as a standard user, on the machine described in [milestone-1.md](milestone-1.md). These are results from one machine, not guarantees.

## Restarting with 100,000 real files

`cargo run --release -p nexus-index --example measure_restart`: 100,000 empty files in 2,000 folders on NTFS with a warm cache. Before each restart, one file is added in each of 20 folders. The time runs from opening the index until a search finds all 20.

| | Median of 5 | Longest | Folders read |
|---|---|---|---|
| First scan | 525 ms (one run) | | 2,062 |
| Restart with a complete check | 463 ms | 483 ms | 2,061 |
| Restart with the change journal | 58 ms | 59 ms | 40 |

A separate probe read a complete 39 MB journal in 30 to 70 ms.

## Search and memory

`measure_search` with synthetic entries, p95 of 60 runs:

| Search | 100,000 entries | 1,000,000 entries |
|---|---|---|
| zebra (rare) | 1.3 ms | 4.8 ms |
| report (7% of names) | 8.2 ms | 29.6 ms |
| images from last month | 0.8 ms | 7.9 ms |
| documents larger than 40 MB modified in 2025 | 2.2 ms | 24.6 ms |
| budgte zebra (similar spelling) | 11.7 ms | 70.7 ms |
| Loading the saved index | 59 ms | 708 ms |
| Private memory of the benchmark | 15 MB | 93 MB |

The searches themselves did not change since [Milestone 3](milestone-3.md). Differences to those numbers show how much runs vary.

The whole application with 1,000,000 synthetic entries, two runs:

| Measurement | Result | Target |
|---|---|---|
| Search text to painted results, 40 searches per run | p50 46 ms, p95 50 and 54 ms | p95 ≤ 100 ms |
| Private working set, Nexus and WebView2, 7 processes | 345 and 347 MB | ≤ 350 MB |
| Idle CPU over 20 s, share of the whole machine | 0.07 and 0.11% | ≤ 1% over 5 minutes |

Following changes was paused in this test, because the synthetic drive does not exist.

## Not measured

A real volume with a million files (creating one would permanently enlarge the file table of the drive), a cold cache, hard disks, launch time, and idle use over five minutes.
