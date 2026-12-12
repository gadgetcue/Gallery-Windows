// Photo editor: Adjust (light, colour, B&W, sharpen, vignette), Filters, Crop (aspect, rotate,
// flip, straighten). Edits render on the CPU into a preview; Done saves "<name> (edited).jpg|png"
// next to the original, which is never modified.
use crate::app::{lower, App, Hit, Pal, TB_H, TITLE_H};
use crate::gfx::{Al, Bmp, C, R};
use std::time::Instant;
use windows::core::{Interface, HSTRING, PCWSTR};
use windows::Win32::Foundation::{GENERIC_WRITE, HWND, LPARAM, WPARAM};
use windows::Win32::Graphics::Imaging::*;
use windows::Win32::System::Com::StructuredStorage::{IPropertyBag2, PROPBAG2};
use windows::Win32::System::Com::{CoCreateInstance, CoInitializeEx, CLSCTX_INPROC_SERVER, COINIT_MULTITHREADED};
use windows::Win32::System::Variant::{VARIANT, VT_R4};
use windows::Win32::UI::Input::KeyboardAndMouse::VK_ESCAPE;
use windows::Win32::UI::WindowsAndMessaging::PostMessageW;

pub const WM_APP_SAVED: u32 = 0x8000 + 9;
const PANEL_W: f32 = 300.0;
const YELLOW: C = C::hex(0xFFD60A);

// slider keys, labels, min, max, section
const SLIDERS: [(&str, &str, f32, f32, usize); 13] = [
    ("ex", "Exposure", -100.0, 100.0, 0),
    ("b", "Brightness", -100.0, 100.0, 0),
    ("hl", "Highlights", -100.0, 100.0, 0),
    ("sh", "Shadows", -100.0, 100.0, 0),
    ("c", "Contrast", -100.0, 100.0, 0),
    ("bp", "Black Point", -100.0, 100.0, 0),
    ("sat", "Saturation", -100.0, 100.0, 1),
    ("vib", "Vibrance", -100.0, 100.0, 1),
    ("warm", "Warmth", -100.0, 100.0, 1),
    ("tint", "Tint", -100.0, 100.0, 1),
    ("bw", "Intensity", 0.0, 100.0, 2),
    ("sharp", "Amount", 0.0, 100.0, 3),
    ("vig", "Strength", 0.0, 100.0, 4),
];
const SECTIONS: [&str; 5] = ["Light", "Color", "Black & White", "Sharpen", "Vignette"];

type Op = (&'static str, f64, f64);
const FILTERS: [(&str, &[Op]); 13] = [
    ("Original", &[]),
    ("Vivid", &[("saturate", 1.0, 1.45), ("contrast", 1.0, 1.1)]),
    ("Vivid Warm", &[("saturate", 1.0, 1.4), ("sepia", 0.0, 0.22)]),
    ("Vivid Cool", &[("saturate", 1.0, 1.4), ("hue", 0.0, 14.0)]),
    ("Dramatic", &[("contrast", 1.0, 1.4), ("saturate", 1.0, 0.8), ("brightness", 1.0, 0.9)]),
    ("Dramatic Warm", &[("contrast", 1.0, 1.4), ("saturate", 1.0, 0.85), ("brightness", 1.0, 0.92), ("sepia", 0.0, 0.25)]),
    ("Dramatic Cool", &[("contrast", 1.0, 1.4), ("saturate", 1.0, 0.85), ("brightness", 1.0, 0.92), ("hue", 0.0, 14.0)]),
    ("Mono", &[("grayscale", 0.0, 1.0)]),
    ("Silvertone", &[("grayscale", 0.0, 1.0), ("contrast", 1.0, 1.1), ("brightness", 1.0, 1.06)]),
    ("Noir", &[("grayscale", 0.0, 1.0), ("contrast", 1.0, 1.45), ("brightness", 1.0, 0.85)]),
    ("Fade", &[("contrast", 1.0, 0.85), ("brightness", 1.0, 1.1), ("saturate", 1.0, 0.8)]),
    ("Chrome", &[("contrast", 1.0, 1.2), ("saturate", 1.0, 1.3), ("brightness", 1.0, 1.05)]),
    ("Instant", &[("sepia", 0.0, 0.25), ("contrast", 1.0, 0.9), ("brightness", 1.0, 1.1), ("saturate", 1.0, 1.3), ("hue", 0.0, -8.0)]),
];
const ASPECTS: [(&str, f32); 8] = [("None", -2.0), ("Freeform", 0.0), ("Original", -1.0), ("Square", 1.0), ("16:9", 16.0 / 9.0), ("4:3", 4.0 / 3.0), ("3:2", 1.5), ("5:4", 1.25)];

#[derive(Clone, PartialEq)]
pub struct Ed {
    pub rot: i32,
    pub flip_h: bool,
    pub flip_v: bool,
    pub angle: f32,
    pub v: [f32; 13],
    pub en: [bool; 5],
    pub filter: usize,
    pub inten: f32,
    pub crop: Option<[f32; 4]>,
    pub asp: Option<usize>,
    pub swapped: bool,
}
impl Default for Ed {
    fn default() -> Ed {
        Ed { rot: 0, flip_h: false, flip_v: false, angle: 0.0, v: [0.0; 13], en: [true; 5], filter: 0, inten: 100.0, crop: None, asp: None, swapped: false }
    }
}
impl Ed {
    fn e(&self, k: usize) -> f64 {
        if self.en[SLIDERS[k].4] {
            self.v[k] as f64
        } else {
            0.0
        }
    }
    pub fn dirty(&self) -> bool {
        self.rot != 0 || self.flip_h || self.flip_v || self.angle != 0.0 || self.v.iter().any(|x| *x != 0.0) || self.filter != 0 || self.crop.is_some()
    }
    fn dims(&self, sw: usize, sh: usize) -> (usize, usize) {
        if self.rot % 180 != 0 {
            (sh, sw)
        } else {
            (sw, sh)
        }
    }
}

enum Drag {
    Slider(String, R, f32, f32),
    Crop(u8, f32, f32, [f32; 4]),
}

pub struct Editor {
    path: String,
    src: Vec<u8>,
    sw: usize,
    sh: usize,
    st: Ed,
    tab: u8,
    prev: Option<Bmp>,
    need_render: bool,
    compare: bool,
    drag: Option<Drag>,
    scroll: f32,
    filters: Vec<Option<Bmp>>,
    warn: bool,
    saving: bool,
    img_rect: R,
    gen: u32,
    last_click: (String, Instant),
}

pub fn open(a: &mut App, path: &str) {
    if a.editor.is_some() {
        return;
    }
    if let Some(v) = a.lb.as_mut() {
        if v.slide {
            a.toggle_slide();
        }
    }
    let Some(f) = wic() else { return };
    let Some((img, _, _)) = crate::thumbs::decode(&f, path, 1600) else {
        a.toast("Can't edit this photo");
        return;
    };
    a.menu = None;
    a.theme_pop = false;
    crate::win::show_edit(a, false);
    let mut ed = Ed::default();
    let r = a.s.rot_of(path);
    ed.rot = r.rem_euclid(360);
    a.editor = Some(Editor { path: path.to_string(), sw: img.w as usize, sh: img.h as usize, src: img.px, st: ed, tab: 0, prev: None, need_render: true, compare: false, drag: None, scroll: 0.0, filters: vec![], warn: false, saving: false, img_rect: R::default(), gen: 0, last_click: (String::new(), Instant::now()) });
    a.inval();
}

fn wic() -> Option<IWICImagingFactory> {
    unsafe { CoCreateInstance(&CLSID_WICImagingFactory, None, CLSCTX_INPROC_SERVER).ok() }
}

pub fn set_tab(a: &mut App, t: u8) {
    if let Some(e) = a.editor.as_mut() {
        e.tab = t;
        if t == 2 && e.st.crop.is_none() {
            e.st.asp = Some(1);
            apply_aspect(e);
        }
    }
}

pub fn can_close(a: &mut App) -> bool {
    let Some(e) = a.editor.as_mut() else { return true };
    if e.st.dirty() && !e.saving {
        e.warn = true;
        a.inval();
        return false;
    }
    close(a, None);
    true
}

fn close(a: &mut App, saved: Option<String>) {
    a.editor = None;
    if a.lb.is_none() {
        crate::win::show_edit(a, true);
    }
    if let Some(p) = saved {
        add_saved(a, &p);
    }
    crate::win::trim_soon(a);
    a.inval();
}

fn add_saved(a: &mut App, p: &str) {
    let Ok(md) = std::fs::metadata(p) else { return };
    let mtime = md.modified().ok().and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok()).map(|d| d.as_millis() as i64).unwrap_or(0);
    let photo = crate::store::Photo::new(p.to_string(), mtime, md.len(), 0.0);
    let name = photo.name.clone();
    let vi = crate::app::vitem(&photo);
    let in_lib = a.s.folders.iter().any(|f| lower(p).starts_with(&lower(f)));
    if in_lib && !a.by.contains_key(&lower(p)) {
        let mut v = std::mem::take(&mut a.photos);
        v.push(photo);
        a.set_photos(v);
        a.save_index();
    }
    let ext = a.lb.as_ref().map(|v| v.external).unwrap_or(true);
    if ext || !in_lib {
        if let Some(v) = a.lb.as_mut() {
            v.items.push(vi);
            v.items.sort_by(|x, y| crate::win::logical_cmp(&x.path, &y.path));
            v.idx = v.items.iter().position(|i| i.path == p).unwrap_or(0);
            a.show_current();
        }
    } else {
        a.rebuild_list();
        if let Some(pos) = a.list.iter().position(|&i| a.photos[i].path == p) {
            a.open_viewer(pos);
        }
    }
    a.toast(&format!("Saved as {}", name));
}

