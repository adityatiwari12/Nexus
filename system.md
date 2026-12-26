# Nexus — system architecture and product requirements

Version 1.0 | Windows-first | Companion: design.md, prompt.md

## 1. Product scope

Nexus is an open-source, local-first alternative to Windows File Explorer for daily file management. It should become the fastest practical route from a person's intent to their files, without an AI model. It must work offline and remain responsive while indexing, browsing, searching and transferring files.

### Requirements and release gates

| Capability | Priority | Release |
|---|---|---|
| Real file/folder browsing, CRUD, open, clipboard, selection, tabs, themes | P0 | MVP |
| Fast filename and metadata search, deterministic language parser, saved views | P0 | MVP |
| Per-user incremental index, watcher fallback and status | P0 | MVP |
| Optional NTFS MFT/USN fast path with safe privileges | P0 | Beta |
| Content indexing, search snippets and safe preview | P0 | Beta |
| Browser download provenance, virtual and physical organization, undo | P0 | Beta |
| Split panes, drag/drop, removable disk support, native shell integration | P1 | V1 |
| Duplicate analysis, storage analytics, developer shortcuts | P1 | V1 |
| Advanced shell integrations and extension API | P2 | Later |

P0 = essential to the product direction; release staging does not remove requirements. “Explorer alternative” means day-to-day replacement, not automatically a Windows shell replacement. Do not modify shell registrations or Explorer defaults without an explicit supported and reversible integration plan. Registry/COM namespace objects, Control Panel, libraries, portable devices, network shares, OneDrive and native shell extensions require individual feasibility and compatibility work.

Non-goals: LLMs/embeddings, cloud synchronization, arbitrary execution from documents, replacing Windows security, kernel drivers, indexing another user's private files, automatic deletion, or promising complete Explorer parity at MVP.

## 2. Technology decisions

| Layer | Choice |
|---|---|
| Core | Rust stable; Cargo workspace |
| Desktop | Tauri 2; WebView2 on Windows |
| UI | React + TypeScript, Vite, Tailwind, Radix primitives, Lucide |
| State/list | Zustand, TanStack Virtual |
| Native bindings | windows-rs, small audited unsafe boundary |
| Persistence | SQLite (rusqlite; WAL where applicable), schema migrations |
| Content search | Tantivy, optional dedicated index |
| Metadata search | indexed SQL predicates plus bounded in-memory matching; measured optimization |
| Fuzzy rank | Nucleo or equivalent after benchmark |
| Parallel work | Tokio for async orchestration, bounded Rayon/worker pools for CPU and blocking I/O |
| Changes | Windows directory notifications; optional documented NTFS journal provider |
| Hashing | BLAKE3; duplicate scans optional |
| IPC/serialization | typed Serde messages + generated or tested TypeScript contracts |
| Tests | Rust unit/integration, Criterion, Vitest, Playwright plus native Windows testing |
| Browser extension | Chromium Manifest V3 TypeScript + native messaging host; Firefox adapter later |
| Distribution | MSI / NSIS, GitHub Actions, Windows 11 x64 primary; ARM64 and Windows 10 evaluated |
| License | MIT (approved by the owner on 2026-12-26); review the licenses of new dependencies |

Rust provides native systems control and memory-safety checks without requiring a garbage-collected core. C++ would provide excellent Win32 access but a higher memory-safety burden; C# with a native UI is a viable alternate with strong Windows integration. Tauri is selected for the original SaaS-like interface, not because WebView2 is costless. Measure actual process tree, rendering and IPC overhead. Pin compatible supported versions after checking official documentation; do not bake speculative current versions into the spec.

