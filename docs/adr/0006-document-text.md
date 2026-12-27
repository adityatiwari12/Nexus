# 6. The text of documents

Status: accepted, 2026-12-26

## Context

Searching what is in documents means parsing files that anyone may have written, and keeping a copy of private text. Parsers for PDF and Office files are the most exposed code in Nexus.

## Decision

**Off by default.** Nexus reads documents only after the user turns that on. The folder `content` in the application data exists exactly as long as it is on. Turning it off deletes the folder.

**Parsing happens in another process** (`crates/extract`). Nexus starts its own program with `--extract-text`, reads the file itself, and passes only the bytes. The process never learns a path. It runs

- with low integrity, so Windows refuses changes to the user's files and settings,
- in a job that allows 768 MB of memory and no further processes, and ends with Nexus,
- with a limit of 20 seconds per document, or 10 in Quick Look. A process that takes longer or fails is replaced.

Tests prove that this process cannot write files, start programs or exceed its memory.

| Limit | Value |
|---|---|
| Document | 50 MB |
| Unpacked parts of an Office file | 128 MB |
| Text of one document | 2 MB, the rest is not searchable |
| Text of all documents | 2 GB |

Formats: PDF with a text layer, DOCX, XLSX, PPTX with their macro variants, and plain text including common source files. Macros, scripts, links and embedded files are ignored. There is no OCR.

**Two stores** (`crates/content`). Tantivy holds the searchable text. SQLite holds which version of which file was read and with what result. A document is known by its file identifier and creation time, so a renamed or moved file is not read again. The stores can't change in one transaction, so text is committed first and recorded second: after a crash some documents are read twice, and none are missed.

**Results come from the name index.** Tantivy only proposes documents. Each has to be a file the name index knows, in the version that was read, and satisfy every other part of the search. A deleted, changed or excluded file therefore can't appear by its old text. Text that no longer belongs to a searchable file is removed from the disk at once when the chosen places change, and otherwise within 10 minutes.

**Reading gives way.** One document at a time, newest first, at background priority, not on battery power and not while indexing is paused. Files stored online are never downloaded.

**Quick Look** uses the same process for text. How documents look is described in [ADR 12](0012-document-previews.md). Images are decoded by WebView2 in its own sandbox, from bytes, never from a path. SVG images are shown as images, so their scripts do not run.

## Consequences and limits

- Low integrity does not stop the process from reading other files of the user or from using the network. An AppContainer would, and is the next step if a parser proves risky.
- The kept text is not encrypted. It is protected by the Windows user account, like the documents themselves.
- Words match from their beginning: `green` finds `greenhouse`, `house` does not. Chinese, Japanese and Thai text has no spaces and is only found by the beginning of a run of characters.
- PDF text can have wrong spaces or order, depending on the program that made the file.
