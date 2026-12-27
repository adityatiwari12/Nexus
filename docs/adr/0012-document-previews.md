# 12. How documents look in Quick Look

Status: accepted, 2026-12-27

## Context

Quick Look showed the text of documents. People recognise a document by how it looks, so that was not what they expected. Drawing a document means running even more code on files that anyone may have written.

## Decision

**A third helper process** draws documents (`--view-document`, `crates/extract/src/viewer.rs`), with the limits of [ADR 6](0006-document-text.md): low integrity, no further processes, 1 GB of memory, 10 seconds per answer. It receives the bytes of the document, not its path. It is separate from the process that reads text for the search, because it keeps one document open while Quick Look shows it. It ends when Quick Look closes.

**The answer has two steps.** Opening a document returns its layout, which Nexus checks against a fixed set of types (`DocumentLayout`). The pictures in it are fetched one by one when they come near the visible part, and given back when they are far from it. So a document of 1,000 pages opens as fast as a short one.

**PDF pages are drawn by Windows** (`Windows.Data.Pdf`). It runs no scripts and follows no links. If Windows can't open a file, its text is shown as before.

**Images that WebView2 can't show**, like TIFF, HEIC and camera files, and one picture of each video, come from the process of [ADR 11](0011-thumbnails.md).

## Consequences and limits

- The process could still read files of the user, as in ADR 6.
- Text in PDF pages can't be selected, because pages are pictures. A screen reader hears the number of the page only.
- Forms, notes and signatures appear only as far as Windows draws them.
- HEIC and some camera files need an extension from the Microsoft Store.