## 3. Logical architecture

    Windows UI (Tauri/WebView2, per user, never elevated)
      ├─ explorer/navigation + virtualized table
      ├─ query composer + search results
      └─ downloads, preview and operation status
                     │ typed IPC: requests / pages / progress
    Rust application coordinator (per-user)
      ├─ browsing + Windows platform adapter ── filesystem / shell
      ├─ operations queue + undo log ────────── filesystem / recycle
      ├─ metadata indexer ───── SQLite ─────────┐
      ├─ query parser / planner / ranker ──────┼─ bounded result pages
      ├─ optional text extraction ─ Tantivy ──┘
      ├─ download provenance / rules ────────── approved download root
      └─ preview, cache, settings and diagnostics
               ↑                       ↑
        directory watcher         native messaging host
        optional NTFS provider    browser extension
        periodic reconciliation   completed download events

Single application coordinator owns policy. UI never gets arbitrary filesystem access. Optional elevated provider, if implemented, has a narrow metadata-only interface, is separately permission-reviewed and cannot act as a privileged file manager. Do not send unrestricted cross-user records from it; enforce user-approved scope and ACL-safe visibility.

Separate browsing from indexing: a new folder can enumerate directly immediately even if its index is unavailable. Search reflects only indexed scope. Actual filesystem state is authoritative at operation time, never SQLite or the UI cache.

## 4. Repository layout

    nexus/
      AGENTS.md
      README.md
      LICENSE
      design.md
      system.md
      prompt.md
      Cargo.toml
      apps/
        desktop/                  React app, Tauri shell
          src/
            features/             home, explorer, search, downloads, settings
            components/
            tokens/
            ipc/
          src-tauri/
        browser-extension/
        native-messaging-host/
      crates/
        platform-win/             Win32, COM, known folders, drives
        filesystem/               browse, metadata, identity
        operations/               file transactions/queue, conflict handling
        index/                    scanner, watcher, metadata store
        journal-provider/         opt-in NTFS acceleration
        search/                   parser, planner, ranking
        content-index/            extractors, Tantivy
        provenance/               source evidence and correlation
        organizer/                rule evaluation and actions
        preview/                  safe previews
        thumbnails/               restricted process, queue and store (ADR 11)
        shared-types/             contracts, error codes
      packages/ui/
      tests/fixtures/
      benchmarks/
      docs/adr/
      installer/
      .github/workflows/

These are module boundaries, not a mandate for premature micro-crates. Consolidate early when appropriate, split only with a clear ownership/testing benefit. UI and OS adapters depend on engine contracts; search and rule evaluation can run independently for testing/CLI.

## 5. Directory and Windows platform layer

Enumerate folders asynchronously, with paged batches and cancellation, using efficient Win32 directory APIs or a measured Rust standard-library implementation. Return basic attributes first; defer expensive icons, owner, MIME probing and thumbnails. Avoid scanning an entire network share as part of navigation. Known folders derive from Windows Known Folder APIs; enumerate volumes and report availability.

Use native UTF-16/OsString and volume-aware path handling internally, not lossy Unicode conversions for identities or operation targets. Support long paths where Windows configuration/API permits. Respect case behavior (do not globally lowercase paths), file IDs, hard links and reparse points. Do not follow directory symlinks/junctions during index scans by default. Treat cloud placeholders as metadata-only until the user explicitly requests hydration. Avoid system/app-data roots by default; user chooses additional roots with clear privacy implications.

Use shell association / verified Shell APIs to open files, honor Windows clipboard/native drag/drop conventions, and prefer IFileOperation for shell-compatible copy/move/delete and recycle support where appropriate. COM integration runs on an appropriate apartment/thread, not the UI event loop. Recycle availability varies; never fall back to permanent deletion without an explicit confirmation. Explorer shell menu integration is a later, separately tested feature.

## 6. Metadata indexing

Implemented without a privileged provider: see [ADR 5](docs/adr/0005-change-journal.md).

### Baseline non-elevated provider

