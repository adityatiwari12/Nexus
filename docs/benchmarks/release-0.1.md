# Release measurements, 0.1.0

Measured on 2026-12-26 with release builds, as a standard user, on the machine described in [milestone-1.md](milestone-1.md). These are results from one machine, not guarantees.

## Starting

From the start of the process to painted content, eight starts with a warm cache, 10,000 searchable files, on a hidden desktop:

| | Median | Longest |
|---|---|---|
| First paint | 352 ms | 401 ms |
| Home, largest content painted | 372 ms | 421 ms |

## At rest

Home open, 47 searchable files, app and WebView2 together (7 processes), three runs:

| | Result |
|---|---|
| Processor time in 15 s | 0.03 to 0.08 s |
| Private working set | 126 to 127 MB |

## Installer

| | Result |
|---|---|
| Size of the installer | 5.7 MB |
| Silent installation, one run | 1.5 s |

Two builds of the same source in different folders gave the same `nexus-desktop.exe`, byte for byte, on this machine. The installers differed.

Tested with a copy that has its own name and data: a clean installation, an update after closing and while running, uninstalling with and without data, and an update that can't replace the program.

## Duplicates

47 files with 11 planted copies of at least 100 KB, 185 MB in all: finished within 3.5 s, and the files, the space and the selection matched what was planted. Large collections were not measured.

## Earlier results

[Folders](milestone-1.md), [file operations](milestone-2.md), [search](milestone-3.md), [restart and one million files](milestone-4.md), and [document text](milestone-5.md).

## Not measured

A cold cache and hard disks, starting right after Windows starts, battery use, other machines, and a real drive with a million files.
