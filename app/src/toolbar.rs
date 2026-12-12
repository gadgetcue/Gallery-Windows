// Customizable toolbar. The layout is a list of groups; a group is one pill capsule holding one or more
// buttons, so a group of one is a button on its own. "~" is the flexible gap that holds the title (what is left
// of it sits on the left, what is right of it on the right). Items missing from the list are hidden.
// Stored in settings as e.g. "sidebar;back+forward;~;modes;grid+list+folders;search".
use crate::app::{App, Hit, TB_H, TITLE_H};
use crate::gfx::{Al, C, R};
use std::time::Instant;

pub struct Item {
    pub id: &'static str,
    pub icon: &'static str,
    pub label: &'static str,
    pub keys: &'static str,
}

pub static ITEMS: [Item; 13] = [
    Item { id: "sidebar", icon: "sidebar", label: "Sidebar", keys: "Ctrl+B" },
    Item { id: "back", icon: "chevL", label: "Back", keys: "Backspace" },
    Item { id: "forward", icon: "chevR", label: "Forward", keys: "Alt+Right" },
    Item { id: "refresh", icon: "refresh", label: "Refresh", keys: "F5" },
    Item { id: "zoomout", icon: "minus", label: "Smaller thumbnails", keys: "Ctrl+Minus" },
    Item { id: "zoomin", icon: "plus", label: "Larger thumbnails", keys: "Ctrl+Plus" },
    Item { id: "theme", icon: "moon", label: "Theme", keys: "" },
    Item { id: "grid", icon: "grid", label: "Grid", keys: "Ctrl+1" },
    Item { id: "list", icon: "list", label: "List", keys: "Ctrl+2" },
    Item { id: "folders", icon: "folder", label: "Folders", keys: "Ctrl+3" },
    Item { id: "settings", icon: "gear", label: "Settings", keys: "Ctrl+," },
    Item { id: "modes", icon: "clock", label: "Years, Months, Days, All", keys: "1 to 4" },
    Item { id: "search", icon: "search", label: "Search", keys: "Ctrl+F" },
];

pub const DEFAULT: &str = "sidebar;back+forward;~;modes;grid+list+folders;refresh+zoomout+zoomin+theme;search";

pub type Groups = Vec<Vec<&'static str>>;

pub fn item(id: &str) -> Option<&'static Item> {
    ITEMS.iter().find(|i| i.id == id)
}

fn canon(id: &str) -> Option<&'static str> {
    if id == "~" {
        Some("~")
    } else {
        item(id).map(|i| i.id)
    }
}

/// Items that always sit in a capsule of their own.
pub fn is_wide(id: &str) -> bool {
    matches!(id, "modes" | "search" | "~")
}

pub fn parse(s: &str) -> Groups {
    let mut out: Groups = vec![];
    let mut seen: Vec<&'static str> = vec![];
    for part in s.split(';') {
        let mut cur: Vec<&'static str> = vec![];
        for tok in part.split('+') {
            let Some(id) = canon(tok.trim()) else { continue };
            if seen.contains(&id) {
                continue;
            }
            seen.push(id);
            if is_wide(id) {
                if !cur.is_empty() {
                    out.push(std::mem::take(&mut cur));
                }
                out.push(vec![id]);
            } else {
                cur.push(id);
            }
        }
        if !cur.is_empty() {
            out.push(cur);
        }
    }
    if out.is_empty() {
        return if s == DEFAULT { vec![vec!["~"]] } else { parse(DEFAULT) };
    }
    if !seen.contains(&"~") {
        let at = out.len().min(1);
        out.insert(at, vec!["~"]);
    }
    out
}

pub fn encode(g: &Groups) -> String {
    g.iter().map(|x| x.join("+")).collect::<Vec<_>>().join(";")
}

pub struct State {
    pub groups: Groups,
    pub edit: bool,
    pub drag: Option<&'static str>,
    /// rectangle of every group (same order as `groups`) from the last paint
    pub geo: Vec<R>,
    pub hover_at: Instant,
}