- On first launch choose roots: Desktop, Documents, Downloads, Pictures and optionally other approved drives/folders. Show coverage, exclusions, paused state and content settings separately.
- Scan directory batches in bounded workers; yield to interactive requests; batch upserts in transactions. Skip inaccessible paths and record aggregate diagnostics without leaking inaccessible names. Do not follow junction cycles.
- Start/reconcile directory watchers so changes during initial scan are replayed. Debounce bursts and coalesce repeated updates. If watcher overflows, disconnects or is unsupported, mark scope dirty and schedule bounded reconciliation. Reconcile at startup and periodically, and allow refresh.
- Watch add, remove, modify, rename and move; resolve stable ID where available. Handle rename pairs, parent rename fan-out, directory deletion, volume removal/re-attachment, clock changes and missed events.
- Maintain an explicit index state: not configured, scanning, ready, partial, stale, paused, failed. Index health is scoped by volume/root. Browsing keeps working regardless.

### Optional NTFS fast path

Use documented volume controls such as FSCTL_ENUM_USN_DATA and FSCTL_READ_USN_JOURNAL to accelerate enumeration and incremental changes when supported and authorized. Do not read raw disk or assume journal access without privilege. Test supported filesystem/version, volume type and journal state before use.

- Capture journal identity and a starting watermark, enumerate metadata below/around that snapshot using documented API semantics, resolve parent references and reconcile relevant records; serialize with replay to avoid missing changes.
- Journal records are not a complete trustworthy path/permission/content inventory. Resolve entries, parent relationships and approved-root/ACL visibility; use direct directory metadata when fields are needed. Handle multiple hard-link paths and journal record versions; do not assume a filename record is globally unique.
- Replay from checkpoint to current journal end; save journal ID and next USN alongside committed changes in the same database transaction.
- On reset, journal ID mismatch, gap, wrapped journal, access denied, volume replacement or unsupported filesystem, declare stale and perform scoped re-enumeration or fallback. Never silently present an incomplete index as ready.
- Optional provider must not create or modify system-wide journals silently. Main app remains standard-user. Prefer existing journal access where available. If an elevated service is necessary, require explicit setup/consent, per-user authenticated ACL-restricted IPC and independent security review. Do not reveal inaccessible filenames, paths or file contents via privileged metadata; if safe filtering cannot be demonstrated, do not ship elevated provider.

## 7. Persistence and data model

SQLite is canonical for metadata/settings and audit. Use transactions, parameterized statements, WAL/busy timeout where suitable, bounded connections and migrations. Store per-user application data under a Windows-known local app data directory. Protect with user ACLs; do not claim index contents are encrypted unless implemented. Rebuild derived indexes without modifying user files.

Suggested logical schema (types and exact indexes refined by measurement):

| Entity | Core fields |
|---|---|
| volumes | volume_key, serial/guid where available, mount paths, fs, online, checkpoint |
| roots | id, volume, entry/path, enabled, scope, exclusions, coverage |
| file_objects | id, volume_key, native_file_id nullable, size, timestamps, attributes, reparse/offline flags |
| entries | entry_id, object_id, parent_entry_id, original_name, normalized_search_name, extension, category, path key, is_dir, revision, root visibility |
| provenance | entry/object reference, origin label, evidence kind, confidence, completed_at, recorded_at, optional redacted origin host, event id |
| tags | tag_id, display_name, entry_id link table |
| content_state | object id, revision/hash, extractor version, index generation, state, error |
| collections | id, name, structured query, sort, scope, icon, pinned |
| rules | id, priority, enabled, predicates, confidence threshold, mode, destination, revision |
| download_events | extension profile id, browser download id, path, source evidence, started/completed, state |
| operations | id, type, status, original/destination entry and path, identity/revision, conflict, error, timestamps, undo eligibility |
| preferences | key, typed value, schema version |

Separate object from entry: one hard-linked object may have multiple visible names; do not deduplicate name results just because they share an object. For unsupported stable IDs use normalized canonical path with generation and validate at operation time. File identity must include volume and enough generation/sequence information to avoid reused-ID ambiguity. Retain real display casing. Efficiently represent hierarchy and update path caches on parent moves; do not create an inconsistent mixture of old/new paths.

