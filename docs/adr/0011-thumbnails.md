# 11. Thumbnails

Status: accepted, 2026-12-26

## Context

The icon views show pictures and video frames. Windows can make them, but the code that reads the files comes from many sources, including other programs, and media files are a common way to attack it. Making a picture takes much longer than drawing a row, so it must not slow down browsing.

## Decision

**Three places are asked in order:**

1. The interface keeps the pictures seen last, up to 64 MB of encoded data.
2. Nexus looks in its own store, `thumbnails.db`, then in the cache of Windows. Windows is told to answer from the cache only, so it does not open the file.
3. A separate process makes the picture. The result goes into `thumbnails.db`, because that process can't write to the cache of Windows. The store holds 256 MB; what was used longest ago goes first.

**Making happens in another process** (`crates/thumbnails`), as in [ADR 6](0006-document-text.md): Nexus starts its own program with `--make-thumbnails`. It runs with low integrity, in a job that allows 1 GB of memory and no further processes. It has 5 seconds per file, is replaced when it fails, and ends after 30 seconds without work. A test proves that it can't change files.

Unlike the process that reads documents, it is told the path, because Windows needs one to choose a reader.

**Only what is on the screen.** A pane sends the files it shows, then those one screen after and before. It does so at once when a view opens, and while the user scrolls only after 60 ms without movement. That replaces its earlier request, so work for a folder the user left is dropped. Two workers with low priority answer over a channel. The length of a video is less urgent than any picture and is asked for last.

**Sizes fit the views.** Pictures are made with 64, 96, 128, 192, 256, 320 or 512 pixels on the longest side, the smallest that is not blurred. Larger ones only take longer to send and decode.

**The processor draws the window, not the graphics card** (`--disable-gpu-rasterization` in `tauri.conf.json`). Otherwise WebView2 copies every picture that scrolls by to the graphics card and keeps several hundred megabytes there, whatever the size of the pictures, and does not let go when it is told that memory is low. Scrolling was as smooth without it. Setting browser arguments replaces the defaults of Tauri, so those are repeated there. Drawing pictures on canvases, and limits for graphics memory, were tried and helped less or not at all.

**A picture belongs to one version of a file:** its path, size and modified time. A changed file gets a new picture.

**Never made** for files stored online only and for links. For files on network drives, only the caches are used, so that scrolling does not flood the connection.

Requests name listed entries, not paths, as [ADR 2](0002-security-boundary.md) requires.

## Consequences and limits

- Low integrity does not stop the process from reading other files of the user or from using the network. The limits of ADR 6 apply here too.
- `thumbnails.db` is not encrypted, and a picture can stay in it after its file was deleted, until space is needed.
- Which formats have pictures depends on what Windows can read. Others keep their icon.
- A file whose picture failed is not tried again until it changes or Nexus restarts, even if something other than the file was the cause.
- A program that keeps the size and modified time of a file while it changes the content keeps the old picture.
