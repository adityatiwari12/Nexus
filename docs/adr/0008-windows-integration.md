# 8. Dragging files, open folders that stay current, and Windows dialogs

Status: accepted, 2026-12-26

## Context

Files have to move between Nexus, its two sides and other programs in the way Windows users expect. The web view reports drops without usable paths, and can't start a drag with real files. A drag also gives another program, or the interface, a chance to name files.

## Decision

**Nexus registers its own drop target** on the window, in place of the one of the web view (`crates/platform-win/src/drag.rs`). The engine reads the dropped paths and keeps them. The interface learns only that files are over the window, and where. It answers with the folder under the pointer. A drop then names the drag by number, so the interface can't make up a source.

**Dragging out** offers the same data object as Explorer, which every program that accepts files understands. Nexus never deletes a file after a drag. A program that moves files does so itself.

**A card follows the pointer** inside the window. It names what is dragged and says what letting go would do; the engine decides that, so the card, the pointer and the result agree. For files from other programs it shows only their number. Outside the window, Windows draws its own picture. The dragged items fade, the folder that would take them is marked, and a tab opens when files are held over it for half a second.

**Copy or move** follows Windows: move on the same drive, copy to another one, Ctrl copies, Shift moves. Everything runs as a normal operation, with the conflict dialog, Activity and undo of [ADR 3](0003-file-operations.md).

**Open folders** are watched with `ReadDirectoryChangesW` and read again after a change. Selection and place stay. Only folders on fixed drives are watched, because a watch on a removable drive would keep it from being ejected, and one on a network drive can block. F5 refreshes the others.

**Properties, Open with and Show in Explorer** use the windows of Windows itself. Nexus doesn't host the context menus of other programs: their code would run inside Nexus and could crash or slow it.

## Consequences and limits

- Commands that other programs add to the context menu of Explorer are missing. Show in Explorer is the way to them.
- Automated tests cover the drop target, the data object and every effect. The last step with a real mouse has to be checked by hand, because a hidden desktop has no input.
