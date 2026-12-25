# Nexus — Design system and UI/UX specification

Version 1.0 | Windows desktop | Companion: system.md and prompt.md

## 1. Visual direction

Nexus is an elegant, fast file explorer with an original interface inspired by the supplied reference. Adapt the soft violet accents, near-white canvas, dark ink, restrained shadows, rounded modular surfaces and compact line icons. Do not reproduce the reference's dashboard composition, distinctive curved rail, texts, illustrations or other assets. Avoid cloning Linear, Raycast or Windows Explorer. Preserve the information density and familiar behavior of a mature desktop application.

### Source image audit

The source is 1200 × 900 pixels. Coordinates are approximate visual measurements; colors are sampled from the raster and include compression and lighting effects.

| Reference element | Approximate image coordinates/measurement | Adaptation |
|---|---|---|
| Background | Entire frame, pale gray-lavender with abstract white curves | Neutral app canvas, no decorative wallpaper |
| Main shell | x49–1151, y41–860, 30px corner radius | Full-window native desktop shell; rounded internal regions |
| Navigation | x49–132, y193–660; violet curved strip, 16–20px icons | Original straight collapsible navigation rail with selected violet state |
| Header | x168–1114, y72–103; compact labels/search/theme switch | Persistent tab/title bar, breadcrumb navigation and search |
| Hero | x168–477, y136–289; dark 29–31px heading | Compact Home title with prominent search; no greeting or filler |
| Upper cards | x505–1164, y133–289; 152–155px widths, 20–24px corners | Category and source cards with live counts and icons |
| Middle cards | x153–1114, y327–568; white surfaces, quiet shadows | Recent files and downloads activity on Home |
| Lower cards | x169–1113, y581–825; mixed density and vivid accent | Storage or downloads summary; no promotional panels |
| Main surface | pixel (600,50): RGB(249,251,252) | Near-white canvas |
| Violet | pixel (88,350): RGB(116,111,240); (650,700): RGB(113,108,240) | Restrained violet emphasis |
| Dark button | pixel (1080,90): RGB(14,14,46) | Navy ink |
| Soft accent | pixel (615,280): RGB(243,243,255) | Selected surface |

The image's appeal comes from whitespace, hierarchy, geometry and restrained color. Its tiny low-contrast labels and visual ornament are unsuitable for serious file management. Use the color and surface language, not literal layout duplication.

## 2. Design tokens

Use CSS variables mapped into Tailwind. Sizes are logical CSS pixels; adapt to Windows DPI.

| Token | Light | Dark |
|---|---|---|
| canvas | #F5F6FA | #12131A |
| surface | #FFFFFF | #1A1C25 |
| surface-subtle | #F8F8FC | #20222D |
| rail | #F1F0FA | #181923 |
| text-primary | #18182B | #F0F1F7 |
| text-secondary | #555B70 | #B2B7CB |
| text-muted | #676C80 | #949BB0 |
| border | #E4E5EE | #343746 |
| accent | #6254DC | #A69AFF |
| accent-hover | #5143C8 | #BCB3FF |
| accent-solid | #6254DC | #6254DC |
| accent-solid-text | #FFFFFF | #FFFFFF |
| accent-soft | #EEEBFF | #302950 |
| focus | #6254DC | #B2A8FF |
| success | #177A57 | #70D6A6 |
| warning | #9B5C00 | #F4BE71 |
| danger | #B52F4D | #FF9DAD |
| shadow | rgba(24,24,43,.08) | rgba(0,0,0,.20) |

Validate every real foreground/background pair against WCAG AA. Communicate status with icons and labels, not color alone.

- Font: Segoe UI Variable, Segoe UI, sans-serif; optional locally bundled Inter. Monospace: Cascadia Mono, Consolas.
- Type: 11px micro-labels only, 12px metadata, 13–14px file rows and controls, 16px section heading, 22px page title, 28px Home heading. Line height 1.3–1.5.
- Weight: 400 body, 500 controls, 600 headings and selection.
- Spacing: 4, 8, 12, 16, 20, 24, 32.
- Radius: 6px inputs, 8px compact controls, 12px panels, 16px cards and dialogs.
- Borders: 1 logical px; shadow only on floating layers and Home panels. No shadow per file row.
- Icons: Lucide-style 1.75px stroke, 16/18/20px. File-type glyphs with semantic colors. Use text labels on unfamiliar actions.
- Motion: 100–150ms color/opacity, 150–180ms overlay. No layout entrance animation or per-row animation. Honor reduced motion.

## 3. Desktop shell

Target 1440 × 900, minimum usable 1024 × 640. Test 100/125/150/200% Windows scale, maximized and restored windows.

