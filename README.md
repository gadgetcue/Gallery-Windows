# Gallery for Windows

A fast, tiny, native photo gallery and viewer for Windows 10 and 11, written in **Rust**. It looks and feels like a modern photo app, but it is local only: it starts in a fraction of a second, uses very little memory, uses no CPU while idle, and never uploads or changes your pictures.

<p align="center"><img src="docs/screenshots/00-hero-macbook.png" alt="Gallery on a laptop, light theme" width="820"></p>

## Why v3

Gallery was rewritten from scratch in Rust (Win32 + Direct2D, no browser or .NET runtime). On the author's PC:

| | v1 (Electron) | v2 (WPF) | **v3 (Rust)** |
| --- | --- | --- | --- |
| Installed app size | ~230 MB | ~140 MB | **~2.5 MB** (3.0.0: ~1 MB, before SVG and extra formats) |
| Time to first photos | slow | ~1 s | **~0.15 s** |
| Idle CPU | low | low | **none** |

## Features

- **Library views:** Years, Months, Days and All Photos, plus Favorites, Recents, Screenshots, Animated, one entry per library folder, Albums and Hidden. Switch between **Grid, List and Folders** layouts; List sorts by name, date, size, dimensions or folder.
- **Drives in the sidebar** with free space; click one to find every photo on it (system and program folders are skipped).
- **Duplicates:** finds identical copies across your library and drives. *Clean Up* keeps one of each and moves the rest to the Recycle Bin only, after a preview and confirmation. Favourites and album photos are never removed.
- **Navigation:** back/forward pill, collapsible sidebar sections and a customizable toolbar (right-click it).
- **Fast thumbnails:** uses the same Windows thumbnail cache as Explorer, so big libraries fill the screen in about a second.
- **Viewer:** step through photos with the arrow keys, filmstrip, zoom, slideshow, photo info, rotate (remembered, the file is never touched), Show in Explorer. Opening and stepping through photos is animated.
- **Photo editor:** Adjust (exposure, brightness, highlights, shadows, contrast, black point, saturation, vibrance, warmth, tint, black and white, sharpen), Filters, Crop, rotate, flip and straighten. Saving writes a copy named `name (edited)`; the original is never changed.
- **Organise without moving files:** favourites, albums and hiding. Right-click a photo for everything you can do with it: open, favourite, hide, add to album, share, show in Explorer, copy image or path, edit, set as desktop background and delete.
- **Safer delete:** delete moves to the Recycle Bin, deleting several photos asks first, and a photo is never deleted permanently if the Recycle Bin can't take it (permanent delete is a separate, confirmed action).
- **Smooth scrolling:** inertial wheel scrolling and a draggable scrollbar.
- **Themes:** Match system, Light and 12 dark styles (Dark, Midnight, Graphite, OLED Black, Mocha, Forest, Aubergine, Arctic Night, Ocean, Crimson, Slate, Espresso), 16 accent colours and a Text size setting.
- **Settings:** a two-pane page (Appearance, Library, Browsing, Viewer, Performance, About), pinned at the bottom of the sidebar next to **About Gallery**. Open it with `Ctrl+,`.
- **Welcome tour** for first-time users and a full-height **What's New** sheet after an update.
- Opens JPG, PNG, GIF, WebP, BMP, ICO, AVIF, **SVG/SVGZ** (built-in renderer), ICNS, TGA, QOI, PNM, HDR and PSD, plus HEIC/HEIF, TIFF, JPEG 2000, JPEG XR, DDS and camera RAW through the Windows imaging codecs (when the codec is installed).
- Registers as an **Open with** handler for common image types.
- Single instance: opening another image reuses the running window.

| Library | Months |
| --- | --- |
| ![Library](docs/screenshots/01-library.png) | ![Months](docs/screenshots/02-months.png) |
| **Viewer** | **Right-click menu** |
| ![Viewer](docs/screenshots/03-viewer.png) | ![Context menu](docs/screenshots/04-context-menu.png) |
| **Settings** | **About** |
| ![Settings](docs/screenshots/05-settings.png) | ![About](docs/screenshots/06-about.png) |
*Screenshots use generated sample images, not real photos, and show the 3.0 look; the newer views are described above.*

