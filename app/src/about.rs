// About page: credits, follow links and the UPI donation card (same details as RustZip's About).
use crate::app::{App, Hit};
use crate::gfx::{Al, C, R};

pub const INSTAGRAM: &str = "https://www.instagram.com/gadgetcue";
pub const YOUTUBE: &str = "https://www.youtube.com/@gadgetcue";
pub const TELEGRAM: &str = "https://t.me/gadgetcue";
const UPI_NAME: &str = "SIDDHANT RAMESH TAMGADGE";
const UPI_ID_MASKED: &str = "\u{00B7}\u{00B7}\u{00B7}\u{00B7}1936@kotakbank";

/// The UPI payment QR (version 4, 33x33 modules), copied from RustZip where it was checked to
/// decode to the same payment link as the original card.
const QR: [&str; 33] = [
    "#######..#...#..#.#..##.#.#######",
    "#.....#...#####...#...#...#.....#",
    "#.###.#.#.####..##..###...#.###.#",
    "#.###.#.#.###.###...#.###.#.###.#",
    "#.###.#.##.....#..####.#..#.###.#",
    "#.....#.####.#####..##....#.....#",
    "#######.#.#.#.#.#.#.#.#.#.#######",
    "........###..#.#.#####.##........",
    "#.#####....#.#.#####......#####..",
    "#.##.#...#..#.##.#.###.##.#...#.#",
    "#.....##..#.#..#.#.#.#...###..###",
    "#..#...#......#.#....##.#..#.##.#",
    "########.###...#....###.#####..#.",
    ".#..#...##.######...#...#..##.###",
    "#..#..##..#...#..#.#....#..#.#.#.",
    "...#.#.##...###.###...#.##...#.#.",
    "#....###.#.#.#...#.#..#.##..####.",
    "##.##...#.#......#..#..#.##......",
    ".#..#.#.....####.##..#..#...###..",
    "...###.####.#.#.##.####.##..#.###",
    "###.#.#....###.##........#####.#.",
    "###..#......#..#..#.#####.#.#.###",
    "#.....###.#....###..##.##.#.#..#.",
    "#..##...##.###.#....##.#.#..#.##.",
    "#.##..##..#.#####...###.#####.###",
    "........#.###.....#..#.##...#...#",
    "#######..###.##...#....##.#.#..#.",
    "#.....#.##.#....#.#.##.##...#.#.#",
    "#.###.#.###.#..#..###...#####....",
    "#.###.#.#..##..##.##..##...###...",
    "#.###.#.#.###....#.#.###.###.....",
    "#.....#..##..#..#.#..##.#...###..",
    "#######.#.##.#..#.#..#.###..#.##.",
];

pub fn open(a: &mut App) {
    a.about = true;
    a.theme_pop = false;
    a.menu = None;
    crate::win::show_edit(a, false);
    a.inval();
}

pub fn close(a: &mut App) {
    a.about = false;
    if a.lb.is_none() && a.editor.is_none() {
        crate::win::show_edit(a, true);
    }
    a.inval();
}

pub fn click(a: &mut App, k: &str) {
    match k {
        "close" => close(a),
        "instagram" => crate::sys::open_url(INSTAGRAM),
        "youtube" => crate::sys::open_url(YOUTUBE),
        "telegram" => crate::sys::open_url(TELEGRAM),
        "tour" => {
            close(a);
            crate::tour::open(a);
        }
        _ => {}
    }
}

fn paint_qr(a: &mut App, r: R) {
    a.g.rr(r, 14.0, C::hex(0xFFFFFF));
    let n = QR.len() as f32;
    let m = (r.w / (n + 5.0)).floor().max(1.0);
    let side = m * n;
    let ox = (r.cx() - side / 2.0).round();
    let oy = (r.cy() - side / 2.0).round();
    let black = C::hex(0x000000);
    for (row, line) in QR.iter().enumerate() {
        // merge horizontal runs so the QR is a handful of rectangles, not a thousand
        let b = line.as_bytes();
        let mut c = 0;
        while c < b.len() {
            if b[c] == b'#' {
                let s = c;
                while c < b.len() && b[c] == b'#' {
                    c += 1;
                }
                a.g.fill(R::new(ox + s as f32 * m, oy + row as f32 * m, (c - s) as f32 * m, m), black);
            } else {
                c += 1;
            }
        }
    }
}