| Region | Geometry and role |
|---|---|
| Title bar | 44px high; app mark, tabs, new tab, native window controls |
| Left sidebar | 216px expanded; 56px collapsed; resizable 176–296px |
| Navigation toolbar | 52px; back/forward/up, breadcrumb address field, persistent search |
| Command row | 42px; New, copy, paste, rename, delete, sort, view, overflow |
| Main content | flexible; 20px Home gutter, 12px file list gutter |
| Inspector | optional 300px, resizable 256–440px |
| Status bar | 28px; item count, selection, scope, index health and queued operations |
| File row | standard 36px; compact 30px; comfortable 44px |
| Column header | 32px; adjustable, sortable columns |
| Command palette | centered, 640px max width, 90% viewport limit |

    ┌───────────────────────────────────────────────────────────────────┐
    │ ◇ Nexus    [Home] [Projects ×] +                       ─  □  ×    │
    ├───────────────┬───────────────────────────────────────────────────┤
    │ WORKSPACE     │ ← → ↑  This PC › Downloads    Search...  Ctrl K   │
    │ Home          ├───────────────────────────────────────────────────┤
    │ Recent        │ + New  Copy Paste Rename Delete      Sort View ⋯  │
    │ Downloads     ├───────────────────────────────────────────────────┤
    │ Favorites     │ All  PDFs  Documents  Images  Videos  Installers  │
    │               │ ┌─────────────────────────────────┬─────────────┐ │
    │ SMART VIEWS   │ │ Name  Modified   Type    Size   │ Inspector   │ │
    │ PDFs          │ │ Real files, virtualized rows    │ Preview     │ │
    │ Images        │ │                                 │ Details     │ │
    │ Documents     │ │                                 │ Source      │ │
    │ Sources       │ └─────────────────────────────────┴─────────────┘ │
    │ LOCATIONS     │                                                   │
    │ This PC       │                                                   │
    │ Local Disk C: │                                                   │
    │ Settings      │                                                   │
    ├───────────────┴───────────────────────────────────────────────────┤
    │ Items · selected                                   Index status  │
    └───────────────────────────────────────────────────────────────────┘

Prefer native titlebar; custom chrome must retain Windows system menu, snap/maximize behavior where supported, double-click maximize and correct draggable/non-draggable regions. Sidebar scrolls independently. At narrow widths collapse labels, hide Inspector, move secondary commands into overflow. No whole-window horizontal overflow. Save panel width and density per user.

## 4. Screen specifications

### Home

An original modular workspace with a restrained, airy feel.

- Heading “Home”, prominent search with placeholder “PDFs from last week” and Ctrl+K hint.
- Quick Access cards: Downloads, Documents, PDFs, Images, Videos, Favorites. Adaptive 2–4 columns; cards 96–112px high, 16px padding, modest violet icon tile, useful title and optional real count. Show indexing state for partial counts.
- Recent files: max 8 rows with name/time/source if known; View all opens Recent.
- Sources: ChatGPT, WhatsApp, browser, Other, Unknown, only where applicable. Clicking opens a filtered collection.
- Downloads activity: completed actions, pending review and Undo if available.
- Optional storage capacity bars from real mounted volumes; never block Home on scans.
- No ornamental illustrations, fictitious metrics, large greeting or marketing panel.

### Directory browsing

- Display actual folder contents. Back/forward history per tab, Up, breadcrumb, path editing (Ctrl+L), known-path completion.
- Table: file glyph, Name, Date modified, Type, Size. Optional Source, Created, Downloaded, Path. Adjustable widths and sorting, folder-first preference. Use truncation plus tooltip/full name in inspector.
- Detailed, compact and thumbnail/grid views. Virtualize all large collections and lazily request thumbnails outside UI thread.
- Ctrl/Shift multi-select, range selection, Ctrl+A. Selection keyed by entry identity, not row index.
- Double-click or Enter opens file through system default app; folders navigate. Space = Quick Look.
- Right click: Open, Open with, Reveal location, Cut/Copy/Paste, Rename, Delete, Properties; native shell extensions through a tested Windows integration, not unsafe bespoke loading.
- Split-pane: independently navigable, active-pane outline, drag/drop between panels, explicit copy/move preview.
- Keep real directory mode distinct from search, saved query and smart folder modes.

### Search

Ctrl+K opens command/search palette; persistent toolbar search transitions to Search mode. Ctrl+Shift+F focuses global search; Ctrl+F scopes to current folder.

Example: WhatsApp image from 24th December → Source: WhatsApp; Type: Images; Date: 24 Dec [inferred year]; Date field: Downloaded when known, otherwise explicit alternate context. Display parsed chips; all editable/removable. User must see exact interpretation, including year and time field; do not silently substitute missing metadata.