## Keyboard shortcuts

| Key | Action |
| --- | --- |
| `←` / `→` | Previous / next photo |
| `F` | Toggle favourite |
| `R` / `Shift+R` | Rotate clockwise / counter-clockwise |
| `E` | Open editor |
| `I` | Photo info |
| `Delete` | Move to Recycle Bin |
| `Shift+Delete` | Delete permanently (asks first) |
| `Ctrl+A` | Select all |
| `Ctrl+F` | Search |
| `Ctrl+,` | Settings |
| `Ctrl+1` / `2` / `3` | Grid / List / Folders |
| `1` - `4` | Years / Months / Days / All |
| `Ctrl+B` | Toggle sidebar |
| `Ctrl+R` | Refresh |
| `Backspace` / `Alt+Left` / `Alt+Right` | Back / forward |
| `F5` | Refresh |
| `Esc` | Close viewer / clear selection |

## Installation

1. Download `Gallery-Setup-3.3.1.exe` from the [latest release](../../releases/latest).
2. Run it and accept the administrator prompt. It installs to `C:\Program Files\Gallery` and registers Gallery for common image types.
3. Start **Gallery** from the Start menu. Add folders with **+** next to *Folders* (subfolders are scanned too).

The installer is the app itself (about 2.5 MB). Windows may show a SmartScreen warning because it is not code-signed: choose **More info -> Run anyway**.

Command line options: `--user` installs for the current user only (no administrator prompt), `--uninstall` removes it (add `--user` for a per-user install), `--silent` hides the dialogs.

If the older WPF Gallery is installed, v3 replaces it in place and imports your folders, favourites, albums and settings.

## Uninstallation

Use **Settings -> Apps -> Installed apps -> Gallery -> Uninstall**, or run the setup exe with `--uninstall`. This removes the app, shortcuts and registry entries.

Your settings and library index stay behind; delete them for a clean slate:

- `%APPDATA%\GalleryNative`
- `%LOCALAPPDATA%\GalleryNative`

## Build from source

Requirements: Windows and the Rust stable toolchain (`x86_64-pc-windows-gnu`).

```powershell
cd app

# fast iteration build
cargo build --profile fast

# shipping build (fat LTO, ~2.5 MB exe)
cargo build --release
```

The release exe is `app\target\release\gallery.exe`. Copy it to `Gallery-Setup-<version>.exe` to get the installer (a file whose name contains "setup", or any copy run with `--install`, installs itself).

Environment variables for development: `GALLERY_DATA=<dir>` uses a separate settings folder, `GALLERY_SW=1` forces the software renderer, and `GALLERY_VIEW="mode=months;theme=light;open=0"` opens the app in a given state (used for the screenshots).

## Repository layout

| Path | Contents |
| --- | --- |
| `app/` | Current app: Rust, Win32 + Direct2D (v3.3.1) |
| `legacy-wpf/` | The WPF / .NET 8 version (v2.0.0), kept for reference |
| `legacy-electron/` | The original Electron version (v1.x), kept for reference |
| `docs/screenshots/` | README screenshots |

See [CHANGELOG.md](CHANGELOG.md) for the full history.

## Privacy

Gallery works entirely offline: no ads, no tracking, no accounts. It only writes to your photo folders when you explicitly save an edited copy or delete a photo.

## License

[MIT](LICENSE). See [THIRD_PARTY_NOTICES.md](THIRD_PARTY_NOTICES.md) for third-party components.

## Credits

Made by **[@gadgetcue](https://www.instagram.com/gadgetcue)**.

- Instagram: [@gadgetcue](https://www.instagram.com/gadgetcue)
- YouTube: [@gadgetcue](https://www.youtube.com/@gadgetcue)
- Telegram: [@gadgetcue](https://t.me/gadgetcue)

Gallery is free. If it saves you time, you can support the project with the UPI QR code on the app's **About Gallery** page.
