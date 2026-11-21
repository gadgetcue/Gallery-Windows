// "What's New" sheet: full window height, shown once after each update (settings.last_version).
use crate::app::{App, Hit};
use crate::gfx::{Al, C, R};

pub const VERSION: &str = env!("CARGO_PKG_VERSION");

/// (icon, title, detail) for the current version. Update with every release.
const NOTES: [(&str, &str, &str); 9] = [
    ("play", "Rebuilt from scratch in Rust", "Gallery now opens in about 0.15 s and the whole app is 1 MB. The old version was 232 MB and took over a second."),
    ("photos", "Thumbnails from Windows", "Uses the same thumbnail cache as Explorer, so even big libraries fill the screen in about a second."),
    ("shot", "Lighter on your PC", "Less memory than before, frees what it doesn't need when idle, and uses no CPU when you're not using it."),
    ("sidebar", "New toolbar and look", "Pill-style toolbar, smoother scrolling, rounded thumbnails, and light, dark and auto themes."),
    ("edit", "Photo editor", "Adjust light and colour, apply filters, crop, rotate, flip and straighten. Edits are saved as a copy."),
    ("album", "Albums, favourites and hiding", "Organise photos without moving them. Right-click for everything you can do with a photo."),
    ("share", "Share and more", "Share with the Windows share sheet, copy the image or path, or set a photo as your desktop background."),
    ("gear", "Settings", "A new Settings page for theme, folders, default view, slideshow speed, filmstrip and performance options."),
    ("heart", "About and welcome tour", "Credits, follow links and a way to support the app, plus a short tour for first-time users."),
];

/// Show after an update (never on a first run: the welcome tour covers that).
pub fn check_on_start(a: &mut App) {
    if a.s.last_version != VERSION {
        if a.s.onboarded && a.tour.is_none() {
            open(a);
        } else {
            a.s.last_version = VERSION.to_string();
            a.s.save();
        }
    }
}

pub fn open(a: &mut App) {
    a.whatsnew = true;
    a.wn_sc.reset();
    a.theme_pop = false;
    a.menu = None;
    crate::win::show_edit(a, false);
    a.inval();
}

pub fn close(a: &mut App) {
    a.whatsnew = false;
    if a.s.last_version != VERSION {
        a.s.last_version = VERSION.to_string();
        a.s.save();
    }
    if a.lb.is_none() && a.editor.is_none() && !a.about && a.tour.is_none() && !a.settings_open {
        crate::win::show_edit(a, true);
    }
    a.inval();
}

pub fn wheel(a: &mut App, delta: f32) {
    a.wn_sc.wheel(delta);
    if a.frames_log {
        crate::perf::mark(&format!("wn wheel {} -> to {} max {}", delta, a.wn_sc.to, a.wn_sc.max));
    }
    a.kick();
    a.inval();
}

pub fn paint(a: &mut App, dt: f32) {
    if a.wn_sc.step(dt) {
        a.animating = true;
    }
    let p = a.pal;
    let full = R::new(0.0, 0.0, a.w, a.h);
    a.g.fill(full, C(0.0, 0.0, 0.0, 0.42));
    a.hits.push((full, Hit::Block));
    let w = 560.0f32.min(a.w - 32.0);
    // full height of the window
    let card = R::new((a.w - w) / 2.0, 16.0, w, a.h - 32.0);
    a.g.shadow(card, 14.0, 6.0, 24.0, if p.dark { 0.47 } else { 0.18 });
    a.g.rr(card, 14.0, p.pill);
    a.g.rr_line(card, 14.0, p.line, 1.0);
    a.hits.push((card, Hit::Block));
    // hero band
    let hero = R::new(card.x, card.y, card.w, 170.0);
    a.g.grad_v(hero, 14.0, p.accent.lerp(C::hex(0xFFFFFF), 0.2), p.accent.lerp(C::hex(0x000000), 0.15));
    a.g.fill(R::new(card.x, hero.b() - 14.0, card.w, 14.0), p.accent.lerp(C::hex(0x000000), 0.15));
    let ic = R::new(card.cx() - 30.0, card.y + 24.0, 60.0, 60.0);
    a.g.rr(ic, 15.0, C(1.0, 1.0, 1.0, 0.2));
    a.g.icon("photos", ic.cx(), ic.cy(), 36.0, C::hex(0xFFFFFF), 1.7, None);
    a.g.text("What\u{2019}s New", R::new(card.x, card.y + 96.0, card.w, 30.0), 24.0, 700, C::hex(0xFFFFFF), Al::C);
    a.g.text(&format!("Gallery {}", VERSION), R::new(card.x, card.y + 128.0, card.w, 20.0), 13.0, 500, C(1.0, 1.0, 1.0, 0.85), Al::C);
    // notes
    let footer_h = 72.0;
    let body = R::new(card.x, hero.b(), card.w, card.h - hero.h - footer_h);
    a.g.clip(body);
    let x = card.x + 28.0;
    let iw = card.w - 56.0;
    let mut y = body.y + 22.0 - a.wn_sc.pos;
    for (icon, title, detail) in NOTES {
        let ib = R::new(x, y, 38.0, 38.0);
        a.g.rr(ib, 10.0, p.accent.a(0.14));
        a.g.icon(icon, ib.cx(), ib.cy(), 20.0, p.accent, 1.5, None);
        a.g.text(title, R::new(x + 52.0, y - 1.0, iw - 52.0, 20.0), 14.0, 600, p.text, Al::L);
        let lines = (a.g.text_w(detail, 12.5, 400) / (iw - 52.0)).ceil().clamp(1.0, 4.0);
        a.g.text_wrap(detail, R::new(x + 52.0, y + 20.0, iw - 52.0, 18.0 * lines + 4.0), 12.5, 400, p.sub);
        y += 28.0 + 18.0 * lines + 16.0;
    }
    let content_h = y + 8.0 + a.wn_sc.pos - body.y;
    a.g.unclip();
    a.wn_sc.extent(content_h, body);
    crate::paint::sheet_scrollbar(a, true);
    // footer
    a.g.fill(R::new(card.x, card.b() - footer_h, card.w, 1.0), p.line);
    let b = R::new(card.x + 28.0, card.b() - footer_h + 18.0, card.w - 56.0, 38.0);
    let hv = a.hover == Some(Hit::Set("wn-close"));
    a.g.rr(b, 10.0, if hv { p.accent.lerp(C::hex(0xFFFFFF), 0.12) } else { p.accent });
    a.g.text("Continue", b, 14.0, 600, C::hex(0xFFFFFF), Al::C);
    a.hits.push((b, Hit::Set("wn-close")));
}