impl State {
    pub fn new(saved: &str) -> State {
        State { groups: parse(if saved.is_empty() { DEFAULT } else { saved }), edit: false, drag: None, geo: vec![], hover_at: Instant::now() }
    }
    pub fn has(&self, id: &str) -> bool {
        self.groups.iter().any(|g| g.contains(&id))
    }
}

#[derive(Clone, Copy, PartialEq, Debug)]
enum Drop {
    None,
    Hide,
    /// new single group before this group index
    Insert(usize),
    /// join this group at this position
    Join(usize, usize),
}

fn target(a: &App, id: &str) -> Drop {
    let (x, y) = (a.mx, a.my);
    if y >= TB_H {
        return if a.tb.has(id) && id != "~" { Drop::Hide } else { Drop::None };
    }
    let groups = &a.tb.groups;
    let geo = &a.tb.geo;
    if geo.len() != groups.len() || geo.is_empty() {
        return Drop::None;
    }
    let src = groups.iter().position(|g| g.contains(&id));
    let wide_id = is_wide(id);
    for (gi, r) in geo.iter().enumerate() {
        if r.w <= 0.0 || x < r.x || x > r.r() {
            continue;
        }
        let gwide = is_wide(groups[gi][0]);
        if wide_id || gwide {
            return Drop::Insert(if x < r.cx() { gi } else { gi + 1 });
        }
        if x < r.x + 10.0 {
            return Drop::Insert(gi);
        }
        if x > r.r() - 10.0 {
            return Drop::Insert(gi + 1);
        }
        if Some(gi) == src && groups[gi].len() == 1 {
            return Drop::None;
        }
        let n = groups[gi].len();
        let pos = (((x - (r.x + 4.0)) / 32.0).round().max(0.0) as usize).min(n);
        return Drop::Join(gi, pos);
    }
    for (gi, r) in geo.iter().enumerate() {
        if r.w > 0.0 && x < r.x {
            return Drop::Insert(gi);
        }
    }
    Drop::Insert(geo.len())
}

fn apply_drop(groups: &mut Groups, id: &'static str, d: Drop) {
    let src = groups.iter().enumerate().find_map(|(gi, g)| g.iter().position(|&k| k == id).map(|si| (gi, si)));
    match d {
        Drop::None => {}
        Drop::Hide => {
            if id == "~" {
                return;
            }
            if let Some((sg, si)) = src {
                groups[sg].remove(si);
                if groups[sg].is_empty() {
                    groups.remove(sg);
                }
            }
        }
        Drop::Join(g, pos) => {
            let (mut g, mut pos) = (g, pos);
            if let Some((sg, si)) = src {
                groups[sg].remove(si);
                if sg == g && si < pos {
                    pos -= 1;
                }
                if groups[sg].is_empty() {
                    groups.remove(sg);
                    if sg < g {
                        g -= 1;
                    }
                }
            }
            let g = g.min(groups.len().saturating_sub(1));
            let pos = pos.min(groups[g].len());
            groups[g].insert(pos, id);
        }
        Drop::Insert(g) => {
            let mut g = g;
            if let Some((sg, si)) = src {
                groups[sg].remove(si);
                if groups[sg].is_empty() {
                    groups.remove(sg);
                    if sg < g {
                        g -= 1;
                    }
                }
            }
            groups.insert(g.min(groups.len()), vec![id]);
        }
    }
}

fn commit(a: &mut App) {
    let e = encode(&a.tb.groups);
    a.s.toolbar = if e == DEFAULT { String::new() } else { e };
    a.s.save();
    apply_edit_vis(a);
    a.layout_dirty = true;
    a.kick();
}

/// The search field is a real child window: show it only while the toolbar has the box and isn't being edited.
pub fn apply_edit_vis(a: &App) {
    let on = a.tb.has("search") && !a.tb.edit && a.lb.is_none() && a.editor.is_none() && !a.settings_open && !a.about && a.tour.is_none() && !a.whatsnew;
    crate::win::show_edit_raw(a, on);
}

