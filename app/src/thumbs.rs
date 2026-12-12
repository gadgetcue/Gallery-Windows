// Background image work: thumbnails from the Windows thumbnail cache (the one Explorer and
// Photos share), full-size decodes for the viewer through WIC, and aspect-ratio probing.
// Results are posted to the window as WM_APP_DONE with a boxed `Done` in lParam.
use std::collections::HashSet;
use std::sync::atomic::{AtomicIsize, Ordering};
use std::sync::{Arc, Condvar, Mutex, OnceLock};
use windows::core::{Interface, HSTRING};
use windows::Win32::Foundation::{GENERIC_READ, HWND, LPARAM, SIZE, WPARAM};
use windows::Win32::Graphics::Gdi::{CreateCompatibleDC, DeleteDC, DeleteObject, GetDIBits, GetObjectW, BITMAP, BITMAPINFO, BITMAPINFOHEADER, BI_RGB, DIB_RGB_COLORS, HGDIOBJ};
use windows::Win32::Graphics::Imaging::*;
use windows::Win32::System::Com::StructuredStorage::{PropVariantToUInt16, PROPVARIANT};
use windows::Win32::System::Com::{CoCreateInstance, CoInitializeEx, CLSCTX_INPROC_SERVER, COINIT_MULTITHREADED};
use windows::Win32::System::Threading::{GetCurrentThread, SetThreadPriority, THREAD_PRIORITY_BELOW_NORMAL, THREAD_MODE_BACKGROUND_BEGIN};
use windows::Win32::UI::Shell::{IShellItemImageFactory, SHCreateItemFromParsingName, SIIGBF};
use windows::Win32::UI::WindowsAndMessaging::PostMessageW;

pub const WM_APP_DONE: u32 = 0x8000 + 1;
static UI: AtomicIsize = AtomicIsize::new(0);

pub struct Img {
    pub w: u32,
    pub h: u32,
    pub px: Vec<u8>, // premultiplied BGRA, top-down
}

pub enum Done {
    Thumb { path: String, px: u32, img: Option<Img> },
    Full { token: u32, path: String, img: Option<Img>, ow: u32, oh: u32 },
    Probe(Vec<(String, f32, u32, u32)>),
}

struct Q {
    thumbs: Vec<(String, u32)>,
    full: Vec<(u32, String, u32)>,
    probe: Vec<String>,
    inflight: HashSet<String>,
}

struct Shared {
    q: Mutex<Q>,
    cv: Condvar,
    fcv: Condvar,
    pcv: Condvar,
}

fn shared() -> &'static Arc<Shared> {
    static S: OnceLock<Arc<Shared>> = OnceLock::new();
    S.get_or_init(|| Arc::new(Shared { q: Mutex::new(Q { thumbs: vec![], full: vec![], probe: vec![], inflight: HashSet::new() }), cv: Condvar::new(), fcv: Condvar::new(), pcv: Condvar::new() }))
}

fn post(d: Done) {
    let h = UI.load(Ordering::Relaxed);
    let b = Box::into_raw(Box::new(d));
    unsafe {
        if h == 0 || PostMessageW(Some(HWND(h as *mut _)), WM_APP_DONE, WPARAM(0), LPARAM(b as isize)).is_err() {
            drop(Box::from_raw(b));
        }
    }
}

pub fn set_window(h: HWND) {
    UI.store(h.0 as isize, Ordering::Relaxed);
}

/// Start the worker threads. Safe to call before the window exists: results are dropped until set_window.
pub fn start() {
    let n = std::thread::available_parallelism().map(|n| n.get()).unwrap_or(4).clamp(2, 8);
    let thumb_workers = (n / 2).clamp(2, 4);
    for _ in 0..thumb_workers {
        std::thread::spawn(thumb_worker);
    }
    std::thread::spawn(full_worker);
    std::thread::spawn(probe_worker);
}

