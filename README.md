# Nexus

A local-first file explorer for Windows, built with Rust, Tauri 2 and React.

**Status: early development.** Milestone 1 (foundation) is in place: you can browse and open real files. Nexus cannot yet copy, move, rename or delete files, and it has no search. See [the changelog](CHANGELOG.md) for what works and [the development plan](prompt.md) for what comes next.

## What works

- Home with your Windows folders and drives, including drive capacity
- Folder browsing with back, forward, up, breadcrumbs and an editable path
- Sorting, hidden items, three row heights, and lists that stay responsive with tens of thousands of files
- Opening files in their default app, with a confirmation before downloading cloud-only files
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
| F5, Ctrl+R | Refresh |
| Arrows, Page Up, Page Down, Home, End | Move in the file list |
| Enter | Open |

## Layout

| Path | Contents |
|---|---|
| `apps/desktop` | React interface |
| `apps/desktop/src-tauri` | Tauri shell and commands |
| `crates/shared-types` | Contracts between engine and interface |
| `crates/filesystem` | Path validation and directory browsing |
| `crates/platform-win` | Windows API adapter, the only crate with `unsafe` code |
| `docs/adr` | Architecture decisions |

The [design](design.md) and [architecture](system.md) specifications describe the intended product, not its current state.