fn brand(a: &mut App, which: &str, cx: f32, cy: f32, s: f32) {
    match which {
        "youtube" => {
            let b = R::new(cx - s / 2.0, cy - s * 0.35, s, s * 0.7);
            a.g.rr(b, b.h * 0.28, C::hex(0xFF0033));
            a.g.icon("play", cx + 0.5, cy, s * 0.62, C::hex(0xFFFFFF), 0.5, Some(C::hex(0xFFFFFF)));
        }
        "instagram" => {
            let col = C::hex(0xE1306C);
            let r = R::new(cx - s / 2.0, cy - s / 2.0, s, s);
            a.g.rr_line(r.inset(1.0), s * 0.28, col, s * 0.11);
            a.g.ellipse(cx, cy, s * 0.24, col);
            a.g.ellipse(cx, cy, s * 0.14, a.pal.pill);
            a.g.ellipse(r.r() - s * 0.25, r.y + s * 0.25, s * 0.07, col);
        }
        _ => {
            a.g.ellipse(cx, cy, s / 2.0, C::hex(0x27A7E7));
            a.g.icon("telegram", cx - s * 0.03, cy + s * 0.02, s * 0.78, C::hex(0xFFFFFF), 0.2, Some(C::hex(0xFFFFFF)));
        }
    }
}

/// The three follow capsules; returns the y below them. Their hits are About("instagram"|...).
pub fn follows(a: &mut App, lx: f32, mut y: f32, lw: f32, dt: f32) -> f32 {
    let p = a.pal;
    for (id, label) in [("instagram", "Instagram"), ("youtube", "YouTube"), ("telegram", "Telegram")] {
        let r = R::new(lx, y, lw, 46.0);
        let hk = Hit::About(id);
        let ht = a.hover.as_ref() == Some(&hk);
        let e = crate::paint::paint_ease(a, hk.clone(), if ht { 1.0 } else { 0.0 }, dt);
        a.g.rr(r, 12.0, p.field.lerp(p.line, e));
        brand(a, id, r.x + 26.0, r.cy(), 24.0);
        a.g.text(label, R::new(r.x + 50.0, r.y + 6.0, r.w - 80.0, 18.0), 13.0, 600, p.text, Al::L);
        a.g.text("@gadgetcue", R::new(r.x + 50.0, r.y + 24.0, r.w - 80.0, 16.0), 11.5, 400, p.sub, Al::L);
        a.g.icon("chevR", r.r() - 20.0, r.cy(), 14.0, p.sub.lerp(p.text, e), 1.6, None);
        a.hits.push((r, hk));
        y += 54.0;
    }
    y
}

/// Width of the donation card for a given QR size.
pub fn donation_w(qr_side: f32) -> f32 {
    qr_side + 36.0
}

/// The UPI donation card with its footer tab, top-left at (x, y).
pub fn donation(a: &mut App, x: f32, y: f32, qr_side: f32) {
    let cw = donation_w(qr_side);
    let ch = 18.0 + qr_side + 16.0 + 62.0;
    let dc = R::new(x, y, cw, ch);
    let crimson = C::hex(0xC41248);
    let tab = R::new(dc.x + 20.0, dc.b() - 20.0, dc.w - 40.0, 52.0);
    a.g.rr(tab, 16.0, crimson);
    a.g.text("Scan to pay with any UPI app", R::new(tab.x, tab.b() - 30.0, tab.w, 26.0), 11.5, 500, C(1.0, 1.0, 1.0, 0.9), Al::C);
    a.g.shadow(dc, 22.0, 8.0, 20.0, 0.35);
    a.g.grad_v(dc, 22.0, C::hex(0x1C0A12), crimson);
    a.g.rr_line(dc, 22.0, C(1.0, 1.0, 1.0, 0.11), 1.0);
    paint_qr(a, R::new(dc.x + 18.0, dc.y + 18.0, qr_side, qr_side));
    let ty = dc.y + 18.0 + qr_side + 14.0;
    a.g.text(UPI_NAME, R::new(dc.x + 22.0, ty, dc.w - 44.0, 22.0), if qr_side < 200.0 { 12.5 } else { 14.0 }, 600, C::hex(0xFFFFFF), Al::L);
    a.g.text(&format!("UPI ID:  {}", UPI_ID_MASKED), R::new(dc.x + 22.0, ty + 26.0, dc.w - 44.0, 18.0), 12.5, 400, C(1.0, 1.0, 1.0, 0.88), Al::L);
}