Indices: parent/name; root/scope; category, extension; timestamp fields; size; source/confidence; normalized name prefix/token/trigram candidates (only if benchmark justifies). Index selective combinations, avoid indexing every column indiscriminately. Store large text in derived full-text index, not duplicate every extracted string in SQLite. Keep records as small as practical, cap in-memory cache, store recent results separately, and avoid copying all file objects into JavaScript.

Data retention: user controls history and content; purge removed roots and stale excerpts. No collection of browser query strings/tokens/full private URLs by default. Clear history and purge content index separately. No telemetry unless explicitly opt-in.

## 8. Intelligent query engine (no AI)

Input → lexer → deterministic grammar/rules → typed query AST → scope/security predicates → candidate retrieval → ranking → results.

Tokenization supports Unicode, quoted phrases, extensions and paths. Use case-folded search representations separately from operational paths. Recognize aliases: photo/picture/image; PDF/document/spreadsheet; app and source labels; relative dates; size units KiB/MB/GB; modified/created/downloaded; location/scope. Preserve unmatched text as filename/content terms rather than silently discarding it.

Example at local date 25 Dec 2026 (Asia/Kolkata):

    Input: WhatsApp image from 24th December
    Parsed:
      source: whatsapp
      category: image
      date: [2026-12-24T00:00:00+05:30, 2026-12-25T00:00:00+05:30)
      field: downloaded_at (if intent is a sourced download)
      date_inferred_year: 2026
      source_confidence: include confirmed and labeled inferred
      scope: approved indexed roots
      terms: []
      sort: relevance

Use current local year for a bare month/day unless explicit user preference or context; disclose interpretation in chips. Dates convert local calendar boundaries to UTC using timezone rules (DST-safe). “Yesterday” means previous local calendar day; “last week” = previous calendar week (configurable week start, default Monday); “last 7 days” = rolling date interval; “in November 2025” = whole month. “Downloaded” requires recorded download timestamp; “modified” uses filesystem modified timestamp; “created” uses creation timestamp when available. Generic date queries default to modified date unless source/download intent suggests downloaded, in which case show that field. Unknown download date must not be represented as known; offer a separately disclosed filename-date/modified fallback toggle. File creation is not equivalent to download time.

| Example input | Parsed intent |
|---|---|
| PDFs from yesterday | category=PDF, modified range unless user specifies field |
| ChatGPT documents downloaded last week | source, document category, downloaded range |
| videos larger than 1 GB | video, bytes > 1,000,000,000 |
| Excel files modified today | xls/xlsx category, modified range |
| resume in Downloads | term=resume, directory scope |
| documents containing "internship" | text phrase query, document category |
| files created on 24 Dec 2025 | created date range |
| screenshots from Monday | filename/type hint, nearest past Monday (shown in chip) |

Support exact, prefix, token, substring and fuzzy matches in that order of confidence; reserve fuzzy matching for bounded candidates from appropriate search structures or measured small scopes. Implemented as a parallel scan of a compact in-memory tree, see [ADR 4](docs/adr/0004-search-index.md). Do not rely on SQL LIKE '%term%' over every filename for million-entry keystrokes. Use FTS5 trigram/token index or other measured design, accounting for short queries and supported tokenizers; provide a fallback for rare terms. Apply structured filters early. Ranking: exact filename > prefix > token/substring > fuzzy > content-only; then explicit source/field/date relevance and modest recency, stable tie-breaker (entry ID). Hard constraints are never relaxed silently; source confidence is displayed. Content snippets distinguish matches.

Return a first page (e.g., 100–200 items) and opaque cursor. Stream batches and cancel stale requests by request ID. No giant JSON payloads. For huge “All files” results use stable keyset pagination and explicit count/estimate semantics. Return duration only if measured, query interpretation, scope/coverage, result count or estimate, and generation. Queries can restart if generation changed; UI keeps focus and scroll anchor where possible.

Unit tests must cover conflicting filters, negation if supported, malformed dates, quoted names, Unicode, ambiguous size units, timezone rollover, leap dates, relative date, missing source/date, parser failure as literal text, cancellation, root exclusions and stale result IDs.

