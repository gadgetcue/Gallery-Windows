// All drawing. Every frame is drawn from state; clickable areas are recorded in `hits`.
use crate::app::*;
use crate::gfx::{rot_scale, Al, C, R};
use crate::store;
use std::time::Instant;

const SEGS: [(&str, &str); 4] = [("Years", "years"), ("Months", "months"), ("Days", "days"), ("All Photos", "all")];

impl App {
    fn ease(&mut self, key: Hit, target: f32, dur: f32, dt: f32) -> f32 {
        let cur = *self.anims.get(&key).unwrap_or(&0.0);
        let step = if dur <= 0.0 { 1.0 } else { dt / dur };
        let v = if cur < target { (cur + step).min(target) } else { (cur - step).max(target) };
        if (v - target).abs() > 0.001 {
            self.animating = true;
        }
        if v <= 0.0 && target <= 0.0 {
            self.anims.remove(&key);
        } else {
            self.anims.insert(key, v);
        }
        v
    }

    fn hit(&mut self, r: R, h: Hit) {
        self.hits.push((r, h));
    }

    fn capsule(&self, r: R) {
        let p = self.pal;
        self.g.shadow(r, r.h / 2.0, 1.0, 4.0, p.shadow);
        self.g.rr(r, r.h / 2.0, p.pill);
        self.g.rr_line(r, r.h / 2.0, p.pill_line, 1.0);
    }

    /// 32x28 icon pill. Returns nothing; registers its hit when enabled.
    fn icon_pill(&mut self, r: R, icon: &'static str, hit: Hit, on: bool, enabled: bool, dt: f32) {
        let p = self.pal;
        if enabled {
            self.hit(r, hit.clone());
        }
        let hovered = enabled && self.hover.as_ref() == Some(&hit);
        let pressed = hovered && self.press.as_ref() == Some(&hit);
        let h = self.ease(hit, if hovered { 1.0 } else { 0.0 }, 0.12, dt);
        let rr = if pressed { r.inset(1.5) } else { r };
        if on {
            self.g.rr(rr, 14.0, p.accent.a(0.14));
        } else if h > 0.0 {
            self.g.rr(rr, 14.0, p.hover.a(h));
        }
        let mut c = p.sub.lerp(p.text, h);
        if on {
            c = p.accent;
        }
        if !enabled {
            c = p.faint.a(0.6);
        }
        let heavy = icon == "chevL" || icon == "chevR";
        let sz = 17.0 * if pressed { 0.86 } else { 1.0 };
        let fill = if icon == "heart" && on { Some(p.accent) } else { None };
        self.g.icon(icon, r.cx(), r.cy(), sz, c, if heavy { 1.6 } else { 1.4 }, fill);
    }

    pub fn paint(&mut self) {
        let now = Instant::now();
        let dt = (now - self.last_frame).as_secs_f32().clamp(0.0, 0.05);
        if std::env::var("GALLERY_FRAMES").is_ok() {
            crate::perf::mark(&format!("frame {} anim={} timer={} want={}", self.frame, self.animating, self.timer_on, self.thumb_wanted));
        }
        self.last_frame = now;
        self.frame += 1;
        self.animating = false;
        let first = self.g.rt.is_none();
        if first { crate::perf::mark("paint: creating render target"); }
        if !self.g.ensure(self.hwnd, self.pw, self.ph, self.software) {
            return;
        }
        if first { crate::perf::mark("paint: render target ready"); }
        let gen = self.g.gen;
        let _ = gen;
        // sidebar slide
        let st = if self.s.sidebar { 1.0 } else { 0.0 };
        if (self.side_t - st).abs() > 0.001 {
            self.side_t = if self.side_t < st { (self.side_t + dt / 0.28).min(1.0) } else { (self.side_t - dt / 0.28).max(0.0) };
            self.layout_dirty = true;
            self.animating = true;
        }
        let cr = self.content_rect();
        if self.list_dirty || self.layout_dirty || (self.laid_w - cr.w).abs() > 0.5 {
            self.relayout();
        }
        // smooth scrolling
        let d = self.scroll_to - self.scroll;
        if d.abs() > 0.5 {
            self.scroll += d * (1.0 - (-dt / 0.055).exp());
            self.animating = true;
        } else {
            self.scroll = self.scroll_to;
        }
        self.hits.clear();
        let p = self.pal;
        self.g.begin(p.bg);
        let mut want: Vec<(String, u32)> = Vec::new();
        if self.editor.is_some() {
            crate::editor::paint(self, dt);
        } else {
            self.paint_content(dt, &mut want);
            self.paint_sidebar(dt, &mut want);
            self.paint_toolbar(dt);
            if self.lb.is_some() {
                self.paint_viewer(dt, &mut want);
            }
            if self.theme_pop {
                self.paint_theme_pop(dt);
            }
            if self.menu.is_some() {
                self.paint_menu(dt);
            }
            if self.prompt.is_some() {
                self.paint_prompt(dt);
            }
            if self.tour.is_some() {
                crate::tour::paint(self, dt);
            }
            if self.about {
                crate::about::paint(self, dt);
            }
            if self.settings_open {
                crate::settings::paint(self, dt);
            }
            if self.whatsnew {
                crate::whatsnew::paint(self, dt);
            }
        }
        self.paint_toast();
        self.paint_caption(dt);
        if !self.g.end() {
            // device lost: every bitmap is gone
            self.thumbs.clear();
            if let Some(v) = self.lb.as_mut() {
                v.img = None;
                v.pre.clear();
            }
            self.show_current_if_viewer();
            self.inval();
            return;
        }
        if self.first_paint_ms == 0.0 {
            self.first_paint_ms = self.t0.elapsed().as_secs_f64() * 1000.0;
            crate::perf::log(&format!("first frame {:.0} ms (process start to first paint)", crate::perf::since_start_ms()));
        }
        // thumbnail queue: LIFO, so push least important first
        want.reverse();
        if self.thumb_wanted > 0 && want.is_empty() {
            // loading finished: give memory back a few seconds later if nothing else happens
            unsafe { windows::Win32::UI::WindowsAndMessaging::SetTimer(Some(self.hwnd), TIMER_TRIM, 4000, None) };
        }
        self.thumb_wanted = want.len();
        crate::thumbs::want_thumbs(want);
        if self.frame % 20 == 0 {
            self.trim_thumbs();
        }
        if let Some(pf) = self.perf.as_mut() {
            pf.frame(self.thumb_wanted);
        }
        if !self.animating && self.timer_on {
            self.timer_on = false;
            unsafe {
                let _ = windows::Win32::UI::WindowsAndMessaging::KillTimer(Some(self.hwnd), TIMER_ANIM);
            }
            // things settled: give memory back a few seconds later if nothing else happens
            unsafe { windows::Win32::UI::WindowsAndMessaging::SetTimer(Some(self.hwnd), TIMER_TRIM, 4000, None) };
        } else if self.animating && !self.timer_on {
            self.kick();
        }
    }

