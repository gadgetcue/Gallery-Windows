# Changelog

All notable changes to Gallery for Windows. Format follows [Keep a Changelog](https://keepachangelog.com/).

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