## 9. Document content indexing and previews

Implemented as described in [ADR 6](docs/adr/0006-document-text.md).

Opt-in at onboarding; metadata indexing remains fast regardless. Start with TXT, MD, CSV, JSON and common source files, then PDF with text layer, DOCX and XLSX via bounded extraction libraries. Support other formats only after testing. Scanned/image-only PDFs are not searchable by text without optional later OCR; clearly label unsupported/encrypted/oversized/failed content. Do not invoke Office macros, scripts, active PDF content, archives recursively or automatic internet fetches.

- Extraction jobs keyed by object revision; cancel stale jobs when file changes. Use byte/file/page/time/archive-expansion limits; proposed initial max document 50 MB and extracted text 2 MB, adjustable. Isolate risky format parsers in constrained worker subprocesses with timeout and memory limits; never parse elevated.
- Background low-priority pool, pause under battery/interactive pressure, prioritize user-requested folders. Do not automatically read offline placeholders or encrypted/inaccessible files.
- Tantivy index: document object key/revision, tokenized text, optional title, indexed metadata as needed. Add/update/delete idempotently, commit in batches, track generation, reconcile against SQLite on startup. Do not claim a cross-store atomic transaction: use durable SQLite pending tasks/outbox and revision checks for consistency. Reject stale hits. Query parser uses safe structured APIs rather than trusting raw query syntax.
- Content results join back to current authorized metadata; if file removed, moved outside scope or unreadable, suppress or revalidate. Snippets limited and escaped.
- Preview engine requests bounded content through safe backend paths. Cache by object/revision/size with quotas, evict LRU; no needless network access. Native shell thumbnail handlers require timeout/isolation and trust review; fall back to icons. See docs/adr/0011-thumbnails.md. PDF preview only trusted local renderer in safe mode; unsupported formats open through Windows.

## 10. Download intelligence and organization

A watcher cannot reliably determine download provenance. Browser extension is optional and reports minimal download metadata via native messaging after user installs and approves it. Chromium downloads API events plus completion state; use known extension ID allowlist in native host manifest, bounded message schemas, explicit per-profile event identifiers, authenticated/restricted per-user channel to coordinator. Validate event paths against approved roots, actual file state, and exact file identity; never accept arbitrary file-operation commands from extension or remote pages.

| Evidence | Treatment |
|---|---|
| Correlated browser completion event and initiating origin | Confirmed when identity and source host mapping verify |
| Supported origin/referrer metadata (Zone.Identifier ADS) | Inferred unless corroborated; may be missing or spoofed |
| Known source-specific path / filename | Inferred, low confidence |
| No evidence | Unknown; never guess |
| Explicit user assignment | User-assigned, auditable |

Map source by validated host and relevant download context, not substring matching (e.g. chatgpt.com vs a misleading domain). Browser is transport, not automatically content origin. WhatsApp desktop/other apps may have no reliable event; infer only with evidence, never promise universal source. Existing downloads can be virtually classified by clues and edited manually. Persist minimal normalized source host rather than sensitive full URLs/query strings by default.

Flow:
1. Receive completion event or watcher notification; deduplicate by profile/event/file identity.
2. Check actual completed file: browser state=complete if available; exclude .crdownload/.part/temp files; for watcher-only events require quiet stability window, size/mtime checks and no active write where detectable. Quiet alone is not proof; uncertain files should stay review-only.
3. Resolve type from extension plus optional bounded sniffing, category, timestamps and confidence. Never execute files.
4. Persist classification even if no move. Evaluate enabled rules deterministic priority then first match; record explanation. Dry-run by default.
5. For Review show destination/impact. Auto-move only after explicit enablement, confident source and verified completion; default virtual. Check exclusion patterns, allowed Downloads destination, same-path/self-move, symlink/reparse traversal, collisions and active file locks.
6. Generate destination from sanitized template inside approved root. Defend reserved Windows names, invalid chars, path length, trailing spaces/dots, absolute segments, alternate data streams and traversal. Do not allow rules to move system files or recursively trigger themselves.
7. Enqueue operation; default conflict behavior keep both via deterministic suffix, never overwrite. Verify actual success and update provenance/entries. Carry event/operation id and dedup suppression to avoid feedback loops.
8. Log original and resulting path, identity and status. Undo only after validating that target is unchanged and original path can safely be restored; prompt on conflict. Keep partial failure recoverable.

