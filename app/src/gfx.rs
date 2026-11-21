// Direct2D + DirectWrite drawing helpers. All coordinates are DIPs.
use std::collections::HashMap;
use std::sync::atomic::{AtomicU32, Ordering as AtOrd};

/// Text size percentage (90/100/115/130), set from App settings.
pub static TEXT_PCT: AtomicU32 = AtomicU32::new(100);
fn scaled(size: f32) -> f32 {
    size * TEXT_PCT.load(AtOrd::Relaxed) as f32 / 100.0
}
use windows::core::{w, Interface, HSTRING, PCWSTR};
use windows::Win32::Foundation::HWND;
use windows::Win32::Graphics::Direct2D::Common::*;
use windows::Win32::Graphics::Direct2D::*;
use windows::Win32::Graphics::DirectWrite::*;
use windows::Win32::Graphics::Dxgi::Common::DXGI_FORMAT_B8G8R8A8_UNORM;
use windows_numerics::{Matrix3x2, Vector2};

#[derive(Clone, Copy, PartialEq, Debug)]
pub struct C(pub f32, pub f32, pub f32, pub f32);
impl C {
    pub const fn hex(v: u32) -> C {
        C(((v >> 16) & 255) as f32 / 255.0, ((v >> 8) & 255) as f32 / 255.0, (v & 255) as f32 / 255.0, 1.0)
    }
    pub const fn hexa(v: u32, a: f32) -> C {
        C(((v >> 16) & 255) as f32 / 255.0, ((v >> 8) & 255) as f32 / 255.0, (v & 255) as f32 / 255.0, a)
    }
    pub fn a(self, a: f32) -> C {
        C(self.0, self.1, self.2, self.3 * a)
    }
    pub fn lerp(self, o: C, t: f32) -> C {
        let t = t.clamp(0.0, 1.0);
        C(self.0 + (o.0 - self.0) * t, self.1 + (o.1 - self.1) * t, self.2 + (o.2 - self.2) * t, self.3 + (o.3 - self.3) * t)
    }
    pub fn colorref(self) -> u32 {
        let c = |v: f32| (v * 255.0).round() as u32;
        c(self.0) | (c(self.1) << 8) | (c(self.2) << 16)
    }
}

#[derive(Clone, Copy, Default, Debug, PartialEq)]
pub struct R {
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
}
impl R {
    pub const fn new(x: f32, y: f32, w: f32, h: f32) -> R {
        R { x, y, w, h }
    }
    pub fn contains(&self, px: f32, py: f32) -> bool {
        px >= self.x && py >= self.y && px < self.x + self.w && py < self.y + self.h
    }
    pub fn r(&self) -> f32 {
        self.x + self.w
    }
    pub fn b(&self) -> f32 {
        self.y + self.h
    }
    pub fn cx(&self) -> f32 {
        self.x + self.w / 2.0
    }
    pub fn cy(&self) -> f32 {
        self.y + self.h / 2.0
    }
    pub fn inset(&self, d: f32) -> R {
        R::new(self.x + d, self.y + d, (self.w - 2.0 * d).max(0.0), (self.h - 2.0 * d).max(0.0))
    }
    fn d2(&self) -> D2D_RECT_F {
        D2D_RECT_F { left: self.x, top: self.y, right: self.x + self.w, bottom: self.y + self.h }
    }
}

/// Moves a COM pointer to another thread. Only used where the object is free-threaded.
pub struct SendPtr<T>(pub T);
unsafe impl<T> Send for SendPtr<T> {}

pub struct Bmp {
    pub b: ID2D1Bitmap,
    pub w: u32,
    pub h: u32,
}

#[derive(Clone, Copy, PartialEq)]
pub enum Al {
    L,
    C,
    Rt,
}

