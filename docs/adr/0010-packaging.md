# 10. Installer and releases

Status: accepted, 2026-12-26

## Decision

**One installer for one user.** Tauri builds it with NSIS. It installs to `%LOCALAPPDATA%\Nexus`, needs no administrator rights and fits the rule that Nexus is never elevated. If WebView2 is missing, it downloads the installer of Microsoft for it; Windows 11 already has it.

**Uninstalling** removes the program, its shortcuts, and the registry keys that connect browsers to Nexus (`installer/hooks.nsh`). The data of Nexus stays unless the user checks the box for it. An update keeps all of it.

**Reproducible program.** `trim-paths` and the linker option `/Brepro` make the same commit give the same bytes in any folder. They also keep the Windows user name of whoever builds it out of the program. The installer itself differs from build to build, because it stores the times of its files.

**Licenses.** `THIRD-PARTY-NOTICES.txt` comes with the program. `tools/notices/notices.mjs` writes it. `deny.toml` lists the licenses that packages may have, and a weekly job checks for known vulnerabilities.

**No automatic updates.** They would be the first network request of Nexus, and need a signing key that someone has to keep safe. A new installer replaces the old version.

## Consequences and limits

- Releases are not signed yet, so Windows warns about them. [The release plan](../release.md) says what signing needs.
- Only x64 is built and tested.
