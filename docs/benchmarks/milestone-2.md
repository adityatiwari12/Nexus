# Milestone 2 measurements

Measured on 2026-12-26 with a release build on the machine described in [milestone-1.md](milestone-1.md), at 1180 × 720 and 125% scaling. These are single runs unless stated, not guarantees. Times run from the key press to the visible result.

| Measurement | Result |
|---|---|
| Cut and paste 1,500 small files within a drive | 1.13 s |
| Undo that move | 0.55 s |
| Create a folder while a 4.4 GB move to another drive runs, until its name can be edited | 20 ms |
| Stop that move | 60 ms |
| Select all of 20,000 files, 8 runs | p50 9.8 ms, longest 12.2 ms |

The list itself did not get slower. The same script as in [ui-redesign.md](ui-redesign.md) gives:

| Measurement | Redesign | Milestone 2 |
|---|---|---|
| Open 20,000 files, p50 / p95 | 33.7 / 36.8 ms | 34.5 / 37.9 ms |
| Scroll, frame time p50 / p95 / longest | 6.9 / 7.1 / 7.2 ms | 6.9 / 7.1 / 7.2 ms |
| Main-thread work per scrolled frame | 2.35 ms | 2.30 ms |
| JavaScript heap | 4.5 MB | 4.7 MB |

Recycling many items was not measured. Each item is a separate shell operation, so it is slower than moving.
