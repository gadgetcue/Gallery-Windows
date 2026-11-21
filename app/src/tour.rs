// First-run welcome tour: 5 screens (welcome, browsing, default app, look, credits + donation).
// Shown once (settings.onboarded); reopen from About > Welcome Tour.
use crate::app::{App, Hit};
use crate::gfx::{Al, C, R};

const PAGES: u8 = 5;

pub fn open(a: &mut App) {
    a.tour = Some(0);
    a.theme_pop = false;
    a.menu = None;
    if !a.s.onboarded {
        a.s.onboarded = true;
        a.s.save();
    }
    crate::win::show_edit(a, false);
    a.kick();
}

pub fn close(a: &mut App) {
    a.tour = None;
    if a.lb.is_none() && a.editor.is_none() && !a.about {
        crate::win::show_edit(a, true);
    }
    a.inval();
}

fn go(a: &mut App, d: i32) {
    let Some(p) = a.tour else { return };
    let n = p as i32 + d;
    if n >= PAGES as i32 {
        close(a);
    } else if n >= 0 {
        a.tour = Some(n as u8);
        a.inval();
    }
}

pub fn click(a: &mut App, k: &str) {
    match k {
        "skip" => close(a),
        "next" => go(a, 1),
        "back" => go(a, -1),
        "defaults" => crate::sys::open_url("ms-settings:defaultapps"),
        "light" | "system" | "dark" => {
            let t = if k == "light" { "light" } else if k == "dark" { "dark" } else { "system" };
            a.set_theme(t);
        }
        _ => {
            if let Some(i) = k.strip_prefix("dot") {
                a.tour = i.parse().ok();
                a.inval();
            }
        }
    }
}

pub fn key(a: &mut App, vk: u16) {
    use windows::Win32::UI::Input::KeyboardAndMouse::{VK_ESCAPE, VK_LEFT, VK_RETURN, VK_RIGHT};
    if vk == VK_ESCAPE.0 {
        close(a);
    } else if vk == VK_RIGHT.0 || vk == VK_RETURN.0 {
        go(a, 1);
    } else if vk == VK_LEFT.0 {
        go(a, -1);
    }
}

fn bullet(a: &mut App, icon: &'static str, title: &str, body: &str, x: f32, y: f32, w: f32) {
    let p = a.pal;
    let ib = R::new(x, y, 36.0, 36.0);
    a.g.rr(ib, 10.0, p.accent.a(0.14));
    a.g.icon(icon, ib.cx(), ib.cy(), 19.0, p.accent, 1.5, None);
    a.g.text(title, R::new(x + 50.0, y - 1.0, w - 50.0, 20.0), 13.5, 600, p.text, Al::L);
    a.g.text_wrap(body, R::new(x + 50.0, y + 19.0, w - 50.0, 40.0), 12.5, 400, p.sub);
}

fn pill_btn(a: &mut App, r: R, label: &str, hit: &'static str, primary: bool) {
    let p = a.pal;
    let h = a.hover == Some(Hit::Tour(hit));
    if primary {
        a.g.rr(r, 8.0, if h { p.accent.lerp(C::hex(0xFFFFFF), 0.12) } else { p.accent });
        a.g.text(label, r, 13.0, 600, C::hex(0xFFFFFF), Al::C);
    } else {
        a.g.rr(r, 8.0, if h { p.line } else { p.field });
        a.g.text(label, r, 13.0, 500, p.text, Al::C);
    }
    a.hits.push((r, Hit::Tour(hit)));
}