pub struct Gfx {
    pub factory: ID2D1Factory,
    pub dw: IDWriteFactory,
    pub rt: Option<ID2D1HwndRenderTarget>,
    dc: Option<ID2D1DeviceContext>,
    brush: Option<ID2D1SolidColorBrush>,
    round: Option<ID2D1StrokeStyle>,
    formats: HashMap<(u32, u32, u8, bool), IDWriteTextFormat>,
    widths: HashMap<(String, u32, u32), f32>,
    icons: HashMap<&'static str, ID2D1PathGeometry>,
    pub scale: f32,
    pub gen: u32, // bumps when the render target is recreated (all bitmaps become invalid)
    font: HSTRING,
}

impl Gfx {
    pub fn new() -> Gfx {
        unsafe {
            let factory: ID2D1Factory = D2D1CreateFactory(D2D1_FACTORY_TYPE_MULTI_THREADED, None).expect("d2d");
            let dw: IDWriteFactory = DWriteCreateFactory(DWRITE_FACTORY_TYPE_SHARED).expect("dwrite");
            let round = factory
                .CreateStrokeStyle(&D2D1_STROKE_STYLE_PROPERTIES { startCap: D2D1_CAP_STYLE_ROUND, endCap: D2D1_CAP_STYLE_ROUND, dashCap: D2D1_CAP_STYLE_ROUND, lineJoin: D2D1_LINE_JOIN_ROUND, miterLimit: 10.0, dashStyle: D2D1_DASH_STYLE_SOLID, dashOffset: 0.0 }, None)
                .ok();
            Gfx { factory, dw, rt: None, dc: None, brush: None, round, formats: HashMap::new(), widths: HashMap::new(), icons: HashMap::new(), scale: 1.0, gen: 0, font: HSTRING::from("Segoe UI Variable Text") }
        }
    }

    /// Create the window's render target. Safe on any thread (the factory is multi-threaded), so
    /// startup creates it in parallel with loading the library.
    pub fn create_rt(factory: &ID2D1Factory, hwnd: HWND, pw: u32, ph: u32, scale: f32, software: bool) -> Option<ID2D1HwndRenderTarget> {
        unsafe {
            let props = D2D1_RENDER_TARGET_PROPERTIES {
                r#type: if software { D2D1_RENDER_TARGET_TYPE_SOFTWARE } else { D2D1_RENDER_TARGET_TYPE_DEFAULT },
                pixelFormat: D2D1_PIXEL_FORMAT { format: DXGI_FORMAT_B8G8R8A8_UNORM, alphaMode: D2D1_ALPHA_MODE_IGNORE },
                dpiX: 96.0 * scale,
                dpiY: 96.0 * scale,
                ..Default::default()
            };
            let hp = D2D1_HWND_RENDER_TARGET_PROPERTIES { hwnd, pixelSize: D2D_SIZE_U { width: pw.max(1), height: ph.max(1) }, presentOptions: D2D1_PRESENT_OPTIONS_NONE };
            factory.CreateHwndRenderTarget(&props, &hp).ok()
        }
    }

    pub fn attach(&mut self, rt: ID2D1HwndRenderTarget) {
        unsafe {
            rt.SetDpi(96.0 * self.scale, 96.0 * self.scale);
            rt.SetTextAntialiasMode(D2D1_TEXT_ANTIALIAS_MODE_GRAYSCALE);
            self.brush = rt.CreateSolidColorBrush(&D2D1_COLOR_F { r: 0.0, g: 0.0, b: 0.0, a: 1.0 }, None).ok();
            self.dc = rt.cast::<ID2D1DeviceContext>().ok();
        }
        self.rt = Some(rt);
        self.gen = self.gen.wrapping_add(1);
    }

    pub fn ensure(&mut self, hwnd: HWND, pw: u32, ph: u32, software: bool) -> bool {
        if self.rt.is_some() {
            return true;
        }
        match Gfx::create_rt(&self.factory, hwnd, pw, ph, self.scale, software) {
            Some(rt) => {
                self.attach(rt);
                true
            }
            None => false,
        }
    }