// ---------- rendering ----------
#[derive(Clone, Copy)]
struct Aff {
    m: [f64; 9],
    o: [f64; 3],
}
impl Aff {
    fn id() -> Aff {
        Aff { m: [1.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 1.0], o: [0.0; 3] }
    }
    /// apply self first, then b
    fn then(self, b: Aff) -> Aff {
        let a = self;
        let mut r = Aff::id();
        for i in 0..3 {
            for j in 0..3 {
                r.m[i * 3 + j] = b.m[i * 3] * a.m[j] + b.m[i * 3 + 1] * a.m[3 + j] + b.m[i * 3 + 2] * a.m[6 + j];
            }
            r.o[i] = b.m[i * 3] * a.o[0] + b.m[i * 3 + 1] * a.o[1] + b.m[i * 3 + 2] * a.o[2] + b.o[i];
        }
        r
    }
    fn is_id(&self) -> bool {
        self.m == [1.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 1.0] && self.o == [0.0; 3]
    }
}
fn op(f: &str, v: f64) -> Aff {
    let mut a = Aff::id();
    match f {
        "brightness" => a.m = [v, 0.0, 0.0, 0.0, v, 0.0, 0.0, 0.0, v],
        "contrast" => {
            a.m = [v, 0.0, 0.0, 0.0, v, 0.0, 0.0, 0.0, v];
            a.o = [0.5 - 0.5 * v; 3];
        }
        "saturate" => a.m = [0.213 + 0.787 * v, 0.715 - 0.715 * v, 0.072 - 0.072 * v, 0.213 - 0.213 * v, 0.715 + 0.285 * v, 0.072 - 0.072 * v, 0.213 - 0.213 * v, 0.715 - 0.715 * v, 0.072 + 0.928 * v],
        "grayscale" => {
            let t = 1.0 - v.clamp(0.0, 1.0);
            a.m = [0.2126 + 0.7874 * t, 0.7152 - 0.7152 * t, 0.0722 - 0.0722 * t, 0.2126 - 0.2126 * t, 0.7152 + 0.2848 * t, 0.0722 - 0.0722 * t, 0.2126 - 0.2126 * t, 0.7152 - 0.7152 * t, 0.0722 + 0.9278 * t];
        }
        "sepia" => {
            let t = 1.0 - v.clamp(0.0, 1.0);
            a.m = [0.393 + 0.607 * t, 0.769 - 0.769 * t, 0.189 - 0.189 * t, 0.349 - 0.349 * t, 0.686 + 0.314 * t, 0.168 - 0.168 * t, 0.272 - 0.272 * t, 0.534 - 0.534 * t, 0.131 + 0.869 * t];
        }
        "hue" => {
            let r = v.to_radians();
            let (s, c) = r.sin_cos();
            a.m = [0.213 + c * 0.787 - s * 0.213, 0.715 - c * 0.715 - s * 0.715, 0.072 - c * 0.072 + s * 0.928, 0.213 - c * 0.213 + s * 0.143, 0.715 + c * 0.285 + s * 0.140, 0.072 - c * 0.072 - s * 0.283, 0.213 - c * 0.213 - s * 0.787, 0.715 - c * 0.715 + s * 0.715, 0.072 + c * 0.928 + s * 0.072];
        }
        _ => {}
    }
    a
}
fn chain(s: &Ed) -> Aff {
    let mut a = op("brightness", (1.0 + s.e(1) / 200.0) * 2f64.powf(s.e(0) / 100.0));
    a = a.then(op("contrast", 1.0 + s.e(4) / 200.0)).then(op("saturate", 1.0 + s.e(6) / 100.0));
    if s.e(10) != 0.0 {
        a = a.then(op("grayscale", s.e(10) / 100.0));
    }
    let t = s.inten as f64 / 100.0;
    for (f, p0, p1) in FILTERS[s.filter].1 {
        a = a.then(op(f, p0 + (p1 - p0) * t));
    }
    a
}
fn soft_light(cb: f64, cs: f64) -> f64 {
    if cs <= 0.5 {
        return cb - (1.0 - 2.0 * cs) * cb * (1.0 - cb);
    }
    let d = if cb <= 0.25 { ((16.0 * cb - 12.0) * cb + 4.0) * cb } else { cb.sqrt() };
    cb + (2.0 * cs - 1.0) * (d - cb)
}

