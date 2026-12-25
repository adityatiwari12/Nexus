# Interface redesign: before and after

Measured on 2026-12-26 with release builds on the machine described in [milestone-1.md](milestone-1.md), at 1180 × 720 and 125% scaling. "Before" is commit `aa4b2ee`. Both builds ran the same script against the same folders.

| Measurement | Before | After |
|---|---|---|
| Open a folder of 20,000 files, submit to painted rows, 12 runs, p50 | 34.2 ms | 33.7 ms |
| Same, p95 | 38.1 ms | 36.8 ms |
| Scroll 600 frames, frame time p50 / p95 / longest | 6.9 / 7.1 / 7.2 ms | 6.9 / 7.1 / 7.2 ms |
| Main-thread work per scrolled frame | 1.84 ms | 2.35 ms |
| JavaScript heap | 3.6 MB | 4.5 MB |
| DOM elements | 514 | 556 |

Main-thread work per frame rose by about 28%. Rows are 30px instead of 36px high, so more of them are on screen and more scroll into view. It stays well below the 6.9 ms frame interval of this display.