pub fn enter_edit(a: &mut App) {
    a.menu = None;
    a.theme_pop = false;
    a.tb.edit = true;
    a.tb.drag = None;
    apply_edit_vis(a);
    a.kick();
}

pub fn exit_edit(a: &mut App) {
    a.tb.edit = false;
    a.tb.drag = None;
    crate::win::capture(a.hwnd, false);
    apply_edit_vis(a);
    a.kick();
}

pub fn reset(a: &mut App) {
    a.tb.groups = parse(DEFAULT);
    a.tb.drag = None;
    commit(a);
}

pub fn drop_now(a: &mut App) {
    let Some(id) = a.tb.drag.take() else { return };
    crate::win::capture(a.hwnd, false);
    let d = target(a, id);
    apply_drop(&mut a.tb.groups, id, d);
    commit(a);
}

// ---------- painting ----------

fn is_on(a: &App, id: &str) -> bool {
    match id {
        "sidebar" => a.s.sidebar,
        "theme" => a.theme_pop,
        "grid" => a.s.layout == "grid" || !matches!(a.s.layout.as_str(), "list" | "folders"),
        "list" | "folders" => a.s.layout == id,
        _ => false,
    }
}

fn is_enabled(a: &App, id: &str) -> bool {
    match id {
        "back" => a.nav_can_back(),
        "forward" => a.nav_can_fwd(),
        "zoomout" => a.s.zoom > 120.5,
        "zoomin" => a.s.zoom < 419.5,
        _ => true,
    }
}

fn button(a: &mut App, it: &'static Item, r: R, dt: f32) {
    if a.tb.edit {
        if a.tb.drag == Some(it.id) {
            a.g.rr(r, 14.0, a.pal.accent.a(0.14));
        } else {
            a.icon_pill(r, it.icon, Hit::TbItem(it.id), false, true, dt);
        }
        return;
    }
    let hit = match it.id {
        "grid" | "list" | "folders" => Hit::Layout(it.id),
        id => Hit::Tb(id),
    };
    let (on, en) = (is_on(a, it.id), is_enabled(a, it.id));
    a.icon_pill(r, it.icon, hit, on, en, dt);
}