fn par_rows<F: Fn(usize, &mut [u8]) + Sync>(dst: &mut [u8], w: usize, f: F) {
    let n = std::thread::available_parallelism().map(|n| n.get()).unwrap_or(4).clamp(1, 12);
    let rows = dst.len() / (w * 4).max(1);
    let per = rows.div_ceil(n).max(1);
    std::thread::scope(|sc| {
        for (k, chunk) in dst.chunks_mut(per * w * 4).enumerate() {
            let f = &f;
            sc.spawn(move || {
                for (j, row) in chunk.chunks_mut(w * 4).enumerate() {
                    f(k * per + j, row);
                }
            });
        }
    });
}

/// Render the edit (geometry + colour) of a BGRA source. Returns pixels and size (crop not applied).
pub fn render(s: &Ed, src: &[u8], sw: usize, sh: usize, compare: bool) -> (Vec<u8>, usize, usize) {
    let (w, h) = s.dims(sw, sh);
    let mut dst = vec![0u8; w * h * 4];
    let th = if compare { 0.0 } else { (s.angle as f64).to_radians() };
    let rot = (s.rot as f64).to_radians() + th;
    let mut k = 1.0;
    if !compare && s.angle != 0.0 {
        k = th.abs().cos() + th.abs().sin() * (w as f64 / h as f64).max(h as f64 / w as f64);
    }
    let (sn, cs) = (-rot).sin_cos();
    let fx = if !compare && s.flip_h { -1.0 } else { 1.0 };
    let fy = if !compare && s.flip_v { -1.0 } else { 1.0 };
    let (cx, cy, scx, scy) = (w as f64 / 2.0, h as f64 / 2.0, sw as f64 / 2.0, sh as f64 / 2.0);
    let aff = if compare { Aff::id() } else { chain(s) };
    let ident = aff.is_id();
    let wm = if compare { 0.0 } else { s.e(8) / 200.0 };
    let vg = if compare { 0.0 } else { s.e(12) / 100.0 * 0.7 };
    let (wr, wg, wb) = if wm > 0.0 { (1.0, 140.0 / 255.0, 0.0) } else { (0.0, 110.0 / 255.0, 1.0) };
    let wa = wm.abs();
    let r0 = w.min(h) as f64 * 0.3;
    let r1 = ((w * w + h * h) as f64).sqrt() / 2.0;
    let m = aff.m;
    let o = aff.o;
    par_rows(&mut dst, w, |y, row| {
        for x in 0..w {
            let dx = x as f64 + 0.5 - cx;
            let dy = y as f64 + 0.5 - cy;
            let px = (cs * dx - sn * dy) / k * fx;
            let py = (sn * dx + cs * dy) / k * fy;
            let u = px + scx - 0.5;
            let v = py + scy - 0.5;
            let i = x * 4;
            if u < -1.0 || v < -1.0 || u > sw as f64 || v > sh as f64 {
                row[i + 3] = 255;
                continue;
            }
            let x0 = u.floor() as i64;
            let y0 = v.floor() as i64;
            let (ax, ay) = (u - x0 as f64, v - y0 as f64);
            let cl = |a: i64, n: usize| a.clamp(0, n as i64 - 1) as usize;
            let (xa, xb, ya, yb) = (cl(x0, sw), cl(x0 + 1, sw), cl(y0, sh), cl(y0 + 1, sh));
            let (i00, i10, i01, i11) = ((ya * sw + xa) * 4, (ya * sw + xb) * 4, (yb * sw + xa) * 4, (yb * sw + xb) * 4);
            let mut c = [0f64; 4];
            for (ch, cv) in c.iter_mut().enumerate() {
                *cv = (src[i00 + ch] as f64 * (1.0 - ax) + src[i10 + ch] as f64 * ax) * (1.0 - ay) + (src[i01 + ch] as f64 * (1.0 - ax) + src[i11 + ch] as f64 * ax) * ay;
            }
            let (mut r, mut g, mut b) = (c[2] / 255.0, c[1] / 255.0, c[0] / 255.0);
            if !ident {
                let nr = m[0] * r + m[1] * g + m[2] * b + o[0];
                let ng = m[3] * r + m[4] * g + m[5] * b + o[1];
                let nb = m[6] * r + m[7] * g + m[8] * b + o[2];
                r = nr.clamp(0.0, 1.0);
                g = ng.clamp(0.0, 1.0);
                b = nb.clamp(0.0, 1.0);
            }
            if wa > 0.0 {
                r += (soft_light(r, wr) - r) * wa;
                g += (soft_light(g, wg) - g) * wa;
                b += (soft_light(b, wb) - b) * wa;
            }
            if vg > 0.0 {
                let rr = (dx * dx + dy * dy).sqrt();
                let t = ((rr - r0) / (r1 - r0)).clamp(0.0, 1.0);
                let mm = 1.0 - vg * t;
                r *= mm;
                g *= mm;
                b *= mm;
            }
            row[i] = (b * 255.0 + 0.5).clamp(0.0, 255.0) as u8;
            row[i + 1] = (g * 255.0 + 0.5).clamp(0.0, 255.0) as u8;
            row[i + 2] = (r * 255.0 + 0.5).clamp(0.0, 255.0) as u8;
            row[i + 3] = c[3].round().clamp(0.0, 255.0) as u8;
        }
    });
    if !compare {
        pixel_pass(s, &mut dst, w, h);
    }
    (dst, w, h)
}

fn pixel_pass(s: &Ed, d: &mut [u8], w: usize, h: usize) {
    let (hl, sh, bp, vib, tint, sharp) = (s.e(2), s.e(3), s.e(5), s.e(7), s.e(9), s.e(11));
    if hl == 0.0 && sh == 0.0 && bp == 0.0 && vib == 0.0 && tint == 0.0 && sharp == 0.0 {
        return;
    }
    let lut: Option<[u8; 256]> = if hl != 0.0 || sh != 0.0 || bp != 0.0 {
        let mut l = [0u8; 256];
        for (i, v) in l.iter_mut().enumerate() {
            let mut x = i as f64 / 255.0;
            let b0 = bp / 100.0 * 0.25;
            if b0 != 0.0 {
                x = ((x - b0) / (1.0 - b0)).max(0.0);
            }
            x += sh / 100.0 * 0.35 * 4.0 * x * (1.0 - x) * (1.0 - x);
            x += hl / 100.0 * 0.35 * 4.0 * x * x * (1.0 - x);
            *v = (x * 255.0).round().clamp(0.0, 255.0) as u8;
        }
        Some(l)
    } else {
        None
    };
    let bl = if sharp != 0.0 { Some(box_blur(d, w, h, ((w as f64 / 1600.0).round() as usize).max(1))) } else { None };
    let (sa, va, ti) = (sharp / 100.0 * 1.2, vib / 100.0, tint / 100.0 * 14.0);
    let bl = bl.as_deref();
    par_rows(d, w, |y, row| {
        for x in 0..w {
            let i = x * 4;
            let (mut b, mut g, mut r) = (row[i] as f64, row[i + 1] as f64, row[i + 2] as f64);
            if let Some(l) = &lut {
                r = l[r as usize] as f64;
                g = l[g as usize] as f64;
                b = l[b as usize] as f64;
            }
            if va != 0.0 {
                let mx = r.max(g).max(b);
                let mn = r.min(g).min(b);
                let sat = if mx > 0.0 { (mx - mn) / mx } else { 0.0 };
                let am = va * (1.0 - sat);
                let gr = (r + g + b) / 3.0;
                r += (r - gr) * am;
                g += (g - gr) * am;
                b += (b - gr) * am;
            }
            if ti != 0.0 {
                g -= ti;
                r += ti * 0.5;
                b += ti * 0.5;
            }
            if let Some(bl) = bl {
                let j = (y * w + x) * 4;
                r += sa * (r - bl[j + 2] as f64);
                g += sa * (g - bl[j + 1] as f64);
                b += sa * (b - bl[j] as f64);
            }
            row[i] = (b + 0.5).clamp(0.0, 255.0) as u8;
            row[i + 1] = (g + 0.5).clamp(0.0, 255.0) as u8;
            row[i + 2] = (r + 0.5).clamp(0.0, 255.0) as u8;
        }
    });
}