    /// Load fonts and build the common text formats ahead of the first frame.
    pub fn warm(&mut self) {
        for (s, w) in [(13.0, 400), (16.0, 700), (12.5, 500), (11.5, 600), (15.0, 700), (12.0, 400)] {
            let _ = self.text_w("Library", s, w);
            let _ = self.format(s, w, Al::L, false);
        }
        for n in ["photos", "heart", "clock", "shot", "anim", "folder", "eyeoff", "sidebar", "refresh", "minus", "plus", "gear", "search", "winMin", "winMax", "x"] {
            let _ = self.geo(n);
        }
    }

    /// Release Direct2D's internal caches (after big bitmaps were freed).
    pub fn clear_caches(&self) {
        if let Some(dc) = &self.dc {
            unsafe {
                if let Ok(d) = dc.GetDevice() {
                    d.ClearResources(0);
                }
            }
        }
    }

    pub fn drop_target(&mut self) {
        self.rt = None;
        self.dc = None;
        self.brush = None;
    }

    pub fn resize(&mut self, pw: u32, ph: u32) {
        if let Some(rt) = &self.rt {
            unsafe {
                let _ = rt.Resize(&D2D_SIZE_U { width: pw.max(1), height: ph.max(1) });
            }
        }
    }

    pub fn set_scale(&mut self, s: f32) {
        self.scale = s;
        if let Some(rt) = &self.rt {
            unsafe { rt.SetDpi(96.0 * s, 96.0 * s) };
        }
    }

    pub fn begin(&self, bg: C) {
        if let Some(rt) = &self.rt {
            unsafe {
                rt.BeginDraw();
                rt.SetTransform(&ident());
                rt.Clear(Some(&col(bg)));
            }
        }
    }
    /// Returns false when the device was lost and the target must be recreated.
    pub fn end(&mut self) -> bool {
        let r = self.rt.as_ref().map(|rt| unsafe { rt.EndDraw(None, None) });
        if let Some(Err(e)) = r {
            if e.code() == windows::core::HRESULT(0x8899000Cu32 as i32) {
                self.drop_target();
                return false;
            }
        }
        true
    }

    fn b(&self, c: C) -> Option<&ID2D1SolidColorBrush> {
        let b = self.brush.as_ref()?;
        unsafe { b.SetColor(&col(c)) };
        Some(b)
    }

    pub fn fill(&self, r: R, c: C) {
        if let (Some(rt), Some(b)) = (&self.rt, self.b(c)) {
            unsafe { rt.FillRectangle(&r.d2(), b) };
        }
    }
    pub fn rr(&self, r: R, rad: f32, c: C) {
        if c.3 <= 0.0 {
            return;
        }
        if let (Some(rt), Some(b)) = (&self.rt, self.b(c)) {
            unsafe { rt.FillRoundedRectangle(&D2D1_ROUNDED_RECT { rect: r.d2(), radiusX: rad, radiusY: rad }, b) };
        }
    }
    pub fn rr_line(&self, r: R, rad: f32, c: C, wdt: f32) {
        if let (Some(rt), Some(b)) = (&self.rt, self.b(c)) {
            let h = wdt / 2.0;
            let rr = R::new(r.x + h, r.y + h, r.w - wdt, r.h - wdt);
            unsafe { rt.DrawRoundedRectangle(&D2D1_ROUNDED_RECT { rect: rr.d2(), radiusX: rad, radiusY: rad }, b, wdt, None) };
        }
    }
    pub fn ellipse(&self, cx: f32, cy: f32, rx: f32, c: C) {
        if let (Some(rt), Some(b)) = (&self.rt, self.b(c)) {
            unsafe { rt.FillEllipse(&D2D1_ELLIPSE { point: Vector2 { X: cx, Y: cy }, radiusX: rx, radiusY: rx }, b) };
        }
    }
    pub fn line(&self, x0: f32, y0: f32, x1: f32, y1: f32, c: C, w: f32) {
        if let (Some(rt), Some(b)) = (&self.rt, self.b(c)) {
            unsafe { rt.DrawLine(Vector2 { X: x0, Y: y0 }, Vector2 { X: x1, Y: y1 }, b, w, self.round.as_ref()) };
        }
    }
    /// Soft drop shadow made from a few translucent rounded rects (no blur effect needed).
    pub fn shadow(&self, r: R, rad: f32, dy: f32, spread: f32, a: f32) {
        let steps = 4;
        for i in 0..steps {
            let k = (i + 1) as f32 / steps as f32;
            let g = spread * k;
            self.rr(R::new(r.x - g * 0.5, r.y + dy - g * 0.5 + 0.5, r.w + g, r.h + g), rad + g * 0.5, C(0.0, 0.0, 0.0, a / steps as f32 * (1.2 - k)));
        }
    }

