// Settings window (Siddhant UI kit): two panes, a category rail on the left and the options on the right.
use std::sync::atomic::{AtomicU8, Ordering};

static CAT: AtomicU8 = AtomicU8::new(0);
use crate::app::{App, Hit};
use crate::gfx::{Al, C, R};

pub fn open(a: &mut App) {
    a.settings_open = true;
    CAT.store(0, Ordering::Relaxed);
    a.set_sc.reset();
    a.theme_pop = false;
    a.menu = None;
    crate::win::show_edit(a, false);
    a.inval();
}

pub fn set_cat(n: u8) {
    CAT.store(n, Ordering::Relaxed);
}

pub fn close(a: &mut App) {
    a.settings_open = false;
    if a.lb.is_none() && a.editor.is_none() && !a.about && a.tour.is_none() {
        crate::win::show_edit(a, true);
    }
    a.inval();
}

pub fn wheel(a: &mut App, delta: f32, x: f32, y: f32) {
    if !a.set_sc.view.contains(x, y) {
        return;
    }
    a.set_sc.wheel(delta);
    a.kick();
    a.inval();
}

pub fn click(a: &mut App, k: &str) {
    let save = |a: &mut App| a.s.save();
    match k {
        "close" => close(a),
        "light" | "system" | "dark" => a.set_theme(k),
        "sys" => {
            let t = if a.s.theme == "system" { if a.pal.dark { "dark" } else { "light" } } else { "system" };
            a.set_theme(t);
        }
        "years" | "months" | "days" | "all" => a.set_mode(k),
        "lay-grid" => a.set_layout("grid"),
        "lay-list" => a.set_layout("list"),
        "lay-folders" => a.set_layout("folders"),
        "zoom-" => a.set_zoom(a.s.zoom - 40.0),
        "zoom+" => a.set_zoom(a.s.zoom + 40.0),
        "sidebar" => {
            a.s.sidebar = !a.s.sidebar;
            save(a);
            a.kick();
        }
        "filmstrip" => {
            a.s.filmstrip = !a.s.filmstrip;
            save(a);
        }
        "confirm" => {
            a.s.confirm_recycle = !a.s.confirm_recycle;
            save(a);
        }
        "hw" => {
            a.s.hw_accel = !a.s.hw_accel;
            save(a);
            a.toast("Restart Gallery to apply");
        }
        "trim" => {
            a.s.idle_trim = !a.s.idle_trim;
            save(a);
        }
        "tbedit" => {
            close(a);
            crate::toolbar::enter_edit(a);
        }
        "tbreset" => crate::toolbar::reset(a),
        "addfolder" => a.add_folder(),
        "rescan" => a.refresh(),
        "defaults" => crate::sys::open_url("ms-settings:defaultapps"),
        "clearcache" => {
            if crate::win::confirm(a.hwnd, "Gallery", "Clear the library index and rebuild it from your folders? Photos, favourites and albums are not touched.") {
                let _ = std::fs::remove_file(crate::store::cache_dir().join("index.tsv"));
                a.thumbs.clear();
                for p in a.photos.iter_mut() {
                    p.ar = 0.0;
                }
                a.refresh();
            }
        }
        "whatsnew" => {
            close(a);
            crate::whatsnew::open(a);
        }
        "tour" => {
            close(a);
            crate::tour::open(a);
        }
        "about" => {
            close(a);
            crate::about::open(a);
        }
        "reset" => {
            if crate::win::confirm(a.hwnd, "Gallery", "Reset all settings to their defaults? Your folders, favourites, albums and hidden photos are kept.") {
                a.s.theme = "system".into();
                a.s.variant = 0;
                a.s.accent = 0;
                a.s.zoom = 220.0;
                a.s.mode = "all".into();
                a.s.sidebar = true;
                a.s.slide_secs = 3;
                a.s.filmstrip = true;
                a.s.confirm_recycle = false;
                a.s.hw_accel = true;
                a.s.idle_trim = true;
                a.s.text_scale = 1;
                a.mode = "all".into();
                crate::toolbar::reset(a);
                a.layout_dirty = true;
                a.list_dirty = true;
                save(a);
                a.apply_theme();
            }
        }
        _ => {
            if let Some(n) = k.strip_prefix("var") {
                a.s.theme = "dark".into();
                a.s.variant = n.parse().unwrap_or(0);
                save(a);
                a.apply_theme();
            } else if let Some(n) = k.strip_prefix("ts") {
                a.s.text_scale = n.parse::<u8>().unwrap_or(1).min(3);
                save(a);
                a.apply_theme();
                a.layout_dirty = true;
                a.relayout();
            } else if let Some(n) = k.strip_prefix("acc") {
                a.s.accent = n.parse().unwrap_or(0);
                save(a);
                a.apply_theme();
            } else if let Some(n) = k.strip_prefix("cat") {
                CAT.store(n.parse().unwrap_or(0), Ordering::Relaxed);
                a.set_sc.reset();
            } else if let Some(n) = k.strip_prefix("slide") {
                a.s.slide_secs = n.parse().unwrap_or(3);
                save(a);
            } else if let Some(i) = k.strip_prefix("rmfolder") {
                if let Ok(i) = i.parse::<usize>() {
                    if let Some(f) = a.s.folders.get(i).cloned() {
                        a.run_act(crate::app::Act::FolderRemove, vec![], f, 0.0, 0.0);
                    }
                }
            }
        }
    }
    a.inval();
}