pub const PITCH: &str = "Gallery is free, with no ads and no tracking. If it saves you time, you can buy me a coffee by scanning the QR with any UPI app (GPay, PhonePe, Paytm, BHIM\u{2026}).";

pub fn paint(a: &mut App, dt: f32) {
    let p = a.pal;
    let full = R::new(0.0, 0.0, a.w, a.h);
    a.g.fill(full, C(0.0, 0.0, 0.0, 0.38));
    a.hits.push((full, Hit::About("close")));
    let w = 700.0f32.min(a.w - 40.0);
    let h = 560.0f32.min(a.h - 40.0);
    let card = R::new((a.w - w) / 2.0, (a.h - h) / 2.0, w, h);
    a.g.shadow(card, 14.0, 6.0, 24.0, if p.dark { 0.47 } else { 0.18 });
    a.g.rr(card, 14.0, p.pill);
    a.g.rr_line(card, 14.0, p.line, 1.0);
    a.hits.push((card, Hit::Block));
    // header
    let icon = R::new(card.x + 24.0, card.y + 22.0, 52.0, 52.0);
    a.g.grad_v(icon, 13.0, p.accent.lerp(C::hex(0xFFFFFF), 0.25), p.accent);
    a.g.icon("photos", icon.cx(), icon.cy(), 32.0, C::hex(0xFFFFFF), 1.8, None);
    a.g.text("Gallery", R::new(icon.r() + 14.0, card.y + 24.0, 300.0, 28.0), 22.0, 700, p.text, Al::L);
    a.g.text(&format!("Version {}  \u{00B7}  Fast, tiny photo gallery for Windows", env!("CARGO_PKG_VERSION")), R::new(icon.r() + 14.0, card.y + 52.0, w - 160.0, 20.0), 12.5, 400, p.sub, Al::L);
    let xr = R::new(card.r() - 44.0, card.y + 14.0, 30.0, 30.0);
    if xr.contains(a.mx, a.my) {
        a.g.rr(xr, 15.0, p.hover);
    }
    a.g.icon("x", xr.cx(), xr.cy(), 14.0, p.sub, 1.6, None);
    a.hits.push((xr, Hit::About("close")));
    a.g.fill(R::new(card.x + 24.0, card.y + 96.0, w - 48.0, 1.0), p.line);

    // left: credits + follow + pitch + tour
    let lx = card.x + 24.0;
    let lw = w - 24.0 * 3.0 - 276.0;
    let mut y = card.y + 116.0;
    a.g.text("This app is brought to you by", R::new(lx, y, lw, 20.0), 13.0, 400, p.sub, Al::L);
    y += 20.0;
    a.g.text("@gadgetcue", R::new(lx, y, lw, 30.0), 22.0, 700, p.accent, Al::L);
    y += 42.0;
    a.g.text("Follow", R::new(lx, y, lw, 18.0), 11.5, 600, p.faint, Al::L);
    y += 24.0;
    y = follows(a, lx, y, lw, dt);
    y += 10.0;
    a.g.text_wrap(PITCH, R::new(lx, y, lw, 90.0), 12.5, 400, p.sub);
    let tb = R::new(lx, card.b() - 54.0, 140.0, 30.0);
    let ht = a.hover == Some(Hit::About("tour"));
    a.g.rr(tb, 8.0, if ht { p.line } else { p.field });
    a.g.text("Welcome Tour", tb, 13.0, 500, p.text, Al::C);
    a.hits.push((tb, Hit::About("tour")));

    // right: donation card
    let qr_side = 240.0f32.min(h - 240.0);
    donation(a, card.r() - 24.0 - donation_w(qr_side), card.y + 116.0, qr_side);
}