pub fn paint(a: &mut App, dt: f32) {
    let p = a.pal;
    let band = R::new(0.0, 0.0, a.w, TB_H);
    a.g.fill(band, p.toolbar);
    a.hit(band, Hit::Drag);
    if a.lb.is_some() {
        return;
    }
    let edit = a.tb.edit;
    let cap_y = TITLE_H + 2.0 + 18.0 - 17.0;
    let groups = a.tb.groups.clone();
    let n = groups.len();
    let ti = groups.iter().position(|g| g[0] == "~").unwrap_or(0);
    // widths
    let narrow = a.w < 980.0;
    let sw = if narrow { 150.0 } else { 218.0 };
    let labels: Vec<(f32, &'static str, &'static str)> = crate::paint::SEGS.iter().map(|(l, m)| (a.g.text_w(l, 12.5, 500) + 22.0, *l, *m)).collect();
    let segw: f32 = labels.iter().map(|l| l.0).sum::<f32>() + 8.0;
    let mut widths: Vec<f32> = groups
        .iter()
        .map(|g| match g[0] {
            "~" => 0.0,
            "modes" => segw,
            "search" => sw,
            _ => 32.0 * g.len() as f32 + 8.0,
        })
        .collect();
    let span = |ws: &[f32]| -> f32 {
        let v: Vec<f32> = ws.iter().copied().filter(|w| *w > 0.0).collect();
        if v.is_empty() { 0.0 } else { v.iter().sum::<f32>() + 10.0 * (v.len() as f32 - 1.0) }
    };
    // not enough room: the Years/Months/Days/All switch goes first
    if let Some(mi) = groups.iter().position(|g| g[0] == "modes") {
        if span(&widths[..ti.min(n)]) + span(&widths[(ti + 1).min(n)..]) + 130.0 > a.w - 28.0 {
            widths[mi] = 0.0;
        }
    }
    // positions
    let mut geo: Vec<R> = vec![R::new(0.0, cap_y, 0.0, 34.0); n];
    let mut x = 14.0;
    let mut left_end = 14.0;
    for gi in 0..ti.min(n) {
        if widths[gi] <= 0.0 {
            continue;
        }
        geo[gi] = R::new(x, cap_y, widths[gi], 34.0);
        x += widths[gi] + 10.0;
        left_end = x - 10.0 + 12.0;
    }
    let right_w = span(&widths[(ti + 1).min(n)..]);
    let mut x = a.w - 14.0 - right_w;
    let right_start = if right_w > 0.0 { x } else { a.w - 14.0 + 10.0 };
    for gi in (ti + 1)..n {
        if widths[gi] <= 0.0 {
            continue;
        }
        geo[gi] = R::new(x, cap_y, widths[gi], 34.0);
        x += widths[gi] + 10.0;
    }
    let title_r = R::new(left_end, cap_y, (right_start - 10.0 - left_end).max(0.0), 34.0);
    if ti < n {
        geo[ti] = title_r;
    }
    // draw
    let mut has_search = false;
    for (gi, g) in groups.iter().enumerate() {
        let r = geo[gi];
        match g[0] {
            "~" => {
                if edit {
                    if a.tb.drag == Some("~") {
                        a.g.rr(r, 17.0, p.accent.a(0.10));
                    } else {
                        a.g.rr_line(r, 17.0, p.accent.a(0.45), 1.5);
                        let t = a.title();
                        a.g.text(&t, R::new(r.x + 14.0, r.y, (r.w - 28.0).max(0.0), r.h), 16.0, 700, p.faint, Al::L);
                        a.hit(r, Hit::TbItem("~"));
                    }
                } else {
                    let t = a.title();
                    a.g.text(&t, r, 16.0, 700, p.text, Al::L);
                }
            }
            _ if r.w <= 0.0 => {}
            "search" => {
                has_search = true;
                a.capsule(r);
                a.g.icon("search", r.x + 15.0, r.cy(), 14.0, p.faint, 1.5, None);
                if edit {
                    a.g.text("Search", R::new(r.x + 32.0, r.y, r.w - 40.0, r.h), 13.0, 400, p.faint, Al::L);
                    if a.tb.drag == Some("search") {
                        a.g.rr(r, 17.0, p.accent.a(0.14));
                    } else {
                        a.hit(r, Hit::TbItem("search"));
                    }
                } else {
                    a.edit_rect = R::new(r.x + 28.0, r.y + 1.0, r.w - 28.0 - 26.0, r.h - 2.0);
                    if !a.search.is_empty() {
                        let xr = R::new(r.r() - 24.0, r.cy() - 10.0, 20.0, 20.0);
                        let hv = a.hover == Some(Hit::Tb("clear"));
                        a.g.icon("x", xr.cx(), xr.cy(), 13.0, if hv { p.text } else { p.faint }, 1.6, None);
                        a.hit(xr, Hit::Tb("clear"));
                    }
                    crate::win::place_edit(a);
                }
            }
            "modes" => {
                a.capsule(r);
                if edit {
                    let mut x = r.x + 4.0;
                    for (w, l, _) in &labels {
                        a.g.text(l, R::new(x, r.y + 3.0, *w, 28.0), 12.5, 500, p.faint, Al::C);
                        x += w;
                    }
                    if a.tb.drag == Some("modes") {
                        a.g.rr(r, 17.0, p.accent.a(0.14));
                    } else {
                        a.hit(r, Hit::TbItem("modes"));
                    }
                } else {
                    segmented(a, r, &labels, dt);
                }
            }
            _ => {
                a.capsule(r);
                for (k, id) in g.iter().enumerate() {
                    if let Some(it) = item(id) {
                        button(a, it, R::new(r.x + 4.0 + 32.0 * k as f32, cap_y + 3.0, 32.0, 28.0), dt);
                    }
                }
            }
        }
        if edit && g[0] != "~" && r.w > 0.0 {
            a.g.rr_line(r, 17.0, p.accent.a(0.5), 1.5);
        }
    }
    let _ = has_search;
    a.tb.geo = geo;
    if edit {
        paint_edit(a, dt);
    }
}