- Default scope = approved indexed locations; label scope and partial coverage.
- Results: name, parent path, source, relevant timestamp, size. Safe highlighted matches and content excerpts as text.
- Relevance, name, modified, size sort. Stable cursor and scroll anchor; cancel stale requests.
- Arrow keys/Enter/Escape in palette. Search suggestions from local history only if enabled.
- Distinguish no results, partial index, content pending, disconnected volume, inaccessible result, search canceled. Offer practical recovery.

### Smart collections

Dynamic filtered views, never physical directories. Same file may appear in several without duplication. Pin, reorder, rename, save/edit filters. Indicate confirmed, inferred or unknown source confidence in inspector.

### Downloads

List grouped by Source or Type; separate queue and persistent audit history. Rule editor: source, extension, size range, destination template, priority, confidence threshold, mode, exclusions and dry-run preview.

- Virtual (default): tag/classify only.
- Review: propose physical destination and ask for confirmation.
- Auto-move: enabled explicitly, completed downloads only, sufficient confidence, safe non-overwriting conflict handling and undo where possible.

Known examples: Downloads/ChatGPT/PDFs/paper.pdf; Downloads/WhatsApp/Images/photo.jpg. Unknown remains Unknown. States: waiting for completion, needs review, organized, skipped, failed. Give reason/retry/undo where safe.

### Quick Look and inspector

Inspector tabs: Preview, Details, Activity. Show exact path with copy, dates, size, category, provenance confidence, tags and genuinely recorded activity. Support images, PDF pages, bounded text/code previews, compatible audio/video; provide Open when unsupported. Use safe, bounded native/isolated handlers; do not execute macros, scripts, HTML or remote content. Large files start with bounded excerpts; do not hydrate cloud placeholders without consent.

### Settings

Appearance (System/Light/Dark, density, accent, rail); Search (roots, exclusions, content opt-in, pause/rebuild, coverage); Downloads (extension, rules); File operations (conflicts, recycle); Privacy (history and index clearing); Shortcuts (conflict checking); About (license, diagnostics, version). Confirm destructive changes. Persist locally.

## 5. Component states and interactions

| Component | Contract |
|---|---|
| Buttons | default/hover/pressed/disabled/loading/focus-visible; tooltip for icon-only buttons |
| Address | breadcrumb and editable path, invalid/inaccessible state, copy |
| Search | cancellable, nonblocking, editable chips, clear, optional history |
| Row | hover, selected, selected-inactive, focus, cut, drag source, drop target, inaccessible |
| Grid | cached image, fallback icon, stable aspect ratio and keyboard navigation |
| Dialog | focus trap, Escape when safe, restore focus, specific action label |
| Toast | short, no blocking; only show Undo when available; persistent detail in Operations |
| Progress | determinate if totals known, indeterminate otherwise, cancel if supported |
| Menu | keyboard navigation, disabled reasons, viewport-aware placement |
| Empty state | clear cause plus actionable recovery; no decorative filler |

Shortcuts: Ctrl+T new tab; Ctrl+W close tab; Ctrl+Tab next tab; Alt+Left/Right history; Alt+Up parent; Ctrl+L address; Ctrl+K palette; Ctrl+Shift+F global search; Ctrl+F folder search; Ctrl+C/X/V clipboard; Ctrl+Z undo; Ctrl+Shift+N folder; F2 rename; F5 refresh; Delete recycle if supported; Shift+Delete explicit permanent confirmation; Alt+Enter properties; Space preview; Escape overlay/cancel safe task. Bindings are configurable with conflict detection.

## 6. Accessibility and UI performance

- Keyboard navigation, visible focus, semantic roles, accessible names, logical tab order, screen-reader selection and operation announcements. Retain focused virtual row.
- WCAG AA contrast; test Windows high contrast, reduced motion, 150/200% DPI, long Unicode and RTL names.
- Minimum hit region 32px, major controls ≥36px. No clipped labels or hidden required information.
- No synchronous disk traversal, preview decoding, content parsing or giant list rendering on UI thread. Cancel stale search; stream meaningful updates in batches.
- Cache thumbnails with memory/disk budgets. Avoid spinner flashes on fast requests, fake delays and decorative motion.
- For multi-item operations, show real counts/byte progress, conflicts and cancellation with partial outcome.

## 7. Visual and functional acceptance

Create isolated component previews with all states, both themes and a screen-reader-friendly mode. Capture actual Windows screenshots at 1440×900 and 1024×640, including 150% DPI, for Home, folder list, search, downloads/rules, settings, and Quick Look. Verify no overlaps/clipping, correct selection, focus, contrast, zero-file states, permission errors, incomplete index and disconnected drives. Test million-entry synthetic search with virtualization and pagination. Every visible interaction must work or explicitly explain why unavailable. No fake files or index status outside labeled demo/test modes.