fn box_blur(s: &[u8], w: usize, h: usize, rad: usize) -> Vec<u8> {
    let mut t = vec![0u8; s.len()];
    par_rows(&mut t, w, |y, row| {
        for x in 0..w {
            for c in 0..3 {
                let (mut sum, mut n) = (0u32, 0u32);
                for xx in x.saturating_sub(rad)..=(x + rad).min(w - 1) {
                    sum += s[(y * w + xx) * 4 + c] as u32;
                    n += 1;
                }
                row[x * 4 + c] = (sum / n) as u8;
            }
        }
    });
    let mut o = vec![0u8; s.len()];
    let tt = &t;
    par_rows(&mut o, w, |y, row| {
        for x in 0..w {
            for c in 0..3 {
                let (mut sum, mut n) = (0u32, 0u32);
                for yy in y.saturating_sub(rad)..=(y + rad).min(h - 1) {
                    sum += tt[(yy * w + x) * 4 + c] as u32;
                    n += 1;
                }
                row[x * 4 + c] = (sum / n) as u8;
            }
        }
    });
    o
}

fn crop_px(c: [f32; 4], w: usize, h: usize) -> (usize, usize, usize, usize) {
    let x = ((c[0] * w as f32).round() as usize).min(w - 1);
    let y = ((c[1] * h as f32).round() as usize).min(h - 1);
    let cw = ((c[2] * w as f32).round() as usize).max(1).min(w - x);
    let ch = ((c[3] * h as f32).round() as usize).max(1).min(h - y);
    (x, y, cw, ch)
}

// ---------- saving ----------
fn save_async(hwnd: HWND, path: String, st: Ed) {
    let h = hwnd.0 as isize;
    std::thread::spawn(move || {
        unsafe {
            let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
        }
        let r = save(&path, &st);
        let b = Box::into_raw(Box::new(r));
        unsafe {
            if PostMessageW(Some(HWND(h as *mut _)), WM_APP_SAVED, WPARAM(0), LPARAM(b as isize)).is_err() {
                drop(Box::from_raw(b));
            }
        }
    });
}

fn save(path: &str, st: &Ed) -> Option<String> {
    let f = wic()?;
    let (img, _, _) = crate::thumbs::decode(&f, path, 100_000)?;
    let (mut px, mut w, mut h) = render(st, &img.px, img.w as usize, img.h as usize, false);
    drop(img);
    if let Some(c) = st.crop {
        let (x, y, cw, ch) = crop_px(c, w, h);
        let mut o = Vec::with_capacity(cw * ch * 4);
        for r in y..y + ch {
            o.extend_from_slice(&px[(r * w + x) * 4..(r * w + x + cw) * 4]);
        }
        px = o;
        w = cw;
        h = ch;
    }
    let png = { let l = lower(path); l.ends_with(".png") || l.ends_with(".svg") || l.ends_with(".svgz") };
    let p = std::path::Path::new(path);
    let dir = p.parent()?;
    let stem = p.file_stem()?.to_string_lossy().into_owned();
    let ext = if png { "png" } else { "jpg" };
    let mut out = dir.join(format!("{} (edited).{}", stem, ext));
    let mut n = 2;
    while out.exists() {
        out = dir.join(format!("{} (edited {}).{}", stem, n, ext));
        n += 1;
    }
    let os = out.to_string_lossy().into_owned();
    unsafe {
        let stream = f.CreateStream().ok()?;
        stream.InitializeFromFilename(&HSTRING::from(os.as_str()), GENERIC_WRITE.0).ok()?;
        let enc = f.CreateEncoder(if png { &GUID_ContainerFormatPng } else { &GUID_ContainerFormatJpeg }, std::ptr::null()).ok()?;
        enc.Initialize(&stream, WICBitmapEncoderNoCache).ok()?;
        let mut frame: Option<IWICBitmapFrameEncode> = None;
        let mut bag: Option<IPropertyBag2> = None;
        enc.CreateNewFrame(&mut frame, &mut bag).ok()?;
        let frame = frame?;
        if let (false, Some(bag)) = (png, &bag) {
            let name: Vec<u16> = "ImageQuality".encode_utf16().chain(std::iter::once(0)).collect();
            let opt = PROPBAG2 { pstrName: windows::core::PWSTR(name.as_ptr() as *mut _), ..Default::default() };
            let mut v = VARIANT::default();
            (*v.Anonymous.Anonymous).vt = VT_R4;
            (*v.Anonymous.Anonymous).Anonymous.fltVal = 0.92;
            let _ = bag.Write(1, &opt, &v);
        }
        frame.Initialize(bag.as_ref()).ok()?;
        frame.SetSize(w as u32, h as u32).ok()?;
        let mut fmt = if png { GUID_WICPixelFormat32bppPBGRA } else { GUID_WICPixelFormat24bppBGR };
        frame.SetPixelFormat(&mut fmt).ok()?;
        // hand WIC our premultiplied BGRA; it converts to whatever the frame accepted
        let bmp = f.CreateBitmapFromMemory(w as u32, h as u32, &GUID_WICPixelFormat32bppPBGRA, (w * 4) as u32, &px).ok()?;
        let src: IWICBitmapSource = bmp.cast().ok()?;
        let src = if fmt != GUID_WICPixelFormat32bppPBGRA {
            let cv = f.CreateFormatConverter().ok()?;
            cv.Initialize(&src, &fmt, WICBitmapDitherTypeNone, None, 0.0, WICBitmapPaletteTypeMedianCut).ok()?;
            cv.cast::<IWICBitmapSource>().ok()?
        } else {
            src
        };
        frame.WriteSource(&src, std::ptr::null()).ok()?;
        frame.Commit().ok()?;
        enc.Commit().ok()?;
    }
    Some(os)
}

pub fn on_saved(a: &mut App, r: Option<String>) {
    let Some(e) = a.editor.as_mut() else { return };
    e.saving = false;
    match r {
        Some(p) => close(a, Some(p)),
        None => {
            a.toast("Couldn't save the edited photo");
            a.inval();
        }
    }
}

// ---------- input ----------
fn slider_index(k: &str) -> Option<usize> {
    SLIDERS.iter().position(|s| s.0 == k)
}