pub fn paint(a: &mut App, dt: f32) {
    let Some(page) = a.tour else { return };
    let p = a.pal;
    let full = R::new(0.0, 0.0, a.w, a.h);
    a.g.fill(full, C(0.0, 0.0, 0.0, 0.42));
    a.hits.push((full, Hit::Block));
    let wide = page == 4;
    let w = (if wide { 700.0 } else { 540.0f32 }).min(a.w - 40.0);
    let h = (if wide { 560.0 } else { 520.0f32 }).min(a.h - 40.0);
    let card = R::new((a.w - w) / 2.0, (a.h - h) / 2.0, w, h);
    a.g.shadow(card, 14.0, 6.0, 24.0, if p.dark { 0.47 } else { 0.18 });
    a.g.rr(card, 14.0, p.pill);
    a.g.rr_line(card, 14.0, p.line, 1.0);
    a.hits.push((card, Hit::Block));
    a.g.text(&format!("{} of {}", page + 1, PAGES), R::new(card.x + 24.0, card.y + 16.0, 100.0, 18.0), 11.5, 500, p.faint, Al::L);
    if page + 1 < PAGES {
        let sk = R::new(card.r() - 74.0, card.y + 10.0, 56.0, 28.0);
        let h = a.hover == Some(Hit::Tour("skip"));
        if h {
            a.g.rr(sk, 8.0, p.hover);
        }
        a.g.text("Skip", sk, 12.5, 500, if h { p.text } else { p.sub }, Al::C);
        a.hits.push((sk, Hit::Tour("skip")));
    }
    let x = card.x + 32.0;
    let iw = w - 64.0;
    let mut y = card.y + 50.0;
    let hero = |a: &mut App, icon: &'static str, y: f32| {
        let ir = R::new(card.cx() - 36.0, y, 72.0, 72.0);
        a.g.shadow(ir, 18.0, 4.0, 12.0, 0.25);
        a.g.grad_v(ir, 18.0, a.pal.accent.lerp(C::hex(0xFFFFFF), 0.25), a.pal.accent);
        a.g.icon(icon, ir.cx(), ir.cy(), 42.0, C::hex(0xFFFFFF), 1.7, None);
    };
    match page {
        0 => {
            hero(a, "photos", y);
            y += 92.0;
            a.g.text("Welcome to Gallery", R::new(card.x, y, w, 30.0), 22.0, 700, p.text, Al::C);
            y += 32.0;
            a.g.text("Your photos, open in a blink.", R::new(card.x, y, w, 20.0), 13.5, 400, p.sub, Al::C);
            y += 42.0;
            bullet(a, "play", "Opens instantly", "A 1 MB native app that starts in a fraction of a second.", x, y, iw);
            y += 66.0;
            bullet(a, "photos", "Thumbnails from Windows", "Uses the same thumbnail cache as Explorer, so big libraries load fast.", x, y, iw);
            y += 66.0;
            bullet(a, "heart", "Free and private", "No ads, no account, no tracking. Your photos never leave your PC.", x, y, iw);
        }
        1 => {
            hero(a, "album", y);
            y += 92.0;
            a.g.text("Browse your way", R::new(card.x, y, w, 30.0), 22.0, 700, p.text, Al::C);
            y += 46.0;
            bullet(a, "clock", "Years, Months, Days, All Photos", "Switch views from the toolbar. Click a year or month to drill in.", x, y, iw);
            y += 62.0;
            bullet(a, "search", "Search", "Find photos by name, folder, year, month, album, \u{201C}screenshot\u{201D} or \u{201C}favorite\u{201D}. Ctrl+F.", x, y, iw);
            y += 62.0;
            bullet(a, "edit", "View and edit", "Arrow keys step, the wheel zooms, E edits, F favorites, S shares, Delete recycles.", x, y, iw);
            y += 62.0;
            bullet(a, "album", "Albums and hiding", "Right-click photos to add them to albums or hide them.", x, y, iw);
        }
        2 => {
            hero(a, "check", y);
            y += 92.0;
            a.g.text("Make Gallery your photo viewer", R::new(card.x, y, w, 30.0), 22.0, 700, p.text, Al::C);
            y += 34.0;
            a.g.text_wrap("Double-click any photo in Explorer and it opens in Gallery, already decoding while the window appears.", R::new(x + 20.0, y, iw - 40.0, 44.0), 13.0, 400, p.sub);
            y += 62.0;
            bullet(a, "gear", "Set it once", "Open Default apps, choose Gallery, then set it for .jpg, .png, .heic and the rest.", x, y, iw);
            y += 62.0;
            bullet(a, "folder", "Or use Open with", "Right-click a photo, Open with, Gallery, and tick \u{201C}Always\u{201D}.", x, y, iw);
            y += 70.0;
            pill_btn(a, R::new(card.cx() - 90.0, y, 180.0, 32.0), "Open Default apps", "defaults", false);
        }
        3 => {
            hero(a, "gear", y);
            y += 92.0;
            a.g.text("Pick your look", R::new(card.x, y, w, 30.0), 22.0, 700, p.text, Al::C);
            y += 34.0;
            a.g.text("Change it later from the toolbar\u{2019}s Appearance menu.", R::new(card.x, y, w, 20.0), 13.0, 400, p.sub, Al::C);
            y += 44.0;
            let opts = [("Light", "light", false), ("Auto", "system", false), ("Dark", "dark", true)];
            let bw = (iw - 24.0) / 3.0;
            for (k, (label, id, dark)) in opts.iter().enumerate() {
                let r = R::new(x + k as f32 * (bw + 12.0), y, bw, 150.0);
                let on = a.s.theme == *id;
                let hv = a.hover == Some(Hit::Tour(*id));
                a.g.rr(r, 12.0, if on { p.accent.a(0.14) } else if hv { p.hover } else { p.field });
                if on {
                    a.g.rr_line(r, 12.0, p.accent, 2.0);
                }
                // miniature window preview
                let pr = R::new(r.x + 14.0, r.y + 14.0, r.w - 28.0, 92.0);
                let pv = |d: bool| crate::app::Pal::new(d);
                let (l, dk) = (pv(false), pv(true));
                if *id == "system" {
                    a.g.rr(R::new(pr.x, pr.y, pr.w / 2.0 + 6.0, pr.h), 8.0, l.toolbar);
                    a.g.rr(R::new(pr.cx() - 6.0, pr.y, pr.w / 2.0 + 6.0, pr.h), 8.0, dk.toolbar);
                    a.g.fill(R::new(pr.cx() - 6.0, pr.y, 6.0, pr.h), l.toolbar);
                } else {
                    let q = if *dark { dk } else { l };
                    a.g.rr(pr, 8.0, q.toolbar);
                    a.g.fill(R::new(pr.x + 8.0, pr.y + 26.0, pr.w * 0.28, pr.h - 34.0), q.side);
                    for i in 0..3 {
                        a.g.rr(R::new(pr.x + pr.w * 0.36 + i as f32 * (pr.w * 0.19), pr.y + 30.0, pr.w * 0.17, 24.0), 3.0, q.accent.a(0.55 - i as f32 * 0.12));
                        a.g.rr(R::new(pr.x + pr.w * 0.36 + i as f32 * (pr.w * 0.19), pr.y + 58.0, pr.w * 0.17, 24.0), 3.0, q.sub.a(0.35));
                    }
                    a.g.rr(R::new(pr.x + 8.0, pr.y + 8.0, pr.w * 0.5, 10.0), 5.0, q.pill);
                }
                a.g.text(label, R::new(r.x, r.b() - 36.0, r.w, 24.0), 13.5, if on { 600 } else { 500 }, if on { p.accent } else { p.text }, Al::C);
                a.hits.push((r, Hit::Tour(*id)));
            }
        }
        _ => {
            // credits, follow and donation
            let lx = card.x + 28.0;
            let qr_side = 196.0f32.min(h - 250.0);
            let dw = crate::about::donation_w(qr_side);
            let lw = w - 28.0 * 3.0 - dw;
            y = card.y + 50.0;
            a.g.text("This app is brought to you by", R::new(lx, y, lw, 20.0), 13.0, 400, p.sub, Al::L);
            y += 20.0;
            a.g.text("@gadgetcue", R::new(lx, y, lw, 34.0), 26.0, 700, p.accent, Al::L);
            y += 46.0;
            a.g.text("Follow for more apps like this", R::new(lx, y, lw, 18.0), 11.5, 600, p.faint, Al::L);
            y += 24.0;
            y = crate::about::follows(a, lx, y, lw, dt);
            y += 8.0;
            a.g.text_wrap(crate::about::PITCH, R::new(lx, y, lw, 90.0), 12.5, 400, p.sub);
            crate::about::donation(a, card.r() - 28.0 - dw, card.y + 54.0, qr_side);
        }
    }
    // footer: dots + back/next
    let fy = card.b() - 52.0;
    let dots_w = PAGES as f32 * 14.0;
    for i in 0..PAGES {
        let cx = card.x + 32.0 + i as f32 * 14.0 + 4.0;
        a.g.ellipse(cx, fy + 16.0, 4.0, if i == page { p.accent } else { p.faint.a(0.5) });
        a.hits.push((R::new(cx - 7.0, fy + 6.0, 14.0, 20.0), Hit::Tour(DOTS[i as usize])));
    }
    let _ = dots_w;
    let nb = R::new(card.r() - 32.0 - 110.0, fy, 110.0, 32.0);
    pill_btn(a, nb, if page + 1 == PAGES { "Get Started" } else { "Next" }, "next", true);
    if page > 0 {
        pill_btn(a, R::new(nb.x - 10.0 - 90.0, fy, 90.0, 32.0), "Back", "back", false);
    }
}

const DOTS: [&str; 5] = ["dot0", "dot1", "dot2", "dot3", "dot4"];
