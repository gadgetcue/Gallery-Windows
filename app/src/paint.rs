// All drawing. Every frame is drawn from state; clickable areas are recorded in `hits`.
use crate::app::*;
use crate::gfx::{rot_scale, Al, C, R};
use crate::store;
use std::time::Instant;

pub const SEGS: [(&str, &str); 4] = [("Years", "years"), ("Months", "months"), ("Days", "days"), ("All Photos", "all")];

impl App {
    pub(crate) fn ease(&mut self, key: Hit, target: f32, dur: f32, dt: f32) -> f32 {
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

    pub(crate) fn hit(&mut self, r: R, h: Hit) {
        self.hits.push((r, h));
    }

    pub(crate) fn capsule(&self, r: R) {
        let p = self.pal;
        self.g.shadow(r, r.h / 2.0, 1.0, 4.0, p.shadow);
        self.g.rr(r, r.h / 2.0, p.pill);
        self.g.rr_line(r, r.h / 2.0, p.pill_line, 1.0);
    }

    /// 32x28 icon pill. Returns nothing; registers its hit when enabled.
    pub(crate) fn icon_pill(&mut self, r: R, icon: &'static str, hit: Hit, on: bool, enabled: bool, dt: f32) {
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
        if self.side_sc.step(dt) {
            self.animating = true;
        }
        self.poll_cleanup();
        if crate::dups::READY.swap(false, std::sync::atomic::Ordering::Relaxed) && self.view == "dups" {
            self.list_dirty = true;
            self.relayout();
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
        crate::toolbar::paint_tip(self);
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
                        // Clean Up preview: label every copy Keep or Remove (removed ones are dimmed)
                        let mark = self.cleanup.as_ref().map(|r| (r.contains(&i), self.cleanup_prot.contains(&i)));
                        if let Some((rem, prot)) = mark {
                            if rem {
                                self.g.rr(tr, 6.0, p.bg.a(0.55));
                            }
                            let (label, col) = if rem { ("Remove", C::hex(0xFF3B30)) } else if prot { ("Protected", p.accent) } else { ("Keep", C::hex(0x30A050)) };
                            let tw = self.g.text_w(label, 11.0, 600) + 18.0;
                            let br = R::new(tr.x + 6.0, tr.y + 6.0, tw, 20.0);
                            self.g.rr(br, 10.0, col);
                            self.g.text(label, br, 11.0, 600, C::hex(0xFFFFFF), Al::C);
                        }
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
                        if hov && self.cleanup.is_none() {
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
                Row::Dirs { h, items, .. } => {
                    for (t, x, w) in items {
                        let cov = self.photos.get(t.cover).map(|ph| (ph.path.clone(), ph.ar));
                        let ih = h - 46.0;
                        if !visible {
                            if let Some((cp, ar)) = &cov {
                                if !self.thumbs.contains_key(cp) {
                                    prefetch.push((cp.clone(), self.thumb_px_cover(*w, ih, *ar)));
                                }
                            }
                            continue;
                        }
                        let r0 = R::new(cr.x + x, ry, *w, *h);
                        let hk = Hit::Dir(t.path.clone());
                        let hv = self.ease(hk.clone(), if self.hover.as_ref() == Some(&hk) { 1.0 } else { 0.0 }, 0.12, dt);
                        if hv > 0.0 {
                            self.g.rr(R::new(r0.x - 6.0, r0.y - 6.0, r0.w + 12.0, r0.h + 6.0), 14.0, p.hover.a(hv));
                        }
                        // a folder "stack": two offset sheets behind the cover
                        let ir = R::new(r0.x, r0.y + 8.0, r0.w, ih - 8.0);
                        self.g.rr(R::new(ir.x + 16.0, r0.y, ir.w - 32.0, 12.0), 6.0, p.card.lerp(p.text, 0.08));
                        self.g.rr(R::new(ir.x + 8.0, r0.y + 4.0, ir.w - 16.0, 12.0), 7.0, p.card.lerp(p.text, 0.04));
                        self.g.rr(ir, 10.0, p.card);
                        if let Some((cp, ar)) = cov {
                            let px = self.thumb_px_cover(ir.w, ir.h, ar);
                            if self.want_thumb(&cp, px, want) {
                                if let Some(tb) = self.thumbs.get(&cp) {
                                    if tb.bmp.w > 1 {
                                        self.g.image_rr(&tb.bmp, ir, 10.0);
                                    }
                                }
                            }
                        }
                        let badge = R::new(ir.x + 8.0, ir.b() - 34.0, 26.0, 26.0);
                        self.g.rr(badge, 8.0, C(0.0, 0.0, 0.0, 0.45));
                        self.g.icon("folder", badge.cx(), badge.cy(), 16.0, C::hex(0xFFFFFF), 1.5, None);
                        self.g.text(&t.name, R::new(r0.x + 2.0, ir.b() + 6.0, r0.w - 4.0, 20.0), 13.5, 600, p.text, Al::L);
                        let n = t.count;
                        self.g.text(&format!("{} photo{}", n, if n == 1 { "" } else { "s" }), R::new(r0.x + 2.0, ir.b() + 25.0, r0.w - 4.0, 16.0), 11.5, 400, p.sub, Al::L);
                        self.hit(r0, hk);
                    }
                }
                Row::Line { h, i, .. } => {
                    let i = *i;
                    let Some(ph) = self.photos.get(i) else { continue };
                    let path = ph.path.clone();
                    let px = self.thumb_px_cover(36.0, 36.0, ph.ar);
                    if !visible {
                        if !self.thumbs.contains_key(&path) {
                            prefetch.push((path, px));
                        }
                        continue;
                    }
                    let (name, fav, size, wh, mt, dir) = (ph.name.clone(), ph.fav, ph.size, (ph.w, ph.h), ph.mtime, parent_dir(&ph.path));
                    let dt_s = { let d = ph.dt; format!("{} {} {}, {}", d.d, &store::MONTHS[(d.m.max(1) - 1) as usize % 12][..3], d.y, d.hm()) };
                    let _ = mt;
                    let rr = R::new(cr.x + 8.0, ry + 1.0, cr.w - 16.0, h - 2.0);
                    let sel = self.sel.contains(&i);
                    let hov = matches!(self.hover, Some(Hit::Tile(k)) | Some(Hit::TileFav(k)) if k == i);
                    if sel {
                        self.g.rr(rr, 8.0, p.accent.a(if p.dark { 0.24 } else { 0.14 }));
                    } else if hov {
                        self.g.rr(rr, 8.0, p.hover);
                    }
                    self.hit(rr, Hit::Tile(i));
                    let tr = R::new(cr.x + 16.0, ry + 4.0, 36.0, 36.0);
                    self.g.rr(tr, 6.0, p.card);
                    if self.want_thumb(&path, px, want) {
                        if let Some(t) = self.thumbs.get(&path) {
                            if t.bmp.w > 1 {
                                self.g.image_rr(&t.bmp, tr, 6.0);
                            }
                        }
                    }
                    self.hit(tr, Hit::Tile(i)); // the viewer opens out of the thumbnail
                    for (id, _, x, w) in list_cols(cr.w) {
                        let c = R::new(cr.x + x, ry, w - 12.0, *h);
                        match id {
                            "name" => {
                                let nr = R::new(c.x + 48.0, c.y, c.w - 48.0 - if fav { 22.0 } else { 0.0 }, c.h);
                                self.g.text(&name, nr, 13.0, if sel { 600 } else { 400 }, p.text, Al::L);
                                if fav {
                                    let nw = self.g.text_w(&name, 13.0, 400).min(nr.w);
                                    self.g.icon("heart", nr.x + nw + 13.0, c.cy(), 12.0, p.accent, 1.4, Some(p.accent));
                                }
                            }
                            "date" => self.g.text(&dt_s, c, 12.5, 400, p.sub, Al::L),
                            "size" => self.g.text(&human_size(size), c, 12.5, 400, p.sub, Al::Rt),
                            "dims" => self.g.text(&if wh.0 > 1 { format!("{} \u{00D7} {}", wh.0, wh.1) } else { String::new() }, c, 12.5, 400, p.sub, Al::L),
                            _ => self.g.text(&dir, c, 12.5, 400, p.faint, Al::L),
                        }
                    }
                    // hover: a heart button at the end of the name column toggles the favourite
                    let fh = Hit::TileFav(i);
                    if hov || self.hover.as_ref() == Some(&fh) {
                        let nc = list_cols(cr.w)[0];
                        let br = R::new(cr.x + nc.2 + nc.3 - 40.0, ry + h / 2.0 - 13.0, 26.0, 26.0);
                        let over = self.hover.as_ref() == Some(&fh);
                        self.g.ellipse(br.cx(), br.cy(), 13.0, if over { p.hover.lerp(p.text, 0.08) } else { p.hover });
                        self.g.icon("heart", br.cx(), br.cy(), 14.0, if fav { p.accent } else { p.sub }, 1.5, if fav { Some(p.accent) } else { None });
                        self.hit(br, fh);
                    }
                    if !sel {
                        self.g.fill(R::new(cr.x + 68.0, ry + h - 0.5, cr.w - 84.0, 1.0), p.line.a(0.6));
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
        if self.eff_mode() == "list" && !self.list.is_empty() {
            // sticky column header; click sorts, click again flips the order
            let hr = R::new(cr.x, cr.y, cr.w, LIST_HDR);
            self.g.fill(hr, p.bg);
            self.g.fill(R::new(cr.x + 16.0, hr.b() - 1.0, cr.w - 32.0, 1.0), p.line);
            for (id, label, x, w) in list_cols(cr.w) {
                let (lx, lw) = if id == "name" { (x + 48.0, w - 48.0) } else { (x, w - 12.0) };
                let c = R::new(cr.x + lx, cr.y, lw, LIST_HDR);
                let on = self.s.sort == id;
                let hk = Hit::Sort(id);
                let hv = self.hover.as_ref() == Some(&hk);
                let col = if on || hv { p.text } else { p.sub };
                let txt = if on { format!("{} {}", label, if self.s.sort_desc { "\u{2193}" } else { "\u{2191}" }) } else { label.to_string() };
                let al = if id == "size" { Al::Rt } else { Al::L };
                self.g.text(&txt, c, 11.5, 600, col, al);
                self.hit(c, hk);
            }
        }
        if self.view == "dups" && !self.dup_idx.is_empty() {
            // summary bar, pinned to the top of the content, with the clean-up controls
            let by = cr.y + 8.0;
            self.g.fill(R::new(cr.x, cr.y, cr.w, 48.0), p.bg);
            self.g.fill(R::new(cr.x + 16.0, cr.y + 47.0, cr.w - 32.0, 1.0), p.line);
            let (run, rdone, rtotal) = self.clean_run.lock().map(|g| (g.running, g.done, g.total)).unwrap_or((false, 0, 0));
            let mut btns: Vec<(&'static str, String, Option<C>, f32)> = Vec::new();
            let text = if self.cleanup.is_some() {
                let (keep, rem, bytes) = self.cleanup_summary();
                if run {
                    format!("Moving copies to the Recycle Bin\u{2026} {} of {}", rdone.min(rtotal), rtotal)
                } else {
                    btns.push(("dupgo", format!("Move {} to Recycle Bin", rem), Some(C::hex(0xFF3B30)), 200.0));
                    btns.push(("dupcancel", "Cancel".into(), None, 84.0));
                    format!("Keeping {} \u{00B7} removing {} \u{00B7} frees {} \u{00B7} click a copy to switch it", keep, rem, human_size(bytes))
                }
            } else {
                let extra: usize = self.dup_idx.iter().map(|g| g.len() - 1).sum();
                let waste: u64 = self.dup_idx.iter().map(|g| self.photos[g[0]].size * (g.len() as u64 - 1)).sum();
                let (scanning, sd, st) = self.dups.lock().map(|g| (g.running, g.done, g.total)).unwrap_or((false, 0, 0));
                if !scanning {
                    btns.push(("dupclean", "Clean Up\u{2026}".into(), Some(p.accent), 112.0));
                    btns.push(("dupsel", "Select Extra Copies".into(), None, 156.0));
                }
                let more = if scanning { format!(" \u{00B7} still comparing ({} of {})", sd.min(st), st) } else { String::new() };
                format!("{} sets \u{00B7} {} extra cop{} using {}{}", self.dup_idx.len(), extra, if extra == 1 { "y" } else { "ies" }, human_size(waste), more)
            };
            let bw: f32 = btns.iter().map(|b| b.3 + 8.0).sum();
            self.g.text(&text, R::new(cr.x + 16.0, by, (cr.w - 32.0 - bw).max(60.0), 32.0), 13.0, 500, p.text, Al::L);
            let mut bx = cr.r() - 16.0;
            for (id, label, fill, w) in btns {
                let b = R::new(bx - w, by + 1.0, w, 30.0);
                bx = b.x - 8.0;
                let hk = Hit::Tb(id);
                let hv = self.hover.as_ref() == Some(&hk);
                match fill {
                    Some(c) => {
                        self.g.rr(b, 15.0, if hv { c.lerp(C::hex(0xFFFFFF), 0.14) } else { c });
                        self.g.text(&label, b, 12.5, 500, C::hex(0xFFFFFF), Al::C);
                    }
                    None => {
                        self.g.rr(b, 15.0, if hv { p.hover.lerp(p.text, 0.06) } else { p.hover });
                        self.g.text(&label, b, 12.5, 500, p.text, Al::C);
                    }
                }
                self.hit(b, hk);
            }
        }
        self.g.unclip();
        // queue: visible first, then the screen around it
        for it in prefetch.into_iter().rev() {
            want.insert(0, it);
        }
        if self.list.is_empty() && self.lb.is_none() {
            let cx = cr.cx();
            let y0 = cr.y + 120.0;
            self.g.icon("photos", cx, y0 + 28.0, 56.0, p.accent, 1.6, None);
            let msg: String = if self.view == "dups" {
                let (run, done, total, phase) = self.dups.lock().map(|g| (g.running, g.done, g.total, g.phase)).unwrap_or((false, 0, 0, 1));
                if run && total > 0 && phase == 2 {
                    format!("Comparing likely duplicates\u{2026} {} of {}", done.min(total), total)
                } else if run && total > 0 {
                    format!("Looking for duplicates\u{2026} checked {} of {} photos", done.min(total), total)
                } else if run {
                    "Looking for duplicates\u{2026}".into()
                } else {
                    "No duplicates found.".into()
                }
            } else if self.scanning && (self.photos.is_empty() || self.view.starts_with("f:")) {
                "Looking for photos\u{2026}".into()
            } else if !self.search.is_empty() {
                "No results.".into()
            } else {
                "No photos here yet.".into()
            };
            let msg = msg.as_str();
            self.g.text(msg,R::new(cr.x, y0 + 66.0, cr.w, 24.0), 14.0, 400, p.sub, Al::C);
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
        let list_b = self.h - 92.0;
        let y_top = TB_H + 4.0;
        let mut y = y_top - self.side_sc.pos.round();
        // section header: click to fold it away (remembered in settings); returns whether it's open
        let sec = |me: &mut App, key: &'static str, t: &str, y: &mut f32, extra: f32| -> bool {
            let open = !me.s.collapsed.iter().any(|c| c == key);
            let hr = R::new(x0 + 10.0, *y + 2.0, SIDE_W - 20.0 - extra, 26.0);
            let hk = Hit::SideSec(key);
            let hv = me.ease(hk.clone(), if me.hover.as_ref() == Some(&hk) { 1.0 } else { 0.0 }, 0.12, dt);
            let col = p.faint.lerp(p.text, hv * 0.6);
            me.g.text(t, R::new(x0 + 18.0, *y + 8.0, 160.0, 18.0), 11.5, 600, col, Al::L);
            let tw = me.g.text_w(t, 11.5, 600);
            // chevron: always shown when folded, otherwise on hover
            let ca = if open { hv } else { 1.0 };
            if ca > 0.01 {
                me.g.icon(if open { "chevD" } else { "chevR" }, x0 + 18.0 + tw + 10.0, *y + 17.0, 11.0, p.faint.a(ca), 1.6, None);
            }
            if hr.b() > TB_H && hr.y < list_b {
                me.hit(hr, hk);
            }
            *y += 28.0;
            open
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
            if r.b() > TB_H && r.y < list_b {
                me.hit(r, hit);
            }
            *y += 32.0;
        };
        let plus = |me: &mut App, hk: Hit, sy: f32| {
            let add = R::new(x0 + SIDE_W - 40.0, sy + 4.0, 26.0, 24.0);
            let ah = me.hover.as_ref() == Some(&hk);
            if ah {
                me.g.rr(add, 8.0, p.hover);
            }
            me.g.icon("plus", add.cx(), add.cy(), 15.0, if ah { p.text } else { p.sub }, 1.5, None);
            if add.b() > TB_H && add.y < list_b {
                me.hit(add, hk);
            }
        };
        if sec(self, "library", "Library", &mut y, 0.0) {
            row(self, "lib".into(), "photos", "Library", None, None, &mut y, want);
            row(self, "fav".into(), "heart", "Favorites", Some(self.favs.len()).filter(|n| *n > 0), None, &mut y, want);
            row(self, "recent".into(), "clock", "Recents", None, None, &mut y, want);
        }
        if sec(self, "media", "Media Types", &mut y, 0.0) {
            row(self, "shots".into(), "shot", "Screenshots", None, None, &mut y, want);
            row(self, "anim".into(), "anim", "Animated", None, None, &mut y, want);
        }
        // folders
        let fy = y;
        let open = sec(self, "folders", "Folders", &mut y, 34.0);
        plus(self, Hit::SideAdd, fy);
        let drives = self.drive_list();
        for f in if open { self.s.folders.clone() } else { vec![] } {
            if drives.iter().any(|d| d.0.eq_ignore_ascii_case(&f)) {
                continue; // whole drives live in the Drives section
            }
            let cover = self.covers.get(&f).cloned().flatten();
            let name = folder_name(&f);
            row(self, format!("f:{}", f), "folder", &name, None, cover, &mut y, want);
        }
        if !drives.is_empty() && sec(self, "drives", "Drives", &mut y, 0.0) {
            for (root, label, free, _total, _rem) in &drives {
                let r = R::new(x0 + 10.0, y, SIDE_W - 20.0, 32.0);
                let v = format!("f:{}", root);
                let hk = Hit::Drive(root.clone());
                let active = self.view.eq_ignore_ascii_case(&v);
                let added = self.s.folders.iter().any(|f| f.eq_ignore_ascii_case(root));
                let hv = self.ease(hk.clone(), if self.hover.as_ref() == Some(&hk) { 1.0 } else { 0.0 }, 0.12, dt);
                if active {
                    self.g.rr(r, 8.0, p.accent.a(if p.dark { 0.2 } else { 0.13 }));
                } else if hv > 0.0 {
                    self.g.rr(r, 8.0, p.hover.a(hv));
                }
                self.g.icon("drive", r.x + 18.0, r.cy(), 18.0, if added || active { p.accent } else { p.sub }, 1.5, None);
                let letter = root.trim_end_matches('\\');
                let free_s = format!("{} free", human_size(*free).replace(".0 ", " "));
                let fw = self.g.text_w(&free_s, 11.0, 400) + 4.0;
                // shorten the label, never the drive letter
                let avail = r.w - 36.0 - fw - 8.0;
                let mut lab = label.clone();
                let mut t = format!("{} ({})", lab, letter);
                while self.g.text_w(&t, 13.0, if active { 600 } else { 400 }) > avail && lab.chars().count() > 1 {
                    lab.pop();
                    t = format!("{}\u{2026} ({})", lab.trim_end(), letter);
                }
                self.g.text(&t, R::new(r.x + 36.0, r.y, avail + 6.0, r.h), 13.0, if active { 600 } else { 400 }, if active { p.accent } else { p.text }, Al::L);
                self.g.text(&free_s, R::new(r.r() - fw - 6.0, r.y, fw, r.h), 11.0, 400, p.faint, Al::Rt);
                if r.b() > TB_H && r.y < list_b {
                    self.hit(r, hk);
                }
                y += 32.0;
            }
        }
        let ay = y;
        let open = sec(self, "albums", "Albums", &mut y, 34.0);
        plus(self, Hit::Tb("newalbum"), ay);
        if open {
            if self.s.albums.is_empty() {
                let r = R::new(x0 + 10.0, y, SIDE_W - 20.0, 32.0);
                let hk = Hit::Tb("newalbum");
                let hv = self.ease(Hit::Set("side-newalbum"), if self.hover.as_ref() == Some(&hk) && r.contains(self.mx, self.my) { 1.0 } else { 0.0 }, 0.12, dt);
                if hv > 0.0 {
                    self.g.rr(r, 8.0, p.hover.a(hv));
                }
                self.g.icon("album", r.x + 18.0, r.cy(), 18.0, p.sub, 1.5, None);
                self.g.text("New Album\u{2026}", R::new(r.x + 36.0, r.y, r.w - 40.0, r.h), 13.0, 400, p.sub, Al::L);
                if r.b() > TB_H && r.y < list_b {
                    self.hit(r, hk);
                }
                y += 32.0;
            }
            for (n, l) in self.s.albums.clone() {
                row(self, format!("a:{}", n), "album", &n, Some(l.len()), None, &mut y, want);
            }
        }
        if sec(self, "utilities", "Utilities", &mut y, 0.0) {
            row(self, "dups".into(), "copy", "Duplicates", None, None, &mut y, want);
            row(self, "hidden".into(), "eyeoff", "Hidden", None, None, &mut y, want);
        }
        // scrolling when the folders, drives and albums outgrow the window
        let view = R::new(x0, TB_H, SIDE_W, (list_b - TB_H).max(0.0));
        let content_h = y + self.side_sc.pos.round() - TB_H + 8.0;
        self.side_sc.extent(content_h, view);
        if self.side_sc.max > 0.0 {
            let near = self.mx < sw && self.my > TB_H && self.my < list_b;
            let hot = self.side_sc.drag.is_some() || self.hover == Some(Hit::SideSb);
            if near || hot {
                let t = self.side_sc.thumb();
                let w = if hot { 7.0 } else { 4.0 };
                self.g.rr(R::new(sw - 3.0 - w, t.y, w, t.h), w / 2.0, p.text.a(if hot { 0.4 } else { 0.22 }));
                self.hit(R::new(sw - 12.0, view.y, 12.0, view.h), Hit::SideSb);
            }
        }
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
        crate::toolbar::paint(self, dt);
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
        let okl = if title == "Rename Album" { "Rename" } else { "Create" };
        self.g.text(okl, ok, 13.0, 500, C::hex(0xFFFFFF), Al::C);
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

/// List-view columns: (sort key, header, x from the content's left edge, width). Narrow windows drop the
/// folder, then the dimensions column; the name column takes what is left.
pub fn list_cols(w: f32) -> Vec<(&'static str, &'static str, f32, f32)> {
    let mut fixed: Vec<(&'static str, &'static str, f32)> = vec![("date", "Date", 170.0), ("size", "Size", 96.0)];
    if w >= 640.0 {
        fixed.push(("dims", "Dimensions", 120.0));
    }
    if w >= 860.0 {
        fixed.push(("folder", "Folder", (w * 0.22).clamp(160.0, 320.0)));
    }
    let used: f32 = fixed.iter().map(|f| f.2).sum();
    let name_w = (w - 32.0 - used).max(120.0);
    let mut v = vec![("name", "Name", 16.0, name_w)];
    let mut x = 16.0 + name_w;
    for (id, l, fw) in fixed {
        let x0 = if id == "size" { x } else { x + 16.0 };
        v.push((id, l, x0, fw));
        x += fw;
    }
    v
}

pub fn human_size(b: u64) -> String {
    let f = b as f64;
    if f >= 1e9 {
        format!("{:.1} GB", f / 1e9)
    } else if f >= 1e6 {
        format!("{:.1} MB", f / 1e6)
    } else {
        format!("{:.0} KB", (f / 1e3).max(1.0))
    }
}

fn parent_dir(p: &str) -> String {
    let d = p.rsplit_once('\\').map(|t| t.0).unwrap_or("");
    if d.len() <= 2 { format!("{}\\", d) } else { crate::app::folder_name(d) }
}
