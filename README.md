<p align="center">
  <img src="assets/icon.png" alt="Xplor icon" width="96" height="96">
</p>

<h1 align="center">Xplor</h1>

<p align="center">
  A fast, native Windows 11 style file explorer built with Rust and egui.
</p>

<p align="center">
  <a href="https://www.rust-lang.org/"><img alt="Rust" src="https://img.shields.io/badge/Rust-2021-orange?logo=rust&logoColor=white"></a>
  <a href="https://github.com/emilk/egui"><img alt="egui" src="https://img.shields.io/badge/UI-egui%20%2F%20eframe-blue"></a>
  <a href="https://www.microsoft.com/windows/windows-11"><img alt="Windows" src="https://img.shields.io/badge/Platform-Windows%2010%20%2F%2011-0078D6?logo=windows&logoColor=white"></a>
  <a href="https://github.com/harisiwan85/xplor/releases/latest"><img alt="Release" src="https://img.shields.io/github/v/release/harisiwan85/xplor?display_name=tag"></a>
  <a href="LICENSE"><img alt="License" src="https://img.shields.io/badge/License-MIT-green.svg"></a>
</p>

<p align="center">
  <a href="https://github.com/harisiwan85/xplor/releases/latest"><b>⬇️ Download the latest Windows executable</b></a>
</p>

<p align="center">
  <img src="assets/screenshot-light.png" alt="Xplor light mode screenshot" width="100%">
</p>

<p align="center"><sub>Light mode — This PC</sub></p>

<p align="center">
  <img src="assets/screenshot-dark.png" alt="Xplor dark mode screenshot" width="100%">
</p>

<p align="center"><sub>Dark mode — This PC</sub></p>

Xplor looks and behaves like Windows Explorer — tabs, breadcrumb address bar, command bar, sidebar tree, details/list/tile/icon views, preview pane, context menus, Recycle Bin delete — and adds the features Explorer leaves out: a command palette, instant recursive search across folders and drives, a WizTree-style disk analyzer, Quick Look, a fast Gallery, configurable columns and per-folder view memory, background folder sizes, batch rename, SHA-256, undo/redo, drag-out to other apps, and a customizable light/dark theme.

The release binary is a single **~4.8 MB** executable with the icon and DPI-aware manifest embedded. It has no external runtime DLL dependencies.

---

## ✨ Features

### Explorer-style basics

- **Custom borderless window** with Windows 11 style title bar, tabs, window controls, drag and resize edges, DWM rounded corners and dark mode.
- **Tabs** — new tab (`Ctrl+T`), close (`Ctrl+W`), reopen closed (`Ctrl+Shift+T`), switch (`Ctrl+Tab`), middle-click sidebar items to open in a new tab, tab context menu.
- **Navigation** — back/forward/up/refresh, breadcrumb address bar, editable path (`Ctrl+L`), Home, Gallery, Disk Analysis, This PC, known folders, pinned folders, drives.
- **Sidebar tree** — expand drives and folders manually and lazily in place; navigating in the right pane never auto-expands the tree. Persisted expansion, resizable width, and a context menu for opening, pinning, analyzing or revealing.
- **Views** — Details, List (multi-column bands), Tiles, Medium icons, Large icons. Image thumbnails load asynchronously.
- **Details columns** — show/hide any column (Name, Folder, Date created, Date modified, Type, Size), resize by dragging header edges, reorder by dragging headers. Column layout is remembered per folder.
- **Per-folder view memory** — each folder remembers its view mode, sort, visible columns and column widths.
- **Sorting** — natural Windows name order, date modified, date created, type, size, folder; ascending/descending.
- **Selection** — click, Ctrl+click, Shift+click range, Ctrl+A, arrow keys, Home/End/PageUp/PageDown, type-to-select, and rubber-band (marquee) selection by dragging on empty space. Click an already-selected item again after a short pause to rename it in place.
- **File operations** — copy, cut, paste, rename (`F2`), delete to Recycle Bin (`Delete`), permanent delete (`Shift+Delete`), new folder, new text/markdown file, drag-and-drop between folders and onto sidebar targets, dragging files out to other applications (Explorer, editors, browsers, etc. via OLE drag-and-drop), external file drops, clipboard file support.
- **Undo/redo** (`Ctrl+Z` / `Ctrl+Y` / `Ctrl+Shift+Z`) for Xplor operations: rename, move, copy, drag-and-drop, delete to Recycle Bin (restores the original items), and new folder/file creation. Toolbar buttons and background context menu entries reflect what can be undone or redone.
- **Context menus** — right-clicking files and folders opens Xplor's own fast context menu (Open, Open with, Cut/Copy/Paste, Rename, Delete, Copy path, Copy SHA-256, Properties, etc.); the full native Windows shell context menu is one click away at the bottom via **Windows context menu**.
- **Preview pane** — image thumbnails, text/code preview, file metadata, folder info, SHA-256, Open and Reveal buttons.
- **Tabbed Properties dialog** in Xplor style — General, Details, Security (owner and inherited permissions summary) and Hash (SHA-256 with copy).
- **Light and dark themes** with customizable accent color and background tint (presets, RGB sliders or hex), plus click behavior settings.
- **Status bar** with item counts, selection size, folder-size progress, search progress and view toggles.