fn segmented(a: &mut App, sr: R, labels: &[(f32, &'static str, &'static str)], dt: f32) {
    let p = a.pal;
    let cap_y = sr.y;
    let cur = a.eff_mode().to_string();
    let mut x = sr.x + 4.0;
    let mut target = (x, labels[0].0);
    for (w, _, m) in labels {
        if *m == cur {
            target = (x, *w);
        }
        x += w;
    }
    if !a.seg_init {
        a.seg_x = target.0;
        a.seg_w = target.1;
        a.seg_init = true;
    }
    let k = 1.0 - (-dt / 0.05).exp();
    if (a.seg_x - target.0).abs() > 0.3 || (a.seg_w - target.1).abs() > 0.3 {
        a.seg_x += (target.0 - a.seg_x) * k;
        a.seg_w += (target.1 - a.seg_w) * k;
        a.animating = true;
    } else {
        a.seg_x = target.0;
        a.seg_w = target.1;
    }
    if cur != "list" && cur != "folders" && cur != "dups" {
        a.g.rr(R::new(a.seg_x, cap_y + 3.0, a.seg_w, 28.0), 14.0, p.seg);
    }
    let mut x = sr.x + 4.0;
    for (w, l, m) in labels {
        let r = R::new(x, cap_y + 3.0, *w, 28.0);
        let hk = Hit::Seg(m);
        let hv = a.ease(hk.clone(), if a.hover.as_ref() == Some(&hk) { 1.0 } else { 0.0 }, 0.1, dt);
        let c = if *m == cur { p.text } else { p.sub.lerp(p.text, hv) };
        a.g.text(l, r, 12.5, 500, c, Al::C);
        a.hit(r, hk);
        x += w;
    }
}

fn chip_w(a: &mut App, it: &Item) -> f32 {
    34.0 + a.g.text_w(it.label, 12.5, 500) + 12.0
}