Example rule:
    source: chatgpt
    categories: [pdf]
    min_confidence: confirmed
    mode: virtual | review | auto_move
    destination: Downloads/ChatGPT/PDFs
    conflict: keep_both
    enabled: true

Modes can coexist by rule; virtual categories are queries, not duplicate files. Root is Windows Known Folder Downloads, not a hard-coded C drive path. Support downloads completed elsewhere only when explicitly approved. Do not silently rearrange historical downloads. Existing-file bulk organization must use preview and user confirmation.

Implemented decisions, evidence levels and limits: [ADR 7](docs/adr/0007-downloads.md).

## 11. File operations and recovery

Operations are explicit jobs (queued/running/awaiting-conflict/succeeded/partial/failed/canceled), not optimistically declared successful. Validate source ID/revision and destination directly against live filesystem. Resolve path components safely and recheck identity after acquiring handles where practical; account for race conditions. Avoid path-based checks alone. Perform as current user with least privilege; re-check scope and access. Never follow unexpected reparse points in organizer.

- Copy/move/rename/create folder/recycle/restore, copy path and open.
- Same-volume move may use native rename semantics; cross-volume move requires copy then validate successful destination before removing source. Prefer shell operations with verified outcomes where appropriate; preserve ACLs/metadata/ADS where supported, document limitations. Handle disk full, locked files, disconnect, partial copy and collisions.
- Default keep both or ask; replacement needs explicit choice. Permanent delete needs confirmation. Never silently bypass unavailable recycle. Cancellation stops at safe boundaries and reports partial items.
- Undo recorded only for safe reversible actions: rename/move if unchanged, eligible recycle when supported, newly created empty folder, etc. Undo copy must verify app-created destination identity and absence of modifications before recycle/removal. Permanent deletion is not undoable. Cross-volume and external modifications may disable undo.
- A durable operation journal records intent before executing and result after reconciling OS state; on restart detect ambiguous/incomplete outcomes, never blindly retry destructive actions.

## 12. IPC and frontend contracts

Tauri commands have narrowly scoped argument schemas, request IDs and validated error types. Prefer opaque entry IDs and bounded typed pages; editable user-qualified paths enter via a specific validated path request. No shell command execution IPC, no arbitrary read/write plugin permissions. Examples (names are proposed):

| Command | Request → result |
|---|---|
| list_directory | location, cursor, sort, page_size → entries, next, status |
| resolve_location | typed path → validated location or structured error |
| search | request_id, typed text/chips, scope, page, sort → query, page, coverage |
| cancel_search | request_id → cancellation acknowledgement |
| file_details | entry_id, expected_revision → bounded details/provenance |
| preview | entry_id, expected_revision, kind → safe bounded preview/token |
| enqueue_operation | action, entries + revisions, destination, conflict → job id |
| resolve_conflict / cancel_operation | job id, allowed decision → state |
| undo_operation | operation id → validated new job or reason |
| update_roots / index_status | approved roots / status query → coverage |
| rule_dry_run / save_rule | rule + approved destination → plan/validated rule |
| download_activity | cursor → bounded events |

Events: index_progress, index_state, files_changed (coalesced), operation_progress, operation_result, download_state. Batch frequent events, cap payloads, coalesce progress to 5–10 Hz, use version/generation IDs and unsubscribe on unmount. Error codes: NOT_FOUND, ACCESS_DENIED, STALE_ENTRY, OFFLINE, CONFLICT, UNSUPPORTED, INDEX_PARTIAL, CANCELLED, IO_ERROR with safe contextual messages. Never leak sensitive contents in logs.

