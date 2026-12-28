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

Revised 2026-12-26 for the premium desktop redesign. `apps/desktop/src/tokens/tokens.css` is the source of truth, and a test checks its contrast against WCAG AA in both themes. Sizes are logical CSS pixels; check them at 125% Windows scaling, a common laptop setting, before changing them.

The window has three layers. The title bar and sidebar form one quiet **frame**. Content is a brighter **surface** set into it. Menus are **raised** above both. Neutral grays separate the layers; violet is reserved for the brand mark, selection, focus, the current place and primary buttons.

| Token | Light | Dark | Use |
|---|---|---|---|
| frame | #EBEBF0 | #141417 | Title bar and sidebar |
| surface | #FFFFFF | #1E1E22 | Content |
| raised | #FFFFFF | #29292F | Menus and notices |
| field | #F3F3F6 | #28282E | Text fields |
| hover | #F3F3F6 | #28282D | Hover on content |
| hover-frame | #DFDFE6 | #25252A | Hover and current place on the frame |
| pressed | #E6E6EC | #323238 | Pressed, open or highlighted |
| selected | #E5E1FD | #37325F | Selection while the list has focus |
| selected-inactive | #EBEBEF | #2E2E35 | Selection without focus |
| border | #E4E4E9 | #2D2D33 | Dividers |
| border-strong | #CDCDD6 | #43434C | Menu edges, meters, scrollbars |
| text-primary | #1B1B20 | #EDEDF1 | Names and headings |
| text-secondary | #55555F | #B3B3BD | Metadata and icons |
| text-muted | #666671 | #9696A2 | Labels and hints |
| accent | #5B4DD6 | #ACA1FF | Brand mark, current place, check marks |
| accent-solid | #6254DC | #6254DC | Primary button |
| accent-solid-hover | #5143C8 | #7062E4 | Primary button hover |
| accent-solid-text | #FFFFFF | #FFFFFF | Text on solid colors |
| focus | #6254DC | #ACA1FF | Focus ring |
| warning | #935600 | #F0B866 | Notices |
| danger | #B52F4D | #FF9DAD | Nearly full drives |
| danger-solid | #C42B1C | #C42B1C | Close button hover |

File-type colors (`--file-*`) appear only in file glyphs. The Type column always repeats the same information in words.

- Font: Segoe UI Variable in its Small, Text and Display cuts, falling back to Segoe UI.
- Type: 12px metadata with tabular figures, 13px rows and controls, 14px message titles, 22px Home heading. Weight 400, and 600 for headings and the current item.
- Radius: 4px rows, 6px controls, 10px menus and the content surface.
- Borders: 1px. Only menus have a shadow.
- Icons: Lucide at 1.75px stroke for actions; solid colored glyphs from `FileIcon` for files.
- Motion: none on rows or navigation. State changes are immediate.

## 3. Desktop shell

Target 1440 × 900, minimum usable 1024 × 640. Test 100/125/150/200% Windows scale, maximized and restored windows.

| Region | Geometry and role |
|---|---|
| Title bar | 40px high; app mark, tabs, new tab, window controls. Drawn by Nexus; dragging, double-click maximize, the Windows system menu (right-click or Alt+Space) and resizing are kept |
| Left sidebar | 200px expanded; 48px collapsed; resizable 160–296px |
| Toolbar | 44px; sidebar toggle, back/forward/up, breadcrumb, folder filter, refresh, view options |
| File commands | New folder, cut, copy, paste, rename and delete in the toolbar, hidden below 960px, and always in the context menu; no separate row |
| Main content | flexible; 20px Home gutter, 12px file list gutter |
| Inspector | optional 300px, resizable 256–440px |
| Status bar | 26px, hidden on Home; item count, selection, scope and index health. Running operations and results appear in a bar above it |
| File row | standard 30px; compact 26px; comfortable 38px |
| Column header | 30px; adjustable, sortable columns. Spare width stays at the end so columns remain close together |
| Search field | in the toolbar, in place of the path |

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
- Quick access as a compact grid of borderless rows: icon, name and path. Not cards. Counts appear only once they are real; show indexing state for partial counts.
- Recent files answer “where is what I just worked on?”: only documents, pictures, media, archives and installers, never what programs write for themselves, and few from the same folder.
- Recent files: max 8 rows with name/time/source if known; View all opens Recent.
- Sources: ChatGPT, WhatsApp, browser, Other, Unknown, only where applicable. Clicking opens a filtered collection.
- Downloads activity: completed actions, pending review and Undo if available.
- Optional storage capacity bars from real mounted volumes; never block Home on scans.
- System: two rows at the end, processor and memory. The value of the computer comes first, with a graph of the last minute on a fixed scale from 0 to 100%; the part of Nexus is secondary. “Measuring…” until there is a real value. Nothing is measured while Home is not visible. Not a monitoring page.
- No ornamental illustrations, fictitious metrics, large greeting or marketing panel.