    fn show_current_if_viewer(&mut self) {
        if self.lb.is_some() {
            self.show_current();
        }
    }

    fn want_thumb(&mut self, path: &str, px: u32, want: &mut Vec<(String, u32)>) -> bool {
        let frame = self.frame;
        match self.thumbs.get_mut(path) {
            Some(t) => {
                t.used = frame;
                if t.px < px {
                    want.push((path.to_string(), px));
                }
                true
            }
            None => {
                want.push((path.to_string(), px));
                false
            }
        }
    }

    // ---------- library ----------
    fn paint_content(&mut self, dt: f32, want: &mut Vec<(String, u32)>) {
        let p = self.pal;
        let cr = self.content_rect();
        self.g.fill(cr, p.bg);
        self.g.clip(cr);
        let rows = std::mem::take(&mut self.rows);
        let top = self.scroll;
        let bot = self.scroll + cr.h;
        // binary search first visible row
        let first = rows.partition_point(|r| r.y() + r.h() < top - cr.h * 0.6);
        let mut prefetch: Vec<(String, u32)> = Vec::new();
        for r in &rows[first..] {
            if r.y() > bot + cr.h * 0.8 {
                break;
            }
            let visible = r.y() + r.h() >= top && r.y() <= bot;
            let ry = cr.y + r.y() - top;
            match r {
                Row::Header { h, text, sub, .. } => {
                    if visible {
                        let tw = self.g.text_w(text, 15.0, 700);
                        self.g.text(text, R::new(cr.x + 16.0, ry + 12.0, cr.w - 32.0, h - 16.0), 15.0, 700, p.text, Al::L);
                        self.g.text(sub, R::new(cr.x + 16.0 + tw + 10.0, ry + 13.0, 120.0, h - 16.0), 12.0, 400, p.sub, Al::L);
                    }
                }
                Row::Tiles { h, items, .. } => {
                    for &(i, x, w) in items {
                        let Some(ph) = self.photos.get(i) else { continue };
                        let path = ph.path.clone();
                        let fav = ph.fav;
                        let px = self.thumb_px_cover(w, *h, ph.ar);
                        if !visible {
                            if !self.thumbs.contains_key(&path) {
                                prefetch.push((path, px));
                            }
                            continue;
                        }
                        let tr = R::new(cr.x + x, ry, w, *h);
                        let have = self.want_thumb(&path, px, want);
                        self.g.rr(tr, 6.0, p.card);
                        if have {
                            if let Some(t) = self.thumbs.get(&path) {
                                if t.bmp.w > 1 {
                                    self.g.image_rr(&t.bmp, tr, 6.0);
                                }
                            }
                        }
                        self.hit(tr, Hit::Tile(i));
                        let sel = self.sel.contains(&i);
                        if sel {
                            self.g.rr(tr, 6.0, p.accent.a(0.1));
                            self.g.rr_line(tr, 6.0, p.accent, 3.0);
                            self.g.ellipse(tr.r() - 17.0, tr.b() - 17.0, 11.0, C::hex(0xFFFFFF));
                            self.g.ellipse(tr.r() - 17.0, tr.b() - 17.0, 9.5, p.accent);
                            self.g.icon("check", tr.r() - 17.0, tr.b() - 17.0, 13.0, C::hex(0xFFFFFF), 2.0, None);
                        }
                        let hov = matches!(self.hover, Some(Hit::Tile(k)) | Some(Hit::TileFav(k)) | Some(Hit::TileDel(k)) if k == i);
                        if fav {
                            self.g.icon("heart", tr.x + 15.0, tr.b() - 14.0, 16.0, C(0.0, 0.0, 0.0, 0.25), 2.6, None);
                            self.g.icon("heart", tr.x + 15.0, tr.b() - 14.0, 16.0, C::hex(0xFFFFFF), 1.4, Some(C::hex(0xFFFFFF)));
                        }
                        if hov {
                            self.g.rr(tr, 6.0, C(1.0, 1.0, 1.0, 0.05));
                            for (k, (ic, hx)) in [("heart", tr.x + 6.0), ("trash", tr.r() - 32.0)].into_iter().enumerate() {
                                let br = R::new(hx, tr.y + 6.0, 26.0, 26.0);
                                let hh = if k == 0 { Hit::TileFav(i) } else { Hit::TileDel(i) };
                                let over = self.hover.as_ref() == Some(&hh);
                                let bg = if over { if k == 0 { C(0.0, 0.0, 0.0, 0.62) } else { C::hex(0xFF3B30) } } else { C(0.0, 0.0, 0.0, 0.42) };
                                self.g.ellipse(br.cx(), br.cy(), 13.0, bg);
                                self.g.icon(ic, br.cx(), br.cy(), 15.0, C::hex(0xFFFFFF), 1.5, if k == 0 && fav { Some(C::hex(0xFFFFFF)) } else { None });
                                self.hit(br, hh);
                            }
                        }
                    }
                }
                Row::Cards { h, year, cards, .. } => {
                    for c in cards {
                        let r0 = R::new(cr.x + c.x, ry, c.w, *h);
                        if !visible {
                            for &i in &c.photos {
                                if let Some(ph) = self.photos.get(i) {
                                    if !self.thumbs.contains_key(&ph.path) {
                                        prefetch.push((ph.path.clone(), 256));
                                    }
                                }
                            }
                            continue;
                        }
                        self.g.rr(r0, 12.0, p.card);
                        let single = *year || c.photos.len() < 3;
                        let cells: Vec<(usize, R)> = if single {
                            vec![(c.photos[0], r0)]
                        } else {
                            let half = (r0.w / 2.0).floor();
                            let qw = ((r0.w - half - 3.0) / 2.0).floor();
                            let qh = ((r0.h - 3.0) / 2.0).floor();
                            let mut v = vec![(c.photos[0], R::new(r0.x, r0.y, half, r0.h))];
                            for (k, &pi) in c.photos.iter().skip(1).take(4).enumerate() {
                                let cx = r0.x + half + 3.0 + (k % 2) as f32 * (qw + 3.0);
                                let cy = r0.y + (k / 2) as f32 * (qh + 3.0);
                                let ww = if k % 2 == 1 { r0.r() - cx } else { qw };
                                let hh = if k / 2 == 1 { r0.b() - cy } else { qh };
                                v.push((pi, R::new(cx, cy, ww, hh)));
                            }
                            v
                        };
                        // draw cells clipped by the card's rounded shape: image_rr per cell with the card radius only at outer corners is
                        // approximated by clipping each cell to the card and drawing it with a small radius
                        for (pi, rr) in cells {
                            let Some(ph) = self.photos.get(pi) else { continue };
                            let path = ph.path.clone();
                            let px = self.thumb_px_cover(rr.w, rr.h, ph.ar);
                            if self.want_thumb(&path, px, want) {
                                if let Some(t) = self.thumbs.get(&path) {
                                    if t.bmp.w > 1 {
                                        let rad = if single { 12.0 } else { 4.0 };
                                        self.g.image_rr(&t.bmp, rr, rad);
                                    }
                                }
                            }
                        }
                        if !single {
                            // restore the big rounded outer corners
                            self.g.rr_line(R::new(r0.x - 6.0, r0.y - 6.0, r0.w + 12.0, r0.h + 12.0), 17.0, p.bg, 12.5);
                        }
                        let gh = (r0.h * 0.55).min(140.0);
                        self.g.grad_v(R::new(r0.x, r0.b() - gh, r0.w, gh), 12.0, C(0.0, 0.0, 0.0, 0.0), C(0.0, 0.0, 0.0, 0.55));
                        let (ts, tb) = if *year { (32.0, 52.0) } else { (24.0, 44.0) };
                        self.g.text(&c.title, R::new(r0.x + 18.0, r0.b() - tb - 14.0, r0.w - 36.0, ts + 10.0), ts, 700, C::hex(0xFFFFFF), Al::L);
                        self.g.text(&c.sub, R::new(r0.x + 18.0, r0.b() - 30.0, r0.w - 36.0, 18.0), 12.0, 400, C(1.0, 1.0, 1.0, 0.85), Al::L);
                        let hk = Hit::Card(c.y, c.m);
                        let hv = self.ease(hk.clone(), if self.hover.as_ref() == Some(&hk) { 1.0 } else { 0.0 }, 0.12, dt);
                        if hv > 0.0 {
                            self.g.rr(r0, 12.0, C(1.0, 1.0, 1.0, 0.07 * hv));
                        }
                        self.hit(r0, hk);
                    }
                }
            }
        }
        self.rows = rows;
        self.g.unclip();
        // queue: visible first, then the screen around it
        for it in prefetch.into_iter().rev() {
            want.insert(0, it);
        }
        if self.list.is_empty() && self.lb.is_none() {
            let cx = cr.cx();
            let y0 = cr.y + 120.0;
            self.g.icon("photos", cx, y0 + 28.0, 56.0, p.accent, 1.6, None);
            let msg = if self.scanning && self.photos.is_empty() { "Looking for photos\u{2026}" } else if !self.search.is_empty() { "No results." } else { "No photos here yet." };
            self.g.text(msg, R::new(cr.x, y0 + 66.0, cr.w, 24.0), 14.0, 400, p.sub, Al::C);
            if self.search.is_empty() && !self.scanning && matches!(self.view.as_str(), "lib") {
                let b = R::new(cx - 70.0, y0 + 102.0, 140.0, 30.0);
                let hv = self.hover == Some(Hit::EmptyAdd);
                self.g.rr(b, 8.0, if hv { p.accent.lerp(C::hex(0xFFFFFF), 0.12) } else { p.accent });
                self.g.text("Add a Folder", b, 13.0, 500, C::hex(0xFFFFFF), Al::C);
                self.hit(b, Hit::EmptyAdd);
            }
        }
        // overlay scrollbar
        if self.max_scroll() > 0.0 && self.lb.is_none() {
            let near = self.mx > cr.r() - 16.0 && self.my > cr.y && self.mx < cr.r();
            let recent = self.sb_seen.elapsed().as_secs_f32() < 1.0;
            let target = if near || recent || self.drag_sb.is_some() { 1.0 } else { 0.0 };
            let t = self.ease(Hit::ScrollBar, target, 0.2, dt);
            if recent && target > 0.0 {
                self.animating = true; // re-check when the 1s window passes
            }
            if t > 0.0 {
                let (ty, th) = self.sb_thumb();
                let wide = near || self.drag_sb.is_some();
                let w = if wide { 8.0 } else { 5.0 };
                self.g.rr(R::new(cr.r() - w - 3.0, ty + 2.0, w, th - 4.0), w / 2.0, p.text.a(0.32 * t));
                self.hit(R::new(cr.r() - 14.0, cr.y, 14.0, cr.h), Hit::ScrollBar);
            }
        }
    }

