# Changelog

All notable changes to Gallery for Windows. Format follows [Keep a Changelog](https://keepachangelog.com/).

## [3.3.1] - 2026-11-25

Everything since 3.0.0 (the intermediate 3.1.x to 3.3.0 builds were never published separately, so they are combined here).

### Added
- **Drives** section in the sidebar: every drive with its free space. Click one to find all the photos on it; right-click to remove it again. System, program and app folders and tiny icons are skipped, OneDrive folders are included.
- **Grid, List and Folders views.** List shows name, date, size, dimensions and folder, and sorts by any column (click again to flip). Folders shows a drive or folder as folder tiles; open one for its subfolders and photos. The choice and sort order are remembered (Settings, Browsing).
- **Duplicates** (under Utilities): finds identical copies across the library and drives on a low-priority background thread, only while the view is open. **Select Extra Copies** and **Clean Up...** keep one of each set and move the rest to the **Recycle Bin only** after a confirmation that previews every Keep/Remove. Favourites and photos in albums are never removed.
- **Back and forward** navigation pill through folders, views, layouts and periods (`Backspace`, `Alt+Left`/`Alt+Right`, mouse back/forward buttons).
- **Customizable toolbar:** right-click the toolbar, choose *Customize Toolbar*, drag buttons to reorder, group into pills or hide them. Reset restores the default.
- **More keyboard shortcuts:** `Ctrl+1/2/3` switch Grid/List/Folders, `1`-`4` pick Years/Months/Days/All, `Ctrl+B` toggles the sidebar, `Ctrl+R` refreshes. Settings has a Shortcuts list and buttons show their shortcut on hover.
- **Albums** are always visible in the sidebar (`+` to create, right-click to rename or delete, remove photos from an album without deleting them). **Favourites** get a heart button in List view and a count in the sidebar.
- **Collapsible, scrollable sidebar:** click a section title to fold it; Gallery remembers which ones are closed.
- **SVG and SVGZ** images show in the grid and open in the viewer, drawn sharp at any size by a small built-in renderer.
- **More file types:** Mac icons (.icns), Windows cursors, TGA, QOI, PNM, HDR and Photoshop (.psd), plus JPEG 2000, JPEG XR, DDS and camera RAW from Fujifilm, Olympus, Panasonic, Pentax and Samsung (RAW needs the matching Windows codec, which Gallery uses when present). Gallery is registered in **Open with** for the new types.

### Changed
- Binary is about 2.5 MB (3.0.0: ~1 MB) because of the SVG renderer and extra image decoders.
- The What's New sheet lists the current update.
## [3.0.0] - Native Rust rewrite

Gallery was rewritten from scratch in **Rust** (plain Win32 window, Direct2D and DirectWrite for drawing, WIC and the Windows thumbnail cache for images). The app is about **1 MB** instead of 140-230 MB, opens in about **0.15 s**, uses much less memory and no CPU while idle. Folders, favourites, albums, hidden photos and settings from earlier versions are imported on first run.

### Performance
- Starts in about 0.15 s. Thumbnails come from the same Windows thumbnail cache Explorer uses, backed by a small on-disk library index, so even big libraries fill the screen in about a second.
- The installed app is a single ~1 MB exe (v2: ~140 MB, v1 Electron: ~230 MB). No .NET or browser runtime.
- Lower memory use, and Gallery frees off-screen thumbnails a few seconds after you stop using it (*Free memory when idle*).
- No CPU use while idle: nothing redraws or polls when you are not interacting.
- Hardware acceleration toggle (takes effect after a restart) with a software-renderer fallback.

### Added
- **About page** with credits (@gadgetcue on Instagram, YouTube and Telegram) and a UPI donation card.
- **Welcome tour** for first-time users, and a full-height **What's New** sheet shown once after an update.
- **Two-pane Settings** (Appearance, Library, Browsing, Viewer, Performance, About), opened from the gear icon or with `Ctrl+,`.
  - Appearance: *Match system*, **Light** and **12 dark styles** (Dark, Midnight, Graphite, OLED Black, Mocha, Forest, Aubergine, Arctic Night, Ocean, Crimson, Slate, Espresso), **16 accent colours** and **Text size**.
  - Library: show sidebar, add folders, look for new photos, rebuild the library index, reset settings, thumbnail size.
  - Viewer and browsing: ask before moving to the Recycle Bin, filmstrip, slideshow speed, open photos with Gallery.
  - Performance: hardware acceleration and free memory when idle.
- **Settings** and **About Gallery** are pinned at the bottom of the sidebar.
- **Animations** when opening a photo and when stepping between photos.
- **Smooth, draggable scrolling** with inertia.
- **Photo editor** rebuilt: Adjust (exposure, brightness, highlights, shadows, contrast, black point, saturation, vibrance, warmth, tint, black and white, sharpen), Filters, Crop, rotate, flip and straighten. Edits are saved as a copy.
- **Right-click menu** with share (Windows share sheet), copy image, copy path, set as desktop background, add to album, hide and more.
- Installer options: `--user` (per-user install, no administrator rights), `--uninstall` and `--silent`. v3 replaces an installed v2 in place.

### Changed
- New look: macOS-style gear icon, a pill-style toolbar placed below a separate title strip, rounded thumbnails.
- The installer is now the app itself (a single exe) instead of a separate NSIS package.
- Settings are stored in `%APPDATA%\GalleryNative\settings.json` and the library index in `%LOCALAPPDATA%\GalleryNative` (v2 used `GalleryWpf`; it is imported automatically).
- Repository layout: the current app lives in `app/`, the WPF version moved to `legacy-wpf/`.

### Safer delete
- Deleting more than one photo asks for confirmation.
- A photo is never deleted permanently just because the Recycle Bin could not take it. Permanent delete is a separate action (`Shift+Delete`) that always asks.

### Removed
- The Electron and WPF code is no longer built. It stays in `legacy-electron/` and `legacy-wpf/` for reference.

## [2.0.0] - WPF rewrite

Gallery was rewritten from Electron to native **WPF on .NET 8** (now kept in [`legacy-wpf/`](legacy-wpf)). It is a single self-contained `Gallery.exe`, starts faster and uses much less memory than the Electron build.

### Added
- Native WPF app that reproduces the Electron UI (Inter font, rounded grid, light/dark/system theme).
- Library views: **Years, Months, Days, All Photos**, plus Favorites, Recents, Screenshots, Animated, Albums (one per library folder) and Hidden.
- Lightbox with arrow-key navigation, filmstrip, zoom (`+` / `-` / `0`), slideshow, info panel and Show in Explorer.
- **Rotation** in the lightbox (`R` clockwise, `Shift+R` counter-clockwise). The rotation is remembered per photo and the original file is not modified.
- Built-in **editor** (Adjust, Filters, Crop). Saving writes a new copy named `name (edited)`; the original is never changed.
- **Delete** moves photos to the **Recycle Bin** (`Delete`). **`Shift+Delete`** deletes permanently after a confirmation. Both work on a multi-selection, and the Recycle Bin move suppresses Windows' admin prompts.
- Multi-select with click, `Ctrl`, `Shift` and `Ctrl+A`; search with `Ctrl+F`.
- Opens HEIC/HEIF and TIFF through the Windows imaging codecs when the codec is installed.
- NSIS installer that registers Gallery machine-wide so it appears in Windows 11's **Open with** list for all common image types, adds Start Menu and Desktop shortcuts, and removes the old Electron build if it is installed.
- Single-instance behaviour: opening another image from Explorer reuses the running window.

### Changed
- **Memory and speed:** software rendering by default (avoids the GPU process and keeps RAM low), a persistent on-disk thumbnail cache (`%LOCALAPPDATA%\GalleryWpf\thumbs`) so folders open fast after the first scan, and no bundled Chromium. The installed footprint is a single ~140 MB self-contained exe (installer ~44 MB) instead of an Electron runtime.
- Settings are stored in `%APPDATA%\GalleryWpf\settings.json`, and existing settings from the Electron version are imported automatically on first run.

### Removed
- RAW format support (not planned).

## [1.0.0] - Electron version (legacy)

The original Electron app, now kept in [`legacy-electron/`](legacy-electron).

### Features
- Responsive photo grid with rounded corners, lazy loading and staggered fade-in.
- Lightbox viewer with arrow-key navigation, click-to-zoom, favourites and Show in Explorer.
- Light / Dark / Auto theme, favourites, recents, per-folder views, search, sorting and a thumbnail size slider.
- Library folders, favourites and theme remembered between launches.
- electron-builder NSIS installer and portable build.

### Fixed during 1.x
- Window mispainted when maximized (software compositing combined with an acrylic/mica backdrop). Fixed by using a solid sidebar.
- Window not coming to the foreground on launch or when opening a second image.
- Grid not filling the window width after maximize/restore; columns now follow the window width.
- Lower RAM use through in-process GPU and software compositing flags, a thumbnail cache, and clearing the Chromium cache after scrolling, the lightbox and the editor.
