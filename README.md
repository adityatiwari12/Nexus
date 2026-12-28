# Nexus

A local-first file explorer for Windows, built with Rust, Tauri 2 and React.

**Status: early development.** You can browse, search, open and organize real files. See [the changelog](CHANGELOG.md) for what works and [the known issues](docs/known-issues.md) for what does not.

## What works

- Home with your Windows folders and drives, including drive capacity, and how busy the processor and memory are, with the part of Nexus
- Tabs, each with its own history, and two folders side by side in one tab
- Folder browsing with back, forward, up, breadcrumbs and an editable path
- Search across the folders you choose, by name, type, size, date and place. `PDFs from last week` or `videos larger than 1 GB` become filters you can change or remove. There is no AI model: the same words always mean the same filters
- If you turn it on, search in the text of PDF, Word, Excel, PowerPoint and plain text files. The matching passage is shown next to the name
- If you turn it on, see which app or site your downloads came from, and let rules suggest folders for them or move them. Guesses are marked as such, files are never replaced, and every move can be undone
- Five views, from a table to extra large icons, remembered for each folder. Images and videos show a picture, and videos their length
- Quick Look: press Space to see PDF pages, images, text and documents without opening them
- Folders you pin to the sidebar
- Collections: searches you keep in the sidebar, with results that update while files change
- What takes up space in your searchable places, and files that exist more than once. Nexus compares their content and removes nothing by itself
- A filter for the names in the current folder
- Sorting, resizable columns, hidden items, three row heights, and lists that stay responsive with tens of thousands of files
- Opening files in their default app, with a confirmation before downloading cloud-only files
- Copy, move, rename, delete and new folders, for many items at once, with progress and undo. Nothing is overwritten: replaced items go to the Recycle Bin
- Copy and paste, and drag and drop, between Nexus, Explorer and other programs
- If you turn it on, folders you double-click in Windows open in Nexus, as tabs of one window
- Open folders that follow changes, and the Properties and Open with windows of Windows
- Clear messages for missing, denied and disconnected locations
- Light, dark and system themes, and the contrast themes of Windows

Nexus makes no network requests of its own and collects no telemetry.

Nothing is searchable until you choose folders. Nexus then keeps the names, dates and sizes of the files in them in `%LOCALAPPDATA%\io.github.adityatiwari12.nexus`, with your choices and the history of file changes. When you look at images and videos as icons, it keeps small pictures of them in `thumbnails.db` there. It reads what is in documents only after you turn on **Also search the text of documents**, keeps their text in the `content` folder there, and deletes that folder when you turn it off. The same goes for **Sources**, which keeps the names of downloads and sites in the `downloads` folder. The data is not encrypted. It is protected by your Windows user account.

## Install

Download the installer from [the releases](https://github.com/adityatiwari12/Nexus/releases) and run it. You need Windows 11 x64, but no administrator rights.

The installer is not signed, so Windows may say that it protected your PC. To check your download first, compare the result of `Get-FileHash <file>` in PowerShell with the SHA-256 hash on the release page. Then choose **More info** and **Run anyway**.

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

To build the program at `target\release\nexus-desktop.exe` and an installer in `target\release\bundle\nsis`:

```powershell
npm run tauri build
```

The first build downloads NSIS, which makes the installer. Add `-- --no-bundle` to build only the program. The installer needs no administrator rights. It is not signed, so Windows warns about it. Uninstalling keeps the data of Nexus unless you choose to delete it. See [how to make a release](docs/release.md).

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
| Ctrl+\ | Show two folders side by side, or one |
| F6 | Go to the other side |
| Ctrl+Shift+1 to Ctrl+Shift+5 | Show as details, or as small to extra large icons |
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
| Alt+Enter | Properties |
| Ctrl+Enter, middle click | Open folder in a new tab |
| Menu key, Shift+F10 | Context menu |
| Alt+Space | Window menu |
| Ctrl+, | Settings |
| F1 | About Nexus, shortcuts and a problem report |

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
| `crates/duplicates` | Finds files with the same content |
| `crates/operations` | File operations, their journal and undo |
| `crates/thumbnails` | Makes pictures of images and videos in a restricted process |
| `crates/platform-win` | Windows API adapter, the only crate with `unsafe` code |
| `docs` | Architecture decisions, measurements, release plan and known issues |
| `tools/notices` | Writes the licenses of the packages in Nexus |

The [design](design.md) and [architecture](system.md) specifications describe the intended product, not its current state.

## License

[MIT](LICENSE)
