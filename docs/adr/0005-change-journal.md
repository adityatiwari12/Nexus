# 5. The NTFS change journal, without a privileged helper

Status: accepted, 2026-12-26

## Context

NTFS keeps a journal of every change on a volume. Reading it finds what changed while Nexus was closed without reading every folder again. [system.md](../../system.md) expected this to need a separate elevated helper.

What a standard user may do was tested on Windows 11 build 26300:

| Request | Result |
|---|---|
| `FSCTL_QUERY_USN_JOURNAL`, volume opened with `FILE_TRAVERSE` only | allowed |
| `FSCTL_READ_UNPRIVILEGED_USN_JOURNAL`, same handle | allowed; returns identifiers and reasons, but no names |
| `FSCTL_READ_USN_JOURNAL`, `FSCTL_ENUM_USN_DATA`, same handle | access denied |
| Opening the volume with `GENERIC_READ` | access denied |

## Decision

- **Nexus uses the unprivileged request, and has no elevated component.** It asks for nothing Windows does not give every user. The identifier of the folder a change happened in is all the index needs, because it handles every change by reading that folder again. Names always come from that read, which Windows checks as usual.
- **The first scan reads folders normally.** Reading the file table directly is what would need elevation. The first scan of 100,000 files took about half a second, so it does not justify a privileged component.
- **Each location has a checkpoint:** journal, position, volume and folder identifier. It is taken before folders are read, and saved only after the items it vouches for. After a crash, Nexus starts from an older checkpoint and reads a few folders twice.
- **The journal is read** at startup, when a watcher lost events, and every 10 minutes. It adds to the watchers and does not replace them.
- **Any doubt leads to a complete check:** no journal, a different journal, volume or folder, a position the journal no longer covers, or an unexpected record. Everything is also compared once a week regardless, and when the user chooses **Check now**.
- The volume is open only while the journal is read, so it does not keep a drive from being ejected.

## Consequences and limits

- The unprivileged request is declared in the Windows SDK, but Microsoft has no documentation page for it. If it stops working, Nexus falls back to complete checks.
- FAT, exFAT and ReFS volumes always get complete checks. ReFS uses identifiers that do not fit the index.
- A file with several hard links is reported for only one of its folders.
- A change to permissions above a location is noticed only by a complete check.