### Directory browsing

- Display actual folder contents. Back/forward history per tab, Up, breadcrumb, path editing (Ctrl+L), known-path completion.
- Table: file glyph, Name, Date modified, Type, Size. Optional Source, Created, Downloaded, Path. Adjustable widths and sorting, folder-first preference. Use truncation plus tooltip/full name in inspector.
- Five views, remembered for each folder: Details, and small, medium, large and extra large icons with images of 16, 64, 112 and 208px. One toolbar button shows and changes the view; Ctrl+Shift+1 to 5 do the same. Icon views have no column header, so sorting is in the View menu.
- Images and videos show a picture from medium icons up, whole and in its own proportions, on a tile of fixed size so that nothing shifts. The file glyph stays until there is one. Videos have a small play mark with their length.
- Virtualize all large collections and lazily request thumbnails outside UI thread.
- Ctrl/Shift multi-select, range selection, Ctrl+A. Selection keyed by entry identity, not row index.
- Double-click or Enter opens file through system default app; folders navigate. Space = Quick Look.
- Right click: Open, Open with, Reveal location, Cut/Copy/Paste, Rename, Delete, Properties; native shell extensions through a tested Windows integration, not unsafe bespoke loading.
- Split view (Ctrl+\): two sides in one tab, each with its own path and history. An accent line marks the active one; F6 goes to the other. While files are dragged, a card next to the pointer names them and says “Move to …”, “Copy to …” or “Drop on a folder”. The dragged items fade, the target is outlined and filled, and it lights up briefly when it takes the files. Files held over a tab open it.
- Keep real directory mode distinct from search, saved query and smart folder modes.

### Search

Ctrl+K and Ctrl+Shift+F open Search in the current tab, with the field in place of the path. There is no separate palette: one place shows the text, its chips and the results. Ctrl+F filters the current folder.

Example: WhatsApp image from 24th December → Source: WhatsApp; Type: Images; Date: 24 Dec [inferred year]; Date field: Downloaded when known, otherwise explicit alternate context. Display parsed chips; all editable/removable. User must see exact interpretation, including year and time field; do not silently substitute missing metadata.

- Default scope = approved indexed locations; label scope and partial coverage.
- Results: name with its matches in bold, folder (its last part stays visible), source, relevant timestamp, size. Safe highlighted matches and content excerpts as text.
- A line above the results says how many tool files are hidden, with a Show button. It adds words to the search text, which appear as a chip.
- Relevance, name, modified, size sort. Stable cursor and scroll anchor; cancel stale requests.
- Down moves from the field to the results; Enter opens the selected one. Search suggestions from local history only if enabled.
- A result that was found by its text comes after all matching names and shows the passage after its name, starting just before the match.
- Distinguish no results, partial index, content pending, disconnected volume, inaccessible result, search canceled. Offer practical recovery.

### Pinned folders

Folders the user pins stand in a Pinned group of the sidebar, before Collections, Folders and Drives. The group is absent while empty. Pin and unpin from the menu of a folder; open in a new tab, reorder and unpin from the menu of the pin. The tooltip has the full path, and files can be dropped on a pin. A pin is only a path: unpinning never touches the folder.

### Smart collections

Dynamic filtered views, never physical directories. Same file may appear in several without duplication. Pin, reorder, rename, save/edit filters. Indicate confirmed, inferred or unknown source confidence in inspector.

### Storage and duplicates

Storage lists the folders and files that take up the most, largest first, with a bar for their share. A folder opens its own contents. Duplicates starts only when the user asks, shows progress and can be stopped. It covers only PDFs, documents, images and videos outside of tool folders, never code or program files. Copies of one file stand together, and "Select extra copies" leaves one of each. Selecting every copy of a file is possible, but removing them needs a clear confirmation.