/// Replace the thumbnail queue. The LAST item is decoded first.
pub fn want_thumbs(list: Vec<(String, u32)>) {
    let s = shared();
    let mut q = s.q.lock().unwrap();
    q.thumbs = list.into_iter().filter(|(p, _)| !q.inflight.contains(p)).collect();
    if !q.thumbs.is_empty() {
        s.cv.notify_all();
    }
}

/// Queue a full-size decode. `keep_older` false drops pending prefetches.
pub fn want_full(token: u32, path: String, max: u32, keep_older: bool) {
    let s = shared();
    let mut q = s.q.lock().unwrap();
    if !keep_older {
        q.full.clear();
    }
    q.full.push((token, path, max));
    s.fcv.notify_one();
}

pub fn want_probe(paths: Vec<String>) {
    let s = shared();
    let mut q = s.q.lock().unwrap();
    q.probe = paths;
    s.pcv.notify_one();
}

fn com() {
    unsafe {
        let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
    }
}

fn wic() -> Option<IWICImagingFactory> {
    unsafe { CoCreateInstance(&CLSID_WICImagingFactory, None, CLSCTX_INPROC_SERVER).ok() }
}

fn thumb_worker() {
    com();
    let f = wic();
    let s = shared().clone();
    loop {
        let (path, px) = {
            let mut q = s.q.lock().unwrap();
            loop {
                if let Some(it) = q.thumbs.pop() {
                    q.inflight.insert(it.0.clone());
                    break it;
                }
                q = s.cv.wait(q).unwrap();
            }
        };
        let mut img = if is_svg(&path) || is_extra(&path) { None } else { shell_thumb(&path, px) };
        if img.is_none() {
            if let Some(f) = &f {
                img = decode(f, &path, px).map(|(i, _, _)| i);
            }
        }
        s.q.lock().unwrap().inflight.remove(&path);
        post(Done::Thumb { path, px, img });
    }
}

fn full_worker() {
    com();
    let f = wic();
    let s = shared().clone();
    loop {
        let (token, path, max) = {
            let mut q = s.q.lock().unwrap();
            loop {
                if !q.full.is_empty() {
                    break q.full.remove(0);
                }
                q = s.fcv.wait(q).unwrap();
            }
        };
        let r = f.as_ref().and_then(|f| decode(f, &path, max));
        match r {
            Some((img, ow, oh)) => post(Done::Full { token, path, img: Some(img), ow, oh }),
            None => post(Done::Full { token, path, img: None, ow: 0, oh: 0 }),
        }
    }
}

fn probe_worker() {
    com();
    unsafe {
        let _ = SetThreadPriority(GetCurrentThread(), THREAD_MODE_BACKGROUND_BEGIN);
        let _ = SetThreadPriority(GetCurrentThread(), THREAD_PRIORITY_BELOW_NORMAL);
    }
    let f = wic();
    let s = shared().clone();
    loop {
        let batch: Vec<String> = {
            let mut q = s.q.lock().unwrap();
            loop {
                if !q.probe.is_empty() {
                    let n = q.probe.len().min(256);
                    let at = q.probe.len() - n;
                    break q.probe.split_off(at);
                }
                q = s.pcv.wait(q).unwrap();
            }
        };
        let Some(f) = &f else { continue };
        let mut out = Vec::with_capacity(batch.len());
        for p in batch {
            let (a, w, h) = probe(f, &p);
            out.push((p.clone(), a, w, h));
        }
        post(Done::Probe(out));
    }
}

// ---------- decoders ----------
fn shell_thumb(path: &str, px: u32) -> Option<Img> {
    unsafe {
        let f: IShellItemImageFactory = SHCreateItemFromParsingName(&HSTRING::from(path), None).ok()?;
        // RESIZETOFIT (0) | THUMBNAILONLY (8): never an icon, and no bigger than asked so memory stays small
        let hb = f.GetImage(SIZE { cx: px as i32, cy: px as i32 }, SIIGBF(0x8)).ok()?;
        let r = hbitmap_pixels(hb);
        let _ = DeleteObject(HGDIOBJ(hb.0));
        r
    }
}