    /// Vertical gradient in a rounded rectangle.
    pub fn grad_v(&self, r: R, rad: f32, top: C, bottom: C) {
        let Some(rt) = &self.rt else { return };
        unsafe {
            let stops = [D2D1_GRADIENT_STOP { position: 0.0, color: col(top) }, D2D1_GRADIENT_STOP { position: 1.0, color: col(bottom) }];
            let Ok(coll) = rt.CreateGradientStopCollection(&stops, D2D1_GAMMA_2_2, D2D1_EXTEND_MODE_CLAMP) else { return };
            let props = D2D1_LINEAR_GRADIENT_BRUSH_PROPERTIES { startPoint: Vector2 { X: r.x, Y: r.y }, endPoint: Vector2 { X: r.x, Y: r.b() } };
            if let Ok(b) = rt.CreateLinearGradientBrush(&props, None, &coll) {
                rt.FillRoundedRectangle(&D2D1_ROUNDED_RECT { rect: r.d2(), radiusX: rad, radiusY: rad }, &b);
            }
        }
    }

    pub fn clip(&self, r: R) {
        if let Some(rt) = &self.rt {
            unsafe { rt.PushAxisAlignedClip(&r.d2(), D2D1_ANTIALIAS_MODE_ALIASED) };
        }
    }
    pub fn unclip(&self) {
        if let Some(rt) = &self.rt {
            unsafe { rt.PopAxisAlignedClip() };
        }
    }
    pub fn transform(&self, m: Matrix3x2) {
        if let Some(rt) = &self.rt {
            unsafe { rt.SetTransform(&m) };
        }
    }

    // ---------- text ----------
    fn format(&mut self, size: f32, weight: u32, al: Al, wrap: bool) -> Option<IDWriteTextFormat> {
        let key = ((size * 10.0) as u32, weight, al as u8, wrap);
        if let Some(f) = self.formats.get(&key) {
            return Some(f.clone());
        }
        unsafe {
            let f = self.dw.CreateTextFormat(&self.font, None, DWRITE_FONT_WEIGHT(weight as i32), DWRITE_FONT_STYLE_NORMAL, DWRITE_FONT_STRETCH_NORMAL, size, w!("en-us")).ok()?;
            let _ = f.SetTextAlignment(match al {
                Al::L => DWRITE_TEXT_ALIGNMENT_LEADING,
                Al::C => DWRITE_TEXT_ALIGNMENT_CENTER,
                Al::Rt => DWRITE_TEXT_ALIGNMENT_TRAILING,
            });
            let _ = f.SetParagraphAlignment(if wrap { DWRITE_PARAGRAPH_ALIGNMENT_NEAR } else { DWRITE_PARAGRAPH_ALIGNMENT_CENTER });
            if !wrap {
                let _ = f.SetWordWrapping(DWRITE_WORD_WRAPPING_NO_WRAP);
                if let Ok(sign) = self.dw.CreateEllipsisTrimmingSign(&f) {
                    let _ = f.SetTrimming(&DWRITE_TRIMMING { granularity: DWRITE_TRIMMING_GRANULARITY_CHARACTER, delimiter: 0, delimiterCount: 0 }, &sign);
                }
            }
            self.formats.insert(key, f.clone());
            Some(f)
        }
    }

