# 13. Opening folders with Nexus

Status: accepted, 2026-12-27

## Context

People who use Nexus want folders on the desktop, and Win+E, to open it. Windows has no setting for another file manager. It looks up the command for folders in the registry, and reads the part of the current user before that of the computer.

## Decision

**A switch in Settings, off by default.** It writes only to `HKEY_CURRENT_USER\Software\Classes`, so it needs no administrator and affects no other user:

| Key | What Nexus sets |
| --- | --- |
| `Directory\shell`, `Drive\shell` | A verb `nexus` with the command `nexus-desktop.exe --open "%1"`, and that verb as the default |
| `CLSID\{52205fd8-5dfb-447d-801a-d0b52f2e83e1}\shell\opennewwindow\command` | The command for Win+E on versions of Windows that look it up, with an empty `DelegateExecute` so that Windows doesn't ask File Explorer |

`Folder` is left alone, because it also stands for places that are not folders on a disk, like Control Panel.

**What was there before comes back.** Nexus keeps the previous default in a value called `Before`. Turning the switch off restores it, removes what Nexus added and leaves alone what another program set in the meantime. The uninstaller does the same with `--release-folders`; an update does not.

**One Nexus runs at a time** (`tauri-plugin-single-instance`). A second start hands over its arguments and ends. Folders open in a new tab, or in the current one if it is an unused Home.

**The folder is untrusted text.** It goes to the interface and through the same checks as a path that someone types. It is never run, and a path to a file or to nothing gives an error message.

## Consequences and limits

- Desktop, taskbar, and Open and Save windows stay with File Explorer, as do programs that start it by name.
- Recent versions of Windows 11 start File Explorer for Win+E without reading the registry. On build 26300 the command above runs when the verb is called, but not when Win+E is pressed. The key is still written for versions that read it.
- Nexus does not work around this. It would have to watch every key press while it runs, or change hidden features of Windows.