    // ---------- sidebar ----------
    fn paint_sidebar(&mut self, dt: f32, want: &mut Vec<(String, u32)>) {
        let sw = SIDE_W * ease_out(self.side_t);
        if sw < 1.0 {
            return;
        }
        let p = self.pal;
        let area = R::new(0.0, TB_H, sw, self.h - TB_H);
        self.g.fill(area, p.side);
        self.g.clip(R::new(0.0, TB_H, sw, (self.h - TB_H - 92.0).max(0.0)));
        let x0 = sw - SIDE_W;
        let mut y = TB_H + 4.0;
        let sec = |me: &mut App, t: &str, y: &mut f32| {
            me.g.text(t, R::new(x0 + 18.0, *y + 8.0, 160.0, 18.0), 11.5, 600, p.faint, Al::L);
            *y += 28.0;
        };
        let row = |me: &mut App, v: String, icon: &'static str, label: &str, count: Option<usize>, cover: Option<String>, y: &mut f32, want: &mut Vec<(String, u32)>| {
            let r = R::new(x0 + 10.0, *y, SIDE_W - 20.0, 32.0);
            let hit = Hit::Side(v.clone());
            let active = me.view == v && me.drill_y.is_none() || me.view == v && v != "lib";
            let hv = me.ease(hit.clone(), if me.hover.as_ref() == Some(&hit) { 1.0 } else { 0.0 }, 0.12, dt);
            if active {
                me.g.rr(r, 8.0, p.accent.a(if p.dark { 0.2 } else { 0.13 }));
            } else if hv > 0.0 {
                me.g.rr(r, 8.0, p.hover.a(hv));
            }
            let ic = if active { p.accent } else { p.accent.lerp(p.sub, 0.0) };
            if let Some(cp) = cover {
                let cr = R::new(r.x + 9.0, r.cy() - 9.0, 18.0, 18.0);
                me.g.rr(cr, 5.0, p.card);
                if me.want_thumb(&cp, 128, want) {
                    if let Some(t) = me.thumbs.get(&cp) {
                        if t.bmp.w > 1 {
                            me.g.image_rr(&t.bmp, cr, 5.0);
                        }
                    }
                }
            } else {
                me.g.icon(icon, r.x + 18.0, r.cy(), 18.0, ic, 1.5, None);
            }
            me.g.text(label, R::new(r.x + 36.0, r.y, r.w - 36.0 - if count.is_some() { 30.0 } else { 6.0 }, r.h), 13.0, if active { 600 } else { 400 }, if active { p.accent } else { p.text }, Al::L);
            if let Some(n) = count {
                me.g.text(&n.to_string(), R::new(r.r() - 40.0, r.y, 32.0, r.h), 11.5, 400, p.faint, Al::Rt);
            }
            me.hit(r, hit);
            *y += 32.0;
        };
        sec(self, "Library", &mut y);
        row(self, "lib".into(), "photos", "Library", None, None, &mut y, want);
        row(self, "fav".into(), "heart", "Favorites", None, None, &mut y, want);
        row(self, "recent".into(), "clock", "Recents", None, None, &mut y, want);
        sec(self, "Media Types", &mut y);
        row(self, "shots".into(), "shot", "Screenshots", None, None, &mut y, want);
        row(self, "anim".into(), "anim", "Animated", None, None, &mut y, want);
        // folders
        let fy = y;
        sec(self, "Folders", &mut y);
        let add = R::new(x0 + SIDE_W - 40.0, fy + 4.0, 26.0, 24.0);
        let ah = self.hover == Some(Hit::SideAdd);
        if ah {
            self.g.rr(add, 8.0, p.hover);
        }
        self.g.icon("plus", add.cx(), add.cy(), 15.0, if ah { p.text } else { p.sub }, 1.5, None);
        self.hit(add, Hit::SideAdd);
        for f in self.s.folders.clone() {
            let cover = self.covers.get(&f).cloned().flatten();
            let name = folder_name(&f);
            row(self, format!("f:{}", f), "folder", &name, None, cover, &mut y, want);
        }
        if !self.s.albums.is_empty() {
            sec(self, "Albums", &mut y);
            for (n, l) in self.s.albums.clone() {
                row(self, format!("a:{}", n), "album", &n, Some(l.len()), None, &mut y, want);
            }
        }
        sec(self, "Utilities", &mut y);
        row(self, "hidden".into(), "eyeoff", "Hidden", None, None, &mut y, want);
        self.g.unclip();
        // pinned footer: Settings and About Gallery
        let fy = self.h - 92.0;
        self.g.fill(R::new(0.0, fy, sw, 92.0), p.side);
        self.g.fill(R::new(x0 + 12.0, fy, SIDE_W - 24.0, 1.0), p.line);
        let r = R::new(x0 + 10.0, fy + 12.0, SIDE_W - 20.0, 32.0);
        let hk = Hit::Tb("settings");
        let hv = self.ease(Hit::Set("side-settings"), if self.hover.as_ref() == Some(&hk) && r.contains(self.mx, self.my) { 1.0 } else { 0.0 }, 0.12, dt);
        if self.settings_open {
            self.g.rr(r, 8.0, p.accent.a(if p.dark { 0.2 } else { 0.13 }));
        } else if hv > 0.0 {
            self.g.rr(r, 8.0, p.hover.a(hv));
        }
        self.g.icon("gear", r.x + 18.0, r.cy(), 18.0, p.accent, 1.5, None);
        self.g.text("Settings", R::new(r.x + 36.0, r.y, r.w - 40.0, r.h), 13.0, if self.settings_open { 600 } else { 400 }, if self.settings_open { p.accent } else { p.text }, Al::L);
        self.hit(r, hk);
        let r = R::new(x0 + 10.0, fy + 48.0, SIDE_W - 20.0, 32.0);
        let hk = Hit::Theme("about");
        let hv = self.ease(Hit::Set("side-about"), if self.hover.as_ref() == Some(&hk) && r.contains(self.mx, self.my) { 1.0 } else { 0.0 }, 0.12, dt);
        if self.about {
            self.g.rr(r, 8.0, p.accent.a(if p.dark { 0.2 } else { 0.13 }));
        } else if hv > 0.0 {
            self.g.rr(r, 8.0, p.hover.a(hv));
        }
        self.g.icon("info", r.x + 18.0, r.cy(), 18.0, p.accent, 1.5, None);
        self.g.text("About Gallery", R::new(r.x + 36.0, r.y, r.w - 40.0, r.h), 13.0, if self.about { 600 } else { 400 }, if self.about { p.accent } else { p.text }, Al::L);
        self.hit(r, hk);
    }

    // ---------- toolbar ----------
    fn caption_w(&self) -> f32 {
        0.0
    }

    fn paint_toolbar(&mut self, dt: f32) {
        let p = self.pal;
        let band = R::new(0.0, 0.0, self.w, TB_H);
        self.g.fill(band, p.toolbar);
        self.hit(band, Hit::Drag);
        if self.lb.is_some() {
            return;
        }
        let cy = TITLE_H + 2.0 + 18.0;
        let cap_y = cy - 17.0;
        // left: navigation capsule
        let drilled = self.drill_y.is_some();
        let nb = if drilled { 2 } else { 1 };
        let nav = R::new(14.0, cap_y, 32.0 * nb as f32 + 8.0, 34.0);
        self.capsule(nav);
        self.icon_pill(R::new(nav.x + 4.0, cap_y + 3.0, 32.0, 28.0), "sidebar", Hit::Tb("sidebar"), self.s.sidebar, true, dt);
        if drilled {
            self.icon_pill(R::new(nav.x + 36.0, cap_y + 3.0, 32.0, 28.0), "chevL", Hit::Tb("back"), false, true, dt);
        }
        // right side, laid out right-to-left
        let mut rx = self.w - 14.0;
        let narrow = self.w < 980.0;
        let sw = if narrow { 150.0 } else { 218.0 };
        let search = R::new(rx - sw, cap_y, sw, 34.0);
        rx = search.x - 10.0;
        self.capsule(search);
        self.g.icon("search", search.x + 15.0, search.cy(), 14.0, p.faint, 1.5, None);
        self.edit_rect = R::new(search.x + 28.0, search.y + 1.0, search.w - 28.0 - 26.0, search.h - 2.0);
        if !self.search.is_empty() {
            let xr = R::new(search.r() - 24.0, search.cy() - 10.0, 20.0, 20.0);
            let hv = self.hover == Some(Hit::Tb("clear"));
            self.g.icon("x", xr.cx(), xr.cy(), 13.0, if hv { p.text } else { p.faint }, 1.6, None);
            self.hit(xr, Hit::Tb("clear"));
        }
        crate::win::place_edit(self);
        // tools capsule
        let tools: [(&'static str, &'static str); 4] = [("refresh", "refresh"), ("minus", "zoomout"), ("plus", "zoomin"), ("moon", "theme")];
        let tw = 32.0 * tools.len() as f32 + 8.0;
        let tr = R::new(rx - tw, cap_y, tw, 34.0);
        rx = tr.x - 10.0;
        self.capsule(tr);
        for (k, (ic, id)) in tools.iter().enumerate() {
            let on = *id == "theme" && self.theme_pop;
            let en = match *id {
                "zoomout" => self.s.zoom > 120.5,
                "zoomin" => self.s.zoom < 419.5,
                _ => true,
            };
            self.icon_pill(R::new(tr.x + 4.0 + 32.0 * k as f32, cap_y + 3.0, 32.0, 28.0), ic, Hit::Tb(id), on, en, dt);
        }
        // segmented
        let labels: Vec<(f32, &'static str, &'static str)> = SEGS.iter().map(|(l, m)| (self.g.text_w(l, 12.5, 500) + 22.0, *l, *m)).collect();
        let segw: f32 = labels.iter().map(|l| l.0).sum::<f32>() + 8.0;
        let show_seg = rx - segw > nav.r() + 70.0;
        let mut title_r = rx;
        if show_seg {
            let sr = R::new(rx - segw, cap_y, segw, 34.0);
            title_r = sr.x - 10.0;
            self.capsule(sr);
            let cur = self.eff_mode().to_string();
            let mut x = sr.x + 4.0;
            let mut target = (x, labels[0].0);
            for (w, l, m) in &labels {
                if *m == cur {
                    target = (x, *w);
                }
                x += w;
            }
            if !self.seg_init {
                self.seg_x = target.0;
                self.seg_w = target.1;
                self.seg_init = true;
            }
            let k = 1.0 - (-dt / 0.05).exp();
            if (self.seg_x - target.0).abs() > 0.3 || (self.seg_w - target.1).abs() > 0.3 {
                self.seg_x += (target.0 - self.seg_x) * k;
                self.seg_w += (target.1 - self.seg_w) * k;
                self.animating = true;
            } else {
                self.seg_x = target.0;
                self.seg_w = target.1;
            }
            self.g.rr(R::new(self.seg_x, cap_y + 3.0, self.seg_w, 28.0), 14.0, p.seg);
            let mut x = sr.x + 4.0;
            for (w, l, m) in labels {
                let r = R::new(x, cap_y + 3.0, w, 28.0);
                let hk = Hit::Seg(m);
                let hv = self.ease(hk.clone(), if self.hover.as_ref() == Some(&hk) { 1.0 } else { 0.0 }, 0.1, dt);
                let c = if m == cur { p.text } else { p.sub.lerp(p.text, hv) };
                self.g.text(l, r, 12.5, 500, c, Al::C);
                self.hit(r, hk);
                x += w;
            }
        }
        // title
        let t = self.title();
        let tx = nav.r() + 12.0;
        self.g.text(&t, R::new(tx, cap_y, (title_r - tx).max(0.0), 34.0), 16.0, 700, p.text, Al::L);
    }

    fn paint_caption(&mut self, dt: f32) {
        let p = if self.editor.is_some() { Pal::new(true) } else { self.pal };
        // title strip: app name on the left (the toolbar sits in its own row underneath)
        self.g.icon("photos", 22.0, TITLE_H / 2.0, 15.0, p.accent, 1.5, None);
        self.g.text("Gallery", R::new(36.0, 0.0, 200.0, TITLE_H), 12.0, 500, p.sub, Al::L);
        let max = crate::win::is_max(self.hwnd);
        let in_lb = self.lb.is_some();
        for k in 0..3u8 {
            let r = R::new(self.w - CAP_W * (3 - k) as f32, 0.0, CAP_W, TITLE_H);
            let hk = Hit::Cap(k);
            let hovered = self.hover.as_ref() == Some(&hk) || self.cap_hover == k as i32;
            let hv = self.ease(hk.clone(), if hovered { 1.0 } else { 0.0 }, 0.1, dt);
            let fg = if in_lb && !p.dark { p.text } else { p.text };
            if k == 2 {
                if hv > 0.0 {
                    self.g.fill(r, C::hex(0xE81123).a(hv));
                }
            } else if hv > 0.0 {
                self.g.fill(r, p.hover.a(hv * 1.4));
            }
            let c = if k == 2 { fg.lerp(C::hex(0xFFFFFF), hv) } else { fg };
            let ic = match k {
                0 => "winMin",
                1 => {
                    if max {
                        "winRes"
                    } else {
                        "winMax"
                    }
                }
                _ => "x",
            };
            self.g.icon(ic, r.cx(), r.cy(), if k == 2 { 14.0 } else { 13.0 }, c, 1.0, None);
            self.hit(r, hk);
        }
    }

    // ---------- viewer ----------
    fn paint_viewer(&mut self, dt: f32, want: &mut Vec<(String, u32)>) {
        let p = self.pal;
        let full = R::new(0.0, 0.0, self.w, self.h);
        self.hit(full, Hit::Block);
        // opening animation: the photo grows out of its thumbnail while the backdrop fades in;
        // stepping to another photo fades the new one in
        let (open_t, img_t, from) = {
            let v = self.lb.as_mut().unwrap();
            v.open_t = (v.open_t + dt / 0.26).min(1.0);
            v.img_t = (v.img_t + dt / 0.18).min(1.0);
            (v.open_t, v.img_t, v.from)
        };
        if open_t < 1.0 || img_t < 1.0 {
            self.animating = true;
        }
        let ot = ease_out(open_t);
        self.g.fill(full, p.lb.a(ot));
        let stage = self.stage_rect();
        let (idx, n, path, name, dt_, size, shot, anim, info, slide, zoom, tx, ty, dims, failed) = {
            let v = self.lb.as_ref().unwrap();
            let it = &v.items[v.idx];
            (v.idx, v.items.len(), it.path.clone(), it.name.clone(), it.dt, it.size, it.shot, it.anim, v.info, v.slide, v.zoom, v.tx, v.ty, v.dims, v.failed)
        };
        let rot = self.s.rot_of(&path) as f32;
        // image (or its thumbnail while the full decode runs)
        let has_img = self.lb.as_ref().unwrap().img.is_some();
        if !has_img {
            self.want_thumb(&path, 512, want);
        }
        {
            let bmp = if has_img { self.lb.as_ref().unwrap().img.as_ref() } else { self.thumbs.get(&path).map(|t| &t.bmp).filter(|b| b.w > 1) };
            if let Some(b) = bmp {
                let (bw, bh) = (b.w as f32, b.h as f32);
                let swap = (rot as i32).rem_euclid(180) == 90;
                let (ew, eh) = if swap { (bh, bw) } else { (bw, bh) };
                let mut s = (stage.w / ew).min(stage.h / eh);
                // a small photo shown at full resolution stays at its real pixel size (no blurry upscale)
                if has_img && dims.0.max(dims.1) as f32 <= bw.max(bh) + 1.0 {
                    s = s.min(1.0 / self.g.scale);
                } else if !has_img {
                    // thumbnail placeholder: size it like the real photo will be
                    if dims.0 == 0 {
                        let ar_s = (stage.w / ew).min(stage.h / eh);
                        s = ar_s;
                    }
                }
                let (dw, dh) = (bw * s, bh * s);
                let cx = stage.cx();
                let cy = stage.cy();
                let dst = R::new(cx - dw / 2.0, cy - dh / 2.0, dw, dh);
                let fade = (0.35 + 0.65 * ease_out(img_t)) * (ot * 1.6).min(1.0);
                if ot < 1.0 {
                    // fly from the tile (or from 94% size when opened from Explorer) to the final spot
                    let start = from.unwrap_or(R::new(cx - dw * 0.47, cy - dh * 0.47, dw * 0.94, dh * 0.94));
                    let lerp = |a: f32, b: f32| a + (b - a) * ot;
                    let r = R::new(lerp(start.x, dst.x), lerp(start.y, dst.y), lerp(start.w, dst.w), lerp(start.h, dst.h));
                    self.g.transform(rot_scale(rot * ot, 1.0, r.cx(), r.cy(), 0.0, 0.0));
                    self.g.image(b, r, false, fade, false);
                    self.g.transform(crate::gfx::ident());
                } else {
                    self.g.clip(stage);
                    self.g.transform(rot_scale(rot, zoom, cx, cy, tx, ty));
                    self.g.image(b, dst, false, fade, has_img);
                    self.g.transform(crate::gfx::ident());
                    self.g.unclip();
                }
            } else if failed {
                self.g.icon("photos", stage.cx(), stage.cy() - 10.0, 48.0, p.faint, 1.5, None);
                self.g.text("Can't open this photo", R::new(stage.x, stage.cy() + 24.0, stage.w, 22.0), 13.0, 400, p.sub, Al::C);
            }
        }
        if slide {
            return;
        }
        // prev/next
        if n > 1 {
            let over_stage = stage.contains(self.mx, self.my);
            for (k, (ic, id)) in [("chevL", "prev"), ("chevR", "next")].into_iter().enumerate() {
                let r = if k == 0 { R::new(16.0, stage.cy() - 20.0, 40.0, 40.0) } else { R::new(stage.r() - 56.0, stage.cy() - 20.0, 40.0, 40.0) };
                let hk = Hit::Lb(id);
                let hovered = self.hover.as_ref() == Some(&hk);
                let vis = self.ease(Hit::Ed(format!("navvis{}", k)), if over_stage || hovered { 1.0 } else { 0.0 }, 0.15, dt);
                if vis > 0.0 {
                    self.g.shadow(r, 20.0, 1.0, 4.0, p.shadow * vis);
                    self.g.ellipse(r.cx(), r.cy(), 20.0, p.pill.a(0.92 * vis));
                    self.g.icon(ic, r.cx(), r.cy(), 20.0, (if hovered { p.text } else { p.sub }).a(vis), 1.7, None);
                    self.hit(r, hk);
                }
            }
        }
        // top bar
        let band = R::new(0.0, 0.0, self.w, TB_H);
        self.g.fill(band, p.lb.a(0.92));
        self.hit(band, Hit::Drag);
        let cap_y = TITLE_H + 3.0;
        let back = R::new(14.0, cap_y, 32.0 + 8.0, 34.0);
        self.capsule(back);
        self.icon_pill(R::new(back.x + 4.0, cap_y + 3.0, 32.0, 28.0), "chevL", Hit::Lb("close"), false, true, dt);
        self.g.text(&dt_.long(), R::new(0.0, TITLE_H + 3.0, self.w, 18.0), 13.0, 700, p.text, Al::C);
        self.g.text(&dt_.hm(), R::new(0.0, TITLE_H + 21.0, self.w, 16.0), 11.5, 400, p.sub, Al::C);
        let fav = self.favs.contains(&lower(&path));
        let tools: [(&'static str, &'static str, bool); 8] = [("play", "slide", false), ("rotL", "rotl", false), ("rotR", "rotr", false), ("edit", "edit", false), ("heart", "fav", fav), ("info", "info", info), ("share", "share", false), ("trash", "del", false)];
        let tw = 32.0 * tools.len() as f32 + 8.0;
        let tr = R::new(self.w - 14.0 - tw, cap_y, tw, 34.0);
        if tr.x > back.r() + 10.0 && tr.x > self.w / 2.0 + 110.0 || self.w > 900.0 {
            self.capsule(tr);
            for (k, (ic, id, on)) in tools.iter().enumerate() {
                self.icon_pill(R::new(tr.x + 4.0 + 32.0 * k as f32, cap_y + 3.0, 32.0, 28.0), ic, Hit::Lb(id), *on, true, dt);
            }
        }
        // filmstrip
        let sy = self.h - 84.0;
        let strip_on = self.s.filmstrip;
        let strip = R::new(0.0, sy, self.w - if info { 300.0 } else { 0.0 }, 84.0);
        if strip_on {
            self.g.fill(strip, p.lb);
        }
        if n > 1 && strip_on {
            let lo = idx.saturating_sub(20);
            let hi = (idx + 20).min(n - 1);
            let cx = strip.cx();
            let items: Vec<(usize, String)> = {
                let v = self.lb.as_ref().unwrap();
                (lo..=hi).map(|k| (k, v.items[k].path.clone())).collect()
            };
            for (k, pth) in items {
                let off = k as i32 - idx as i32;
                let cur = off == 0;
                let sz = if cur { 60.0 } else { 46.0 };
                let x = if cur { cx - 30.0 } else if off < 0 { cx - 30.0 - 8.0 - (-off) as f32 * 48.0 } else { cx + 30.0 + 8.0 + (off - 1) as f32 * 48.0 + 2.0 };
                if x + sz < strip.x || x > strip.r() {
                    continue;
                }
                let r = R::new(x, sy + 42.0 - sz / 2.0, sz, sz);
                self.g.rr(r, 6.0, p.card);
                if self.want_thumb(&pth, 128, want) {
                    if let Some(t) = self.thumbs.get(&pth) {
                        if t.bmp.w > 1 {
                            self.g.image_rr(&t.bmp, r, 6.0);
                        }
                    }
                }
                let hk = Hit::Strip(k);
                if cur {
                    self.g.rr_line(R::new(r.x - 2.0, r.y - 2.0, r.w + 4.0, r.h + 4.0), 8.0, p.accent, 2.0);
                } else {
                    let hv = self.ease(hk.clone(), if self.hover.as_ref() == Some(&hk) { 1.0 } else { 0.0 }, 0.12, dt);
                    self.g.rr(r, 6.0, p.lb.a(0.35 * (1.0 - hv)));
                }
                self.hit(r, hk);
            }
        }
        // info panel
        if info {
            let ip = R::new(self.w - 300.0, TB_H, 300.0, self.h - TB_H);
            self.g.fill(ip, p.side);
            self.g.fill(R::new(ip.x, ip.y, 1.0, ip.h), p.line);
            self.hit(ip, Hit::Block);
            self.g.text("Info", R::new(ip.x + 20.0, ip.y + 12.0, 200.0, 22.0), 15.0, 700, p.text, Al::L);
            let mut y = ip.y + 46.0;
            let sz = if size > 1_048_576 { format!("{:.1} MB", size as f64 / 1_048_576.0) } else { format!("{} KB", (size as f64 / 1024.0).round()) };
            let dim = if dims.0 > 0 { format!("{} \u{00D7} {} ({:.1} MP)", dims.0, dims.1, dims.0 as f64 * dims.1 as f64 / 1e6) } else if failed { "\u{2014}".into() } else { "\u{2026}".into() };
            let loc = std::path::Path::new(&path).parent().map(|p| p.to_string_lossy().into_owned()).unwrap_or_default();
            let mut extra = format!("{} of {}", idx + 1, n);
            if shot {
                extra.push_str(" \u{00B7} Screenshot");
            }
            if anim {
                extra.push_str(" \u{00B7} Animated");
            }
            let rows = [("Name", name.clone()), ("Date", format!("{}, {}", dt_.long(), dt_.hm())), ("Size", sz), ("Dimensions", dim), ("Location", loc), ("Photo", extra)];
            for (k, v) in rows {
                self.g.text(k, R::new(ip.x + 20.0, y, 260.0, 16.0), 11.5, 400, p.sub, Al::L);
                let lines = ((self.g.text_w(&v, 13.0, 500) / 260.0).ceil()).clamp(1.0, 4.0);
                self.g.text_wrap(&v, R::new(ip.x + 20.0, y + 17.0, 260.0, 18.0 * lines + 2.0), 13.0, 500, p.text);
                y += 17.0 + 18.0 * lines + 10.0;
                self.g.fill(R::new(ip.x + 20.0, y - 5.0, 260.0, 1.0), p.line);
            }
            let b = R::new(ip.x + 20.0, y + 8.0, 150.0, 30.0);
            let hv = self.hover == Some(Hit::Lb("reveal"));
            self.g.rr(b, 8.0, if hv { p.line } else { p.field });
            self.g.text("Show in Explorer", b, 13.0, 500, p.text, Al::C);
            self.hit(b, Hit::Lb("reveal"));
        }
    }

    // ---------- overlays ----------
    fn paint_theme_pop(&mut self, dt: f32) {
        let p = self.pal;
        let anchor = self.hits.iter().find(|(_, h)| *h == Hit::Tb("theme")).map(|(r, _)| *r).unwrap_or(R::new(self.w - 300.0, 6.0, 32.0, 28.0));
        let w = 236.0;
        let r = R::new((anchor.cx() - w / 2.0).clamp(8.0, self.w - w - 8.0), anchor.b() + 10.0, w, 124.0);
        self.hit(r, Hit::Block);
        self.g.shadow(r, 10.0, 6.0, 18.0, if p.dark { 0.47 } else { 0.18 });
        self.g.rr(r, 10.0, p.pill);
        self.g.rr_line(r, 10.0, p.line, 1.0);
        self.g.text("Appearance", R::new(r.x + 12.0, r.y + 8.0, 200.0, 18.0), 11.5, 600, p.faint, Al::L);
        let seg = R::new(r.x + 10.0, r.y + 28.0, r.w - 20.0, 30.0);
        self.g.rr(seg, 15.0, p.field);
        let opts = [("Light", "light"), ("Auto", "system"), ("Dark", "dark")];
        let ow = (seg.w - 4.0) / 3.0;
        for (k, (l, t)) in opts.iter().enumerate() {
            let o = R::new(seg.x + 2.0 + ow * k as f32, seg.y + 2.0, ow, 26.0);
            let on = self.s.theme == *t;
            if on {
                self.g.rr(o, 13.0, if p.dark { C::hex(0x5A5C64) } else { C::hex(0xFFFFFF) });
            }
            let hk = Hit::Theme(t);
            let hv = self.ease(hk.clone(), if self.hover.as_ref() == Some(&hk) { 1.0 } else { 0.0 }, 0.1, dt);
            self.g.text(l, o, 12.5, 500, if on { p.text } else { p.sub.lerp(p.text, hv) }, Al::C);
            self.hit(o, hk);
        }
        let ar = R::new(r.x + 6.0, r.y + 64.0, r.w - 12.0, 26.0);
        let hk = Hit::Theme("add");
        if self.hover.as_ref() == Some(&hk) {
            self.g.rr(ar, 6.0, p.accent.a(0.45));
        }
        self.g.icon("folder", ar.x + 14.0, ar.cy(), 15.0, p.sub, 1.4, None);
        self.g.text("Add Folder to Library\u{2026}", R::new(ar.x + 28.0, ar.y, ar.w - 30.0, ar.h), 13.0, 400, p.text, Al::L);
        self.hit(ar, hk);
        let br = R::new(r.x + 6.0, r.y + 92.0, r.w - 12.0, 26.0);
        let hk = Hit::Theme("about");
        if self.hover.as_ref() == Some(&hk) {
            self.g.rr(br, 6.0, p.accent.a(0.45));
        }
        self.g.icon("info", br.x + 14.0, br.cy(), 15.0, p.sub, 1.4, None);
        self.g.text("About Gallery", R::new(br.x + 28.0, br.y, br.w - 30.0, br.h), 13.0, 400, p.text, Al::L);
        self.hit(br, hk);
    }

    fn paint_menu(&mut self, _dt: f32) {
        let p = self.pal;
        let m = self.menu.take().unwrap();
        let mut w: f32 = 190.0;
        for it in &m.items {
            let tw = self.g.text_w(&it.label, 13.0, 400) + if it.hint.is_empty() { 0.0 } else { self.g.text_w(it.hint, 11.5, 400) + 24.0 };
            w = w.max(tw + 30.0);
        }
        let h: f32 = m.items.iter().map(|it| if it.act.is_none() { 9.0 } else { 26.0 }).sum::<f32>() + 12.0;
        let x = m.x.min(self.w - w - 6.0).max(6.0);
        let y = if m.y + h > self.h - 6.0 { (m.y - h).max(6.0) } else { m.y };
        let r = R::new(x, y, w, h);
        self.hit(R::new(0.0, 0.0, self.w, self.h), Hit::Block);
        self.g.shadow(r, 10.0, 6.0, 18.0, if p.dark { 0.47 } else { 0.18 });
        self.g.rr(r, 10.0, p.pill);
        self.g.rr_line(r, 10.0, p.line, 1.0);
        let mut yy = y + 6.0;
        for (k, it) in m.items.iter().enumerate() {
            if it.act.is_none() {
                self.g.fill(R::new(x + 8.0, yy + 4.0, w - 16.0, 1.0), p.line);
                yy += 9.0;
                continue;
            }
            let ir = R::new(x + 6.0, yy, w - 12.0, 26.0);
            let hk = Hit::Menu(k);
            let hv = self.hover.as_ref() == Some(&hk);
            if hv {
                self.g.rr(ir, 6.0, if it.danger { p.bad.a(0.85) } else { p.accent.a(0.45) });
            }
            let tc = if it.danger && !hv { p.bad } else { p.text };
            self.g.text(&it.label, R::new(ir.x + 8.0, ir.y, ir.w - 16.0, ir.h), 13.0, 400, tc, Al::L);
            if !it.hint.is_empty() {
                self.g.text(it.hint, R::new(ir.x + 8.0, ir.y, ir.w - 16.0, ir.h), 11.5, 400, if hv { p.text } else { p.faint }, Al::Rt);
            }
            self.hit(ir, hk);
            yy += 26.0;
        }
        self.menu = Some(m);
    }

    fn paint_prompt(&mut self, dt: f32) {
        let p = self.pal;
        let title = self.prompt.as_ref().unwrap().title.clone();
        self.g.fill(R::new(0.0, 0.0, self.w, self.h), C(0.0, 0.0, 0.0, 0.32));
        self.hit(R::new(0.0, 0.0, self.w, self.h), Hit::Block);
        let r = R::new((self.w - 360.0) / 2.0, (self.h - 160.0) / 2.0, 360.0, 160.0);
        self.g.shadow(r, 14.0, 6.0, 22.0, if p.dark { 0.47 } else { 0.18 });
        self.g.rr(r, 14.0, p.pill);
        self.g.rr_line(r, 14.0, p.line, 1.0);
        self.g.text(&title, R::new(r.x + 20.0, r.y + 16.0, r.w - 40.0, 22.0), 15.0, 700, p.text, Al::L);
        let er = R::new(r.x + 20.0, r.y + 52.0, r.w - 40.0, 32.0);
        self.g.rr(er, 8.0, p.field);
        self.g.rr_line(er, 8.0, p.accent, 1.5);
        crate::win::place_prompt_edit(self, R::new(er.x + 10.0, er.y + 1.0, er.w - 20.0, er.h - 2.0));
        let ok = R::new(r.r() - 20.0 - 90.0, r.b() - 50.0, 90.0, 30.0);
        let ca = R::new(ok.x - 10.0 - 90.0, ok.y, 90.0, 30.0);
        let hc = self.ease(Hit::PromptCancel, if self.hover == Some(Hit::PromptCancel) { 1.0 } else { 0.0 }, 0.1, dt);
        self.g.rr(ca, 8.0, p.field.lerp(p.line, hc));
        self.g.text("Cancel", ca, 13.0, 500, p.text, Al::C);
        let ho = self.hover == Some(Hit::PromptOk);
        self.g.rr(ok, 8.0, if ho { p.accent.lerp(C::hex(0xFFFFFF), 0.12) } else { p.accent });
        self.g.text("Create", ok, 13.0, 500, C::hex(0xFFFFFF), Al::C);
        self.hit(ca, Hit::PromptCancel);
        self.hit(ok, Hit::PromptOk);
    }

    fn paint_toast(&mut self) {
        let Some((m, t)) = self.toast.clone() else { return };
        let age = t.elapsed().as_secs_f32();
        let life = 2.4 + (m.len() as f32 / 40.0);
        if age > life {
            self.toast = None;
            return;
        }
        self.animating = true;
        let a = if age < 0.2 { age / 0.2 } else if age > life - 0.3 { (life - age) / 0.3 } else { 1.0 };
        let tw = self.g.text_w(&m, 13.0, 500).min(self.w - 80.0);
        let r = R::new((self.w - tw) / 2.0 - 18.0, self.h - 28.0 - 38.0 - if self.lb.is_some() { 70.0 } else { 0.0 }, tw + 36.0, 38.0);
        self.g.shadow(r, 19.0, 4.0, 12.0, 0.3 * a);
        self.g.rr(r, 19.0, C::hex(0x282829).a(0.95 * a));
        self.g.text(&m, R::new(r.x + 18.0, r.y, r.w - 36.0, r.h), 13.0, 500, C(1.0, 1.0, 1.0, a), Al::C);
    }
}

pub fn paint_ease(a: &mut App, key: Hit, target: f32, dt: f32) -> f32 {
    a.ease(key, target, 0.12, dt)
}

#[allow(dead_code)]
fn _unused() -> store::Dt {
    store::Dt::default()
}

/// Scrollbar for a full-height sheet (What's New when `wn`, else Settings): wider on hover, draggable.
pub fn sheet_scrollbar(a: &mut App, wn: bool) {
    let sc = if wn { a.wn_sc } else { a.set_sc };
    if sc.max <= 0.0 {
        return;
    }
    let key = if wn { "wn-sb" } else { "set-sb" };
    let hot = sc.drag.is_some() || sc.track.contains(a.mx, a.my);
    let t = sc.thumb();
    let w = if hot { 8.0 } else { 5.0 };
    a.g.rr(R::new(sc.track.r() - 3.0 - w, t.y, w, t.h), w / 2.0, a.pal.text.a(if hot { 0.45 } else { 0.28 }));
    a.hits.push((sc.track, Hit::Set(key)));
}
