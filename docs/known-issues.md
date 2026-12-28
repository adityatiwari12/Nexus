# Known issues and limits

For version 0.3.0. Nexus is young: keep backups of files that matter.

## Installing

- The installer is not signed, so Windows SmartScreen warns about it. There are no automatic updates.
- Tested on one computer with Windows 11 x64. Windows 10 and ARM64 are not tested.

## Files

- Folders with the same name can't be merged. Keep both, replace or skip.
- Items whose path has 260 or more characters can't go to the Recycle Bin, only be deleted permanently.
- Copies don't keep the creation date, and copied folders don't keep their dates.
- A pinned folder that is renamed or moved stays in the sidebar under its old path. Unpin it and pin it again.
- Folders on removable and network drives refresh only with F5.
- Network drives, FAT and exFAT have not been tested with real devices.
- Commands that other programs add to the context menu are only in Explorer.
- Dropping files with a real mouse, and the Properties, Open with and Show in Explorer windows, have not been checked by hand yet.

## Opening folders with Nexus

- Win+E opens File Explorer on recent versions of Windows 11 (seen on build 26300), whatever the setting says. Windows no longer looks up what to start. Pin Nexus to the taskbar instead: Win+1 opens the first pinned program.
- File Explorer still draws the desktop and the taskbar, and shows the Open and Save windows of programs.
- Programs that start File Explorer by name, or ask it to show a file in its folder, still open File Explorer. So do This PC, the Recycle Bin and libraries.
- Folders that are opened from inside a File Explorer window also open in Nexus.
- If you delete Nexus without its uninstaller, folders have nothing to open with. Install it again and turn the setting off.

## Icon views

- Which images and videos have a picture depends on what Windows can read. Formats such as HEIC may need an extension from the Microsoft Store.
- Files on network drives show a picture only if there is one already. Files stored online only never do.
- The kept pictures are not encrypted, and can stay after their files were deleted, until Nexus needs the space.
- Pictures are made in a process with few rights, but that process could still read files and use the network if a harmful file took it over.
- If making a picture fails, the icon stays until the file changes or Nexus restarts.
- Dragging tiles with a real mouse has not been checked by hand yet.

## System on Home

- Task Manager can show other values for the processor, because it takes the clock speed into account.

## Search

- Network folders can't be searchable. Removable drives are not followed: check them again by hand.
- Words match names, not the folders above a file. "resume" does not find "résumé".
- In Chinese, Japanese and Korean documents, a search finds text only from the start of a run of characters.
- Text in scanned pages, audio and video is not read.
- The index, including the text of documents, is not encrypted. Other programs of the same Windows user can read it.
- Documents are read in a process with few rights, but that process could still read files and use the network if a harmful document took it over.

## Sources

- The browser extension has to be loaded by hand, and exists for Chrome and Edge only.
- Only files directly in one folder are followed. Rules can't use sizes.
- Programs of the same Windows user could report a wrong source.
- Folders that a rule created stay after an undo, even if empty.

## Storage and duplicates

- Both cover searchable places only. Duplicates lists only documents, images and videos of at least 100 KB outside of tool folders, so not music, archives or installers, and the list ends at 10,000 files.
- A file with several hard links counts once for each name.

## Quick Look

- Text in PDF pages can't be selected, and screen readers hear only the number of a page.
- Office documents show their text, not their layout.
- Videos show one picture and don't play.
- HEIC and some camera files need an extension from the Microsoft Store.

## Accessibility

- Checked with axe-core, by keyboard and with a simulated contrast theme. Not yet tested by people who use a screen reader.
