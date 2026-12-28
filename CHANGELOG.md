# Changelog

## Unreleased

### Added

- Pin folders to the sidebar: right-click a folder, or the empty space in it, and choose **Pin to sidebar**. Pinned folders can be reordered and take dropped files

## 0.3.0 - 2026-12-27

### Added

- **Use Nexus to open folders** in the new Settings: folders you double-click on the desktop, and those most programs open, appear in Nexus. It is off until you turn it on, and turning it off or removing Nexus brings File Explorer back. Win+E works on older versions of Windows only; recent versions of Windows 11 keep it for File Explorer
- Settings, with the theme, in the sidebar or with Ctrl+,
- Quick Look shows the pages of PDF documents, also of scanned ones, instead of their text
- Quick Look shows TIFF, HEIC and camera images, and a picture of videos
- Dragging shows what you drag and what letting go does: a card at the pointer says “Move to Photos” or “Copy to Photos”, the dragged items fade and the target folder is marked
- Tabs open when files are held over them
- A Quick Look button in the toolbar; Page Down, Page Up, Home and End scroll in it

### Changed

- Starting Nexus again shows the window that is already open

## 0.2.0 - 2026-12-27

### Added

- Five views for files: details, and small, medium, large and extra large icons. Nexus remembers the view of each folder
- Pictures of images and videos in the icon views, and the length of videos
- Processor and memory use on Home, of the computer and of Nexus

### Changed

- Searches without a name, such as `images from last week`, leave out tool files and say how many: names that start with a dot, and what is in folders such as `Program Files` and `node_modules`. **Show**, or the words `including tool files`, lists them. Searches with a name list them after your own files
- **Recently changed** on Home lists only documents, pictures, videos, music, archives and installers, and few from the same folder. `my files` finds the same in a search
- Duplicates compares only PDFs, documents, images and videos, and leaves out tool files. Code and libraries, which projects each need their own copy of, are no longer listed

### Fixed

- Scrolling through pictures takes much less memory, and pictures that were made before appear sooner
- Searches without a name, such as `last 7 days`, listed files like `.cargo-ok` before all others. The newest files come first now

## 0.1.0 - 2026-12-26

The first release.

### Added

- Browse local folders and drives, sort them, and open files in their default app
- Home with Windows folders and drive capacity
- Back, forward, up, breadcrumbs and an editable path
- Light, dark and system themes, three row heights and a collapsible, resizable sidebar
- Tabs, a filter for the current folder, resizable columns and context menus
- Select several items with Ctrl, Shift and Ctrl+A
- Copy, move, rename, delete and create folders, with progress, stop and undo
- A clipboard shared with Explorer and other programs
- A choice to keep both, replace or skip when a name is taken; replaced items go to the Recycle Bin
- Activity, a private history of file changes that survives restarts and reports interrupted ones

- Search names, types, sizes, dates and places in the folders you choose, with filters you can edit, similar spellings when nothing matches, and live results
- Collections in the sidebar: searches you keep
- Search in the text of documents, off until you turn it on
- Quick Look for text, documents and images with Space
- Sources: see which app or site your downloads came from and how sure that is, correct it, and search with `from ChatGPT`. Off until you turn it on
- Rules that suggest a folder for downloads, or move them by themselves once your browser reports them as complete
- An extension for Chrome and Edge that reports finished downloads to Nexus on the same computer
- Two folders side by side in one tab
- Drag and drop between folders, both sides, Explorer and other programs
- Recently changed files and sources on Home
- Storage: what takes up space in your searchable places
- Duplicates: files with the same content, with a choice of which copies go to the Recycle Bin
- Properties, Open with and Show in Explorer
- About Nexus, with all shortcuts and details for a problem report that contain no names of your files
- Support for the contrast themes of Windows
- An installer that needs no administrator rights

### Changed

- Space opens Quick Look; Ctrl+Space selects single items
- Starting is faster with many searchable files: on NTFS drives only folders that changed are read again
- Open folders on fixed drives follow changes by other programs
- Refreshing keeps your place and selection
- Redesigned the interface: one title bar with tabs, a single toolbar, layered neutral surfaces, colored file icons and a new logo
- The window now opens at a size that fits laptop screens at 125% scaling

### Not yet available

- The browser extension in the Chrome and Edge stores; it has to be loaded by hand. Firefox
- The layout of PDF and Office documents in Quick Look, which shows their text; audio, video and text in scanned pages
- Merging folders
- The inspector and thumbnails
- A signed installer and automatic updates

See [known issues](docs/known-issues.md) for all limits.