struct Ui<'a> {
    a: &'a mut App,
    x: f32,
    w: f32,
    y: f32,
    dt: f32,
    first: bool,
}

impl Ui<'_> {
    /// Small uppercase group heading.
    fn heading(&mut self, t: &str) {
        if !self.first {
            self.y += 12.0;
        }
        self.first = false;
        let p = self.a.pal;
        self.a.g.text(&t.to_uppercase(), R::new(self.x, self.y, self.w, 16.0), 10.5, 600, p.faint, Al::L);
        self.y += 24.0;
    }
    /// Kit settings row: title + description left, control right, 1px rule underneath.
    fn row(&mut self, title: &str, desc: &str, right_pad: f32) -> R {
        let h = if desc.is_empty() { 48.0 } else { 58.0 };
        let r = R::new(self.x, self.y, self.w, h);
        let p = self.a.pal;
        let tw = r.w - right_pad;
        if desc.is_empty() {
            self.a.g.text(title, R::new(r.x, r.y, tw, h), 13.5, 600, p.text, Al::L);
        } else {
            self.a.g.text(title, R::new(r.x, r.y + 10.0, tw, 20.0), 13.5, 600, p.text, Al::L);
            self.a.g.text(desc, R::new(r.x, r.y + 31.0, tw, 18.0), 12.0, 400, p.sub, Al::L);
        }
        self.a.g.fill(R::new(r.x, r.b() - 1.0, r.w, 1.0), p.line);
        self.y += h;
        r
    }
    fn toggle(&mut self, label: &str, detail: &str, on: bool, key: &'static str) {
        let r = self.row(label, detail, 70.0);
        let p = self.a.pal;
        let t = crate::paint::paint_ease(self.a, Hit::Set(match key {
            "sidebar" => "anim-sidebar",
            "filmstrip" => "anim-filmstrip",
            "confirm" => "anim-confirm",
            "hw" => "anim-hw",
            "sys" => "anim-sys",
            _ => "anim-trim",
        }), if on { 1.0 } else { 0.0 }, self.dt);
        let sw = R::new(r.r() - 42.0, r.cy() - 12.0, 42.0, 24.0);
        self.a.g.rr(sw, 12.0, p.line.lerp(p.accent, t));
        self.a.g.ellipse(sw.x + 12.0 + 18.0 * t, sw.cy(), 9.0, C::hex(0xFFFFFF));
        self.a.hits.push((r, Hit::Set(key)));
    }
    fn segmented(&mut self, label: &str, desc: &str, opts: &[(&str, &'static str)], cur: &str) {
        let r = self.row(label, desc, 280.0);
        let p = self.a.pal;
        let ws: Vec<f32> = opts.iter().map(|(l, _)| self.a.g.text_w(l, 12.5, 500) + 22.0).collect();
        let total: f32 = ws.iter().sum::<f32>() + 6.0;
        let seg = R::new(r.r() - total, r.cy() - 17.0, total, 34.0);
        self.a.g.shadow(seg, 17.0, 1.0, 4.0, p.shadow);
        self.a.g.rr(seg, 17.0, p.pill);
        self.a.g.rr_line(seg, 17.0, p.pill_line, 1.0);
        let mut x = seg.x + 3.0;
        for (i, (l, k)) in opts.iter().enumerate() {
            let o = R::new(x, seg.y + 3.0, ws[i], 28.0);
            let on = *k == cur;
            let hv = self.a.hover == Some(Hit::Set(k));
            if on {
                self.a.g.rr(o, 14.0, p.seg);
            }
            self.a.g.text(l, o, 12.5, 500, if on || hv { p.text } else { p.sub }, Al::C);
            self.a.hits.push((o, Hit::Set(k)));
            x += ws[i];
        }
    }
    fn button_row(&mut self, label: &str, detail: &str, btn: &str, key: &'static str, danger: bool) {
        let r = self.row(label, detail, 150.0);
        let p = self.a.pal;
        let bw = self.a.g.text_w(btn, 13.0, 500) + 26.0;
        let b = R::new(r.r() - bw, r.cy() - 15.0, bw, 30.0);
        let hv = self.a.hover == Some(Hit::Set(key));
        if danger {
            self.a.g.rr(b, 8.0, if hv { p.bad } else { p.bad.a(0.88) });
            self.a.g.text(btn, b, 13.0, 500, C::hex(0xFFFFFF), Al::C);
        } else {
            self.a.g.rr(b, 8.0, if hv { p.line } else { p.field });
            self.a.g.text(btn, b, 13.0, 500, p.text, Al::C);
        }
        self.a.hits.push((b, Hit::Set(key)));
    }
}

const RMKEYS: [&str; 32] = ["rmfolder0", "rmfolder1", "rmfolder2", "rmfolder3", "rmfolder4", "rmfolder5", "rmfolder6", "rmfolder7", "rmfolder8", "rmfolder9", "rmfolder10", "rmfolder11", "rmfolder12", "rmfolder13", "rmfolder14", "rmfolder15", "rmfolder16", "rmfolder17", "rmfolder18", "rmfolder19", "rmfolder20", "rmfolder21", "rmfolder22", "rmfolder23", "rmfolder24", "rmfolder25", "rmfolder26", "rmfolder27", "rmfolder28", "rmfolder29", "rmfolder30", "rmfolder31"];
const VARKEYS: [&str; 12] = ["var0", "var1", "var2", "var3", "var4", "var5", "var6", "var7", "var8", "var9", "var10", "var11"];
const ACCKEYS: [&str; 18] = ["acc0", "acc1", "acc2", "acc3", "acc4", "acc5", "acc6", "acc7", "acc8", "acc9", "acc10", "acc11", "acc12", "acc13", "acc14", "acc15", "acc16", "acc17"];
const CATS: [(&str, &str, &str); 7] = [
    ("Appearance", "circles", "cat0"),
    ("Library", "photos", "cat1"),
    ("Browsing", "sliders", "cat2"),
    ("Viewer", "play", "cat3"),
    ("Performance", "anim", "cat4"),
    ("Shortcuts", "keys", "cat5"),
    ("About", "info", "cat6"),
];

pub fn paint(a: &mut App, dt: f32) {
    if a.set_sc.step(dt) {
        a.animating = true;
    }
    let p = a.pal;
    let full = R::new(0.0, 0.0, a.w, a.h);
    a.g.fill(full, C(0.0, 0.0, 0.0, if p.dark { 0.59 } else { 0.35 }));
    a.hits.push((full, Hit::Set("close")));
    let w = (a.w - 80.0).clamp(560.0, 860.0).min(a.w - 16.0);
    let h = (a.h - 80.0).clamp(380.0, 580.0).min(a.h - 16.0);
    let card = R::new(((a.w - w) / 2.0).floor(), ((a.h - h) / 2.0).floor(), w, h);
    a.g.shadow(card, 16.0, 10.0, 36.0, if p.dark { 0.59 } else { 0.2 });
    a.g.rr(card, 16.0, p.pill);
    // left rail
    let rail = R::new(card.x, card.y, 200.0, card.h);
    a.g.rr(rail, 16.0, p.side);
    a.g.fill(R::new(rail.x + 100.0, rail.y, 100.0, rail.h), p.side);
    a.g.fill(R::new(rail.r() - 1.0, rail.y, 1.0, rail.h), p.line);
    a.g.rr_line(card, 16.0, p.line, 1.0);
    a.hits.push((card, Hit::Block));
    a.g.text("Settings", R::new(rail.x + 20.0, rail.y + 18.0, 160.0, 28.0), 18.0, 700, p.text, Al::L);
    let cur = CAT.load(Ordering::Relaxed).min(6) as usize;
    let mut cy = rail.y + 64.0;
    for (i, (name, icon, key)) in CATS.iter().enumerate() {
        let r = R::new(rail.x + 10.0, cy, rail.w - 20.0, 34.0);
        let on = i == cur;
        let hv = a.hover == Some(Hit::Set(key));
        if on {
            a.g.rr(r, 9.0, p.accent.a(0.16));
        } else if hv {
            a.g.rr(r, 9.0, p.hover);
        }
        a.g.icon(icon, r.x + 20.0, r.cy(), 16.0, if on { p.accent } else { p.sub }, 1.4, None);
        a.g.text(name, R::new(r.x + 38.0, r.y, r.w - 44.0, r.h), 13.5, if on { 600 } else { 500 }, if on { p.text } else { p.sub }, Al::L);
        a.hits.push((r, Hit::Set(key)));
        cy += 38.0;
    }
    a.g.text(&format!("Gallery {}", env!("CARGO_PKG_VERSION")), R::new(rail.x + 20.0, rail.b() - 34.0, 160.0, 18.0), 11.5, 400, p.faint, Al::L);
    // title + close
    let xr = R::new(card.r() - 44.0, card.y + 14.0, 28.0, 28.0);
    if xr.contains(a.mx, a.my) {
        a.g.rr(xr, 14.0, p.hover);
    }
    a.g.icon("x", xr.cx(), xr.cy(), 14.0, p.sub, 1.6, None);
    a.hits.push((xr, Hit::Set("close")));
    let cx = rail.r() + 28.0;
    a.g.text(CATS[cur].0, R::new(cx, card.y + 16.0, card.w - 300.0, 30.0), 20.0, 700, p.text, Al::L);
    // scrolling body
    let body = R::new(rail.r() + 1.0, card.y + 56.0, card.r() - rail.r() - 1.0, card.h - 62.0);
    a.g.clip(body);
    let hits_before = a.hits.len();
    let iw = card.r() - 34.0 - cx;
    let mut u = Ui { a, x: cx, w: iw, y: body.y - 4.0, dt, first: true };
    u.y -= u.a.set_sc.pos;
    let top = u.y;
    match cur {
        0 => {
            u.heading("Theme");
            let sysm = u.a.s.theme == "system";
            u.toggle("Match system", "Follow the Windows light or dark setting", sysm, "sys");
            // theme swatches: Light + the 12 dark styles
            let (x0, sw_w, sw_h, gap) = (u.x, 96.0f32, 78.0f32, 10.0f32);
            let cols = (((u.w + gap) / (sw_w + gap)).floor() as usize).max(1);
            let theme = u.a.s.theme.clone();
            let variant = u.a.s.variant as usize;
            let cur_dark = u.a.pal.dark;
            u.y += 14.0;
            for i in 0..13usize {
                let (col, row) = (i % cols, i / cols);
                let r = R::new(x0 + col as f32 * (sw_w + gap), u.y + row as f32 * (sw_h + 28.0 + 4.0), sw_w, sw_h);
                let (pv, name, key): (crate::app::Pal, &str, &'static str) = if i == 0 {
                    (crate::app::Pal::themed(false, 0, 0), "Light", "light")
                } else {
                    (crate::app::Pal::themed(true, (i - 1) as u8, 0), crate::app::VARIANT_NAMES[i - 1], VARKEYS[i - 1])
                };
                let p = u.a.pal;
                let sel = if i == 0 { theme == "light" } else { theme == "dark" && variant == i - 1 };
                let _ = cur_dark;
                u.a.g.rr(r, 12.0, pv.bg);
                u.a.g.rr(R::new(r.x, r.y, 26.0, r.h), 12.0, pv.side);
                u.a.g.fill(R::new(r.x + 14.0, r.y, 12.0, r.h), pv.side);
                u.a.g.rr(R::new(r.x + 34.0, r.y + 12.0, 44.0, 12.0), 6.0, pv.pill);
                u.a.g.rr(R::new(r.x + 34.0, r.y + 32.0, 52.0, 8.0), 4.0, pv.field);
                u.a.g.rr(R::new(r.x + 34.0, r.y + 46.0, 30.0, 8.0), 4.0, pv.accent);
                u.a.g.rr_line(r, 12.0, if sel { p.accent } else { p.line }, if sel { 2.5 } else { 1.0 });
                u.a.g.text(name, R::new(r.x - 4.0, r.b() + 4.0, r.w + 8.0, 18.0), 12.0, if sel { 600 } else { 500 }, if sel { p.text } else { p.sub }, Al::C);
                u.a.hits.push((r, Hit::Set(key)));
            }
            let rows = (13 + cols - 1) / cols;
            u.y += rows as f32 * (sw_h + 32.0) + 6.0;
            u.heading("Accent colour");
            let acc = u.a.s.accent as usize;
            let dark = u.a.pal.dark;
            let ax = u.x;
            let acols = (((u.w + 8.0) / 38.0).floor() as usize).max(1);
            for i in 0..18usize {
                let (col, row) = (i % acols, i / acols);
                let c = R::new(ax + col as f32 * 38.0, u.y + row as f32 * 38.0, 30.0, 30.0);
                let p = u.a.pal;
                let fillc = if i == 0 { crate::app::Pal::themed(dark, u.a.s.variant, 0).accent } else if i == 17 { crate::gfx::C::hex(crate::sys::windows_accent()) } else { let (_, d, l) = crate::app::ACCENTS[i - 1]; crate::gfx::C::hex(if dark { d } else { l }) };
                u.a.g.ellipse(c.cx(), c.cy(), 12.0, fillc);
                if i == 0 {
                    u.a.g.text("A", c, 12.0, 700, crate::gfx::C::hex(0xFFFFFF), Al::C);
                }
                if acc == i {
                    u.a.g.rr_line(R::new(c.cx() - 14.5, c.cy() - 14.5, 29.0, 29.0), 14.5, p.text, 2.0);
                }
                u.a.hits.push((c, Hit::Set(ACCKEYS[i])));
            }
            let arows = (18 + acols - 1) / acols;
            u.y += arows as f32 * 38.0 + 8.0;
            u.heading("Text size");
            let tsc = ["ts0", "ts1", "ts2", "ts3"][(u.a.s.text_scale as usize).min(3)];
            u.segmented("Text size", "Scales text only", &[("Small", "ts0"), ("Default", "ts1"), ("Large", "ts2"), ("Extra large", "ts3")], tsc);
            u.heading("Layout");
            let sb = u.a.s.sidebar;
            u.toggle("Show sidebar", "Library, media types, folders and albums", sb, "sidebar");
            u.heading("Toolbar");
            u.button_row("Customize toolbar", "Show, hide, reorder and group the buttons (also: right-click the toolbar)", "Customize\u{2026}", "tbedit", false);
            u.button_row("Reset toolbar", "Back to the standard buttons", "Reset", "tbreset", false);
        }
        1 => {
            u.heading("Folders");
            let folders = u.a.s.folders.clone();
            for (i, f) in folders.iter().enumerate().take(RMKEYS.len()) {
                let r = u.row("", "", 0.0);
                let p = u.a.pal;
                u.a.g.icon("folder", r.x + 10.0, r.cy(), 18.0, p.accent, 1.5, None);
                u.a.g.text(&crate::app::folder_name(f), R::new(r.x + 30.0, r.y + 8.0, r.w - 130.0, 20.0), 13.5, 600, p.text, Al::L);
                u.a.g.text(f, R::new(r.x + 30.0, r.y + 28.0, r.w - 130.0, 16.0), 11.5, 400, p.sub, Al::L);
                let b = R::new(r.r() - 76.0, r.cy() - 14.0, 76.0, 28.0);
                let hv = u.a.hover == Some(Hit::Set(RMKEYS[i]));
                u.a.g.rr(b, 8.0, if hv { p.bad.a(0.16) } else { p.field });
                u.a.g.text("Remove", b, 12.5, 500, p.bad, Al::C);
                u.a.hits.push((b, Hit::Set(RMKEYS[i])));
            }
            u.button_row("Add a folder", "Photos in it and its subfolders appear in the library", "Add Folder\u{2026}", "addfolder", false);
            u.button_row("Look for new photos", "Gallery also checks every time it starts", "Refresh", "rescan", false);
            u.heading("Data");
            u.button_row("Rebuild library index", "Fixes missing or out-of-date photos", "Rebuild", "clearcache", false);
            u.button_row("Reset settings", "Folders, favourites, albums and hidden photos are kept", "Reset", "reset", true);
        }
        2 => {
            u.heading("Browsing");
            let mode = u.a.s.mode.clone();
            u.segmented("Default view", "What opens first", &[("Years", "years"), ("Months", "months"), ("Days", "days"), ("All", "all")], &mode);
            let lay = format!("lay-{}", u.a.s.layout);
            u.segmented("Layout", "Photo grid, a list with details, or browse by folder", &[("Grid", "lay-grid"), ("List", "lay-list"), ("Folders", "lay-folders")], &lay);
            let r = u.row("Thumbnail size", "", 220.0);
            let p = u.a.pal;
            let z = u.a.s.zoom;
            let lbl = if z < 180.0 { "Small" } else if z < 260.0 { "Medium" } else if z < 340.0 { "Large" } else { "Extra large" };
            let seg = R::new(r.r() - 190.0, r.cy() - 17.0, 190.0, 34.0);
            u.a.g.shadow(seg, 17.0, 1.0, 4.0, p.shadow);
            u.a.g.rr(seg, 17.0, p.pill);
            u.a.g.rr_line(seg, 17.0, p.pill_line, 1.0);
            for (k, (ic, key)) in [("minus", "zoom-"), ("plus", "zoom+")].iter().enumerate() {
                let b = R::new(if k == 0 { seg.x + 3.0 } else { seg.r() - 35.0 }, seg.y + 3.0, 32.0, 28.0);
                if u.a.hover == Some(Hit::Set(key)) {
                    u.a.g.rr(b, 14.0, p.hover);
                }
                u.a.g.icon(ic, b.cx(), b.cy(), 16.0, p.text, 1.4, None);
                u.a.hits.push((b, Hit::Set(key)));
            }
            u.a.g.text(lbl, R::new(seg.x + 35.0, seg.y, seg.w - 70.0, seg.h), 12.5, 500, p.text, Al::C);
            u.heading("Deleting");
            let cr = u.a.s.confirm_recycle;
            u.toggle("Ask before moving to the Recycle Bin", "Permanent delete always asks", cr, "confirm");
        }
        3 => {
            u.heading("Viewer");
            let fs = u.a.s.filmstrip;
            u.toggle("Show filmstrip", "Thumbnails of nearby photos along the bottom", fs, "filmstrip");
            let ss = format!("slide{}", u.a.s.slide_secs);
            u.segmented("Slideshow speed", "Time each photo stays on screen", &[("2 s", "slide2"), ("3 s", "slide3"), ("5 s", "slide5"), ("10 s", "slide10")], &ss);
            u.heading("Default app");
            u.button_row("Open photos with Gallery", "Pick Gallery for .jpg, .png, .heic and more", "Default apps", "defaults", false);
        }
        4 => {
            u.heading("Performance");
            let hw = u.a.s.hw_accel;
            u.toggle("Hardware acceleration", "Draw with the graphics card (takes effect after a restart)", hw, "hw");
            let tr = u.a.s.idle_trim;
            u.toggle("Free memory when idle", "Drops off-screen thumbnails a few seconds after you stop", tr, "trim");
        }
        5 => {
            let mut last = "";
            for (grp, desc, alts) in crate::toolbar::SHORTCUTS {
                if *grp != last {
                    u.heading(grp);
                    last = grp;
                }
                let r = R::new(u.x, u.y, u.w, 38.0);
                u.y += 38.0;
                let p = u.a.pal;
                u.a.g.text(desc, R::new(r.x, r.y, r.w - 150.0, r.h), 13.0, 400, p.text, Al::L);
                u.a.g.fill(R::new(r.x, r.b() - 1.0, r.w, 1.0), p.line);
                let mut rx = r.r();
                for (ai, alt) in alts.iter().enumerate().rev() {
                    for tok in alt.split('+').collect::<Vec<_>>().into_iter().rev() {
                        let lbl = match tok {
                            "Plus" => "+",
                            "Minus" => "\u{2212}",
                            "Left" => "\u{2190}",
                            "Right" => "\u{2192}",
                            t => t,
                        };
                        let w = (u.a.g.text_w(lbl, 11.5, 600) + 16.0).max(26.0);
                        let cap = R::new(rx - w, r.cy() - 12.0, w, 24.0);
                        u.a.g.rr(cap, 6.0, p.field);
                        u.a.g.rr_line(cap, 6.0, p.line, 1.0);
                        u.a.g.text(lbl, cap, 11.5, 600, p.sub, Al::C);
                        rx -= w + 4.0;
                    }
                    if ai > 0 {
                        u.a.g.text("or", R::new(rx - 18.0, r.cy() - 9.0, 18.0, 18.0), 11.5, 400, p.faint, Al::C);
                        rx -= 22.0;
                    }
                }
            }
        }
        _ => {
            u.heading("About");
            u.button_row("What's new", "Changes in this version", "Open", "whatsnew", false);
            u.button_row("Welcome tour", "The five-step introduction", "Start", "tour", false);
            u.button_row("About Gallery", "Credits, follow links and support", "About", "about", false);
        }
    }
    let content_h = u.y - top + 20.0;
    let a = u.a;
    a.g.unclip();
    // keep hits of the scrolled body inside the visible area
    let mut i = hits_before;
    while i < a.hits.len() {
        let (r, _) = a.hits[i];
        if r.b() < body.y || r.y > body.b() {
            a.hits.remove(i);
        } else {
            if r.y < body.y || r.b() > body.b() {
                let y0 = r.y.max(body.y);
                let y1 = r.b().min(body.b());
                a.hits[i].0 = R::new(r.x, y0, r.w, y1 - y0);
            }
            i += 1;
        }
    }
    a.set_sc.extent(content_h, body);
    crate::paint::sheet_scrollbar(a, false);
}