## 13. Security, privacy and reliability

Threat model: malicious file names and preview contents, compromised extension/browser context, path traversal and symlink swap, accidental overwrites, privilege abuse, index privacy, denial of service by large files, untrusted ZIP/PDF, stale index and removable drives.

- Strict Tauri capability scopes and content security policy; no remote frontend origins, remote scripts or arbitrary local file URLs. Serve previews through narrow validated resource handlers; render snippets and names as text, not HTML. Validate backend input and limit lengths/page sizes.
- Run standard user, restrictive ACLs for app db, IPC and native messaging; any optional service narrows privilege and validates caller/session/root. No data exposed from other users' directories. Avoid creating a privileged command executor.
- Revalidate permissions before returning sensitive results/snippets/opening files and when scope/ACLs change; if an ACL-safe fast path cannot be established, index only as the user can access and reconcile changes. Protect against stale access and do not assume app data encryption.
- Bound scan/extraction/cache/queue concurrency, disk quotas and memory. Prioritize interactive browsing. Avoid default indexing hidden private/system roots. Provide pause/clear/rebuild per scope.
- Use dependency audit, pinned lockfiles, reproducible release artifacts where practical, signature/checksum strategy, vulnerability reporting. Logs local, rotated, redact paths by default; export diagnostics only with explicit consent.
- SQLite migrations transactional/backed up where needed; rebuild derived indexes on corruption or schema mismatch; never touch user files during index repair. Uninstall must not delete organized user files. Offer opt-in removal of local index/settings; keep or clear with explicit choice.

## 14. Performance engineering and benchmark plan

All targets are proposed engineering goals, not measured claims. Reference test baseline: Windows 11 x64, modern 6-core CPU, 16 GB RAM, NVMe SSD, supported WebView2, local NTFS, clean user account; record actual hardware, power mode, OS, antivirus, dataset and cold/warm state.

| Metric | Target / test definition |
|---|---|
| Warm launch | p95 ≤1.5s to usable shell; index startup nonblocking |
| Warm indexed name search | p95 ≤20ms backend for first 100 selective results at 1M entries |
| Global search visible response | p95 ≤100ms from accepted keystroke to first rendered page on warm index; include IPC/render/debounce |
| Metadata/structured query | p95 ≤50ms backend for representative selective filters |
| Content search | p95 ≤200ms first page against representative committed corpus; record index size/coverage |
| Cached folder navigation | p95 ≤100ms to first usable list |
| Cold folder navigation | p95 ≤250ms to first page for typical local folder; report slow/network separately |
| Scroll | 60 FPS target on standard hardware; monitor frame time/jank with large lists |
| Freshness | local watcher p95 ≤2s after committed file event at ordinary load; report bursts |
| Idle | ≤1% average aggregate CPU target over 5 minutes after indexing; report WebView2 child processes |
| Memory | target ≤350 MB private working set across typical app process tree with 1M metadata entries; measure peak and baseline separately |
| Cold indexing | report entries/s, I/O, time to first usable results, full completion, privilege state; measure fast path versus fallback |
| Disk | report bytes per metadata entry and content/thumbnail index growth; configurable caps |

Use reproducible fixtures at 10k, 100k, 1M entries, deep paths, large folders, multilingual text, duplicate names/hard links, burst rename/delete/move, mixed file types, permission errors, long paths and disconnected volumes. Include common, rare, empty, broad, short and fuzzy queries, dates and source filters. Compare against Windows Explorer and optionally Everything on identical supported scopes and semantics; avoid misleading comparison of cached metadata to full content scan. Record p50/p95/p99, memory, CPU and correctness; repeat enough trials. Use ETW/Windows Performance Recorder where appropriate, Criterion engine benches and real end-to-end UI measurements. Do not optimize without regression evidence.