fn set_slider(e: &mut Editor, key: &str, track: R, x: f32, lo: f32, hi: f32) {
    let t = ((x - track.x) / track.w).clamp(0.0, 1.0);
    let mut v = (lo + (hi - lo) * t).round();
    if lo < 0.0 && v.abs() <= 2.0 {
        v = 0.0; // snap to the middle
    }
    match key {
        "inten" => e.st.inten = v,
        "angle" => e.st.angle = v,
        k => {
            if let Some(i) = slider_index(k) {
                e.st.v[i] = v;
            }
        }
    }
    e.need_render = true;
}

pub fn mouse_down(a: &mut App, x: f32, y: f32, h: Option<Hit>) {
    let Some(e) = a.editor.as_mut() else { return };
    if let Some(Hit::Ed(k)) = &h {
        if let Some(key) = k.strip_prefix("sl:") {
            if let Some(&(r, _)) = a.hits.iter().rev().find(|(_, hh)| hh == h.as_ref().unwrap()) {
                let (lo, hi) = match key {
                    "inten" => (0.0, 100.0),
                    "angle" => (-45.0, 45.0),
                    k => slider_index(k).map(|i| (SLIDERS[i].2, SLIDERS[i].3)).unwrap_or((0.0, 100.0)),
                };
                let track = R::new(r.x + 8.0, r.y, r.w - 16.0, r.h);
                // double-click resets
                let now = Instant::now();
                if e.last_click.0 == *k && (now - e.last_click.1).as_millis() < 400 {
                    let mid = if lo < 0.0 { 0.0 } else if key == "inten" { 100.0 } else { 0.0 };
                    let tx = track.x + (mid - lo) / (hi - lo) * track.w;
                    set_slider(e, key, track, tx, lo, hi);
                    e.last_click = (String::new(), now);
                } else {
                    e.last_click = (k.clone(), now);
                    set_slider(e, key, track, x, lo, hi);
                    e.drag = Some(Drag::Slider(key.to_string(), track, lo, hi));
                    crate::win::capture(a.hwnd, true);
                }
                a.inval();
                return;
            }
        }
        if let Some(m) = k.strip_prefix("crop:") {
            if let Some(c) = e.st.crop {
                let mode = match m {
                    "nw" => 1,
                    "ne" => 2,
                    "sw" => 3,
                    "se" => 4,
                    _ => 0,
                };
                e.drag = Some(Drag::Crop(mode, x, y, c));
                crate::win::capture(a.hwnd, true);
                return;
            }
        }
        if k == "compare" {
            e.compare = true;
            e.need_render = true;
            a.inval();
        }
    }
}

pub fn mouse_move(a: &mut App, x: f32, y: f32) -> bool {
    let Some(e) = a.editor.as_mut() else { return false };
    match &e.drag {
        Some(Drag::Slider(k, track, lo, hi)) => {
            let (k, track, lo, hi) = (k.clone(), *track, *lo, *hi);
            set_slider(e, &k, track, x, lo, hi);
            a.inval();
            true
        }
        Some(Drag::Crop(mode, sx, sy, c0)) => {
            let (mode, sx, sy, c0) = (*mode, *sx, *sy, *c0);
            let ir = e.img_rect;
            if ir.w <= 0.0 {
                return true;
            }
            let (dx, dy) = ((x - sx) / ir.w, (y - sy) / ir.h);
            let (rw, rh) = e.st.dims(e.sw, e.sh);
            let ratio = eff_ratio(&e.st, rw, rh);
            let c = if mode == 0 {
                [(c0[0] + dx).clamp(0.0, 1.0 - c0[2]), (c0[1] + dy).clamp(0.0, 1.0 - c0[3]), c0[2], c0[3]]
            } else {
                let west = mode == 1 || mode == 3;
                let north = mode == 1 || mode == 2;
                let x1 = if west { c0[0] + dx } else { c0[0] };
                let x2 = if west { c0[0] + c0[2] } else { c0[0] + c0[2] + dx };
                let y1 = if north { c0[1] + dy } else { c0[1] };
                let y2 = if north { c0[1] + c0[3] } else { c0[1] + c0[3] + dy };
                let (x1, x2, y1, y2) = (x1.clamp(0.0, 1.0), x2.clamp(0.0, 1.0), y1.clamp(0.0, 1.0), y2.clamp(0.0, 1.0));
                let mut w = (x2 - x1).abs().max(0.05);
                let mut h = (y2 - y1).abs().max(0.05);
                if ratio > 0.0 {
                    h = w * rw as f32 / (rh as f32 * ratio);
                    if h > 1.0 {
                        h = 1.0;
                        w = h * rh as f32 * ratio / rw as f32;
                    }
                }
                let ax = if west { c0[0] + c0[2] } else { c0[0] };
                let ay = if north { c0[1] + c0[3] } else { c0[1] };
                let cx = if west { ax - w } else { ax };
                let cy = if north { ay - h } else { ay };
                [cx.clamp(0.0, 1.0 - w), cy.clamp(0.0, 1.0 - h), w, h]
            };
            e.st.crop = Some(c);
            a.inval();
            true
        }
        None => false,
    }
}

pub fn mouse_up(a: &mut App, x: f32, y: f32) {
    let pressed = a.press.take();
    let Some(e) = a.editor.as_mut() else { return };
    if e.compare {
        e.compare = false;
        e.need_render = true;
    }
    if e.drag.take().is_some() {
        a.inval();
        return;
    }
    let h = a.hit_at(x, y);
    if h.is_none() || h != pressed {
        a.inval();
        return;
    }
    click(a, h.unwrap());
    a.inval();
}

fn eff_ratio(s: &Ed, w: usize, h: usize) -> f32 {
    match s.asp {
        Some(i) => {
            let r = ASPECTS[i].1;
            if r == -1.0 {
                if s.swapped {
                    h as f32 / w as f32
                } else {
                    w as f32 / h as f32
                }
            } else if r > 0.0 && s.swapped {
                1.0 / r
            } else {
                r.max(0.0)
            }
        }
        None => 0.0,
    }
}

fn apply_aspect(e: &mut Editor) {
    let (w, h) = e.st.dims(e.sw, e.sh);
    let r = eff_ratio(&e.st, w, h);
    if e.st.asp.is_none() {
        return;
    }
    let ia = w as f32 / h as f32;
    let (cw, ch) = if r == 0.0 {
        (0.8, 0.8)
    } else if r >= ia {
        (0.9, 0.9 * ia / r)
    } else {
        (0.9 * r / ia, 0.9)
    };
    e.st.crop = Some([(1.0 - cw) / 2.0, (1.0 - ch) / 2.0, cw, ch]);
}

