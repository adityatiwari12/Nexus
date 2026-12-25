# 3. File operations

Status: accepted, 2026-12-26

## Context

Copying, moving and deleting are where a file explorer can lose data. Windows offers `IFileOperation`, which handles many cases but can replace or permanently delete without a decision Nexus controls, and has poor support for long paths.

## Decision

`crates/operations` owns every change to user files.

- **Copies and moves use Win32 calls that fail if the target exists** (`CopyFileExW`, `MoveFileExW`). A name that appears between the check and the change causes a new question, never an overwrite.
- **Copies are built under a temporary name**, `<operation>-<item>.nexus-partial`, in the destination folder, and renamed when complete. A crash or cancellation never leaves a truncated file under its real name.
- **A move to another drive** copies everything, then removes only the files it copied, and only if their size and modification time are unchanged. If any file cannot be copied, the copy is discarded and nothing moves.
- **Replace recycles the existing item first** and puts it back if the new one cannot take its place. If it cannot be recycled, it is not replaced.
- **Recycling uses `IFileOperation`**, one item at a time. A progress sink refuses any item Windows is about to delete for good, for example on a network drive.
- **Links are never followed.** Copying a folder reports links to folders inside it. Deleting one removes only the link.
- **Identity is checked.** A listed item is acted on only if its creation time still matches the listing. Undo compares the file identifier.
- **Undo** reverses renames, moves, recycling, copies that were not modified since, and new folders that are still empty. Undone copies go to the Recycle Bin.
- **A SQLite journal** in the user's local app data records the intent, flushed to disk, before anything changes. After a crash the operation is shown as interrupted. Nothing is retried automatically. If the journal cannot be opened, Nexus only browses.
- **The clipboard uses the Explorer formats** (`CF_HDROP`, `Preferred DropEffect`). The engine reads it directly, so the interface never supplies source paths, and paths from other programs are validated.
- Copies and moves share one queue. Everything else has its own, so it never waits for a long copy.

## Consequences and limits

- Two folders with the same name are not merged. The choices are keep both, replace or skip.
- As in Explorer, copied files get the permissions of the destination folder. Creation times, and the modification times of folders, are not carried to another drive.
- Restoring moves the content (`$R…`) out of the Recycle Bin and removes its record (`$I…`). That layout is stable but not documented by Microsoft.
- Items with paths of 260 or more characters cannot be recycled. They can be deleted permanently.
- Files that need administrator rights are reported as denied. Nexus never asks for elevation.
- Between checking an item and changing it, another program can still swap it. The window is short but not zero.
- History keeps the last 500 operations with their paths. **Activity > Clear history** removes them.