    pub fn text(&mut self, s: &str, r: R, size: f32, weight: u32, c: C, al: Al) {
        self.text_x(s, r, size, weight, c, al, false)
    }
    pub fn text_wrap(&mut self, s: &str, r: R, size: f32, weight: u32, c: C) {
        self.text_x(s, r, size, weight, c, Al::L, true)
    }
    fn text_x(&mut self, s: &str, r: R, size: f32, weight: u32, c: C, al: Al, wrap: bool) {
        if s.is_empty() || r.w <= 0.0 {
            return;
        }
        let Some(f) = self.format(scaled(size), weight, al, wrap) else { return };
        let w: Vec<u16> = s.encode_utf16().collect();
        if let (Some(rt), Some(b)) = (&self.rt, self.b(c)) {
            unsafe { rt.DrawText(&w, &f, &r.d2(), b, D2D1_DRAW_TEXT_OPTIONS_CLIP, DWRITE_MEASURING_MODE_NATURAL) };
        }
    }
    pub fn text_w(&mut self, s: &str, size: f32, weight: u32) -> f32 {
        let size = scaled(size);
        let key = (s.to_string(), (size * 10.0) as u32, weight);
        if let Some(w) = self.widths.get(&key) {
            return *w;
        }
        let Some(f) = self.format(size, weight, Al::L, true) else { return 0.0 };
        let w: Vec<u16> = s.encode_utf16().collect();
        let v = unsafe {
            match self.dw.CreateTextLayout(&w, &f, 10000.0, 1000.0) {
                Ok(l) => {
                    let mut m = DWRITE_TEXT_METRICS::default();
                    if l.GetMetrics(&mut m).is_ok() {
                        m.widthIncludingTrailingWhitespace
                    } else {
                        0.0
                    }
                }
                Err(_) => 0.0,
            }
        };
        if self.widths.len() > 4000 {
            self.widths.clear();
        }
        self.widths.insert(key, v);
        v
    }

    // ---------- bitmaps ----------
    pub fn bitmap(&self, w: u32, h: u32, px: &[u8]) -> Option<Bmp> {
        let rt = self.rt.as_ref()?;
        unsafe {
            let props = D2D1_BITMAP_PROPERTIES { pixelFormat: D2D1_PIXEL_FORMAT { format: DXGI_FORMAT_B8G8R8A8_UNORM, alphaMode: D2D1_ALPHA_MODE_PREMULTIPLIED }, dpiX: 96.0, dpiY: 96.0 };
            let b = rt.CreateBitmap(D2D_SIZE_U { width: w, height: h }, Some(px.as_ptr() as *const _), w * 4, &props).ok()?;
            Some(Bmp { b, w, h })
        }
    }
    /// Draw `b` into `dst`. `cover` crops to fill; otherwise fits inside.
    pub fn image(&self, b: &Bmp, dst: R, cover: bool, opacity: f32, hq: bool) {
        let (bw, bh) = (b.w as f32, b.h as f32);
        let (src, d) = if cover {
            let s = (dst.w / bw).max(dst.h / bh);
            let (sw, sh) = (dst.w / s, dst.h / s);
            (R::new((bw - sw) / 2.0, (bh - sh) / 2.0, sw, sh), dst)
        } else {
            let s = (dst.w / bw).min(dst.h / bh);
            let (w, h) = (bw * s, bh * s);
            (R::new(0.0, 0.0, bw, bh), R::new(dst.x + (dst.w - w) / 2.0, dst.y + (dst.h - h) / 2.0, w, h))
        };
        self.image_src(b, d, src, opacity, hq);
    }
    pub fn image_src(&self, b: &Bmp, d: R, src: R, opacity: f32, hq: bool) {
        unsafe {
            if let (true, Some(dc)) = (hq, &self.dc) {
                dc.DrawBitmap(&b.b, Some(&d.d2()), opacity, D2D1_INTERPOLATION_MODE_HIGH_QUALITY_CUBIC, Some(&src.d2()), None);
            } else if let Some(rt) = &self.rt {
                rt.DrawBitmap(&b.b, Some(&d.d2()), opacity, D2D1_BITMAP_INTERPOLATION_MODE_LINEAR, Some(&src.d2()));
            }
        }
    }
    /// Cover-fit image clipped to a rounded rectangle.
    pub fn image_rr(&self, b: &Bmp, dst: R, rad: f32) {
        let Some(rt) = &self.rt else { return };
        let (bw, bh) = (b.w as f32, b.h as f32);
        let s = (dst.w / bw).max(dst.h / bh);
        let ox = dst.x + (dst.w - bw * s) / 2.0;
        let oy = dst.y + (dst.h - bh * s) / 2.0;
        unsafe {
            let m = Matrix3x2 { M11: s, M12: 0.0, M21: 0.0, M22: s, M31: ox, M32: oy };
            let rrect = D2D1_ROUNDED_RECT { rect: dst.d2(), radiusX: rad, radiusY: rad };
            if let Some(dc) = &self.dc {
                // cubic filtering keeps downscaled thumbnails sharp without shimmering
                let props = D2D1_BITMAP_BRUSH_PROPERTIES1 { extendModeX: D2D1_EXTEND_MODE_CLAMP, extendModeY: D2D1_EXTEND_MODE_CLAMP, interpolationMode: if s < 0.95 { D2D1_INTERPOLATION_MODE_HIGH_QUALITY_CUBIC } else { D2D1_INTERPOLATION_MODE_LINEAR } };
                if let Ok(br) = dc.CreateBitmapBrush(&b.b, Some(&props), None) {
                    br.SetTransform(&m);
                    dc.FillRoundedRectangle(&rrect, &br);
                    return;
                }
            }
            let props = D2D1_BITMAP_BRUSH_PROPERTIES { extendModeX: D2D1_EXTEND_MODE_CLAMP, extendModeY: D2D1_EXTEND_MODE_CLAMP, interpolationMode: D2D1_BITMAP_INTERPOLATION_MODE_LINEAR };
            if let Ok(br) = rt.CreateBitmapBrush(&b.b, Some(&props), None) {
                br.SetTransform(&Matrix3x2 { M11: s, M12: 0.0, M21: 0.0, M22: s, M31: ox, M32: oy });
                rt.FillRoundedRectangle(&D2D1_ROUNDED_RECT { rect: dst.d2(), radiusX: rad, radiusY: rad }, &br);
            }
        }
    }

