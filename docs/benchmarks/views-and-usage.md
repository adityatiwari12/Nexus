# Icon views, thumbnails and system usage

Measured on 2026-12-26 with release builds on the machine described in [milestone-1.md](milestone-1.md), at 1180 × 720 and 125% scaling, on a 60 Hz display. "Before" is commit `c809c1a`, "after" is `9389dd3`. These are results from one machine, not guarantees.

## Browsing in Details

Two runs of each build, alternating, with the same script and folders.

| Measurement | Before | After |
|---|---|---|
| Open 20,000 files, submit to painted rows, 20 times, p50 | 55.7 and 55.4 ms | 56.8 and 55.9 ms |
| Same, p95 | 69.1 and 64.2 ms | 68.2 and 66.6 ms |
| Scroll 600 frames, frame time p95 | 16.8 and 16.9 ms | 16.9 and 16.9 ms |
| Main-thread work per scrolled frame | 3.64 and 3.31 ms | 3.32 and 3.33 ms |
| JavaScript heap | 5.2 MB | 5.3 MB |

Earlier reports used the same computer at a higher refresh rate, so their times are not comparable.

## Scrolling 2,000 photos

240 frames in each view.

| View | Frame time p50 / p95 / longest | Main-thread work per frame |
|---|---|---|
| Details | 16.7 / 16.9 / 17.0 ms | 4.45 ms |
| Small icons | 16.7 / 16.9 / 17.0 ms | 5.36 ms |
| Medium icons | 16.7 / 16.9 / 17.1 ms | 6.63 ms |
| Large icons | 16.7 / 16.9 / 17.0 ms | 3.92 ms |
| Extra large icons | 16.7 / 16.9 / 17.0 ms | 2.75 ms |

## Thumbnails

From the change to Large icons until all 24 files on the screen are painted, one run each. This includes the 60 ms that Nexus waits for scrolling to stop.

| Files | First picture | All pictures |
|---|---|---|
| Photos of 12 megapixels, about 5 MB each, made for the first time | 405 ms | 1,450 ms |
| Same, from the store of Nexus after a restart | 134 ms | 195 ms |
| Short videos, made for the first time | 373 ms | 2,471 ms |
| Same, from the store of Nexus after a restart | 95 ms | 130 ms |

The aim was 150 ms for a screen from a cache. The videos met it, the photos did not.

## Processor and memory

| Measurement | Before | After |
|---|---|---|
| Home open and idle for 15.7 s, processor time of all Nexus processes | 0.08 s | 0.37 s |
| Same, share of the whole computer (16 threads) | 0.03% | 0.15% |
| Same, private memory | 128 MB | 128 MB |

The difference is the System section, which measures once a second. It stops when Home is not shown and when the window is minimized.

After scrolling through photos in all five views, Nexus and its processes used 436 MB of private memory, and 383 MB shortly after leaving the folder. The caches are limited, but WebView2 also keeps decoded images and does not return memory at once.

## After the changes for 0.2.0

Measured on 2026-12-27 on the same computer, this time at 144 Hz. Pictures come from the store of Nexus after a restart, in Large icons, three runs. The aim of 150 ms is met.

| Files | First picture | All 24 pictures |
|---|---|---|
| Photos | 52 to 55 ms | 74 to 82 ms |
| Short videos | 30 to 36 ms | 42 to 57 ms |

Private working set of Nexus and its processes while scrolling through 2,000 photos in one view after the other, one run each. "Before" is the build of `9389dd3` at 144 Hz. It uses more than in the table above, probably because more frames were drawn.

| | Before | After |
|---|---|---|
| Home | 135 MB | 139 MB |
| After Medium icons | 419 MB | 279 MB |
| After Large icons | 615 MB | 295 MB |
| After Extra large icons | 750 MB | 304 MB |
| 13 s after leaving the folder | 743 MB | 287 MB |

The build of `9389dd3` with only the graphics card setting changed scrolled as smoothly as without it: 6.9 ms p50 and at most 7.1 ms p95 in every view. Opening 20,000 files took 34.4 instead of 33.5 ms (p50).

## Not measured

A screen filled from the cache of Windows, network drives, and computers with fewer processor cores.
