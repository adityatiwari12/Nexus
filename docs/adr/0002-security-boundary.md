# 2. Security boundary between interface and engine

Status: accepted, 2026-12-26

## Context

File names and paths are untrusted, and a compromised web view must gain as little as possible.

## Decision

- The window may call only the commands listed in `src-tauri/capabilities/main.json`. The only Tauri core permissions move, minimize, maximize and close the window, because Nexus draws its own title bar. No filesystem, shell or other plugin permission is granted.
- The production content security policy allows only bundled scripts and styles, and connections only to Tauri IPC. Images may also come from `blob:` addresses, which only the interface itself can create.
- Typed paths must be absolute drive or share paths. Device and verbatim paths, alternate data streams, and names that Win32 would rewrite (`CON`, `report.`) are refused, not interpreted. Entries with such names are listed but cannot be opened.
- Only listed entries can be opened, never a path supplied by the interface. Files open with their default verb and no arguments, so Windows applies its usual checks to downloaded files.
- Cloud-only files are detected from attributes. Opening one requires confirmation because it downloads the file.
- Listing never recurses, so junction cycles cannot trap it.
- Network drives are listed but not contacted until the user opens them.
- Error messages do not contain paths, and nothing is logged.
- `unsafe` code is denied by lint outside `crates/platform-win`, where every block documents why it is sound.
- The search index covers only folders the user chose. The interface can ask to add, exclude or remove a folder, and gets back only matching entries. [ADR 4](0004-search-index.md) lists what is left out.
- Previews and passages take listed entries, never paths. Documents are parsed in a restricted process, see [ADR 6](0006-document-text.md).
- Download rules name folders below the followed folder only. What a browser reports is checked against the file on disk and can never name an action, see [ADR 7](0007-downloads.md).
- Changes to files take listed entries, or the clipboard as the engine reads it. The interface never supplies a source or destination path. [ADR 3](0003-file-operations.md) describes their safeguards.

## Known limits

- Any script running in the window can list folders the user can read. That is inherent to a file explorer, and is why remote content is blocked.
- A file could be replaced between the check and the shell opening it. The result is the same as opening the replacement in Explorer.
- Typing a share path contacts that server, and Windows may authenticate to it, as in Explorer.