/// The customize panel under the toolbar: hidden buttons, Reset, Done, plus the drag ghost and drop marker.
fn paint_edit(a: &mut App, dt: f32) {
    let p = a.pal;
    let below = R::new(0.0, TB_H, a.w, (a.h - TB_H).max(0.0));
    a.g.fill(below, C(0.0, 0.0, 0.0, if p.dark { 0.45 } else { 0.28 }));
    a.hit(below, Hit::Block);
    let pw = (a.w - 32.0).min(700.0);
    let px = ((a.w - pw) / 2.0).floor();
    let inner = pw - 40.0;
    // hidden chips layout
    let hidden: Vec<&'static Item> = ITEMS.iter().filter(|i| !a.tb.has(i.id)).collect();
    let mut rows: Vec<Vec<(&'static Item, f32)>> = vec![vec![]];
    let mut rowx = 0.0;
    for it in &hidden {
        let w = chip_w(a, it);
        if rowx + w > inner && !rows.last().unwrap().is_empty() {
            rows.push(vec![]);
            rowx = 0.0;
        }
        rows.last_mut().unwrap().push((it, w));
        rowx += w + 8.0;
    }
    let chip_rows = if hidden.is_empty() { 1 } else { rows.len() };
    let ph = 18.0 + 22.0 + 20.0 + 18.0 + 30.0 + chip_rows as f32 * 42.0 + 14.0 + 30.0 + 18.0;
    let panel = R::new(px, TB_H + 12.0, pw, ph);
    a.g.shadow(panel, 16.0, 8.0, 28.0, if p.dark { 0.55 } else { 0.22 });
    a.g.rr(panel, 16.0, p.pill);
    let hide_drop = a.tb.drag.map(|id| a.my >= TB_H && a.tb.has(id) && id != "~").unwrap_or(false);
    a.g.rr_line(panel, 16.0, if hide_drop { p.accent } else { p.line }, if hide_drop { 2.5 } else { 1.0 });
    a.hit(panel, Hit::Block);
    let (x0, mut y) = (panel.x + 20.0, panel.y + 18.0);
    a.g.text("Customize toolbar", R::new(x0, y, inner, 22.0), 15.0, 700, p.text, Al::L);
    y += 26.0;
    a.g.text("Drag a button to move it. Drop it on a pill to group it, or between pills to keep it on its own.", R::new(x0, y, inner, 18.0), 12.0, 400, p.sub, Al::L);
    y += 18.0;
    a.g.text("Drop it down here to hide it. Right-click the toolbar any time to come back.", R::new(x0, y, inner, 18.0), 12.0, 400, p.sub, Al::L);
    y += 30.0;
    a.g.text("HIDDEN BUTTONS", R::new(x0, y, inner, 16.0), 10.5, 600, p.faint, Al::L);
    y += 22.0;
    if hidden.is_empty() {
        a.g.text("Nothing is hidden. Drag a button down here to hide it.", R::new(x0, y, inner, 34.0), 12.5, 400, p.faint, Al::L);
    } else {
        for row in &rows {
            let mut cx = x0;
            for (it, w) in row {
                let r = R::new(cx, y, *w, 34.0);
                let hk = Hit::TbItem(it.id);
                let hv = a.hover.as_ref() == Some(&hk);
                let dragging = a.tb.drag == Some(it.id);
                a.g.rr(r, 17.0, if dragging { p.accent.a(0.14) } else if hv { p.line } else { p.field });
                if !dragging {
                    a.g.icon(it.icon, r.x + 18.0, r.cy(), 16.0, p.sub.lerp(p.text, if hv { 1.0 } else { 0.0 }), 1.4, None);
                    a.g.text(it.label, R::new(r.x + 34.0, r.y, r.w - 38.0, r.h), 12.5, 500, p.text, Al::L);
                    a.hit(r, hk);
                }
                cx += w + 8.0;
            }
            y += 42.0;
        }
    }
    // buttons
    let by = panel.b() - 18.0 - 30.0;
    let rw = a.g.text_w("Reset to default", 13.0, 500) + 26.0;
    let reset = R::new(x0, by, rw, 30.0);
    let hv = a.hover == Some(Hit::Tb("tbreset"));
    a.g.rr(reset, 8.0, if hv { p.line } else { p.field });
    a.g.text("Reset to default", reset, 13.0, 500, p.text, Al::C);
    a.hit(reset, Hit::Tb("tbreset"));
    let dw = a.g.text_w("Done", 13.0, 600) + 40.0;
    let done = R::new(panel.r() - 20.0 - dw, by, dw, 30.0);
    let hv = a.hover == Some(Hit::Tb("tbdone"));
    a.g.rr(done, 8.0, if hv { p.accent.a(0.88) } else { p.accent });
    a.g.text("Done", done, 13.0, 600, C::hex(0xFFFFFF), Al::C);
    a.hit(done, Hit::Tb("tbdone"));
    // drag marker and ghost
    if let Some(id) = a.tb.drag {
        let d = target(a, id);
        let cap_y = TITLE_H + 2.0 + 18.0 - 17.0;
        match d {
            Drop::Insert(g) => {
                let geo = &a.tb.geo;
                let vis: Vec<R> = geo.iter().copied().filter(|r| r.w > 0.0).collect();
                let bx = if g < geo.len() && geo[g].w > 0.0 {
                    Some(geo[g].x - 5.0)
                } else {
                    // after the last visible group at or before g
                    geo.iter().take(g).filter(|r| r.w > 0.0).last().map(|r| r.r() + 5.0).or_else(|| vis.first().map(|r| r.x - 5.0))
                };
                if let Some(bx) = bx {
                    a.g.rr(R::new(bx - 1.5, cap_y - 2.0, 3.0, 38.0), 1.5, p.accent);
                }
            }
            Drop::Join(g, pos) => {
                if let Some(r) = a.tb.geo.get(g).copied() {
                    a.g.rr_line(r.inset(-2.0), 19.0, p.accent, 2.5);
                    let n = a.tb.groups[g].len();
                    let bx = r.x + 4.0 + 32.0 * pos.min(n) as f32;
                    a.g.rr(R::new(bx - 1.0, cap_y + 4.0, 2.0, 26.0), 1.0, p.accent);
                }
            }
            _ => {}
        }
        // ghost
        let wide = is_wide(id);
        if let Some(it) = item(id) {
            let (gw, label) = if wide { (a.g.text_w(it.label, 12.5, 500) + 44.0, it.label) } else { (40.0, "") };
            let gr = R::new(a.mx - gw / 2.0, a.my - 17.0, gw, 34.0);
            a.g.shadow(gr, 17.0, 4.0, 14.0, if p.dark { 0.6 } else { 0.28 });
            a.g.rr(gr, 17.0, p.pill);
            a.g.rr_line(gr, 17.0, p.accent, 1.5);
            if wide {
                a.g.icon(it.icon, gr.x + 18.0, gr.cy(), 16.0, p.text, 1.4, None);
                a.g.text(label, R::new(gr.x + 34.0, gr.y, gr.w - 38.0, gr.h), 12.5, 500, p.text, Al::L);
            } else {
                a.g.icon(it.icon, gr.cx(), gr.cy(), 17.0, p.text, 1.4, None);
            }
        } else if id == "~" {
            let gr = R::new(a.mx - 50.0, a.my - 17.0, 100.0, 34.0);
            a.g.shadow(gr, 17.0, 4.0, 14.0, if p.dark { 0.6 } else { 0.28 });
            a.g.rr(gr, 17.0, p.pill);
            a.g.rr_line(gr, 17.0, p.accent, 1.5);
            a.g.text("Title", gr, 13.0, 600, p.text, Al::C);
        }
    }
    let _ = dt;
}

// ---------- tooltips ----------

pub fn hover_changed(a: &mut App) {
    a.tb.hover_at = Instant::now();
    if tip_for(a.hover.as_ref()).is_some() {
        unsafe {
            windows::Win32::UI::WindowsAndMessaging::SetTimer(Some(a.hwnd), crate::app::TIMER_TIP, 500, None);
        }
    }
}

fn tip_for(h: Option<&Hit>) -> Option<(&'static str, &'static str)> {
    let h = h?;
    match h {
        Hit::Tb("clear") => Some(("Clear search", "Esc")),
        Hit::Tb(id) | Hit::Layout(id) => item(id).map(|i| (i.label, i.keys)),
        Hit::Seg(m) => Some(match *m {
            "years" => ("Years", "1"),
            "months" => ("Months", "2"),
            "days" => ("Days", "3"),
            _ => ("All photos", "4"),
        }),
        Hit::Lb(k) => Some(match *k {
            "close" => ("Back to library", "Esc"),
            "prev" => ("Previous", "Left"),
            "next" => ("Next", "Right"),
            "slide" => ("Slideshow", ""),
            "rotl" => ("Rotate left", "Shift+R"),
            "rotr" => ("Rotate right", "R"),
            "fav" => ("Favourite", "F"),
            "info" => ("Info", "I"),
            "share" => ("Share", "S"),
            "del" => ("Move to Recycle Bin", "Del"),
            "edit" => ("Edit", "E"),
            "reveal" => ("Show in Explorer", ""),
            _ => return None,
        }),
        _ => None,
    }
}

pub fn paint_tip(a: &mut App) {
    if a.tb.edit || a.menu.is_some() || a.press.is_some() || a.settings_open || a.prompt.is_some() {
        return;
    }
    if a.tb.hover_at.elapsed().as_millis() < 450 {
        return;
    }
    let Some(h) = a.hover.clone() else { return };
    let Some((label, keys)) = tip_for(Some(&h)) else { return };
    let Some(r) = a.hits.iter().rev().find(|(_, x)| *x == h).map(|(r, _)| *r) else { return };
    let lw = a.g.text_w(label, 12.5, 500);
    let kw = if keys.is_empty() { 0.0 } else { a.g.text_w(keys, 11.5, 500) + 10.0 };
    let w = lw + kw + 22.0;
    let x = (r.cx() - w / 2.0).clamp(6.0, (a.w - w - 6.0).max(6.0));
    let y = if r.b() + 8.0 + 26.0 > a.h - 6.0 { r.y - 8.0 - 26.0 } else { r.b() + 8.0 };
    let t = R::new(x, y, w, 26.0);
    a.g.shadow(t, 8.0, 3.0, 10.0, 0.3);
    a.g.rr(t, 8.0, C::hex(0x282829).a(0.96));
    a.g.text(label, R::new(t.x + 11.0, t.y, lw + 2.0, t.h), 12.5, 500, C(1.0, 1.0, 1.0, 1.0), Al::L);
    if kw > 0.0 {
        a.g.text(keys, R::new(t.x + 11.0 + lw + 10.0, t.y, kw, t.h), 11.5, 500, C(1.0, 1.0, 1.0, 0.55), Al::L);
    }
}

// ---------- keyboard shortcuts (the list shown in Settings) ----------

/// (group, description, alternatives; each alternative is a key combo written as keys joined by "+")
pub const SHORTCUTS: &[(&str, &str, &[&str])] = &[
    ("Browsing", "Back", &["Backspace", "Alt+Left"]),
    ("Browsing", "Forward", &["Alt+Right"]),
    ("Browsing", "Open the selected photo", &["Enter"]),
    ("Browsing", "Select all", &["Ctrl+A"]),
    ("Browsing", "Clear selection, or go up a level", &["Esc"]),
    ("Browsing", "Search", &["Ctrl+F"]),
    ("Browsing", "Favourite the selection", &["F"]),
    ("Browsing", "Move to Recycle Bin", &["Del"]),
    ("Browsing", "Delete permanently", &["Shift+Del"]),
    ("Browsing", "Refresh", &["F5", "Ctrl+R"]),
    ("View", "Grid layout", &["Ctrl+1"]),
    ("View", "List layout", &["Ctrl+2"]),
    ("View", "Folders layout", &["Ctrl+3"]),
    ("View", "Group by Years, Months, Days or All", &["1", "2", "3", "4"]),
    ("View", "Bigger thumbnails", &["Ctrl+Plus"]),
    ("View", "Smaller thumbnails", &["Ctrl+Minus"]),
    ("View", "Reset thumbnail size", &["Ctrl+0"]),
    ("View", "Show or hide the sidebar", &["Ctrl+B"]),
    ("App", "Customize the toolbar", &["Ctrl+Shift+T"]),
    ("App", "Settings", &["Ctrl+,"]),
    ("App", "About Gallery", &["F1"]),
    ("Photo viewer", "Previous or next photo", &["Left", "Right", "Space"]),
    ("Photo viewer", "First or last photo", &["Home", "End"]),
    ("Photo viewer", "Zoom in or out", &["Plus", "Minus", "Wheel"]),
    ("Photo viewer", "Fit to window", &["0"]),
    ("Photo viewer", "Favourite", &["F"]),
    ("Photo viewer", "Rotate right or left", &["R", "Shift+R"]),
    ("Photo viewer", "Info panel", &["I"]),
    ("Photo viewer", "Share", &["S"]),
    ("Photo viewer", "Edit", &["E"]),
    ("Photo viewer", "Copy image", &["Ctrl+C"]),
    ("Photo viewer", "Delete", &["Del"]),
    ("Photo viewer", "Back to the library", &["Esc", "Backspace"]),
    ("Mouse", "Back or forward", &["Mouse back", "Mouse forward"]),
];