unsafe fn hbitmap_pixels(hb: windows::Win32::Graphics::Gdi::HBITMAP) -> Option<Img> {
    let mut bm = BITMAP::default();
    if GetObjectW(HGDIOBJ(hb.0), std::mem::size_of::<BITMAP>() as i32, Some(&mut bm as *mut _ as *mut _)) == 0 {
        return None;
    }
    let (w, h) = (bm.bmWidth.unsigned_abs(), bm.bmHeight.unsigned_abs());
    if w == 0 || h == 0 {
        return None;
    }
    let mut bi = BITMAPINFO::default();
    bi.bmiHeader = BITMAPINFOHEADER { biSize: std::mem::size_of::<BITMAPINFOHEADER>() as u32, biWidth: w as i32, biHeight: -(h as i32), biPlanes: 1, biBitCount: 32, biCompression: BI_RGB.0, ..Default::default() };
    let mut px = vec![0u8; (w * h * 4) as usize];
    let dc = CreateCompatibleDC(None);
    let n = GetDIBits(dc, hb, 0, h, Some(px.as_mut_ptr() as *mut _), &mut bi, DIB_RGB_COLORS);
    let _ = DeleteDC(dc);
    if n == 0 {
        return None;
    }
    // Opaque thumbnails often come back with alpha 0; transparent ones are already premultiplied.
    if px.chunks_exact(4).all(|c| c[3] == 0) {
        for c in px.chunks_exact_mut(4) {
            c[3] = 255;
        }
    }
    Some(Img { w, h, px })
}

fn has_exif(path: &str) -> bool {
    let l = path.to_ascii_lowercase();
    [".jpg", ".jpeg", ".jpe", ".jfif", ".tif", ".tiff"].iter().any(|e| l.ends_with(e))
}

unsafe fn orientation(fr: &IWICBitmapFrameDecode) -> u16 {
    let Ok(r) = fr.GetMetadataQueryReader() else { return 1 };
    for q in ["/app1/ifd/{ushort=274}", "/ifd/{ushort=274}", "System.Photo.Orientation"] {
        let mut pv = PROPVARIANT::default();
        if r.GetMetadataByName(&HSTRING::from(q), &mut pv).is_ok() {
            if let Ok(v) = PropVariantToUInt16(&pv) {
                if (1..=8).contains(&v) {
                    return v;
                }
            }
        }
    }
    1
}