### Extras beyond Windows Explorer

- **Command palette** (`Ctrl+K` or `Ctrl+P`) — fuzzy-search every command and the current folder's files; arrow keys + Enter.
- **Instant recursive search** (`Ctrl+F`) — searches the current folder tree, This PC (all drives), Home, Gallery or Disk Analysis scope in the background with a parallel worker pool, live progress and results rendered in the current view. No depth limit; supports filters in the query: `ext:pdf`, `kind:image`, `size:>10mb`, `size:<1kb`, etc.
- **Disk Analysis** — a WizTree-style three-panel page: a folder tree with size and percent columns on the left, a colorful squarified treemap (or contents list) in the center with drill-down and hover details, and a right panel with **By Extension**, a **File Types** donut chart, hints and a **Show Large Files** view. Includes drive chips, scan progress, elapsed time, file/folder counts and cancel/rescan controls in the bottom status bar. The scanner uses `NtQueryDirectoryFile` with a 4 MB thread-local buffer and a parallel worker pool (up to 16 threads) to enumerate directories without per-file metadata calls.
- **Quick Look** (`Space`) — preview the selected image, text/code file or icon in a large overlay without opening it; includes Open, Reveal and Close actions.
- **Gallery** — fast virtualized thumbnail grid for your Pictures folder with async thumbnails, selection, context menu, search and a single-click vs double-click open setting.
- **Batch rename** — rename many items with `{name}`, `{ext}`, `{n}`, `{nn}` placeholders and a live before/after preview.
- **SHA-256** — compute and copy a file's SHA-256 from Properties, the preview pane, the context menu or the palette.
- **Filter chips** — filter by type (folders, documents, images, videos, audio, archives, code, apps), large files (>100 MB) or modified this week; active filters appear as removable chips.
- **Open terminal / VS Code / Windows Explorer here** from the More menu, context menu or palette.
- **Pin folders** to Quick access; unpin known folders.
- **Recent files** on Home, with Clear.
- **Copy path / Copy as path / Send via email** share menu.
- **Keyboard shortcuts reference** (`F1`) and About dialog.

---

## ⌨️ Keyboard shortcuts

| Shortcut | Action |
| --- | --- |
| `Ctrl+T` | New tab |
| `Ctrl+W` | Close tab |
| `Ctrl+Shift+T` | Reopen closed tab |
| `Ctrl+Tab` | Next tab |
| `Ctrl+L` | Focus address bar |
| `Ctrl+F` / `Ctrl+E` | Search current folder |
| `Ctrl+K` / `Ctrl+P` | Command palette |
| `Ctrl+,` | Settings |
| `Space` | Quick Look at the selected file |
| `Ctrl+Shift+N` | New folder |
| `Ctrl+A` | Select all |
| `Ctrl+C` / `Ctrl+X` / `Ctrl+V` | Copy / cut / paste |
| `Ctrl+Z` | Undo the last Xplor operation |
| `Ctrl+Y` / `Ctrl+Shift+Z` | Redo the last undone operation |
| `Ctrl+H` | Toggle hidden files |
| `Ctrl+Shift+R` / `F5` | Refresh |
| `Alt+Left` / `Alt+Right` / `Alt+Up` | Back / forward / up |
| `Alt+P` | Toggle preview pane |
| `Alt+Enter` | Properties |
| `F1` | Keyboard shortcuts |
| `F2` | Rename selection |
| `Delete` / `Shift+Delete` | Recycle Bin / permanent delete |
| `Enter` | Open selection |
| `Backspace` | Back |
| `Esc` | Clear selection or search |
| Arrows / `Home` / `End` / `PageUp` / `PageDown` | Move selection |
| Type a name | Jump to matching item |

---

## 🚀 Build

### Requirements

- Rust (stable). `rust-toolchain.toml` pins `stable-x86_64-pc-windows-gnu`.
- Windows 10/11 x64.

The GNU target needs `dlltool` and `as` to generate import libraries for `raw-dylib` dependencies. They are vendored in `tools/binutils/` (GNU binutils 2.47 from MSYS2, GPL-3.0-or-later, with their runtime DLLs; used only at build time).

### One command

```powershell
.\build.ps1
```