    // ---------- icons ----------
    fn geo(&mut self, name: &'static str) -> Option<ID2D1PathGeometry> {
        if let Some(g) = self.icons.get(name) {
            return Some(g.clone());
        }
        let d = crate::icons::path(name);
        let g = unsafe { build_path(&self.factory, d)? };
        self.icons.insert(name, g.clone());
        Some(g)
    }
    /// Stroke icon from the 24-unit grid, centred at (cx, cy), `size` DIPs wide.
    pub fn icon(&mut self, name: &'static str, cx: f32, cy: f32, size: f32, c: C, stroke: f32, fill: Option<C>) {
        let Some(g) = self.geo(name) else { return };
        let s = size / 24.0;
        let m = Matrix3x2 { M11: s, M12: 0.0, M21: 0.0, M22: s, M31: cx - 12.0 * s, M32: cy - 12.0 * s };
        let Some(rt) = self.rt.clone() else { return };
        unsafe {
            let mut old = ident();
            rt.GetTransform(&mut old);
            rt.SetTransform(&mul(&m, &old));
            if let Some(fc) = fill {
                if let Some(b) = self.b(fc) {
                    rt.FillGeometry(&g, b, None);
                }
            }
            if let Some(b) = self.b(c) {
                rt.DrawGeometry(&g, b, stroke / s, self.round.as_ref());
            }
            rt.SetTransform(&old);
        }
    }
}