Strategies: page/stream results, avoid O(N) per keystroke, lazy load icons, coalesce events, background priority, bounded worker pools, cache immutable small records, indexed SQL, avoid whole-index JSON, index incremental deltas, throttle extraction while browsing. Profile before adding a separate giant RAM index.

## 15. Tests and release gates

- Unit: parser/ranking, date/time, rule matching and confidence, path validation, conflict naming, identity revisions, schema migrations.
- Integration: scan/watch replay, journal reset/gap, restart during transaction, out-of-scope changes, file rename/move/delete, hard links, denied permissions, clipboard, shell operations, download duplicate events, incomplete download, undo and crash recovery, content revisions and stale hits.
- Windows-native fixtures: NTFS, FAT/exFAT fallback, removable drive, network shares, long paths, junctions, Windows Known Folder relocation, locked files, cloud placeholders, multi-user ACL changes, high DPI.
- Security: malicious path/source, forged message, malicious archives/preview, privilege/IPC, symlink races, index data exposure.
- E2E: real browsing and file operations in disposable sandbox directories, search chips, tabs and keyboard, virtual/physical rules, theme, operation errors/accessibility. Never run destructive tests against real user folders.
- CI: cargo fmt/clippy/test, frontend typecheck/lint/unit, Rust/frontend integration, Windows runner build/install packages. Run manual exploratory tests on actual Windows. Verify clean installation, restart, migration, update and uninstall.
- Release blocker: data loss, privilege bypass, unsafe preview execution, incorrectly reported success, stale authorization leak, reproducible UI hang, failure of core P0 workflows. Document unsupported formats/features.

## 16. Implementation order

1. Running Tauri desktop and native folder adapter; themes and virtualized list.
2. Safe operations, tabs, navigation, selection and clipboard. User acceptance: everyday browsing works without index.
3. Non-elevated indexing, watchers, deterministic search, saved queries and benchmark suite. User acceptance: metadata query retrieves actual files accurately and indicates coverage.
4. Optional NTFS acceleration with proof of permission boundaries/fallback; benchmark gate.
5. Optional document extraction/content search and Quick Look; parsing security gate.
6. Browser/native provenance and download modes; dry-run, conflict and recovery tests.
7. Split view, native integration, storage and duplicates. Duplicate scanner first groups by size, then hashes candidate content; only review/recycle by user command.
8. Packaging, accessibility, security review, measured performance results, documentation and release.

Decisions made along the way are in [docs/adr](docs/adr), limits in [docs/known-issues.md](docs/known-issues.md), and the release steps in [docs/release.md](docs/release.md).

Unresolved decisions: name availability, supported Windows 10 and ARM64 versions, whether optional elevated provider is acceptable, document extraction dependencies and budget, default download auto-move permission threshold. Default to safe non-elevated virtual mode and opt-in content search until decisions are explicitly made.

## 17. Implementation references

Verify API details and supported version combinations against current official documentation before coding.

- Microsoft, Walking a Buffer of Change Journal Records: https://learn.microsoft.com/en-us/windows/win32/fileio/walking-a-buffer-of-change-journal-records
- Microsoft, FSCTL_ENUM_USN_DATA: https://learn.microsoft.com/en-us/windows/win32/api/winioctl/ni-winioctl-fsctl_enum_usn_data
- Microsoft, FSCTL_READ_USN_JOURNAL: https://learn.microsoft.com/en-us/windows/win32/api/winioctl/ni-winioctl-fsctl_read_usn_journal
- Microsoft, Win32 file I/O docs: https://learn.microsoft.com/en-us/windows/win32/fileio/file-io
- Tauri documentation: https://v2.tauri.app/
- SQLite FTS5: https://www.sqlite.org/fts5.html
- Tantivy project: https://github.com/quickwit-oss/tantivy
- Chromium extension API docs: https://developer.chrome.com/docs/extensions/reference/api/downloads and https://developer.chrome.com/docs/extensions/develop/concepts/native-messaging

These are implementation references, not evidence that a Nexus build or any performance target has already been achieved.
