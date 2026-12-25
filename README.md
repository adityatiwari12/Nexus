# Nexus

A local-first file explorer for Windows, built with Rust, Tauri 2 and React.

**Status: early development.** You can browse, search, open and organize real files. See [the changelog](CHANGELOG.md) for what works and [the development plan](prompt.md) for what comes next.

## What works

- Home with your Windows folders and drives, including drive capacity
- Tabs, each with its own history
- Folder browsing with back, forward, up, breadcrumbs and an editable path
- Search across the folders you choose, by name, type, size, date and place. `PDFs from last week` or `videos larger than 1 GB` become filters you can change or remove. There is no AI model: the same words always mean the same filters
- If you turn it on, search in the text of PDF, Word, Excel, PowerPoint and plain text files. The matching passage is shown next to the name
- If you turn it on, see which app or site your downloads came from, and let rules suggest folders for them or move them. Guesses are marked as such, files are never replaced, and every move can be undone
- Quick Look: press Space to see text, documents and images without opening them
- Saved searches, and results that update while files change
- A filter for the names in the current folder
- Sorting, resizable columns, hidden items, three row heights, and lists that stay responsive with tens of thousands of files
- Opening files in their default app, with a confirmation before downloading cloud-only files
- Copy, move, rename, delete and new folders, for many items at once, with progress and undo. Nothing is overwritten: replaced items go to the Recycle Bin
- Copy and paste between Nexus, Explorer and other programs
- Clear messages for missing, denied and disconnected locations
- Light, dark and system themes

Nexus makes no network requests of its own and collects no telemetry.

Nothing is searchable until you choose folders. Nexus then keeps the names, dates and sizes of the files in them in `%LOCALAPPDATA%\io.github.adityatiwari12.nexus`, with your choices and the history of file changes. It reads what is in documents only after you turn on **Also search the text of documents**, keeps their text in the `content` folder there, and deletes that folder when you turn it off. The same goes for **Sources**, which keeps the names of downloads and sites in the `downloads` folder. The data is not encrypted. It is protected by your Windows user account.

## Build and run

You need Windows 11 x64 and:

- [Node.js](https://nodejs.org) 24
- [Rust](https://rustup.rs); the pinned version installs itself on first use
- Visual Studio 2022 Build Tools with **Desktop development with C++** (MSVC and a Windows SDK)
- WebView2, which Windows 11 includes

```powershell
git clone https://github.com/adityatiwari12/Nexus.git
cd Nexus\apps\desktop
npm ci
npm run tauri dev
```

To build a release executable at `target\release\nexus-desktop.exe`:

```powershell
npm run tauri build -- --no-bundle
```

There is no installer yet.

## Browser extension

The extension tells Nexus when a download is complete and which site it came from. Without it, sources are judged by weaker signs and rules only suggest.

1. In Nexus, open **Sources**, follow your downloads folder, then choose **Settings** and **Connect browsers**.
2. Open `chrome://extensions` or `edge://extensions` and turn on **Developer mode**.
3. Choose **Load unpacked** and pick the folder that Nexus shows.

**Disconnect** and **Stop following** in the same place remove the connection again. The extension passes on the name of the site, never the full address, and nothing from private windows.

## Checks

From `apps\desktop`:

```powershell
npm run typecheck
npm run lint
npm run test
npm run build
```

From the repository root, after `npm run build`:

```powershell
cargo fmt --all -- --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace
```

`cargo test` also regenerates the TypeScript contracts in `apps/desktop/src/ipc/bindings`. Commit them with the Rust change that caused them. Tests only touch temporary directories they create.

## Keyboard shortcuts

| Keys | Action |
|---|---|
| Alt+Left, Alt+Right | Back, forward |
| Alt+Up | Up one level |
| Ctrl+L | Edit the path |
| Ctrl+F | Filter this folder |
| Ctrl+K, Ctrl+Shift+F | Search |
| Ctrl+T, Ctrl+W | New tab, close tab |
| Ctrl+Tab, Ctrl+Shift+Tab | Next, previous tab |
| Ctrl+1 to Ctrl+8, Ctrl+9 | Go to that tab, last tab |
| Ctrl+B | Show or collapse the sidebar |
| F5, Ctrl+R | Refresh |
| Arrows, Page Up, Page Down, Home, End | Move in the file list |
| Space | Quick Look; again or Esc to close it |
| Shift or Ctrl with arrows or click, Ctrl+Space | Select several items |
| Ctrl+A, Esc | Select all, clear selection |
| Ctrl+C, Ctrl+X, Ctrl+V | Copy, cut, paste |
| Ctrl+Z | Undo the last change |
| F2 | Rename |
| Delete | Move to the Recycle Bin |
| Shift+Delete | Delete permanently, after confirmation |
| Ctrl+Shift+N | New folder |
| Enter | Open |
| Ctrl+Enter, middle click | Open folder in a new tab |
| Menu key, Shift+F10 | Context menu |
| Alt+Space | Window menu |

## Layout

| Path | Contents |
|---|---|
| `apps/desktop` | React interface |
| `apps/browser-extension` | Reports finished downloads from Chrome and Edge |
| `apps/desktop/src-tauri` | Tauri shell and commands |
| `crates/shared-types` | Contracts between engine and interface |
| `crates/filesystem` | Path validation and directory browsing |
| `crates/search` | What search text means: filters, dates, sizes |
| `crates/index` | Follows chosen folders and answers searches |
| `crates/extract` | Reads documents in a restricted process |
| `crates/content` | The text of documents and searches in it |
| `crates/downloads` | Where downloads came from, and rules for them |
| `crates/operations` | File operations, their journal and undo |
| `crates/platform-win` | Windows API adapter, the only crate with `unsafe` code |
| `docs/adr` | Architecture decisions |

The [design](design.md) and [architecture](system.md) specifications describe the intended product, not its current state.

## License

[MIT](LICENSE)