fn auto_enhance(e: &mut Editor) {
    let (pw, ph) = (e.sw, e.sh);
    let mut hist = [0u32; 256];
    let mut sum = 0.0;
    let mut n = 0u32;
    for y in 0..128 {
        for x in 0..128 {
            let (sx, sy) = (x * pw / 128, y * ph / 128);
            let i = (sy * pw + sx) * 4;
            let l = (0.299 * e.src[i + 2] as f64 + 0.587 * e.src[i + 1] as f64 + 0.114 * e.src[i] as f64).round() as usize;
            hist[l.min(255)] += 1;
            sum += l as f64;
            n += 1;
        }
    }
    let mean = sum / n as f64;
    let (mut lo, mut hi, mut acc) = (0usize, 255usize, 0u32);
    for (i, c) in hist.iter().enumerate() {
        acc += c;
        if acc as f64 > n as f64 * 0.01 {
            lo = i;
            break;
        }
    }
    acc = 0;
    for i in (0..256).rev() {
        acc += hist[i];
        if acc as f64 > n as f64 * 0.01 {
            hi = i;
            break;
        }
    }
    let set = |e: &mut Editor, k: &str, v: f64| {
        if let Some(i) = slider_index(k) {
            e.st.v[i] = v.clamp(-100.0, 100.0).round() as f32;
        }
    };
    set(e, "c", ((255.0 / (hi as f64 - lo as f64).max(60.0) - 1.0) * 70.0).clamp(0.0, 40.0));
    set(e, "b", (118.0 - mean) / 118.0 * 40.0);
    set(e, "sat", 12.0);
    set(e, "bp", if lo > 8 { (lo as f64 / 3.0).min(25.0) } else { 0.0 });
    e.need_render = true;
}

fn click(a: &mut App, h: Hit) {
    let hwnd = a.hwnd;
    if let Hit::Cap(k) = h {
        match k {
            0 => unsafe {
                let _ = windows::Win32::UI::WindowsAndMessaging::ShowWindow(hwnd, windows::Win32::UI::WindowsAndMessaging::SW_MINIMIZE);
            },
            1 => crate::win::toggle_max(hwnd),
            _ => unsafe {
                let _ = PostMessageW(Some(hwnd), windows::Win32::UI::WindowsAndMessaging::WM_CLOSE, WPARAM(0), LPARAM(0));
            },
        }
        return;
    }
    let Hit::Ed(k) = h else { return };
    let Some(e) = a.editor.as_mut() else { return };
    let k = k.as_str();
    match k {
        "cancel" => {
            if e.st.dirty() {
                e.warn = true;
            } else {
                close(a, None);
            }
            return;
        }
        "keep" => e.warn = false,
        "discard" => {
            close(a, None);
            return;
        }
        "done" => {
            if e.saving {
                return;
            }
            if !e.st.dirty() {
                close(a, None);
                return;
            }
            e.saving = true;
            save_async(hwnd, e.path.clone(), e.st.clone());
        }
        "revert" => {
            let rot = 0;
            e.st = Ed { rot, ..Ed::default() };
            e.need_render = true;
        }
        "auto" => auto_enhance(e),
        "swap" => {
            if e.st.asp.is_some() {
                e.st.swapped = !e.st.swapped;
                apply_aspect(e);
            }
        }
        "rotl" | "rotr" => {
            e.st.rot = (e.st.rot + if k == "rotl" { 270 } else { 90 }) % 360;
            if e.st.crop.is_some() {
                apply_aspect(e);
                if e.st.asp.is_none() {
                    e.st.crop = None;
                }
            }
            e.need_render = true;
        }
        "fliph" => {
            e.st.flip_h = !e.st.flip_h;
            e.need_render = true;
        }
        "flipv" => {
            e.st.flip_v = !e.st.flip_v;
            e.need_render = true;
        }
        _ => {
            if let Some(t) = k.strip_prefix("tab:") {
                e.tab = t.parse().unwrap_or(0);
                e.scroll = 0.0;
            } else if let Some(i) = k.strip_prefix("en:") {
                let i: usize = i.parse().unwrap_or(0);
                e.st.en[i] = !e.st.en[i];
                e.need_render = true;
            } else if let Some(i) = k.strip_prefix("flt:") {
                e.st.filter = i.parse().unwrap_or(0);
                e.need_render = true;
            } else if let Some(i) = k.strip_prefix("asp:") {
                let i: usize = i.parse().unwrap_or(0);
                if ASPECTS[i].1 == -2.0 {
                    e.st.asp = None;
                    e.st.crop = None;
                } else {
                    e.st.asp = Some(i);
                    e.st.swapped = false;
                    apply_aspect(e);
                }
            }
        }
    }
}

pub fn key(a: &mut App, vk: u16) -> bool {
    let Some(e) = a.editor.as_mut() else { return false };
    if vk == VK_ESCAPE.0 {
        if e.warn {
            e.warn = false;
        } else if e.st.dirty() {
            e.warn = true;
        } else {
            close(a, None);
            return true;
        }
        a.inval();
        return true;
    }
    if vk == 0x43 && !e.compare {
        e.compare = true;
        e.need_render = true;
        a.inval();
        return true;
    }
    true
}

pub fn key_up(a: &mut App, vk: u16) {
    if let Some(e) = a.editor.as_mut() {
        if vk == 0x43 && e.compare {
            e.compare = false;
            e.need_render = true;
            a.inval();
        }
    }
}

pub fn wheel(a: &mut App, delta: f32, x: f32) {
    if let Some(e) = a.editor.as_mut() {
        if x > a.w - PANEL_W {
            e.scroll = (e.scroll - delta / 120.0 * 60.0).max(0.0);
            a.inval();
        }
    }
}