/// Create (and keep briefly) a D3D11 device so the GPU driver DLLs are loaded and initialised
/// in parallel with window creation.
pub fn warm_gpu() -> SendPtr<Option<windows::Win32::Graphics::Direct3D11::ID3D11Device>> {
    use windows::Win32::Graphics::Direct3D::D3D_DRIVER_TYPE_HARDWARE;
    use windows::Win32::Graphics::Direct3D11::*;
    if std::env::var("GALLERY_SW").map(|v| v == "1").unwrap_or(false) {
        return SendPtr(None);
    }
    let mut dev = None;
    unsafe {
        let _ = D3D11CreateDevice(None, D3D_DRIVER_TYPE_HARDWARE, Default::default(), D3D11_CREATE_DEVICE_BGRA_SUPPORT, None, D3D11_SDK_VERSION, Some(&mut dev), None, None);
    }
    SendPtr(dev)
}

/// Load the UI font into DirectWrite's caches (runs on a helper thread at startup).
pub fn warm_dwrite() {
    unsafe {
        let Ok(dw): windows::core::Result<IDWriteFactory> = DWriteCreateFactory(DWRITE_FACTORY_TYPE_SHARED) else { return };
        for (wgt, sz) in [(400, 13.0f32), (700, 16.0), (500, 12.5), (600, 11.5)] {
            if let Ok(f) = dw.CreateTextFormat(w!("Segoe UI Variable Text"), None, DWRITE_FONT_WEIGHT(wgt), DWRITE_FONT_STYLE_NORMAL, DWRITE_FONT_STRETCH_NORMAL, sz, w!("en-us")) {
                let s: Vec<u16> = "Library Favorites 0123456789".encode_utf16().collect();
                if let Ok(l) = dw.CreateTextLayout(&s, &f, 1000.0, 100.0) {
                    let mut m = DWRITE_TEXT_METRICS::default();
                    let _ = l.GetMetrics(&mut m);
                }
            }
        }
    }
}

pub fn ident() -> Matrix3x2 {
    Matrix3x2 { M11: 1.0, M12: 0.0, M21: 0.0, M22: 1.0, M31: 0.0, M32: 0.0 }
}
pub fn mul(a: &Matrix3x2, b: &Matrix3x2) -> Matrix3x2 {
    Matrix3x2 {
        M11: a.M11 * b.M11 + a.M12 * b.M21,
        M12: a.M11 * b.M12 + a.M12 * b.M22,
        M21: a.M21 * b.M11 + a.M22 * b.M21,
        M22: a.M21 * b.M12 + a.M22 * b.M22,
        M31: a.M31 * b.M11 + a.M32 * b.M21 + b.M31,
        M32: a.M31 * b.M12 + a.M32 * b.M22 + b.M32,
    }
}
/// Rotate by `deg` degrees and scale by `s` around (cx, cy), then translate by (tx, ty).
pub fn rot_scale(deg: f32, s: f32, cx: f32, cy: f32, tx: f32, ty: f32) -> Matrix3x2 {
    let (sn, cs) = deg.to_radians().sin_cos();
    let (a, b, c, d) = (cs * s, sn * s, -sn * s, cs * s);
    Matrix3x2 { M11: a, M12: b, M21: c, M22: d, M31: cx - (cx * a + cy * c) + tx, M32: cy - (cx * b + cy * d) + ty }
}

fn col(c: C) -> D2D1_COLOR_F {
    D2D1_COLOR_F { r: c.0, g: c.1, b: c.2, a: c.3 }
}