/// Width/height (already oriented) read straight from the file header: no decoder needed.
fn header_size(path: &str) -> Option<(u32, u32)> {
    use std::io::{Read, Seek, SeekFrom};
    let mut f = std::fs::File::open(path).ok()?;
    let mut h = [0u8; 32];
    let n = f.read(&mut h).ok()?;
    if n < 26 {
        return None;
    }
    let be16 = |b: &[u8]| u16::from_be_bytes([b[0], b[1]]) as u32;
    let le16 = |b: &[u8]| u16::from_le_bytes([b[0], b[1]]) as u32;
    if h[0] == 0xFF && h[1] == 0xD8 {
        // JPEG: walk the segments; EXIF orientation from APP1, size from SOFn
        let mut pos: u64 = 2;
        let mut ori = 1u16;
        for _ in 0..64 {
            f.seek(SeekFrom::Start(pos)).ok()?;
            let mut m = [0u8; 4];
            f.read_exact(&mut m).ok()?;
            if m[0] != 0xFF {
                return None;
            }
            let marker = m[1];
            if marker == 0xD8 || (0xD0..=0xD7).contains(&marker) || marker == 0x01 {
                pos += 2;
                continue;
            }
            let len = be16(&m[2..4]) as u64;
            if marker == 0xE1 && len > 16 {
                let mut b = vec![0u8; (len as usize - 2).min(4096)];
                f.read_exact(&mut b).ok()?;
                if b.starts_with(b"Exif\0\0") {
                    ori = exif_orientation(&b[6..]).unwrap_or(1);
                }
            } else if (0xC0..=0xCF).contains(&marker) && marker != 0xC4 && marker != 0xC8 && marker != 0xCC {
                let mut b = [0u8; 5];
                f.read_exact(&mut b).ok()?;
                let (hh, ww) = (be16(&b[1..3]), be16(&b[3..5]));
                return if ori >= 5 { Some((hh, ww)) } else { Some((ww, hh)) };
            }
            pos += 2 + len;
        }
        return None;
    }
    if &h[0..8] == b"\x89PNG\r\n\x1a\n" {
        return Some((u32::from_be_bytes([h[16], h[17], h[18], h[19]]), u32::from_be_bytes([h[20], h[21], h[22], h[23]])));
    }
    if &h[0..3] == b"GIF" {
        return Some((le16(&h[6..8]), le16(&h[8..10])));
    }
    if &h[0..2] == b"BM" {
        let w = i32::from_le_bytes([h[18], h[19], h[20], h[21]]).unsigned_abs();
        let hh = i32::from_le_bytes([h[22], h[23], h[24], h[25]]).unsigned_abs();
        return Some((w, hh));
    }
    if &h[0..4] == b"RIFF" && &h[8..12] == b"WEBP" {
        match &h[12..16] {
            b"VP8 " => return Some((le16(&h[26..28]) & 0x3FFF, le16(&h[28..30]) & 0x3FFF)),
            b"VP8L" => {
                let b = u32::from_le_bytes([h[21], h[22], h[23], h[24]]);
                return Some(((b & 0x3FFF) + 1, ((b >> 14) & 0x3FFF) + 1));
            }
            b"VP8X" => {
                let w = (h[24] as u32 | (h[25] as u32) << 8 | (h[26] as u32) << 16) + 1;
                let hh = (h[27] as u32 | (h[28] as u32) << 8 | (h[29] as u32) << 16) + 1;
                return Some((w, hh));
            }
            _ => {}
        }
    }
    None
}

fn exif_orientation(t: &[u8]) -> Option<u16> {
    if t.len() < 8 {
        return None;
    }
    let le = &t[0..2] == b"II";
    let r16 = |o: usize| -> Option<u16> {
        let b = t.get(o..o + 2)?;
        Some(if le { u16::from_le_bytes([b[0], b[1]]) } else { u16::from_be_bytes([b[0], b[1]]) })
    };
    let r32 = |o: usize| -> Option<u32> {
        let b = t.get(o..o + 4)?;
        Some(if le { u32::from_le_bytes([b[0], b[1], b[2], b[3]]) } else { u32::from_be_bytes([b[0], b[1], b[2], b[3]]) })
    };
    let ifd = r32(4)? as usize;
    let n = r16(ifd)? as usize;
    for i in 0..n.min(64) {
        let e = ifd + 2 + i * 12;
        if r16(e)? == 0x0112 {
            let v = r16(e + 8)?;
            return if (1..=8).contains(&v) { Some(v) } else { None };
        }
    }
    None
}

fn probe(f: &IWICImagingFactory, path: &str) -> (f32, u32, u32) {
    // never open online-only (OneDrive) files: that would download them. Their thumbnail gives the shape.
    use std::os::windows::fs::MetadataExt;
    if let Ok(m) = std::fs::metadata(path) {
        if m.file_attributes() & (0x0040_0000 | 0x0000_1000 | 0x0004_0000) != 0 {
            return (1.0, 1, 1);
        }
    }
    if is_extra(path) {
        return match extra_rgba(path) {
            Some((w, h, _)) if h > 0 => (w as f32 / h as f32, w, h),
            _ => (1.0, 1, 1),
        };
    }
    if is_svg(path) {
        return match svg_tree(path) {
            Some(t) => {
                let (w, h) = (t.size().width().round().max(1.0) as u32, t.size().height().round().max(1.0) as u32);
                (w as f32 / h as f32, w, h)
            }
            None => (1.0, 1, 1),
        };
    }
    if let Some((w, h)) = header_size(path) {
        if w > 0 && h > 0 {
            return (w as f32 / h as f32, w, h);
        }
    }
    unsafe {
        let Ok(dec) = f.CreateDecoderFromFilename(&HSTRING::from(path), None, GENERIC_READ, WICDecodeMetadataCacheOnDemand) else { return (1.0, 1, 1) };
        let Ok(fr) = dec.GetFrame(0) else { return (1.0, 1, 1) };
        let (mut w, mut h) = (0u32, 0u32);
        if fr.GetSize(&mut w, &mut h).is_err() || h == 0 {
            return (1.0, 1, 1);
        }
        if has_exif(path) && orientation(&fr) >= 5 {
            std::mem::swap(&mut w, &mut h);
        }
        (w as f32 / h as f32, w, h)
    }
}