// ---------- painting ----------
pub fn paint(a: &mut App, dt: f32) {
    let p = Pal::new(true);
    let bg = C::hex(0x1C1C1E);
    let panel = C::hex(0x242426);
    let full = R::new(0.0, 0.0, a.w, a.h);
    a.g.fill(full, bg);
    a.hits.push((full, Hit::Block));
    let Some(mut e) = a.editor.take() else { return };
    // (re)render the preview
    if e.need_render || e.prev.is_none() || e.gen != a.g.gen {
        let (px, w, h) = render(&e.st, &e.src, e.sw, e.sh, e.compare);
        e.prev = a.g.bitmap(w as u32, h as u32, &px);
        e.need_render = false;
        e.gen = a.g.gen;
        if e.filters.is_empty() || e.filters.iter().any(|f| f.is_none()) {
            e.filters.clear();
        }
    }
    // top bar
    let band = R::new(0.0, 0.0, a.w, TB_H);
    a.g.fill(band, bg);
    a.hits.push((band, Hit::Drag));
    let hov = |a: &App, k: &str| matches!(&a.hover, Some(Hit::Ed(s)) if s == k);
    let cancel = R::new(14.0, TITLE_H + 7.0, 76.0, 30.0);
    if hov(a, "cancel") {
        a.g.rr(cancel, 8.0, p.hover);
    }
    a.g.text("Cancel", cancel, 13.0, 500, p.text, Al::C);
    a.hits.push((cancel, Hit::Ed("cancel".into())));
    // tabs
    let labels = ["Adjust", "Filters", "Crop"];
    let tw: f32 = 86.0;
    let seg = R::new((a.w - PANEL_W - tw * 3.0 - 8.0) / 2.0, TITLE_H + 5.0, tw * 3.0 + 8.0, 34.0);
    a.g.rr(seg, 17.0, p.pill);
    a.g.rr_line(seg, 17.0, p.pill_line, 1.0);
    for (i, l) in labels.iter().enumerate() {
        let r = R::new(seg.x + 4.0 + tw * i as f32, seg.y + 3.0, tw, 28.0);
        if e.tab as usize == i {
            a.g.rr(r, 14.0, p.seg);
        }
        let k = format!("tab:{}", i);
        let c = if e.tab as usize == i || hov(a, &k) { p.text } else { p.sub };
        a.g.text(l, r, 12.5, 500, c, Al::C);
        a.hits.push((r, Hit::Ed(k)));
    }
    // right: revert, compare, auto, done
    let mut rx = a.w - 14.0;
    let done = R::new(rx - 78.0, TITLE_H + 7.0, 78.0, 30.0);
    rx = done.x - 8.0;
    a.g.rr(done, 15.0, if hov(a, "done") { YELLOW.lerp(C::hex(0xFFFFFF), 0.15) } else { YELLOW });
    a.g.text(if e.saving { "Saving\u{2026}" } else { "Done" }, done, 13.0, 600, C::hex(0x1C1C1E), Al::C);
    a.hits.push((done, Hit::Ed("done".into())));
    for (ic, k, tip) in [("wand", "auto", ""), ("photos", "compare", "")] {
        let r = R::new(rx - 32.0, TITLE_H + 8.0, 32.0, 28.0);
        let _ = tip;
        if hov(a, k) || (k == "compare" && e.compare) {
            a.g.rr(r, 14.0, p.hover.a(2.0));
        }
        a.g.icon(ic, r.cx(), r.cy(), 17.0, if hov(a, k) { p.text } else { p.sub }, 1.4, None);
        a.hits.push((r, Hit::Ed(k.into())));
        rx = r.x - 4.0;
    }
    if e.st.dirty() {
        let w = a.g.text_w("Revert to Original", 12.5, 500) + 20.0;
        let r = R::new(rx - w, TITLE_H + 8.0, w, 28.0);
        if hov(a, "revert") {
            a.g.rr(r, 14.0, p.hover);
        }
        a.g.text("Revert to Original", r, 12.5, 500, YELLOW, Al::C);
        a.hits.push((r, Hit::Ed("revert".into())));
    }
    // stage
    let stage = R::new(0.0, TB_H, a.w - PANEL_W, a.h - TB_H);
    if let Some(b) = &e.prev {
        let (bw, bh) = (b.w as f32, b.h as f32);
        let show_crop_only = e.tab != 2 && e.st.crop.is_some();
        let (src, sw_, sh_) = if show_crop_only {
            let c = e.st.crop.unwrap();
            (R::new(c[0] * bw, c[1] * bh, c[2] * bw, c[3] * bh), c[2] * bw, c[3] * bh)
        } else {
            (R::new(0.0, 0.0, bw, bh), bw, bh)
        };
        let k = ((stage.w - 80.0) / sw_).min((stage.h - 80.0) / sh_).max(0.01);
        let (dw, dh) = (sw_ * k, sh_ * k);
        let d = R::new(stage.x + (stage.w - dw) / 2.0, stage.y + (stage.h - dh) / 2.0, dw, dh);
        a.g.image_src(b, d, src, 1.0, true);
        e.img_rect = d;
        if e.tab == 2 {
            if let Some(c) = e.st.crop {
                let (x, y, w, h) = (d.x + c[0] * d.w, d.y + c[1] * d.h, c[2] * d.w, c[3] * d.h);
                let dim = C(0.0, 0.0, 0.0, 0.55);
                a.g.fill(R::new(d.x, d.y, d.w, y - d.y), dim);
                a.g.fill(R::new(d.x, y + h, d.w, d.b() - y - h), dim);
                a.g.fill(R::new(d.x, y, x - d.x, h), dim);
                a.g.fill(R::new(x + w, y, d.r() - x - w, h), dim);
                for f in [1.0 / 3.0, 2.0 / 3.0] {
                    a.g.line(x + w * f, y, x + w * f, y + h, C(1.0, 1.0, 1.0, 0.5), 1.0);
                    a.g.line(x, y + h * f, x + w, y + h * f, C(1.0, 1.0, 1.0, 0.5), 1.0);
                }
                a.g.rr_line(R::new(x, y, w, h), 0.0, C::hex(0xFFFFFF), 1.5);
                a.hits.push((R::new(x, y, w, h), Hit::Ed("crop:move".into())));
                for (nm, hx, hy) in [("nw", x, y), ("ne", x + w, y), ("sw", x, y + h), ("se", x + w, y + h)] {
                    a.g.ellipse(hx, hy, 8.0, C(0.0, 0.0, 0.0, 0.4));
                    a.g.ellipse(hx, hy, 7.0, C::hex(0xFFFFFF));
                    a.hits.push((R::new(hx - 11.0, hy - 11.0, 22.0, 22.0), Hit::Ed(format!("crop:{}", nm))));
                }
            }
        }
    }
    // panel
    let pr = R::new(a.w - PANEL_W, TB_H, PANEL_W, a.h - TB_H);
    a.g.fill(pr, panel);
    a.g.fill(R::new(pr.x, pr.y, 1.0, pr.h), p.line);
    a.hits.push((pr, Hit::Block));
    a.g.clip(pr);
    let x0 = pr.x + 18.0;
    let iw = PANEL_W - 36.0;
    let mut y = pr.y + 14.0 - e.scroll;
    let slider = |a: &mut App, e: &Editor, key: &str, label: &str, v: f32, lo: f32, hi: f32, unit: &str, y: &mut f32, on: bool| {
        a.g.text(label, R::new(x0, *y, iw - 60.0, 18.0), 12.5, 400, if on { p.text } else { p.faint }, Al::L);
        a.g.text(&format!("{}{}", v as i32, unit), R::new(x0 + iw - 60.0, *y, 60.0, 18.0), 12.0, 500, if v != 0.0 && on { YELLOW } else { p.sub }, Al::Rt);
        let track = R::new(x0, *y + 22.0, iw, 16.0);
        let t = ((v - lo) / (hi - lo)).clamp(0.0, 1.0);
        let ty = track.cy();
        a.g.rr(R::new(track.x, ty - 1.5, track.w, 3.0), 1.5, C(1.0, 1.0, 1.0, 0.16));
        let zero: f32 = if lo < 0.0 { 0.5 } else { 0.0 };
        let (s0, s1) = (zero.min(t), zero.max(t));
        a.g.rr(R::new(track.x + track.w * s0, ty - 1.5, track.w * (s1 - s0), 3.0), 1.5, if on { YELLOW } else { p.faint });
        let kx = track.x + track.w * t;
        a.g.ellipse(kx, ty, 8.0, C::hex(0xFFFFFF));
        let _ = e;
        a.hits.push((R::new(track.x - 8.0, track.y - 4.0, track.w + 16.0, track.h + 8.0), Hit::Ed(format!("sl:{}", key))));
        *y += 50.0;
    };
    match e.tab {
        0 => {
            for (si, sec) in SECTIONS.iter().enumerate() {
                let on = e.st.en[si];
                a.g.text(sec, R::new(x0, y, iw - 50.0, 22.0), 13.5, 700, p.text, Al::L);
                // enable switch
                let sr = R::new(x0 + iw - 36.0, y + 2.0, 36.0, 20.0);
                a.g.rr(sr, 10.0, if on { C::hex(0x34C759) } else { C(1.0, 1.0, 1.0, 0.2) });
                a.g.ellipse(if on { sr.r() - 10.0 } else { sr.x + 10.0 }, sr.cy(), 8.0, C::hex(0xFFFFFF));
                a.hits.push((sr, Hit::Ed(format!("en:{}", si))));
                y += 32.0;
                for (i, s) in SLIDERS.iter().enumerate() {
                    if s.4 == si {
                        let v = e.st.v[i];
                        slider(a, &e, s.0, s.1, v, s.2, s.3, "", &mut y, on);
                    }
                }
                y += 8.0;
                a.g.fill(R::new(x0, y - 6.0, iw, 1.0), p.line);
                y += 6.0;
            }
        }
        1 => {
            // filter swatches (rendered once from a small copy of the photo)
            if e.filters.is_empty() {
                let tw = 120usize;
                let s = tw as f32 / e.sw.max(e.sh) as f32;
                let (w, h) = (((e.sw as f32 * s) as usize).max(1), ((e.sh as f32 * s) as usize).max(1));
                let mut small = vec![0u8; w * h * 4];
                for yy in 0..h {
                    for xx in 0..w {
                        let (sx, sy) = (xx * e.sw / w, yy * e.sh / h);
                        small[(yy * w + xx) * 4..(yy * w + xx) * 4 + 4].copy_from_slice(&e.src[(sy * e.sw + sx) * 4..(sy * e.sw + sx) * 4 + 4]);
                    }
                }
                for fi in 0..FILTERS.len() {
                    let st = Ed { filter: fi, rot: e.st.rot, ..Ed::default() };
                    let (px, ow, oh) = render(&st, &small, w, h, false);
                    e.filters.push(a.g.bitmap(ow as u32, oh as u32, &px));
                }
            }
            let cw = (iw - 10.0) / 2.0;
            for (fi, (name, _)) in FILTERS.iter().enumerate() {
                let col = fi % 2;
                let r = R::new(x0 + col as f32 * (cw + 10.0), y, cw, cw * 0.75);
                if let Some(Some(b)) = e.filters.get(fi) {
                    a.g.image_rr(b, r, 8.0);
                }
                let sel = e.st.filter == fi;
                if sel {
                    a.g.rr_line(R::new(r.x - 2.0, r.y - 2.0, r.w + 4.0, r.h + 4.0), 10.0, YELLOW, 2.0);
                }
                a.g.text(name, R::new(r.x, r.b() + 4.0, r.w, 18.0), 12.0, 500, if sel { p.text } else { p.sub }, Al::C);
                a.hits.push((R::new(r.x, r.y, r.w, r.h + 22.0), Hit::Ed(format!("flt:{}", fi))));
                if col == 1 || fi == FILTERS.len() - 1 {
                    y += cw * 0.75 + 32.0;
                }
            }
            if e.st.filter != 0 {
                y += 4.0;
                let v = e.st.inten;
                slider(a, &e, "inten", "Intensity", v, 0.0, 100.0, "%", &mut y, true);
            }
        }
        _ => {
            a.g.text("Aspect", R::new(x0, y, iw, 18.0), 11.5, 600, p.faint, Al::L);
            y += 24.0;
            let mut x = x0;
            for (i, (name, _)) in ASPECTS.iter().enumerate() {
                let w = a.g.text_w(name, 12.0, 500) + 22.0;
                if x + w > x0 + iw {
                    x = x0;
                    y += 34.0;
                }
                let r = R::new(x, y, w, 28.0);
                let on = e.st.asp == Some(i) || (e.st.asp.is_none() && i == 0);
                let k = format!("asp:{}", i);
                a.g.rr(r, 14.0, if on { C::hex(0x636366) } else if hov(a, &k) { C(1.0, 1.0, 1.0, 0.16) } else { C(1.0, 1.0, 1.0, 0.1) });
                a.g.text(name, r, 12.0, 500, p.text, Al::C);
                a.hits.push((r, Hit::Ed(k)));
                x += w + 6.0;
            }
            y += 40.0;
            let sr = R::new(x0, y, 140.0, 28.0);
            a.g.rr(sr, 8.0, if hov(a, "swap") { C(1.0, 1.0, 1.0, 0.16) } else { C(1.0, 1.0, 1.0, 0.1) });
            a.g.text("Swap orientation", sr, 12.0, 500, p.text, Al::C);
            a.hits.push((sr, Hit::Ed("swap".into())));
            y += 44.0;
            a.g.text("Orientation", R::new(x0, y, iw, 18.0), 11.5, 600, p.faint, Al::L);
            y += 24.0;
            for (i, (ic, k)) in [("rotL", "rotl"), ("rotR", "rotr"), ("flipH", "fliph"), ("flipH", "flipv")].iter().enumerate() {
                let r = R::new(x0 + i as f32 * 42.0, y, 36.0, 32.0);
                a.g.rr(r, 8.0, if hov(a, k) { C(1.0, 1.0, 1.0, 0.16) } else { C(1.0, 1.0, 1.0, 0.1) });
                if *k == "flipv" {
                    a.g.transform(crate::gfx::rot_scale(90.0, 1.0, r.cx(), r.cy(), 0.0, 0.0));
                }
                a.g.icon(ic, r.cx(), r.cy(), 18.0, p.text, 1.4, None);
                a.g.transform(crate::gfx::ident());
                a.hits.push((r, Hit::Ed((*k).into())));
            }
            y += 50.0;
            a.g.text("Straighten", R::new(x0, y, iw, 18.0), 11.5, 600, p.faint, Al::L);
            y += 24.0;
            let v = e.st.angle;
            slider(a, &e, "angle", "Angle", v, -45.0, 45.0, "\u{00B0}", &mut y, true);
        }
    }
    let content_h = y + e.scroll - pr.y;
    e.scroll = e.scroll.min((content_h - pr.h + 20.0).max(0.0));
    a.g.unclip();
    // discard confirmation
    if e.warn {
        let w = 380.0;
        let r = R::new((a.w - PANEL_W - w) / 2.0, TB_H + 12.0, w, 46.0);
        a.g.shadow(r, 10.0, 4.0, 12.0, 0.4);
        a.g.rr(r, 10.0, C::hex(0x2C2C2E));
        a.g.rr_line(r, 10.0, p.line, 1.0);
        a.g.text("Discard your changes?", R::new(r.x + 14.0, r.y, 180.0, r.h), 13.0, 500, p.text, Al::L);
        let keep = R::new(r.r() - 196.0, r.y + 9.0, 104.0, 28.0);
        let disc = R::new(r.r() - 84.0, r.y + 9.0, 72.0, 28.0);
        a.g.rr(keep, 7.0, C(1.0, 1.0, 1.0, if hov(a, "keep") { 0.18 } else { 0.1 }));
        a.g.text("Keep editing", keep, 12.5, 500, p.text, Al::C);
        a.g.rr(disc, 7.0, if hov(a, "discard") { C::hex(0xFF5A50) } else { C::hex(0xFF3B30) });
        a.g.text("Discard", disc, 12.5, 600, C::hex(0xFFFFFF), Al::C);
        a.hits.push((r, Hit::Block));
        a.hits.push((keep, Hit::Ed("keep".into())));
        a.hits.push((disc, Hit::Ed("discard".into())));
    }
    let _ = dt;
    a.editor = Some(e);
    let _ = (PCWSTR::null(), Instant::now());
}