### Downloads

The view is called Sources, because Downloads is the folder. It lists every followed file, newest first, with its source as a column. The eight most common sources, the chosen one and Unknown are buttons above the list; the rest are in a menu. An inferred source reads "Likely ChatGPT"; one the browser reported has a check mark, with the reason in a tooltip. A single line above the list, and a count in the sidebar, say when suggestions wait for review. Rules read as sentences, and their editor shows which files would match and where they would go before anything is saved.

- Without a rule, files are only listed by source and never moved.
- Review: propose physical destination and ask for confirmation.
- Auto-move: enabled explicitly, completed downloads only, sufficient confidence, safe non-overwriting conflict handling and undo where possible.

Known examples: Downloads/ChatGPT/PDFs/paper.pdf; Downloads/WhatsApp/Images/photo.jpg. Unknown remains Unknown. States: waiting for completion, needs review, organized, skipped, failed. Give reason/retry/undo where safe.

### Quick Look and inspector

Quick Look is a dialog over the list, opened with Space or from the menu. Up and Down move the selection behind it, Enter opens the file, and Space or Esc closes it and returns to the list. Text files use a monospaced font; PDF pages appear on white paper in both themes, as wide as printed at most; documents without a layout use the interface font and say so. Page Down, Page Up, Home and End scroll. A file without a preview gets its icon and the reason. Files stored online are never downloaded for it.

Inspector tabs: Preview, Details, Activity. Show exact path with copy, dates, size, category, provenance confidence, tags and genuinely recorded activity. Support images, PDF pages, bounded text/code previews, compatible audio/video; provide Open when unsupported. Use safe, bounded native/isolated handlers; do not execute macros, scripts, HTML or remote content. Large files start with bounded excerpts; do not hydrate cloud placeholders without consent.

### Settings

A dialog, opened from the sidebar or with Ctrl+,. It has the theme and the switch **Use Nexus to open folders** today; each switch says what it changes and how to go back. Planned: Appearance (System/Light/Dark, density, accent, rail); Search (roots, exclusions, content opt-in, pause/rebuild, coverage); Downloads (extension, rules); File operations (conflicts, recycle); Privacy (history and index clearing); Shortcuts (conflict checking); About (license, diagnostics, version). Confirm destructive changes. Persist locally.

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

Shortcuts: Ctrl+T new tab; Ctrl+W close tab; Ctrl+Tab next tab; Alt+Left/Right history; Alt+Up parent; Ctrl+L address; Ctrl+K or Ctrl+Shift+F search; Ctrl+F folder search; Ctrl+C/X/V clipboard; Ctrl+Z undo; Ctrl+Shift+N folder; F2 rename; F5 refresh; Delete recycle if supported; Shift+Delete explicit permanent confirmation; Alt+Enter properties; Space preview; Escape overlay/cancel safe task. Bindings are configurable with conflict detection.

## 6. Accessibility and UI performance

- Keyboard navigation, visible focus, semantic roles, accessible names, logical tab order, screen-reader selection and operation announcements. Retain focused virtual row.
- WCAG AA contrast; test Windows high contrast, reduced motion, 150/200% DPI, long Unicode and RTL names.
- Minimum hit region 28px for controls and 26px for rows; the comfortable row height offers more. No clipped labels or hidden required information.
- No synchronous disk traversal, preview decoding, content parsing or giant list rendering on UI thread. Cancel stale search; stream meaningful updates in batches.
- Cache thumbnails with memory/disk budgets. Avoid spinner flashes on fast requests, fake delays and decorative motion.
- For multi-item operations, show real counts/byte progress, conflicts and cancellation with partial outcome.

## 7. Visual and functional acceptance

Create isolated component previews with all states, both themes and a screen-reader-friendly mode. Capture actual Windows screenshots at 1440×900 and 1024×640, including 150% DPI, for Home, folder list, search, downloads/rules, settings, and Quick Look. Verify no overlaps/clipping, correct selection, focus, contrast, zero-file states, permission errors, incomplete index and disconnected drives. Test million-entry synthetic search with virtualization and pagination. Every visible interaction must work or explicitly explain why unavailable. No fake files or index status outside labeled demo/test modes.
