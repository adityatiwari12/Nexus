# Making a release

Nothing here runs by itself. A maintainer decides when to publish.

## Before

1. Set the same version in `Cargo.toml`, `apps/desktop/package.json` and `apps/desktop/src-tauri/tauri.conf.json`, and give the changelog a heading for it.
2. Run every check in the [README](../README.md#checks), and see that CI passed for the commit.
3. Check dependencies: `cargo deny check` and, in `apps\desktop`, `npm audit`.
4. If dependencies changed, run `node tools/notices/notices.mjs` and commit the result.

## Build

From a clean checkout, in `apps\desktop`:

```powershell
npm ci
npm run tauri build
```

The installer is in `target\release\bundle\nsis`. To see that the program matches the source, build the same commit in another folder and compare `Get-FileHash target\release\nexus-desktop.exe`.

## Test the installer

Use a copy with its own name and data, so your own Nexus stays as it is:

```powershell
npm run tauri build -- --config '{\"identifier\":\"io.github.adityatiwari12.nexus.apptest\",\"productName\":\"Nexus Test\",\"mainBinaryName\":\"nexus-apptest\"}'
```

- Install, start, browse a folder, search, quit.
- Install a newer version over it. Settings, searchable places and Activity are still there.
- Uninstall. The program, its shortcuts, and `HKCU\Software\Google\Chrome\NativeMessagingHosts\<identifier>` (the same for `Microsoft\Edge`) are gone.
- By hand, with a mouse: drag files from Nexus to Explorer, from Explorer to Nexus, and between two sides. Open Properties, Open with and Show in Explorer. Go through the window with Narrator.

## Sign

Not set up. Nexus is free and has no budget for a certificate, so only a free program for open source projects is an option. Without a signature, SmartScreen warns whoever downloads the installer, and some antivirus programs are suspicious.

1. Choose a certificate. Each choice needs a proven identity, and most cost money: a cloud signing service, such as Azure Artifact Signing, a certificate from a certificate authority on a hardware token, or a program that signs open source projects for free, such as the SignPath Foundation. Check who may apply and the price at that time.
2. Keep the key in the service or on the token, never in the repository or in a plain CI secret.
3. Set `bundle.windows.signCommand` in `tauri.conf.json`. Tauri then signs the program, the uninstaller and the installer. Use a timestamp server, so signatures outlive the certificate.
4. Check with `Get-AuthenticodeSignature`. Reputation with SmartScreen still has to build up.

A signed program no longer has the same bytes as an unsigned one. Compare it before signing.

## Publish

1. Tag the commit `v<version>`.
2. Create a GitHub release with the installer, its SHA-256 hash, the changelog of the version and a link to [the known issues](known-issues.md).

If a release turns out to lose data or weaken security, mark it as a pre-release with a warning, and publish a fixed version. Data formats have versions: an older Nexus may not open the data of a newer one.
