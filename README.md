# Nexus

A local-first file explorer for Windows, built with Rust, Tauri 2 and React.

**Status: early development.** You can browse, open and organize real files. Nexus has no search across folders yet. See [the changelog](CHANGELOG.md) for what works and [the development plan](prompt.md) for what comes next.

## What works

- Home with your Windows folders and drives, including drive capacity
- Tabs, each with its own history
- Folder browsing with back, forward, up, breadcrumbs and an editable path
- A filter for the names in the current folder
- Sorting, resizable columns, hidden items, three row heights, and lists that stay responsive with tens of thousands of files
- Opening files in their default app, with a confirmation before downloading cloud-only files
- Copy, move, rename, delete and new folders, for many items at once, with progress and undo. Nothing is overwritten: replaced items go to the Recycle Bin
- Copy and paste between Nexus, Explorer and other programs
- Clear messages for missing, denied and disconnected locations
- Light, dark and system themes

Nexus makes no network requests of its own and collects no telemetry.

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
| Ctrl+T, Ctrl+W | New tab, close tab |
| Ctrl+Tab, Ctrl+Shift+Tab | Next, previous tab |
| Ctrl+1 to Ctrl+8, Ctrl+9 | Go to that tab, last tab |
| Ctrl+B | Show or collapse the sidebar |
| F5, Ctrl+R | Refresh |
| Arrows, Page Up, Page Down, Home, End | Move in the file list |
| Shift or Ctrl with arrows or click, Space | Select several items |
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
| `apps/desktop/src-tauri` | Tauri shell and commands |
| `crates/shared-types` | Contracts between engine and interface |
| `crates/filesystem` | Path validation and directory browsing |
| `crates/operations` | File operations, their journal and undo |
| `crates/platform-win` | Windows API adapter, the only crate with `unsafe` code |
| `docs/adr` | Architecture decisions |

The [design](design.md) and [architecture](system.md) specifications describe the intended product, not its current state.

## License

[MIT](LICENSE)