/// Decode `path` so its longest side is at most `max`, upright, as premultiplied BGRA.
/// Returns the image plus the original (oriented) pixel size.
pub fn decode(f: &IWICImagingFactory, path: &str, max: u32) -> Option<(Img, u32, u32)> {
    if is_svg(path) {
        return decode_svg(path, max);
    }
    if is_extra(path) {
        return decode_extra(path, max);
    }
    unsafe {
        let dec = f.CreateDecoderFromFilename(&HSTRING::from(path), None, GENERIC_READ, WICDecodeMetadataCacheOnDemand).ok()?;
        let fr = dec.GetFrame(0).ok()?;
        let (mut w, mut h) = (0u32, 0u32);
        fr.GetSize(&mut w, &mut h).ok()?;
        if w == 0 || h == 0 {
            return None;
        }
        let ori = if has_exif(path) { orientation(&fr) } else { 1 };
        let mut src: IWICBitmapSource = fr.cast().ok()?;
        let s = (max as f32 / w.max(h) as f32).min(1.0);
        if s < 1.0 {
            let sw = ((w as f32 * s).round() as u32).max(1);
            let sh = ((h as f32 * s).round() as u32).max(1);
            let sc = f.CreateBitmapScaler().ok()?;
            sc.Initialize(&src, sw, sh, WICBitmapInterpolationModeFant).ok()?;
            src = sc.cast().ok()?;
        }
        if ori != 1 {
            let t = match ori {
                2 => WICBitmapTransformFlipHorizontal,
                3 => WICBitmapTransformRotate180,
                4 => WICBitmapTransformFlipVertical,
                5 => WICBitmapTransformOptions(WICBitmapTransformRotate90.0 | WICBitmapTransformFlipHorizontal.0),
                6 => WICBitmapTransformRotate90,
                7 => WICBitmapTransformOptions(WICBitmapTransformRotate270.0 | WICBitmapTransformFlipHorizontal.0),
                _ => WICBitmapTransformRotate270,
            };
            let r = f.CreateBitmapFlipRotator().ok()?;
            r.Initialize(&src, t).ok()?;
            src = r.cast().ok()?;
        }
        let cv = f.CreateFormatConverter().ok()?;
        cv.Initialize(&src, &GUID_WICPixelFormat32bppPBGRA, WICBitmapDitherTypeNone, None, 0.0, WICBitmapPaletteTypeMedianCut).ok()?;
        let (mut ow, mut oh) = (0u32, 0u32);
        cv.GetSize(&mut ow, &mut oh).ok()?;
        let mut px = vec![0u8; (ow * oh * 4) as usize];
        cv.CopyPixels(std::ptr::null(), ow * 4, &mut px).ok()?;
        let (fw, fh) = if ori >= 5 { (h, w) } else { (w, h) };
        Some((Img { w: ow, h: oh, px }, fw, fh))
    }
}

// ---------- SVG (resvg without text/raster features: small and fast) ----------
pub fn is_svg(path: &str) -> bool {
    let l = path.to_ascii_lowercase();
    l.ends_with(".svg") || l.ends_with(".svgz")
}

fn svg_tree(path: &str) -> Option<resvg::usvg::Tree> {
    if std::fs::metadata(path).ok()?.len() > 32 << 20 {
        return None;
    }
    let data = std::fs::read(path).ok()?;
    resvg::usvg::Tree::from_data(&data, &resvg::usvg::Options::default()).ok()
}