// ---------- SVG path mini-language -> D2D geometry ----------
unsafe fn build_path(f: &ID2D1Factory, d: &str) -> Option<ID2D1PathGeometry> {
    let g = f.CreatePathGeometry().ok()?;
    let sink = g.Open().ok()?;
    sink.SetFillMode(D2D1_FILL_MODE_WINDING);
    let toks = tokenize(d);
    let mut i = 0;
    let (mut cx, mut cy) = (0.0f32, 0.0f32);
    let (mut sx, mut sy) = (0.0f32, 0.0f32);
    let mut open = false;
    let mut cmd = 'M';
    let num = |i: &mut usize| -> f32 {
        if let Some(Tok::N(v)) = toks.get(*i) {
            *i += 1;
            *v
        } else {
            *i += 1;
            0.0
        }
    };
    let p = |x: f32, y: f32| Vector2 { X: x, Y: y };
    while i < toks.len() {
        if let Tok::C(c) = toks[i] {
            cmd = c;
            i += 1;
        }
        let rel = cmd.is_ascii_lowercase();
        let (bx, by) = if rel { (cx, cy) } else { (0.0, 0.0) };
        match cmd.to_ascii_uppercase() {
            'M' => {
                if open {
                    sink.EndFigure(D2D1_FIGURE_END_OPEN);
                }
                cx = bx + num(&mut i);
                cy = by + num(&mut i);
                sx = cx;
                sy = cy;
                sink.BeginFigure(p(cx, cy), D2D1_FIGURE_BEGIN_FILLED);
                open = true;
                cmd = if rel { 'l' } else { 'L' };
            }
            'L' => {
                cx = bx + num(&mut i);
                cy = by + num(&mut i);
                sink.AddLine(p(cx, cy));
            }
            'H' => {
                cx = bx + num(&mut i);
                sink.AddLine(p(cx, cy));
            }
            'V' => {
                cy = by + num(&mut i);
                sink.AddLine(p(cx, cy));
            }
            'C' => {
                let (x1, y1, x2, y2, x, y) = (bx + num(&mut i), by + num(&mut i), bx + num(&mut i), by + num(&mut i), bx + num(&mut i), by + num(&mut i));
                sink.AddBezier(&D2D1_BEZIER_SEGMENT { point1: p(x1, y1), point2: p(x2, y2), point3: p(x, y) });
                cx = x;
                cy = y;
            }
            'A' => {
                let (rx, ry, rot, large, sweep) = (num(&mut i), num(&mut i), num(&mut i), num(&mut i), num(&mut i));
                let (x, y) = (bx + num(&mut i), by + num(&mut i));
                sink.AddArc(&D2D1_ARC_SEGMENT {
                    point: p(x, y),
                    size: D2D_SIZE_F { width: rx, height: ry },
                    rotationAngle: rot,
                    sweepDirection: if sweep != 0.0 { D2D1_SWEEP_DIRECTION_CLOCKWISE } else { D2D1_SWEEP_DIRECTION_COUNTER_CLOCKWISE },
                    arcSize: if large != 0.0 { D2D1_ARC_SIZE_LARGE } else { D2D1_ARC_SIZE_SMALL },
                });
                cx = x;
                cy = y;
            }
            'Z' => {
                if open {
                    sink.EndFigure(D2D1_FIGURE_END_CLOSED);
                    open = false;
                }
                cx = sx;
                cy = sy;
                // a following number would be invalid; stop the implicit repeat
                if let Some(Tok::N(_)) = toks.get(i) {
                    i += 1;
                }
            }
            _ => i += 1,
        }
    }
    if open {
        sink.EndFigure(D2D1_FIGURE_END_OPEN);
    }
    sink.Close().ok()?;
    Some(g)
}

enum Tok {
    C(char),
    N(f32),
}
fn tokenize(d: &str) -> Vec<Tok> {
    let mut v = Vec::new();
    let b: Vec<char> = d.chars().collect();
    let mut i = 0;
    while i < b.len() {
        let c = b[i];
        if c.is_ascii_alphabetic() && c != 'e' && c != 'E' {
            v.push(Tok::C(c));
            i += 1;
        } else if c.is_ascii_digit() || c == '-' || c == '.' || c == '+' {
            let st = i;
            i += 1;
            let mut dot = c == '.';
            while i < b.len() {
                let d = b[i];
                if d.is_ascii_digit() {
                    i += 1;
                } else if d == '.' && !dot {
                    dot = true;
                    i += 1;
                } else if (d == 'e' || d == 'E') && i + 1 < b.len() {
                    i += 2;
                } else {
                    break;
                }
            }
            let s: String = b[st..i].iter().collect();
            v.push(Tok::N(s.parse().unwrap_or(0.0)));
        } else {
            i += 1;
        }
    }
    v
}

#[allow(dead_code)]
pub fn pcwstr(s: &HSTRING) -> PCWSTR {
    PCWSTR(s.as_ptr())
}