This prepends `tools\binutils` to `PATH` and runs `cargo build --release`. The result is `target\release\xplor.exe`.

For a debug build:

```powershell
.\build.ps1 -DebugBuild
```

### Manual build

```powershell
$env:PATH = "$PWD\tools\binutils;$env:PATH"
cargo build --release
```

If you already have `dlltool` and `as` on your `PATH` (for example from MSYS2 or a MinGW-w64 toolchain), plain `cargo build --release` works too.

The icon and manifest are compiled into `assets/xplor.res.o` and linked by `build.rs`. To regenerate the resource object after editing `assets/xplor.rc`, `assets/xplor.manifest` or `assets/icon.ico`, run `windres` from `assets/`:

```powershell
windres -i xplor.rc -o xplor.res.o -O coff
```

---

## ▶️ Run

```powershell
.\target\release\xplor.exe
.\target\release\xplor.exe "E:\some\folder"
.\target\release\xplor.exe "E:\some\folder\file.txt"
```

With a folder argument Xplor opens that folder; with a file argument it opens the parent folder and selects the file.

Settings are stored in `%APPDATA%\Xplor\config.txt`.

---

## ⚡ Performance

Measured on the development machine (Windows 11, release build, 1280x800 window):

- Time from process start to window creation: **~0.1 s** (release build)
- Working set after startup: **~100–110 MB** (private memory **~60 MB**)
- Disk Analysis scan: **~2.1 million files / 384k folders on `C:\` in ~12 s** (NVMe SSD, release build)

The app loads the system Segoe UI Semilight / Segoe UI / Segoe UI Variable / Segoe UI Semibold / Segoe Fluent Icons / Consolas fonts directly from `C:\Windows\Fonts` so text and icons match Windows 11 without bundling font files. Segoe UI Semilight is used as the primary UI font (with Segoe UI regular and Segoe UI Variable as fallbacks) for a lighter, less bold appearance; Segoe UI Semibold is reserved for headings and emphasis.

---

## 🗂️ Project layout

| Path | Description |
| --- | --- |
| `src/main.rs` | eframe entry point, font setup, window options |
| `src/app.rs` | Application state, tabs, navigation, selection, file operations, undo/redo, search, palette, dialogs, shortcuts, background polling |
| `src/fs.rs` | Filesystem layer: drives, known folders, directory listing, natural sort, copy/move/paste, Recycle Bin delete/restore, shell open, clipboard, OLE drag-out, parallel search, folder sizes, SHA-256, recent files, async gallery, text preview, config, per-folder views |
| `src/analysis.rs` | Disk usage scanner and treemap data model |
| `src/icons.rs` | Shell icon extraction (16/32/48/64 px) and asynchronous image thumbnail worker pool |
| `src/theme.rs` | Light/dark color palettes and egui style |
| `src/win.rs` | GDI+ lifetime guard, HICON → RGBA conversion, DWM rounded corners/dark mode |
| `src/ui/mod.rs` | UI orchestration, shared painting helpers, resize edges, drag overlay |
| `src/ui/chrome.rs` | Title bar/tabs, navigation row, address bar, search box, command bar, filter chips, status bar |
| `src/ui/sidebar.rs` | Navigation pane |
| `src/ui/content.rs` | Details/List/Tiles/Icon views, Home, This PC, Gallery, empty states, rename overlay, column resize/reorder, rubber-band selection |
| `src/ui/analysis.rs` | Disk Analysis page: treemap, lists, progress and selection bar |
| `src/ui/preview.rs` | Preview pane |
| `src/ui/overlay.rs` | Menus, command palette, dialogs (Settings, Columns, Quick Look, Properties, etc.), toast |
| `assets/` | App icon, manifest, resource script, compiled resource object and screenshot |
| `tools/binutils/` | Vendored `dlltool.exe`/`as.exe` and runtime DLLs for the GNU target |

---

## 📝 Notes and limitations

- Xplor does not currently watch folders for external changes; press `F5` or use Refresh after files change outside the app.
- Search is capped at 50,000 results per query and runs on demand; it does not use the Windows Search index.
- Disk Analysis scans on demand and keeps the result until you rescan or analyze another path.
- Gallery scans the Pictures folder (including subfolders) and loads thumbnails asynchronously.
- "Open with" uses the Windows "Open with" dialog; "Send via email" opens a `mailto:` link.
- Archive extraction and elevation are not implemented. The native Windows shell context menu is available from the **Windows context menu** item in Xplor's own item menu.
- The UI is English, matching the system locale on the development machine.

---

## 🙏 Acknowledgements

- [egui](https://github.com/emilk/egui) / [eframe](https://github.com/emilk/eframe) — immediate-mode GUI framework.

---

## 📄 License

[MIT](LICENSE)