fn decode_svg(path: &str, max: u32) -> Option<(Img, u32, u32)> {
    let tree = svg_tree(path)?;
    let (sw, sh) = (tree.size().width(), tree.size().height());
    if !(sw > 0.0 && sh > 0.0) {
        return None;
    }
    // vector art: render at the requested size (up or down), capped so memory stays small
    let s = max.clamp(16, 4096) as f32 / sw.max(sh);
    let w = ((sw * s).round() as u32).clamp(1, 8192);
    let h = ((sh * s).round() as u32).clamp(1, 8192);
    let mut pm = resvg::tiny_skia::Pixmap::new(w, h)?;
    resvg::render(&tree, resvg::tiny_skia::Transform::from_scale(w as f32 / sw, h as f32 / sh), &mut pm.as_mut());
    let mut px = pm.take();
    for c in px.chunks_exact_mut(4) {
        c.swap(0, 2); // premultiplied RGBA -> premultiplied BGRA
    }
    Some((Img { w, h, px }, sw.round().max(1.0) as u32, sh.round().max(1.0) as u32))
}

// ---------- formats WIC lacks: icns, tga, qoi, pnm, hdr, psd, cur (small pure-Rust decoders) ----------
pub fn is_extra(path: &str) -> bool {
    let l = path.to_ascii_lowercase();
    [".icns", ".tga", ".icb", ".vda", ".vst", ".qoi", ".pbm", ".pgm", ".ppm", ".pnm", ".pam", ".hdr", ".psd", ".cur"].iter().any(|e| l.ends_with(e))
}

fn extra_rgba(path: &str) -> Option<(u32, u32, Vec<u8>)> {
    if std::fs::metadata(path).ok()?.len() > 256 << 20 {
        return None;
    }
    let l = path.to_ascii_lowercase();
    if l.ends_with(".icns") {
        let fam = icns::IconFamily::read(std::io::BufReader::new(std::fs::File::open(path).ok()?)).ok()?;
        let best = fam.available_icons().into_iter().max_by_key(|t| t.pixel_width() * t.pixel_height() * t.pixel_density())?;
        let im = fam.get_icon_with_type(best).ok()?;
        return Some((im.width(), im.height(), im.data().to_vec()));
    }
    let data = std::fs::read(path).ok()?;
    if l.ends_with(".psd") {
        let p = psd::Psd::from_bytes(&data).ok()?;
        return Some((p.width(), p.height(), p.rgba()));
    }
    let fmt = if l.ends_with(".cur") { image::ImageFormat::Ico } else { image::ImageFormat::from_path(path).ok()? };
    let im = image::load_from_memory_with_format(&data, fmt).ok()?.to_rgba8();
    Some((im.width(), im.height(), im.into_raw()))
}

fn decode_extra(path: &str, max: u32) -> Option<(Img, u32, u32)> {
    let (w, h, rgba) = extra_rgba(path)?;
    if w == 0 || h == 0 || rgba.len() < (w * h * 4) as usize {
        return None;
    }
    let (mut ow, mut oh, mut rgba) = (w, h, rgba);
    if w.max(h) > max.max(16) {
        let s = max.max(16) as f32 / w.max(h) as f32;
        let (nw, nh) = (((w as f32 * s).round() as u32).max(1), ((h as f32 * s).round() as u32).max(1));
        let src = image::RgbaImage::from_raw(w, h, rgba)?;
        rgba = image::imageops::resize(&src, nw, nh, image::imageops::FilterType::Triangle).into_raw();
        ow = nw;
        oh = nh;
    }
    for c in rgba.chunks_exact_mut(4) {
        let a = c[3] as u32;
        let (r, g, b) = (c[0] as u32 * a / 255, c[1] as u32 * a / 255, c[2] as u32 * a / 255);
        c[0] = b as u8;
        c[1] = g as u8;
        c[2] = r as u8;
    }
    Some((Img { w: ow, h: oh, px: rgba }, w, h))
}
