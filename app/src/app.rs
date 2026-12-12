// Application state, data operations and input handling. Drawing lives in paint.rs.
use crate::gfx::{Bmp, Gfx, C, R};
use crate::store::{self, Dt, Photo, Settings};
use crate::thumbs::{self, Done};
use std::collections::{HashMap, HashSet};
use std::time::Instant;
use windows::Win32::Foundation::{HWND, LPARAM, RECT, WPARAM};
use windows::Win32::UI::Input::KeyboardAndMouse::*;
use windows::Win32::UI::WindowsAndMessaging::*;

pub const TITLE_H: f32 = 32.0; // window title strip (app name + minimize/maximize/close)
pub const TB_H: f32 = TITLE_H + 46.0; // title strip + toolbar row (2 + 36 + 8)
pub const SIDE_W: f32 = 220.0;
pub const CAP_W: f32 = 46.0;
pub const WM_APP_SCAN: u32 = 0x8000 + 2;
pub const TIMER_ANIM: usize = 1;
pub const TIMER_SLIDE: usize = 2;
pub const TIMER_SAVE: usize = 3;
pub const TIMER_TRIM: usize = 4;
pub const TIMER_PERF: usize = 5;
pub const TIMER_TIP: usize = 6;

#[derive(Clone, Copy)]
pub struct Pal {
    pub dark: bool,
    pub bg: C,
    pub toolbar: C,
    pub side: C,
    pub pill: C,
    pub pill_line: C,
    pub field: C,
    pub text: C,
    pub sub: C,
    pub faint: C,
    pub line: C,
    pub hover: C,
    pub seg: C,
    pub accent: C,
    pub bad: C,
    pub card: C,
    pub lb: C,
    pub shadow: f32,
}

impl Pal {
    pub fn new(dark: bool) -> Pal {
        if dark {
            Pal {
                dark,
                bg: C::hex(0x1E1F23),
                toolbar: C::hex(0x242529),
                side: C::hex(0x26272C),
                pill: C::hex(0x2C2D33),
                pill_line: C::hex(0x3A3C43),
                field: C::hex(0x36383F),
                text: C::hex(0xECEDF0),
                sub: C::hex(0xA0A4AE),
                faint: C::hex(0x6E727C),
                line: C::hex(0x3A3C43),
                hover: C(1.0, 1.0, 1.0, 0.055),
                seg: C(1.0, 1.0, 1.0, 0.118),
                accent: C::hex(0x409CFF),
                bad: C::hex(0xFF5A50),
                card: C::hex(0x2C2D33),
                lb: C::hex(0x111214),
                shadow: 0.275,
            }
        } else {
            Pal {
                dark,
                bg: C::hex(0xFFFFFF),
                toolbar: C::hex(0xF1F3F7),
                side: C::hex(0xF1F3F7),
                pill: C::hex(0xFFFFFF),
                pill_line: C(0.0, 0.0, 0.0, 0.078),
                field: C::hex(0xEAEDF2),
                text: C::hex(0x1C1E24),
                sub: C::hex(0x646A78),
                faint: C::hex(0x969CA8),
                line: C::hex(0xE0E3EA),
                hover: C(0.0, 0.0, 0.0, 0.055),
                seg: C(0.0, 0.0, 0.0, 0.063),
                accent: C::hex(0x0A78F5),
                bad: C::hex(0xE13C32),
                card: C::hex(0xEAEDF2),
                lb: C::hex(0xFFFFFF),
                shadow: 0.094,
            }
        }
    }
}

pub const VARIANTS: [[u32; 7]; 12] = [
    [0x1E1F23, 0x26272C, 0x24252A, 0x2C2D33, 0x36383F, 0x3A3C43, 0x409CFF],
    [0x0F1424, 0x141B2E, 0x12182A, 0x1C253E, 0x263150, 0x2C385A, 0x60A5FF],
    [0x222222, 0x2A2A2A, 0x282828, 0x343434, 0x3E3E3E, 0x464646, 0x409CFF],
    [0x000000, 0x0A0A0A, 0x080808, 0x161616, 0x1E1E1E, 0x262626, 0x409CFF],
    [0x211C1A, 0x292320, 0x26211E, 0x342D29, 0x3F3732, 0x483F39, 0xFF9F5A],
    [0x141C19, 0x1A2420, 0x18211D, 0x222F2A, 0x2C3C36, 0x34463F, 0x48D68C],
    [0x1C1424, 0x241A2E, 0x21182A, 0x2E223C, 0x3A2C4C, 0x423256, 0xBE82FF],
    [0x242933, 0x2B313D, 0x282E39, 0x343B4A, 0x3F4758, 0x464F62, 0x88C0D0],
    [0x0C1A24, 0x10222E, 0x0E1F2A, 0x162E3E, 0x1E3A4E, 0x244258, 0x40C8E6],
    [0x1E1014, 0x28161B, 0x241418, 0x341E24, 0x42262E, 0x4A2C34, 0xFF6E78],
    [0x1A1E24, 0x20252C, 0x1E2229, 0x2A3039, 0x343B46, 0x3A424E, 0x78AAFF],
    [0x1A1410, 0x221B16, 0x1F1914, 0x2E251E, 0x3A2F26, 0x42362C, 0xE6AA6E],
];
pub const VARIANT_NAMES: [&str; 12] = ["Dark", "Midnight", "Graphite", "OLED Black", "Mocha", "Forest", "Aubergine", "Arctic Night", "Ocean", "Crimson", "Slate", "Espresso"];
pub const ACCENTS: [(&str, u32, u32); 16] = [
    ("Blue", 0x409CFF, 0x0A78F5),
    ("Sky", 0x5AC8FA, 0x0096D6),
    ("Cyan", 0x40D2E6, 0x009CB4),
    ("Teal", 0x3CD6BE, 0x009688),
    ("Mint", 0x66E0A0, 0x1EAA6E),
    ("Green", 0x48D678, 0x22A046),
    ("Lime", 0xB0E050, 0x78A014),
    ("Yellow", 0xFFD640, 0xC89600),
    ("Amber", 0xFFB23C, 0xE0820A),
    ("Orange", 0xFF8C46, 0xE86414),
    ("Red", 0xFF645C, 0xE2382E),
    ("Rose", 0xFF6E96, 0xE03264),
    ("Pink", 0xFF82CD, 0xD63CA0),
    ("Purple", 0xBE82FF, 0x8246DC),
    ("Indigo", 0x828CFF, 0x505ADC),
    ("Graphite", 0xAAB0BE, 0x5A606E),
];

impl Pal {
    /// Palette for a dark style (0..11) and accent (0 = the style's own, 1..16 = kit accents).
    pub fn themed(dark: bool, variant: u8, accent: u8) -> Pal {
        let mut p = Pal::new(dark);
        if dark {
            let v = VARIANTS[(variant as usize).min(11)];
            p.bg = C::hex(v[0]);
            p.side = C::hex(v[1]);
            p.toolbar = C::hex(v[2]);
            p.pill = C::hex(v[3]);
            p.card = C::hex(v[3]);
            p.field = C::hex(v[4]);
            p.line = C::hex(v[5]);
            p.pill_line = C::hex(v[5]);
            p.accent = C::hex(v[6]);
            if variant == 3 {
                p.lb = C::hex(0x000000);
            }
        }
        if accent == 17 {
            p.accent = C::hex(crate::sys::windows_accent());
        } else if accent >= 1 && accent <= 16 {
            let (_, d, l) = ACCENTS[accent as usize - 1];
            p.accent = C::hex(if dark { d } else { l });
        }
        p
    }
}

#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub enum Hit {
    Block,
    Drag,
    Cap(u8), // 0 min 1 max 2 close
    Side(String),
    SideAdd,
    Tb(&'static str),
    Seg(&'static str),
    Tile(usize),
    TileFav(usize),
    TileDel(usize),
    Card(i32, i32),
    ScrollBar,
    EmptyAdd,
    Theme(&'static str),
    Lb(&'static str),
    Strip(usize),
    Menu(usize),
    PromptOk,
    PromptCancel,
    Ed(String),
    About(&'static str),
    Tour(&'static str),
    Set(&'static str),
    Drive(String),
    Sort(&'static str),
    Layout(&'static str),
    SideSb,
    Dir(String),
    SideSec(&'static str),
    TbItem(&'static str),
}

pub enum Row {
    Tiles { y: f32, h: f32, items: Vec<(usize, f32, f32)> },
    Header { y: f32, h: f32, text: String, sub: String },
    Cards { y: f32, h: f32, year: bool, cards: Vec<Card> },
    Line { y: f32, h: f32, i: usize },
    Dirs { y: f32, h: f32, items: Vec<(DirTile, f32, f32)> },
}

/// A sub-folder tile in the Folders layout.
#[derive(Clone)]
pub struct DirTile {
    pub path: String, // original case, ends with '\'
    pub name: String,
    pub count: usize,
    pub cover: usize,
}
impl Row {
    pub fn y(&self) -> f32 {
        match self {
            Row::Tiles { y, .. } | Row::Header { y, .. } | Row::Cards { y, .. } | Row::Line { y, .. } | Row::Dirs { y, .. } => *y,
        }
    }
    pub fn h(&self) -> f32 {
        match self {
            Row::Tiles { h, .. } | Row::Header { h, .. } | Row::Cards { h, .. } | Row::Line { h, .. } | Row::Dirs { h, .. } => *h,
        }
    }
}
pub struct Card {
    pub x: f32,
    pub w: f32,
    pub title: String,
    pub sub: String,
    pub photos: Vec<usize>,
    pub y: i32,
    pub m: i32,
}

pub struct ThumbEnt {
    pub bmp: Bmp,
    pub px: u32,
    pub used: u64,
}

#[derive(Clone)]
pub struct VItem {
    pub path: String,
    pub name: String,
    pub size: u64,
    pub dt: Dt,
    pub shot: bool,
    pub anim: bool,
}

pub struct Viewer {
    pub open_t: f32,
    pub from: Option<R>,
    pub img_t: f32,
    pub items: Vec<VItem>,
    pub idx: usize,
    pub token: u32,
    pub img: Option<Bmp>,
    pub img_path: String,
    pub dims: (u32, u32),
    pub hi: bool,
    pub zoom: f32,
    pub tx: f32,
    pub ty: f32,
    pub pan: Option<(f32, f32, f32, f32)>,
    pub info: bool,
    pub external: bool,
    pub slide: bool,
    pub fade: f32,
    pub opened: Instant,
    pub pre: Vec<(String, Bmp, u32, u32)>,
    pub failed: bool,
    pub dir: i32,
}

#[derive(Clone, Copy, PartialEq)]
pub enum Act {
    Open,
    Fav,
    Hide,
    AlbumMenu,
    AddAlbum(usize),
    NewAlbum,
    Share,
    Reveal,
    CopyImage,
    CopyPath,
    Recycle,
    DeleteForever,
    FolderReveal,
    FolderRemove,
    AlbumDelete,
    AlbumRename,
    AlbumRemove,
    AddFolder,
    Edit,
    RotL,
    RotR,
    SetWallpaper,
    EditToolbar,
    ResetToolbar,
}

pub struct MenuItem {
    pub label: String,
    pub act: Option<Act>,
    pub danger: bool,
    pub hint: &'static str,
}

pub struct Menu {
    pub x: f32,
    pub y: f32,
    pub items: Vec<MenuItem>,
    pub targets: Vec<String>, // paths
    pub arg: String,          // folder / album name
}

#[derive(Clone, PartialEq)]
pub struct NavState {
    pub view: String,
    pub mode: String,
    pub layout: String,
    pub drill_y: Option<i32>,
    pub drill_m: Option<i32>,
    pub browse_dir: Option<String>,
}

pub struct Prompt {
    pub title: String,
    pub targets: Vec<String>,
    pub edit: HWND,
}

pub struct App {
    pub hwnd: HWND,
    pub g: Gfx,
    pub s: Settings,
    pub pal: Pal,
    pub photos: Vec<Photo>,
    pub by: HashMap<String, usize>,
    pub favs: HashSet<String>,
    pub hidden: HashSet<String>,
    pub list: Vec<usize>,
    pub view: String,
    pub mode: String,
    pub drill_y: Option<i32>,
    pub drill_m: Option<i32>,
    pub sel: HashSet<usize>,
    pub anchor: Option<usize>,
    pub rows: Vec<Row>,
    pub content_h: f32,
    pub scroll: f32,
    pub scroll_to: f32,
    pub layout_dirty: bool,
    pub list_dirty: bool,
    pub laid_w: f32,
    pub thumbs: HashMap<String, ThumbEnt>,
    pub frame: u64,
    pub hits: Vec<(R, Hit)>,
    pub hover: Option<Hit>,
    pub press: Option<Hit>,
    pub mx: f32,
    pub my: f32,
    pub w: f32,
    pub h: f32,
    pub pw: u32,
    pub ph: u32,
    pub search: String,
    pub edit: HWND,
    pub edit_font: windows::Win32::Graphics::Gdi::HFONT,
    pub edit_brush: windows::Win32::Graphics::Gdi::HBRUSH,
    pub edit_rect: R,
    pub lb: Option<Viewer>,
    pub menu: Option<Menu>,
    pub prompt: Option<Prompt>,
    pub theme_pop: bool,
    pub toast: Option<(String, Instant)>,
    pub anims: HashMap<Hit, f32>,
    pub side_t: f32,
    pub seg_x: f32,
    pub seg_w: f32,
    pub seg_init: bool,
    pub last_frame: Instant,
    pub animating: bool,
    pub timer_on: bool,
    pub drag_sb: Option<(f32, f32)>,
    pub sb_t: f32,
    pub sb_seen: Instant,
    pub cap_hover: i32,
    pub token: u32,
    pub scanning: bool,
    pub refresh_msg: Option<usize>,
    pub probing: bool,
    pub software: bool,
    pub tracking: bool,
    pub editor: Option<crate::editor::Editor>,
    pub perf: Option<crate::perf::Perf>,
    pub t0: Instant,
    pub first_paint_ms: f64,
    pub thumb_wanted: usize,
    pub preload: Option<String>,
    pub shown_token: u32,
    pub rt_pending: bool,
    pub covers: HashMap<String, Option<String>>,
    pub probed: usize,
    pub frames_log: bool,
    pub open_from: Option<R>,
    pub about: bool,
    pub tour: Option<u8>,
    pub settings_open: bool,
    pub set_sc: crate::mscroll::MScroll,
    pub whatsnew: bool,
    pub wn_sc: crate::mscroll::MScroll,
    pub side_sc: crate::mscroll::MScroll,
    pub drives: std::sync::Arc<std::sync::Mutex<Vec<Drive>>>,
    /// Folders layout: the folder being browsed (original case, ends with '\'); None = the view's own root
    pub browse_dir: Option<String>,
    pub dups: crate::dups::Shared,
    /// duplicate groups as photo indexes, rebuilt with the list
    pub dup_idx: Vec<Vec<usize>>,
    /// Clean Up preview: photos marked for removal (None = not previewing)
    pub cleanup: Option<HashSet<usize>>,
    pub cleanup_prot: HashSet<usize>,
    pub clean_run: crate::dups::CleanShared,
    pub nav_back: Vec<NavState>,
    pub nav_fwd: Vec<NavState>,
    pub tb: crate::toolbar::State,
}

/// (root like "D:\\", label, free bytes, total bytes, removable)
pub type Drive = (String, String, u64, u64, bool);
pub const LIST_HDR: f32 = 34.0;
pub const LIST_ROW: f32 = 44.0;

pub fn lower(s: &str) -> String {
    s.to_lowercase()
}

impl App {
    pub fn new(hwnd: HWND, g: Gfx, s: Settings, t0: Instant) -> App {
        let settings_toolbar = s.toolbar.clone();
        let mut a = App {
            hwnd,
            g,
            pal: Pal::new(false),
            favs: store::lower_set(&s.favs),
            hidden: store::lower_set(&s.hidden),
            mode: s.mode.clone(),
            side_t: if s.sidebar { 1.0 } else { 0.0 },
            s,
            photos: vec![],
            by: HashMap::new(),
            list: vec![],
            view: "lib".into(),
            drill_y: None,
            drill_m: None,
            sel: HashSet::new(),
            anchor: None,
            rows: vec![],
            content_h: 0.0,
            scroll: 0.0,
            scroll_to: 0.0,
            layout_dirty: true,
            list_dirty: true,
            laid_w: 0.0,
            thumbs: HashMap::new(),
            frame: 0,
            hits: vec![],
            hover: None,
            press: None,
            mx: -1.0,
            my: -1.0,
            w: 1280.0,
            h: 820.0,
            pw: 1,
            ph: 1,
            search: String::new(),
            edit: HWND::default(),
            edit_font: Default::default(),
            edit_brush: Default::default(),
            edit_rect: R::default(),
            lb: None,
            menu: None,
            prompt: None,
            theme_pop: false,
            toast: None,
            anims: HashMap::new(),
            seg_x: 0.0,
            seg_w: 0.0,
            seg_init: false,
            last_frame: Instant::now(),
            animating: false,
            timer_on: false,
            drag_sb: None,
            sb_t: 0.0,
            sb_seen: Instant::now().checked_sub(std::time::Duration::from_secs(10)).unwrap_or_else(Instant::now),
            cap_hover: -1,
            token: 100,
            scanning: false,
            refresh_msg: None,
            probing: false,
            software: std::env::var("GALLERY_SW").map(|v| v == "1").unwrap_or(false),
            tracking: false,
            editor: None,
            perf: None,
            t0,
            first_paint_ms: 0.0,
            thumb_wanted: 0,
            preload: None,
            shown_token: 0,
            rt_pending: false,
            covers: HashMap::new(),
            probed: 0,
            frames_log: std::env::var("GALLERY_FRAMES").is_ok(),
            open_from: None,
            about: false,
            tour: None,
            settings_open: false,
            set_sc: Default::default(),
            whatsnew: false,
            wn_sc: Default::default(),
            side_sc: Default::default(),
            drives: Default::default(),
            browse_dir: None,
            dups: Default::default(),
            dup_idx: vec![],
            cleanup: None,
            cleanup_prot: HashSet::new(),
            clean_run: Default::default(),
            nav_back: vec![],
            nav_fwd: vec![],
            tb: crate::toolbar::State::new(&settings_toolbar),
        };
        a.apply_theme();
        a
    }

    // ---------- theme ----------
    pub fn apply_theme(&mut self) {
        let dark = match self.s.theme.as_str() {
            "dark" => true,
            "light" => false,
            _ => !crate::sys::system_light(),
        };
        crate::gfx::TEXT_PCT.store([90, 100, 115, 130][(self.s.text_scale as usize).min(3)], std::sync::atomic::Ordering::Relaxed);
        self.pal = Pal::themed(dark, self.s.variant, self.s.accent);
        crate::win::dwm_theme(self.hwnd, &self.pal);
        crate::win::style_edit(self);
        self.inval();
    }
    pub fn set_theme(&mut self, t: &str) {
        self.s.theme = t.to_string();
        self.s.save();
        self.apply_theme();
    }

    pub fn inval(&self) {
        unsafe {
            let _ = windows::Win32::Graphics::Gdi::InvalidateRect(Some(self.hwnd), None, false);
        }
    }

    pub fn toast(&mut self, m: &str) {
        self.toast = Some((m.to_string(), Instant::now()));
        self.kick();
    }

    /// Make sure the animation timer runs (it stops itself when nothing moves).
    pub fn kick(&mut self) {
        if !self.timer_on {
            self.timer_on = true;
            self.last_frame = Instant::now();
            unsafe { SetTimer(Some(self.hwnd), TIMER_ANIM, 8, None) };
        }
        self.inval();
    }

    // ---------- library ----------
    pub fn load_index(&mut self) {
        let items = store::load_index(&self.s.folders);
        self.photos = items.into_iter().map(store::photo_from).collect();
        self.reindex();
    }

    pub fn set_photos(&mut self, v: Vec<Photo>) {
        self.photos = v;
        self.reindex();
    }

    fn reindex(&mut self) {
        for p in self.photos.iter_mut() {
            p.fav = self.favs.contains(&p.key);
        }
        self.by = store::map_by_lower(&self.photos);
        // newest photo of each folder is its sidebar cover
        self.covers.clear();
        for f in &self.s.folders {
            let fl = lower(f);
            let c = self.photos.iter().filter(|p| p.key.starts_with(&fl)).max_by_key(|p| p.mtime).map(|p| p.path.clone());
            self.covers.insert(f.clone(), c);
        }
        self.list_dirty = true;
        self.layout_dirty = true;
    }

    pub fn rescan(&mut self) {
        if self.scanning {
            return;
        }
        self.scanning = true;
        let folders = self.s.folders.clone();
        let hwnd = self.hwnd.0 as isize;
        std::thread::spawn(move || {
            let mut out = Vec::new();
            for f in &folders {
                crate::perf::mark(&format!("scan {}", f));
                store::scan_dir(std::path::Path::new(f), true, 0, &mut out);
                crate::perf::mark(&format!("scan {} done, {} files so far", f, out.len()));
            }
            let b = Box::into_raw(Box::new(out));
            unsafe {
                if PostMessageW(Some(HWND(hwnd as *mut _)), WM_APP_SCAN, WPARAM(0), LPARAM(b as isize)).is_err() {
                    drop(Box::from_raw(b));
                }
            }
        });
    }

    pub fn on_scan(&mut self, found: Vec<store::Found>) {
        self.scanning = false;
        crate::perf::mark(&format!("scan finished: {} files", found.len()));
        let before = self.photos.len();
        let old_keys: Vec<String> = self.photos.iter().map(|p| p.key.clone()).collect();
        let mut old: HashMap<String, Photo> = self.photos.drain(..).map(|p| (p.key.clone(), p)).collect();
        let mut seen = HashSet::new();
        let mut changed = old.len() != found.len();
        let mut nl = Vec::with_capacity(found.len());
        for f in found {
            let k = lower(&f.path);
            if !seen.insert(k.clone()) {
                continue;
            }
            match old.remove(&k) {
                Some(o) if o.mtime == f.mtime && o.size == f.size => nl.push(o),
                Some(o) => {
                    changed = true;
                    self.thumbs.remove(&o.path);
                    nl.push(Photo::new(f.path, f.mtime, f.size, 0.0));
                }
                None => {
                    changed = true;
                    nl.push(Photo::new(f.path, f.mtime, f.size, 0.0));
                }
            }
        }
        if !old.is_empty() {
            changed = true;
        }
        // keep the selection (by path) across the refresh
        let sel_keys: Vec<String> = self.sel.iter().filter_map(|&i| self.photos_old_key(&old_keys, i)).collect();
        let anchor_key = self.anchor.and_then(|i| self.photos_old_key(&old_keys, i));
        self.sel.clear();
        self.anchor = None;
        self.photos = nl;
        self.reindex();
        for k in sel_keys {
            if let Some(&i) = self.by.get(&k) {
                self.sel.insert(i);
            }
        }
        self.anchor = anchor_key.and_then(|k| self.by.get(&k).copied());
        if changed {
            self.save_index();
        }
        if let Some(b) = self.refresh_msg.take() {
            let d = self.photos.len() as i64 - b as i64;
            let m = if d == 0 && !changed {
                "Library up to date".to_string()
            } else if d > 0 {
                format!("{} new photo{} found", d, if d == 1 { "" } else { "s" })
            } else if d < 0 {
                format!("{} photo{} removed", -d, if d == -1 { "" } else { "s" })
            } else {
                "Library updated".to_string()
            };
            self.toast(&m);
        }
        let _ = before;
        self.start_probe();
        self.inval();
    }

    fn photos_old_key(&self, keys: &[String], i: usize) -> Option<String> {
        keys.get(i).cloned()
    }

    pub fn start_probe(&mut self) {
        let need: Vec<String> = self.photos.iter().filter(|p| p.ar <= 0.0 || p.w == 0).map(|p| p.path.clone()).collect();
        crate::perf::mark(&format!("probe needed for {} photos", need.len()));
        self.probing = !need.is_empty();
        if self.probing {
            thumbs::want_probe(need);
        }
    }

    pub fn save_index(&self) {
        store::save_index(self.photos.iter().map(|p| (p.path.clone(), p.mtime, p.size, p.ar, p.w, p.h)).collect());
    }

    pub fn eff_mode(&self) -> &str {
        if self.view == "dups" {
            "dups"
        } else if self.s.layout == "list" {
            "list"
        } else if self.s.layout == "folders" {
            "folders"
        } else if self.view == "recent" {
            "all"
        } else {
            &self.mode
        }
    }

    fn matches(&self, p: &Photo, q: &str) -> bool {
        let n = lower(&p.name);
        if n.contains(q) || p.key.contains(q) {
            return true;
        }
        if p.dt.y.to_string() == q || store::MONTHS[(p.dt.m.max(1) - 1) as usize].to_lowercase().starts_with(q) {
            return true;
        }
        if q.starts_with("screenshot") {
            return p.is_shot();
        }
        if q == "gif" || q == "animated" {
            return p.is_anim();
        }
        if q == "favorite" || q == "favourite" {
            return p.fav;
        }
        self.s.albums.iter().any(|(a, v)| a.to_lowercase().contains(q) && v.iter().any(|x| x.eq_ignore_ascii_case(&p.path) || lower(x) == p.key))
    }

    pub fn rebuild_list(&mut self) {
        let q = self.search.trim().to_lowercase();
        let v = self.view.clone();
        let album: Option<HashSet<String>> = v.strip_prefix("a:").map(|a| self.s.albums.iter().find(|(n, _)| n == a).map(|(_, l)| store::lower_set(l)).unwrap_or_default());
        let folder = v.strip_prefix("f:").map(lower);
        let mut l: Vec<usize> = (0..self.photos.len())
            .filter(|&i| {
                let p = &self.photos[i];
                let pl = &p.key;
                let hid = self.hidden.contains(pl);
                if v == "hidden" {
                    return hid;
                }
                if hid {
                    return false;
                }
                match v.as_str() {
                    "fav" => p.fav,
                    "shots" => p.is_shot(),
                    "anim" => p.is_anim(),
                    _ => {
                        if let Some(f) = &folder {
                            pl.starts_with(f.as_str())
                        } else if let Some(a) = &album {
                            a.contains(pl)
                        } else {
                            true
                        }
                    }
                }
            })
            .filter(|&i| q.is_empty() || self.matches(&self.photos[i], &q))
            .collect();
        l.sort_by(|&a, &b| self.photos[b].mtime.cmp(&self.photos[a].mtime));
        if v == "recent" {
            l.truncate(100);
        }
        if self.s.layout == "list" && !(self.s.sort == "date" && self.s.sort_desc) {
            let ph = &self.photos;
            let dir = |k: &str| k.rsplit_once('\\').map(|t| t.0.to_string()).unwrap_or_default();
            match self.s.sort.as_str() {
                "name" => l.sort_by_cached_key(|&a| lower(&ph[a].name)),
                "size" => l.sort_by_key(|&a| ph[a].size),
                "dims" => l.sort_by_key(|&a| ph[a].w as u64 * ph[a].h as u64),
                "folder" => l.sort_by_cached_key(|&a| dir(&ph[a].key)),
                _ => l.sort_by_key(|&a| ph[a].mtime),
            }
            if self.s.sort_desc {
                l.reverse();
            }
        }
        if let Some(y) = self.drill_y {
            l.retain(|&i| self.photos[i].dt.y as i32 == y && self.drill_m.map(|m| self.photos[i].dt.m as i32 == m).unwrap_or(true));
        }
        if v == "dups" {
            let groups = self.dups.lock().ok().and_then(|g| g.groups.clone()).unwrap_or_default();
            self.dup_idx = groups
                .iter()
                .map(|g| g.iter().filter_map(|p| self.by.get(&lower(p)).copied()).filter(|i| !self.hidden.contains(&self.photos[*i].key)).collect::<Vec<usize>>())
                .filter(|g| g.len() > 1)
                .collect();
            l = self.dup_idx.iter().flatten().copied().collect();
        }
        if self.s.layout == "folders" && v != "dups" {
            // only the folder being browsed; its own photos first, so the viewer steps through them before sub-folders
            if let Some(c) = self.browse_cur() {
                let lc = lower(&c);
                let ph = &self.photos;
                l.retain(|&i| ph[i].key.starts_with(&lc));
                let (mut own, deeper): (Vec<usize>, Vec<usize>) = l.iter().partition(|&&i| !ph[i].key[lc.len()..].contains('\\'));
                own.extend(deeper);
                l = own;
            }
        }
        self.list = l;
        self.list_dirty = false;
        self.layout_dirty = true;
    }

    pub fn title(&self) -> String {
        if self.sel.len() > 1 {
            return format!("{} Selected", self.sel.len());
        }
        if let Some(d) = &self.browse_dir {
            return folder_name(d);
        }
        if let Some(y) = self.drill_y {
            return match self.drill_m {
                Some(m) => format!("{} {}", store::MONTHS[(m - 1) as usize], y),
                None => y.to_string(),
            };
        }
        match self.view.as_str() {
            "lib" => "Library".into(),
            "fav" => "Favorites".into(),
            "recent" => "Recents".into(),
            "shots" => "Screenshots".into(),
            "anim" => "Animated".into(),
            "hidden" => "Hidden".into(),
            "dups" => "Duplicates".into(),
            v => {
                if let Some(f) = v.strip_prefix("f:") {
                    self.drive_label(f).unwrap_or_else(|| folder_name(f))
                } else if let Some(a) = v.strip_prefix("a:") {
                    a.to_string()
                } else {
                    "Library".into()
                }
            }
        }
    }

    pub fn content_rect(&self) -> R {
        let sw = SIDE_W * ease_out(self.side_t);
        R::new(sw, TB_H, (self.w - sw).max(0.0), (self.h - TB_H).max(0.0))
    }

    pub fn relayout(&mut self) {
        if self.list_dirty {
            self.rebuild_list();
        }
        let cr = self.content_rect();
        let w = cr.w;
        self.laid_w = cr.w;
        let mut rows = Vec::new();
        let mut y = 0.0f32;
        let zoom = self.s.zoom;
        let mode = self.eff_mode().to_string();
        let pad = 16.0;
        match mode.as_str() {
            "dups" => {
                let avail = cr.w - pad * 2.0;
                let ts = (zoom * 0.8).round();
                let cols = ((avail / ts).round() as usize).max(1);
                let gap = 4.0;
                let size = ((avail - (cols as f32 - 1.0) * gap) / cols as f32).floor();
                y = if self.dup_idx.is_empty() { 0.0 } else { 52.0 }; // room for the summary bar
                for g in &self.dup_idx {
                    let sz = self.photos[g[0]].size;
                    rows.push(Row::Header { y, h: 44.0, text: format!("{} copies", g.len()), sub: format!("{} each", crate::paint::human_size(sz)) });
                    y += 44.0;
                    for ch in g.chunks(cols) {
                        let items = ch.iter().enumerate().map(|(k, &i)| (i, pad + k as f32 * (size + gap), size)).collect();
                        rows.push(Row::Tiles { y, h: size, items });
                        y += size + gap;
                    }
                    y += 8.0;
                }
            }
            "folders" => {
                let (tiles, own) = self.dir_contents();
                let avail = cr.w - pad * 2.0;
                let gap = 12.0;
                let cols = (((avail + gap) / (zoom + gap)).round() as usize).max(1);
                let size = ((avail - (cols as f32 - 1.0) * gap) / cols as f32).floor();
                let th = (size * 0.72).round() + 46.0;
                y = 4.0;
                if !tiles.is_empty() {
                    rows.push(Row::Header { y, h: 44.0, text: "Folders".into(), sub: tiles.len().to_string() });
                    y += 44.0;
                    for ch in tiles.chunks(cols) {
                        let items = ch.iter().enumerate().map(|(k, t)| (t.clone(), pad + k as f32 * (size + gap), size)).collect();
                        rows.push(Row::Dirs { y, h: th, items });
                        y += th + gap;
                    }
                }
                if !own.is_empty() {
                    if !tiles.is_empty() {
                        rows.push(Row::Header { y, h: 44.0, text: "Photos".into(), sub: own.len().to_string() });
                        y += 44.0;
                    }
                    let cols = ((avail / zoom).round() as usize).max(1);
                    let gap = 4.0;
                    let size = ((avail - (cols as f32 - 1.0) * gap) / cols as f32).floor();
                    for ch in own.chunks(cols) {
                        let items = ch.iter().enumerate().map(|(k, &i)| (i, pad + k as f32 * (size + gap), size)).collect();
                        rows.push(Row::Tiles { y, h: size, items });
                        y += size + gap;
                    }
                }
            }
            "list" => {
                y = LIST_HDR;
                for &i in &self.list {
                    rows.push(Row::Line { y, h: LIST_ROW, i });
                    y += LIST_ROW;
                }
            }
            "all" => {
                let avail = cr.w - pad * 2.0;
                let cols = ((avail / zoom).round() as usize).max(1);
                let gap = 4.0;
                let size = ((avail - (cols as f32 - 1.0) * gap) / cols as f32).floor();
                y = 4.0;
                for ch in self.list.chunks(cols) {
                    let items = ch.iter().enumerate().map(|(k, &i)| (i, pad + k as f32 * (size + gap), size)).collect();
                    rows.push(Row::Tiles { y, h: size, items });
                    y += size + gap;
                }
            }
            "days" => {
                let ts = (zoom * 0.7).round();
                let avail = w - pad * 2.0;
                let gap = 4.0;
                let mut i = 0;
                let l = &self.list;
                while i < l.len() {
                    let key = self.photos[l[i]].dt.day_key();
                    let mut j = i;
                    while j < l.len() && self.photos[l[j]].dt.day_key() == key {
                        j += 1;
                    }
                    let dt = self.photos[l[i]].dt;
                    rows.push(Row::Header { y, h: 44.0, text: dt.long(), sub: (j - i).to_string() });
                    y += 44.0;
                    let mut k = i;
                    while k < j {
                        let mut cur: Vec<(usize, f32)> = Vec::new();
                        let mut used = 0.0;
                        while k < j {
                            let ar = self.photos[l[k]].ar;
                            let tw = (ts * if ar > 0.0 { ar } else { 1.0 }).round().min(ts * 3.0).max(ts * 0.4);
                            if !cur.is_empty() && used + gap + tw > avail {
                                break;
                            }
                            used += if cur.is_empty() { 0.0 } else { gap } + tw;
                            cur.push((l[k], tw));
                            k += 1;
                        }
                        let last = k >= j;
                        let mut ws: Vec<f32> = cur.iter().map(|c| c.1).collect();
                        let mut rh = ts;
                        if !last {
                            // justify: scale the whole row so it exactly fills the width
                            let sum: f32 = ws.iter().sum();
                            let gaps = gap * (ws.len() as f32 - 1.0);
                            let f = (avail - gaps) / sum;
                            for x in ws.iter_mut() {
                                *x = (*x * f).floor();
                            }
                            rh = (ts * f).round().min(ts * 1.6);
                        }
                        let mut x = pad;
                        let items = cur.iter().zip(ws.iter()).map(|((idx, _), w)| {
                            let it = (*idx, x, *w);
                            x += w + gap;
                            it
                        });
                        let items: Vec<_> = items.collect();
                        rows.push(Row::Tiles { y, h: rh, items });
                        y += rh + gap;
                    }
                    y += 6.0;
                    i = j;
                }
            }
            "months" => {
                let cols = (((w - 32.0 + 10.0) / (420.0 + 10.0)).floor() as usize).max(1);
                let cw = ((w - 32.0 - (cols as f32 - 1.0) * 10.0) / cols as f32).floor();
                let mut cards: Vec<Card> = Vec::new();
                let l = &self.list;
                let mut i = 0;
                while i < l.len() {
                    let d = self.photos[l[i]].dt;
                    let mut j = i;
                    while j < l.len() && self.photos[l[j]].dt.y == d.y && self.photos[l[j]].dt.m == d.m {
                        j += 1;
                    }
                    let n = j - i;
                    cards.push(Card { x: 0.0, w: cw, title: format!("{} {}", store::MONTHS[(d.m - 1) as usize], d.y), sub: format!("{} photo{}", n, if n == 1 { "" } else { "s" }), photos: l[i..j].iter().take(if n < 3 { 1 } else { 5 }).copied().collect(), y: d.y as i32, m: d.m as i32 });
                    i = j;
                }
                y = 8.0;
                for ch in cards.chunks_mut(cols) {
                    for (k, c) in ch.iter_mut().enumerate() {
                        c.x = 16.0 + k as f32 * (cw + 10.0);
                    }
                    rows.push(Row::Cards { y, h: 280.0, year: false, cards: ch.to_vec_cards() });
                    y += 290.0;
                }
            }
            _ => {
                let cols = (((w - 32.0 + 10.0) / (340.0 + 10.0)).floor() as usize).max(1);
                let cw = ((w - 32.0 - (cols as f32 - 1.0) * 10.0) / cols as f32).floor();
                let ch_h = (cw * 9.0 / 16.0).round();
                let mut cards: Vec<Card> = Vec::new();
                let l = &self.list;
                let mut i = 0;
                while i < l.len() {
                    let yv = self.photos[l[i]].dt.y;
                    let mut j = i;
                    while j < l.len() && self.photos[l[j]].dt.y == yv {
                        j += 1;
                    }
                    let n = j - i;
                    cards.push(Card { x: 0.0, w: cw, title: yv.to_string(), sub: format!("{} photo{}", n, if n == 1 { "" } else { "s" }), photos: vec![l[i]], y: yv as i32, m: -1 });
                    i = j;
                }
                y = 8.0;
                for ch in cards.chunks_mut(cols) {
                    for (k, c) in ch.iter_mut().enumerate() {
                        c.x = 16.0 + k as f32 * (cw + 10.0);
                    }
                    rows.push(Row::Cards { y, h: ch_h, year: true, cards: ch.to_vec_cards() });
                    y += ch_h + 10.0;
                }
            }
        }
        self.rows = rows;
        self.content_h = y + 16.0;
        self.layout_dirty = false;
        let max = self.max_scroll();
        self.scroll = self.scroll.min(max);
        self.scroll_to = self.scroll_to.min(max);
    }

    pub fn max_scroll(&self) -> f32 {
        (self.content_h - self.content_rect().h).max(0.0)
    }

    pub fn set_view(&mut self, v: &str) {
        self.nav_mark();
        self.view = v.to_string();
        self.browse_dir = None;
        self.cancel_cleanup();
        if v == "dups" {
            self.start_dups();
        }
        self.drill_y = None;
        self.drill_m = None;
        self.clear_sel();
        self.list_dirty = true;
        self.scroll = 0.0;
        self.scroll_to = 0.0;
        self.inval();
    }
    pub fn set_layout(&mut self, l: &str) {
        if self.s.layout != l {
            self.nav_mark();
        }
        if self.s.layout == l {
            return;
        }
        self.s.layout = l.to_string();
        self.browse_dir = None;
        self.s.save();
        self.list_dirty = true;
        self.scroll = 0.0;
        self.scroll_to = 0.0;
        self.kick();
    }
    /// The folder the Folders layout shows: the browsed one, else the open folder or drive; None at the
    /// Library level, where the top level is the library's own folders.
    pub fn browse_cur(&self) -> Option<String> {
        self.browse_dir.clone().or_else(|| self.view.strip_prefix("f:").map(|f| if f.ends_with('\\') { f.to_string() } else { format!("{}\\", f) }))
    }
    /// True when Back would step up a folder.
    pub fn can_go_up(&self) -> bool {
        self.s.layout == "folders" && self.browse_dir.is_some()
    }
    pub fn enter_dir(&mut self, p: &str) {
        self.nav_mark();
        self.browse_dir = Some(p.to_string());
        self.clear_sel();
        self.list_dirty = true;
        self.scroll = 0.0;
        self.scroll_to = 0.0;
        self.kick();
    }
    pub fn up_dir(&mut self) {
        self.nav_mark();
        let Some(c) = self.browse_dir.clone() else { return };
        let t = c.trim_end_matches('\\');
        let parent = t.rfind('\\').map(|k| t[..=k].to_string());
        // stop at the view's root (the open folder or drive), or at a library folder on the Library level
        let root = self.view.strip_prefix("f:").map(|f| lower(f.trim_end_matches('\\')) + "\\");
        let at_top = match (&root, &parent) {
            (Some(r), Some(p)) => lower(p).len() <= r.len() || !lower(p).starts_with(r.as_str()),
            (None, Some(p)) => !self.s.folders.iter().any(|f| { let fl = lower(f.trim_end_matches('\\')) + "\\"; lower(p).starts_with(&fl) }),
            _ => true,
        };
        self.browse_dir = if at_top { None } else { parent };
        self.clear_sel();
        self.list_dirty = true;
        self.scroll = 0.0;
        self.scroll_to = 0.0;
        self.kick();
    }
    /// Sub-folders (with photo counts and the newest photo as cover) and the photos directly inside.
    pub fn dir_contents(&self) -> (Vec<DirTile>, Vec<usize>) {
        let mut tiles: Vec<DirTile> = Vec::new();
        let mut own = Vec::new();
        let mut at: HashMap<String, usize> = HashMap::new();
        match self.browse_cur() {
            None => {
                for f in &self.s.folders {
                    let fp = if f.ends_with('\\') { f.clone() } else { format!("{}\\", f) };
                    let fl = lower(&fp);
                    let mut t = DirTile { path: fp.clone(), name: self.drive_label(f).unwrap_or_else(|| folder_name(f)), count: 0, cover: usize::MAX };
                    for &i in &self.list {
                        if self.photos[i].key.starts_with(&fl) {
                            if t.count == 0 {
                                t.cover = i;
                            }
                            t.count += 1;
                        }
                    }
                    if t.count > 0 {
                        tiles.push(t);
                    }
                }
            }
            Some(c) => {
                let lc = lower(&c);
                let depth = c.matches('\\').count();
                for &i in &self.list {
                    let p = &self.photos[i];
                    let Some(rest) = p.key.get(lc.len()..) else { continue };
                    match rest.find('\\') {
                        None => own.push(i),
                        Some(k) => {
                            let sub = &rest[..k];
                            if let Some(&n) = at.get(sub) {
                                tiles[n].count += 1;
                            } else {
                                let name = p.path.split('\\').nth(depth).unwrap_or(sub).to_string();
                                at.insert(sub.to_string(), tiles.len());
                                tiles.push(DirTile { path: format!("{}{}\\", c, name), name, count: 1, cover: i });
                            }
                        }
                    }
                }
            }
        }
        tiles.sort_by_cached_key(|t| lower(&t.name));
        (tiles, own)
    }
    /// Look for duplicates in the background (only when the Duplicates view is open, and again only
    /// after the library changed).
    pub fn start_dups(&mut self) {
        {
            let g = self.dups.lock().unwrap();
            if g.running || (g.groups.is_some() && g.seen == self.photos.len()) {
                return;
            }
        }
        let files: Vec<(String, u64, i64)> = self.photos.iter().filter(|p| !self.hidden.contains(&p.key)).map(|p| (p.path.clone(), p.size, p.mtime)).collect();
        crate::perf::mark(&format!("dups: start over {} files", files.len()));
        let hwnd = self.hwnd.0 as isize;
        crate::dups::start(&self.dups, files, self.photos.len(), move || {
            unsafe {
                let _ = windows::Win32::Graphics::Gdi::InvalidateRect(Some(HWND(hwnd as *mut _)), None, false);
            }
        });
        self.inval();
    }
    pub fn dups_running(&self) -> bool {
        self.dups.lock().map(|g| g.running).unwrap_or(false)
    }
    /// Select every copy except the first of each group, ready for Delete (which always confirms).
    pub fn select_dup_extras(&mut self) {
        self.sel.clear();
        for g in &self.dup_idx {
            for &i in g.iter().skip(1) {
                self.sel.insert(i);
            }
        }
        self.anchor = self.sel.iter().next().copied();
        let n = self.sel.len();
        self.toast(&format!("{} extra cop{} selected. Press Delete to move them to the Recycle Bin.", n, if n == 1 { "y" } else { "ies" }));
        self.inval();
    }
    pub fn set_sort(&mut self, k: &str) {
        if self.s.sort == k {
            self.s.sort_desc = !self.s.sort_desc;
        } else {
            self.s.sort = k.to_string();
            self.s.sort_desc = matches!(k, "date" | "size" | "dims");
        }
        self.s.save();
        self.list_dirty = true;
        self.kick();
    }
    /// Read the PC's drives off the UI thread (a sleeping network drive can take seconds).
    pub fn load_drives(&self) {
        let d = self.drives.clone();
        let hwnd = self.hwnd.0 as isize;
        std::thread::spawn(move || {
            let v = store::drives();
            if let Ok(mut g) = d.lock() {
                *g = v;
            }
            unsafe {
                let _ = windows::Win32::Graphics::Gdi::InvalidateRect(Some(HWND(hwnd as *mut _)), None, false);
            }
        });
    }
    pub fn drive_list(&self) -> Vec<Drive> {
        self.drives.lock().map(|g| g.clone()).unwrap_or_default()
    }
    pub fn drive_label(&self, f: &str) -> Option<String> {
        self.drive_list().into_iter().find(|d| d.0.eq_ignore_ascii_case(f)).map(|d| format!("{} ({})", d.1, d.0.trim_end_matches('\\')))
    }
    pub fn open_drive(&mut self, root: &str) {
        if !self.s.folders.iter().any(|x| x.eq_ignore_ascii_case(root)) {
            self.s.folders.push(root.to_string());
            self.s.save();
            self.toast(&format!("Scanning {} for photos\u{2026}", root.trim_end_matches('\\')));
            self.rescan();
        }
        self.set_view(&format!("f:{}", root));
    }
    pub fn set_mode(&mut self, m: &str) {
        self.nav_mark();
        self.s.layout = "grid".into();
        self.mode = m.to_string();
        self.drill_y = None;
        self.drill_m = None;
        self.s.mode = m.to_string();
        self.s.save();
        self.list_dirty = true;
        self.scroll = 0.0;
        self.scroll_to = 0.0;
        self.kick();
    }
    pub fn back(&mut self) {
        self.nav_mark();
        if self.can_go_up() {
            self.up_dir();
            return;
        }
        if self.drill_m.is_some() {
            self.drill_m = None;
            self.mode = "months".into();
        } else {
            self.drill_y = None;
            self.mode = "years".into();
        }
        self.list_dirty = true;
        self.scroll = 0.0;
        self.scroll_to = 0.0;
        self.kick();
    }
    // ---------- navigation history (back / forward) ----------
    fn nav_snap(&self) -> NavState {
        NavState { view: self.view.clone(), mode: self.mode.clone(), layout: self.s.layout.clone(), drill_y: self.drill_y, drill_m: self.drill_m, browse_dir: self.browse_dir.clone() }
    }
    /// Remember where we are before a change of view, folder, layout or period.
    pub fn nav_mark(&mut self) {
        let s = self.nav_snap();
        if self.nav_back.last() != Some(&s) {
            self.nav_back.push(s);
            if self.nav_back.len() > 40 {
                self.nav_back.remove(0);
            }
        }
        self.nav_fwd.clear();
    }
    pub fn nav_can_back(&self) -> bool {
        let cur = self.nav_snap();
        self.nav_back.iter().any(|s| *s != cur) || self.drill_y.is_some() || self.can_go_up()
    }
    pub fn nav_can_fwd(&self) -> bool {
        !self.nav_fwd.is_empty()
    }
    fn nav_restore(&mut self, s: NavState) {
        let lay_changed = self.s.layout != s.layout;
        self.view = s.view;
        self.mode = s.mode;
        self.s.layout = s.layout;
        self.drill_y = s.drill_y;
        self.drill_m = s.drill_m;
        self.browse_dir = s.browse_dir;
        self.cancel_cleanup();
        if self.view == "dups" {
            self.start_dups();
        }
        self.clear_sel();
        self.list_dirty = true;
        self.scroll = 0.0;
        self.scroll_to = 0.0;
        if lay_changed {
            self.save_soon();
        }
        self.kick();
    }
    pub fn nav_back_step(&mut self) {
        let cur = self.nav_snap();
        while let Some(s) = self.nav_back.pop() {
            if s == cur {
                continue;
            }
            self.nav_fwd.push(cur);
            self.nav_restore(s);
            return;
        }
        // no history: still step up out of a drilled period or folder
        if self.drill_y.is_some() || self.can_go_up() {
            self.back();
        }
    }
    pub fn nav_forward_step(&mut self) {
        let cur = self.nav_snap();
        while let Some(s) = self.nav_fwd.pop() {
            if s == cur {
                continue;
            }
            self.nav_back.push(cur);
            self.nav_restore(s);
            return;
        }
    }
    pub fn drill(&mut self, y: i32, m: i32) {
        self.nav_mark();
        self.drill_y = Some(y);
        if m > 0 {
            self.drill_m = Some(m);
            self.mode = "days".into();
        } else {
            self.drill_m = None;
            self.mode = "months".into();
        }
        self.list_dirty = true;
        self.scroll = 0.0;
        self.scroll_to = 0.0;
        self.kick();
    }

    pub fn clear_sel(&mut self) {
        self.sel.clear();
        self.anchor = None;
    }

    pub fn set_zoom(&mut self, z: f32) {
        let z = z.clamp(120.0, 420.0);
        if (z - self.s.zoom).abs() < 0.5 {
            return;
        }
        // keep the first visible photo in view
        let first = self.rows.iter().find(|r| r.y() + r.h() > self.scroll).and_then(|r| if let Row::Tiles { items, .. } = r { items.first().map(|i| i.0) } else { None });
        self.s.zoom = z;
        self.layout_dirty = true;
        self.relayout();
        if let Some(f) = first {
            if let Some(r) = self.rows.iter().find(|r| matches!(r, Row::Tiles { items, .. } if items.iter().any(|i| i.0 == f))) {
                self.scroll = r.y().min(self.max_scroll());
                self.scroll_to = self.scroll;
            }
        }
        self.save_soon();
        self.inval();
    }

    pub fn save_soon(&self) {
        unsafe { SetTimer(Some(self.hwnd), TIMER_SAVE, 800, None) };
    }

    // ---------- thumbnails ----------
    pub fn thumb_px(&self, size: f32) -> u32 {
        bucket(size * self.g.scale)
    }

    /// Thumbnail size (longest side, px) whose cover-crop still fills a w x h tile without upscaling.
    pub fn thumb_px_cover(&self, w: f32, h: f32, ar: f32) -> u32 {
        let s = self.g.scale;
        let (w, h) = (w * s, h * s);
        let need = if ar <= 0.0 {
            w.max(h) * 1.5
        } else if ar >= 1.0 {
            w.max(h * ar)
        } else {
            h.max(w / ar)
        };
        bucket(need.min(1024.0))
    }

    pub fn on_done(&mut self, d: Done) {
        match d {
            Done::Thumb { path, px, img } => {
                if std::env::var("GALLERY_FRAMES").is_ok() {
                    crate::perf::mark(&format!("thumb want {} got {:?}", px, img.as_ref().map(|i| (i.w, i.h))));
                }
                let Some(img) = img else {
                    // no thumbnail: remember a 1x1 placeholder so we don't ask again
                    if let Some(b) = self.g.bitmap(1, 1, &[0, 0, 0, 0]) {
                        self.thumbs.insert(path, ThumbEnt { bmp: b, px: 99999, used: self.frame });
                    }
                    return;
                };
                if let Some(&i) = self.by.get(&lower(&path)) {
                    let tar = if img.h > 0 { img.w as f32 / img.h as f32 } else { 0.0 };
                    // the thumbnail's shape is authoritative (it is already upright)
                    if tar > 0.0 && (self.photos[i].ar <= 0.0 || (self.photos[i].ar - tar).abs() > 0.03 * tar) && img.w.max(img.h) >= 64 {
                        self.photos[i].ar = tar;
                        if self.eff_mode() == "days" {
                            self.layout_dirty = true;
                        }
                    }
                }
                if let Some(b) = self.g.bitmap(img.w, img.h, &img.px) {
                    self.thumbs.insert(path, ThumbEnt { bmp: b, px, used: self.frame });
                }
                self.inval();
            }
            Done::Full { token, path, img, ow, oh } => {
                let gen_ok = true;
                let Some(v) = self.lb.as_mut() else { return };
                let cur = v.items.get(v.idx).map(|i| i.path.clone()).unwrap_or_default();
                match img {
                    Some(img) if gen_ok => {
                        if let Some(b) = self.g.bitmap(img.w, img.h, &img.px) {
                            if path == cur && (token == v.token || v.img.is_none()) && !(v.hi && token != v.token) {
                                v.img = Some(b);
                                v.img_path = path;
                                v.dims = (ow, oh);
                                v.failed = false;
                                self.after_full_shown();
                            } else if path != cur && !v.pre.iter().any(|p| p.0 == path) {
                                v.pre.push((path, b, ow, oh));
                                if v.pre.len() > 2 {
                                    v.pre.remove(0);
                                }
                            }
                        }
                    }
                    _ => {
                        if token == v.token && path == cur {
                            v.failed = true;
                            let heic = cur.to_lowercase().ends_with(".heic") || cur.to_lowercase().ends_with(".heif");
                            self.toast(if heic { "Cannot open this file. Install \u{201C}HEIF Image Extensions\u{201D} from the Microsoft Store" } else { "Cannot open this file" });
                        }
                    }
                }
                self.inval();
            }
            Done::Probe(v) => {
                let mut any = false;
                self.probed += v.len();
                if self.probed >= 1500 {
                    // keep progress across restarts
                    self.probed = 0;
                    self.save_index();
                }
                for (p, ar, w, h) in v {
                    if let Some(&i) = self.by.get(&lower(&p)) {
                        if self.photos[i].ar <= 0.0 {
                            self.photos[i].ar = ar;
                            any = true;
                        }
                        if self.photos[i].w == 0 {
                            self.photos[i].w = w.max(1);
                            self.photos[i].h = h.max(1);
                            if self.s.layout == "list" {
                                self.inval();
                            }
                        }
                    }
                }
                if any && self.eff_mode() == "days" {
                    self.layout_dirty = true;
                    self.inval();
                }
                if !self.photos.iter().any(|p| p.ar <= 0.0 || p.w == 0) && self.probing {
                    self.probing = false;
                    self.save_index();
                }
            }
        }
    }

    /// Idle trim: keep only what is on screen, let Direct2D drop its caches, and shrink the working set.
    pub fn idle_trim(&mut self) {
        if !self.s.idle_trim {
            return;
        }
        let f = self.frame;
        self.thumbs.retain(|_, t| t.used + 1 >= f);
        self.g.clear_caches();
        crate::win::trim_now();
    }

    /// Drop thumbnails that are off screen once the cache is big. Visible ones were touched this frame.
    pub fn trim_thumbs(&mut self) {
        let budget: u64 = 64 * 1024 * 1024;
        let total: u64 = self.thumbs.values().map(|t| t.bmp.w as u64 * t.bmp.h as u64 * 4).sum();
        if total <= budget {
            return;
        }
        let mut v: Vec<(String, u64, u64)> = self.thumbs.iter().map(|(k, t)| (k.clone(), t.used, t.bmp.w as u64 * t.bmp.h as u64 * 4)).collect();
        v.sort_by_key(|x| x.1);
        let mut t = total;
        for (k, used, sz) in v {
            if t <= budget * 3 / 4 || used + 2 >= self.frame {
                break;
            }
            self.thumbs.remove(&k);
            t -= sz;
        }
    }

    // ---------- actions ----------
    pub fn path_of(&self, i: usize) -> String {
        self.photos.get(i).map(|p| p.path.clone()).unwrap_or_default()
    }

    pub fn toggle_fav_path(&mut self, path: &str) {
        let k = lower(path);
        let on = !self.favs.contains(&k);
        if on {
            self.favs.insert(k.clone());
            self.s.favs.push(path.to_string());
        } else {
            self.favs.remove(&k);
            self.s.favs.retain(|x| lower(x) != k);
        }
        if let Some(&i) = self.by.get(&k) {
            self.photos[i].fav = on;
        }
        self.s.save();
        if self.view == "fav" && self.lb.is_none() {
            self.list_dirty = true;
        }
        self.inval();
    }

    pub fn set_fav_many(&mut self, paths: &[String]) {
        let all_fav = paths.iter().all(|p| self.favs.contains(&lower(p)));
        for p in paths {
            if self.favs.contains(&lower(p)) == all_fav {
                self.toggle_fav_path(p);
            }
        }
    }

    pub fn hide_paths(&mut self, paths: &[String], hide: bool) {
        for p in paths {
            let k = lower(p);
            self.s.hidden.retain(|x| lower(x) != k);
            self.hidden.remove(&k);
            if hide {
                self.s.hidden.push(p.clone());
                self.hidden.insert(k);
            }
        }
        self.s.save();
        self.clear_sel();
        self.list_dirty = true;
        if self.lb.is_some() && !self.lb.as_ref().unwrap().external {
            self.rebuild_list();
            self.viewer_resync();
        }
        self.toast(if hide { "Hidden" } else { "Unhidden" });
    }

    pub fn rename_album(&mut self, old: &str, new: &str) {
        if old == new {
            return;
        }
        if self.s.albums.iter().any(|(n, _)| n == new) {
            self.toast(&format!("There's already an album called {}", new));
            return;
        }
        if let Some(a) = self.s.albums.iter_mut().find(|(n, _)| n == old) {
            a.0 = new.to_string();
            self.s.save();
            if self.view == format!("a:{}", old) {
                self.view = format!("a:{}", new);
            }
            self.inval();
        }
    }

    pub fn add_to_album(&mut self, name: &str, paths: &[String]) {
        let name = name.trim();
        if name.is_empty() {
            return;
        }
        let idx = match self.s.albums.iter().position(|(n, _)| n == name) {
            Some(i) => i,
            None => {
                self.s.albums.push((name.to_string(), vec![]));
                self.s.albums.len() - 1
            }
        };
        for p in paths {
            if !self.s.albums[idx].1.iter().any(|x| x.eq_ignore_ascii_case(p)) {
                self.s.albums[idx].1.push(p.clone());
            }
        }
        self.s.save();
        if paths.is_empty() {
            // a new empty album from the sidebar: open it so it's clear where photos will go
            self.set_view(&format!("a:{}", name));
            self.toast(&format!("Album {} created. Right-click photos and choose Add to Album to fill it.", name));
        } else {
            self.toast(&format!("Added to {}", name));
        }
    }

    /// Drop photos that were deleted from every list Gallery keeps (library, favourites, albums, hidden, index).
    pub fn forget_deleted(&mut self, done: &[String]) {
        let dl: HashSet<String> = done.iter().map(|p| lower(p)).collect();
        self.s.favs.retain(|x| !dl.contains(&lower(x)));
        self.s.hidden.retain(|x| !dl.contains(&lower(x)));
        for k in &dl {
            self.favs.remove(k);
            self.hidden.remove(k);
        }
        for (_, l) in self.s.albums.iter_mut() {
            l.retain(|x| !dl.contains(&lower(x)));
        }
        self.s.save();
        for p in done {
            self.thumbs.remove(p);
        }
        self.photos.retain(|p| !dl.contains(&p.key));
        self.clear_sel();
        self.reindex();
        self.save_index();
        if let Some(v) = self.lb.as_mut() {
            if v.external {
                v.items.retain(|it| !dl.contains(&lower(&it.path)));
                if v.items.is_empty() {
                    self.close_viewer();
                } else {
                    v.idx = v.idx.min(v.items.len() - 1);
                    self.show_current();
                }
            } else {
                self.rebuild_list();
                self.viewer_resync();
            }
        }
        self.list_dirty = true;
        self.layout_dirty = true;
    }

    // ---------- duplicate clean-up (keep the best copy of each set) ----------

    /// Rank the copies in each set and mark everything except the best one for removal. Favourites and album
    /// members are never marked. Nothing is deleted here: the user previews and can override first.
    pub fn start_cleanup(&mut self) {
        if self.dup_idx.is_empty() {
            return;
        }
        let albums: HashSet<String> = self.s.albums.iter().flat_map(|(_, l)| l.iter().map(|p| lower(p))).collect();
        let mut remove = HashSet::new();
        let mut prot = HashSet::new();
        for g in &self.dup_idx {
            let is_prot = |i: usize| {
                let k = &self.photos[i].key;
                self.favs.contains(k) || albums.contains(k)
            };
            // best = protected, then most pixels, then biggest file, then oldest, then shortest path
            let best = *g
                .iter()
                .max_by(|&&a, &&b| {
                    let (pa, pb) = (&self.photos[a], &self.photos[b]);
                    is_prot(a)
                        .cmp(&is_prot(b))
                        .then((pa.w as u64 * pa.h as u64).cmp(&(pb.w as u64 * pb.h as u64)))
                        .then(pa.size.cmp(&pb.size))
                        .then(pb.mtime.cmp(&pa.mtime))
                        .then(pb.path.len().cmp(&pa.path.len()))
                        .then(pb.key.cmp(&pa.key))
                })
                .unwrap();
            for &i in g {
                if is_prot(i) {
                    prot.insert(i);
                } else if i != best {
                    remove.insert(i);
                }
            }
        }
        if remove.is_empty() {
            self.toast("Nothing to clean up: the copies in each set are favourites or in albums.");
            return;
        }
        self.clear_sel();
        self.cleanup = Some(remove);
        self.cleanup_prot = prot;
        self.layout_dirty = true;
        self.inval();
    }

    pub fn cancel_cleanup(&mut self) {
        if self.cleanup.take().is_some() {
            self.cleanup_prot.clear();
            self.inval();
        }
    }

    /// Click on a copy during the preview: switch it between keep and remove (every set keeps at least one).
    pub fn toggle_cleanup(&mut self, i: usize) {
        if self.cleanup_prot.contains(&i) {
            self.toast("Favourites and photos in albums are never removed.");
            return;
        }
        let in_remove = self.cleanup.as_ref().map(|r| r.contains(&i)).unwrap_or(false);
        if in_remove {
            self.cleanup.as_mut().unwrap().remove(&i);
        } else {
            let keepers = self.dup_idx.iter().find(|g| g.contains(&i)).map(|g| g.iter().filter(|k| !self.cleanup.as_ref().unwrap().contains(k)).count()).unwrap_or(0);
            if keepers <= 1 {
                self.toast("Each set keeps at least one copy. Mark another copy to keep first.");
                return;
            }
            self.cleanup.as_mut().unwrap().insert(i);
        }
        self.inval();
    }

    /// (copies kept, copies to remove, bytes freed)
    pub fn cleanup_summary(&self) -> (usize, usize, u64) {
        let Some(r) = &self.cleanup else { return (0, 0, 0) };
        let all: usize = self.dup_idx.iter().map(|g| g.len()).sum();
        let bytes: u64 = r.iter().map(|&i| self.photos[i].size).sum();
        (all - r.len(), r.len(), bytes)
    }

    /// The one confirmation, then the copies go to the Recycle Bin on a worker thread.
    pub fn go_cleanup(&mut self) {
        let Some(r) = self.cleanup.clone() else { return };
        if r.is_empty() || self.clean_run.lock().map(|g| g.running).unwrap_or(false) {
            return;
        }
        let (keep, rem, bytes) = self.cleanup_summary();
        let msg = format!("Keep the best copy of each set ({} photos) and move {} extra cop{} to the Recycle Bin, freeing {}?\n\nFavourites and photos in albums are never moved. You can restore anything from the Recycle Bin.", keep, rem, if rem == 1 { "y" } else { "ies" }, crate::paint::human_size(bytes));
        if !crate::win::confirm(self.hwnd, "Clean Up Duplicates", &msg) {
            return;
        }
        let mut paths: Vec<String> = r.iter().map(|&i| self.photos[i].path.clone()).collect();
        paths.sort();
        let hwnd = self.hwnd.0 as isize;
        crate::dups::run_cleanup(&self.clean_run, paths, move || unsafe {
            let _ = windows::Win32::Graphics::Gdi::InvalidateRect(Some(HWND(hwnd as *mut _)), None, false);
        });
        self.inval();
    }

    /// Called every frame: when the worker has finished, drop the moved photos and report.
    pub fn poll_cleanup(&mut self) {
        // the library changed while the Duplicates view is open (scan finished, files removed): look again
        if self.view == "dups" && !self.scanning {
            self.start_dups();
        }
        let fin = self.clean_run.lock().map(|g| g.finished).unwrap_or(false);
        if !fin {
            return;
        }
        let (moved, cloud, other, failed, stopped) = {
            let mut g = self.clean_run.lock().unwrap();
            g.finished = false;
            (std::mem::take(&mut g.moved), g.skipped_cloud, g.skipped_other, g.failed, g.stopped)
        };
        self.cleanup = None;
        self.cleanup_prot.clear();
        self.forget_deleted(&moved);
        let mut msg = format!("{} cop{} moved to the Recycle Bin.", moved.len(), if moved.len() == 1 { "y" } else { "ies" });
        let skipped = cloud + other + failed;
        if skipped > 0 {
            msg.push_str(&format!(" {} left alone", skipped));
            let mut why = vec![];
            if cloud > 0 {
                why.push(format!("{} online-only", cloud));
            }
            if other > 0 {
                why.push(format!("{} on other drives, too big or missing", other));
            }
            if failed > 0 {
                why.push(format!("{} the Recycle Bin couldn't take", failed));
            }
            msg.push_str(&format!(" ({}).", why.join(", ")));
        }
        if stopped {
            msg.push_str(" Stopped because Windows asked about permanent deletion.");
        }
        self.toast(&msg);
    }

    pub fn delete_paths(&mut self, paths: Vec<String>, permanent: bool) {
        // several photos at once always ask, so one stray keypress can never empty a library
        if !permanent && (self.s.confirm_recycle || paths.len() > 1) {
            let n = paths.len();
            let what = if n > 1 { format!("{} photos", n) } else { format!("\u{201C}{}\u{201D}", folder_name(&paths[0])) };
            if !crate::win::confirm(self.hwnd, "Move to Recycle Bin", &format!("Move {} to the Recycle Bin?", what)) {
                return;
            }
        }
        if permanent {
            let n = paths.len();
            let what = if n > 1 { format!("{} photos", n) } else { format!("\u{201C}{}\u{201D}", folder_name(&paths[0])) };
            if !crate::win::confirm(self.hwnd, "Delete Permanently", &format!("Permanently delete {}? This can't be undone.", what)) {
                return;
            }
        }
        let mut done = Vec::new();
        for p in &paths {
            let ok = if permanent { std::fs::remove_file(p).is_ok() } else { crate::sys::recycle(p) };
            if ok {
                done.push(p.clone());
            }
        }
        if done.is_empty() {
            self.toast("Couldn't delete. Windows blocked it (Controlled folder access may need to allow Gallery).");
            return;
        }
        self.forget_deleted(&done);
        let n = done.len();
        self.toast(&if permanent {
            if n > 1 { format!("{} photos deleted permanently", n) } else { "Deleted permanently".into() }
        } else if n > 1 {
            format!("{} photos moved to the Recycle Bin", n)
        } else {
            "Moved to the Recycle Bin".into()
        });
    }

    pub fn add_folder(&mut self) {
        if let Some(f) = crate::sys::pick_folder(self.hwnd) {
            if !self.s.folders.iter().any(|x| x.eq_ignore_ascii_case(&f)) {
                self.s.folders.push(f);
                self.s.save();
                self.toast("Adding folder\u{2026}");
                self.rescan();
            }
        }
    }

    pub fn refresh(&mut self) {
        if self.scanning {
            return;
        }
        self.load_drives();
        self.refresh_msg = Some(self.photos.len());
        self.toast("Refreshing\u{2026}");
        self.rescan();
    }

    pub fn selected_paths(&self, fallback: usize) -> Vec<String> {
        if self.sel.contains(&fallback) && self.sel.len() > 1 {
            let mut v: Vec<usize> = self.sel.iter().copied().collect();
            v.sort();
            v.into_iter().map(|i| self.path_of(i)).collect()
        } else {
            vec![self.path_of(fallback)]
        }
    }

    pub fn copy_image(&mut self, path: &str) {
        let ok = crate::thumbs_copy(path);
        self.toast(if ok { "Copied" } else { "Couldn't copy" });
    }

    // ---------- context menu ----------
    pub fn open_menu_for(&mut self, i: usize, x: f32, y: f32) {
        if !self.sel.contains(&i) {
            self.sel.clear();
            self.sel.insert(i);
            self.anchor = Some(i);
        }
        let targets = self.selected_paths(i);
        let all_fav = targets.iter().all(|p| self.favs.contains(&lower(p)));
        let n = targets.len();
        let nn = if n > 1 { format!("{} Photos", n) } else { "Photo".into() };
        let it = |l: &str, a: Act| MenuItem { label: l.to_string(), act: Some(a), danger: false, hint: "" };
        let mut items = vec![
            it("Open", Act::Open),
            it(if all_fav { "Remove from Favorites" } else { "Add to Favorites" }, Act::Fav),
            it(if self.view == "hidden" { "Unhide" } else { "Hide" }, Act::Hide),
            it("Add to Album\u{2026}", Act::AlbumMenu),
            MenuItem { label: String::new(), act: None, danger: false, hint: "" },
            it(if n > 1 { "Share Photos\u{2026}" } else { "Share\u{2026}" }, Act::Share),
            it("Show in Explorer", Act::Reveal),
            it("Copy Image", Act::CopyImage),
            it("Copy Path", Act::CopyPath),
        ];
        if n == 1 {
            items.push(it("Edit", Act::Edit));
            items.push(it("Set as Desktop Background", Act::SetWallpaper));
        }
        items.push(MenuItem { label: String::new(), act: None, danger: false, hint: "" });
        items.push(MenuItem { label: format!("Move {} to Recycle Bin", nn), act: Some(Act::Recycle), danger: false, hint: "Del" });
        items.push(MenuItem { label: format!("Delete {} Permanently", nn), act: Some(Act::DeleteForever), danger: true, hint: "Shift+Del" });
        if let Some(it0) = items.get_mut(0) {
            it0.hint = "Enter";
        }
        let album = self.view.strip_prefix("a:").map(String::from).unwrap_or_default();
        if !album.is_empty() {
            items.insert(4, MenuItem { label: "Remove from This Album".into(), act: Some(Act::AlbumRemove), danger: false, hint: "" });
        }
        self.menu = Some(Menu { x, y, items, targets, arg: album });
        self.inval();
    }

    pub fn album_menu(&mut self, targets: Vec<String>, x: f32, y: f32) {
        let mut items: Vec<MenuItem> = self.s.albums.iter().enumerate().map(|(k, (n, _))| MenuItem { label: n.clone(), act: Some(Act::AddAlbum(k)), danger: false, hint: "" }).collect();
        if !items.is_empty() {
            items.push(MenuItem { label: String::new(), act: None, danger: false, hint: "" });
        }
        items.push(MenuItem { label: "New Album\u{2026}".into(), act: Some(Act::NewAlbum), danger: false, hint: "" });
        self.menu = Some(Menu { x, y, items, targets, arg: String::new() });
        self.inval();
    }

    pub fn run_act(&mut self, a: Act, targets: Vec<String>, arg: String, mx: f32, my: f32) {
        match a {
            Act::Open => {
                if let Some(p) = targets.first() {
                    if let Some(pos) = self.list.iter().position(|&i| self.photos[i].path == *p) {
                        self.clear_sel();
                        self.open_viewer(pos);
                    } else if let Some(v) = &self.lb {
                        let _ = v;
                    }
                }
            }
            Act::Fav => self.set_fav_many(&targets),
            Act::Hide => {
                let hide = self.view != "hidden";
                self.hide_paths(&targets, hide)
            }
            Act::AlbumMenu => self.album_menu(targets, mx, my),
            Act::AddAlbum(k) => {
                if let Some((n, _)) = self.s.albums.get(k).cloned() {
                    self.add_to_album(&n, &targets);
                }
            }
            Act::NewAlbum => crate::win::open_prompt(self, "New Album", targets),
            Act::Share => {
                let paths: Vec<String> = targets.into_iter().filter(|p| std::path::Path::new(p).exists()).collect();
                if paths.is_empty() {
                    self.toast("Nothing to share");
                } else if let Some(m) = crate::sys::share(self.hwnd, paths) {
                    self.toast(m);
                }
            }
            Act::Reveal => {
                if let Some(p) = targets.first() {
                    crate::sys::reveal(p);
                }
            }
            Act::CopyImage => {
                if let Some(p) = targets.first() {
                    let p = p.clone();
                    self.copy_image(&p);
                }
            }
            Act::CopyPath => {
                let s = targets.join("\r\n");
                crate::sys::copy_text(&s);
                self.toast("Path copied");
            }
            Act::Recycle => self.delete_paths(targets, false),
            Act::DeleteForever => self.delete_paths(targets, true),
            Act::FolderReveal => crate::sys::open_url(&arg),
            Act::FolderRemove => {
                if crate::win::confirm(self.hwnd, "Gallery", &format!("Remove \u{201C}{}\u{201D} from the Library? The photos stay on your PC.", arg)) {
                    self.s.folders.retain(|f| f != &arg);
                    self.s.save();
                    if self.view == format!("f:{}", arg) {
                        self.view = "lib".into();
                    }
                    let fl = lower(&arg);
                    self.photos.retain(|p| !p.key.starts_with(&fl));
                    self.reindex();
                    self.save_index();
                    self.rescan();
                }
            }
            Act::AlbumRename => crate::win::open_prompt(self, "Rename Album", vec![arg.clone()]),
            Act::EditToolbar => crate::toolbar::enter_edit(self),
            Act::ResetToolbar => crate::toolbar::reset(self),
            Act::AlbumRemove => {
                let ks: HashSet<String> = targets.iter().map(|p| lower(p)).collect();
                if let Some(a) = self.s.albums.iter_mut().find(|(n, _)| n == &arg) {
                    a.1.retain(|x| !ks.contains(&lower(x)));
                }
                self.s.save();
                self.clear_sel();
                self.list_dirty = true;
                let n = targets.len();
                self.toast(&format!("Removed {} from {}", if n == 1 { "1 photo".to_string() } else { format!("{} photos", n) }, arg));
            }
            Act::AlbumDelete => {
                if crate::win::confirm(self.hwnd, "Gallery", &format!("Delete the album \u{201C}{}\u{201D}? The photos are not deleted.", arg)) {
                    self.s.albums.retain(|(n, _)| n != &arg);
                    self.s.save();
                    if self.view == format!("a:{}", arg) {
                        self.view = "lib".into();
                    }
                    self.list_dirty = true;
                }
            }
            Act::AddFolder => self.add_folder(),
            Act::Edit => {
                if let Some(p) = targets.first() {
                    let p = p.clone();
                    crate::editor::open(self, &p);
                }
            }
            Act::RotL => self.rotate(-90),
            Act::RotR => self.rotate(90),
            Act::SetWallpaper => {
                if let Some(p) = targets.first() {
                    let ok = crate::win::set_wallpaper(p);
                    self.toast(if ok { "Set as desktop background" } else { "Couldn't set the background" });
                }
            }
        }
        self.inval();
    }

    // ---------- viewer ----------
    pub fn open_viewer(&mut self, pos: usize) {
        let items: Vec<VItem> = self.list.iter().map(|&i| vitem(&self.photos[i])).collect();
        if pos >= items.len() {
            return;
        }
        self.start_viewer(items, pos, false);
    }

    pub fn start_viewer(&mut self, items: Vec<VItem>, idx: usize, external: bool) {
        self.menu = None;
        self.theme_pop = false;
        let pre = self.lb.take().map(|v| v.pre).unwrap_or_default();
        let from = self.open_from.take();
        self.lb = Some(Viewer { open_t: 0.0, from, img_t: 1.0, items, idx, token: 0, img: None, img_path: String::new(), dims: (0, 0), hi: false, zoom: 1.0, tx: 0.0, ty: 0.0, pan: None, info: false, external, slide: false, fade: 0.0, opened: Instant::now(), pre, failed: false, dir: 1 });
        crate::win::show_edit(self, false);
        self.show_current();
        self.kick();
    }

    pub fn fit_px(&self) -> u32 {
        let s = self.g.scale;
        let m = (self.w.max(self.h - 130.0) * s / 64.0).ceil() * 64.0;
        (m as u32).clamp(1280, 2560)
    }

    pub fn show_current(&mut self) {
        let fit = self.fit_px();
        self.token += 1;
        let tok = self.token;
        let Some(v) = self.lb.as_mut() else { return };
        if v.items.is_empty() {
            return;
        }
        let p = v.items[v.idx].path.clone();
        v.token = tok;
        v.zoom = 1.0;
        v.tx = 0.0;
        v.ty = 0.0;
        v.hi = false;
        v.failed = false;
        if let Some(k) = v.pre.iter().position(|x| x.0 == p) {
            let (path, b, ow, oh) = v.pre.remove(k);
            v.img = Some(b);
            v.img_path = path;
            v.dims = (ow, oh);
            self.after_full_shown();
        } else {
            v.img = None;
            v.dims = (0, 0);
            if self.preload.as_deref() == Some(p.as_str()) {
                // decode already started at process launch
                self.preload = None;
            } else {
                thumbs::want_full(tok, p, fit, false);
            }
        }
        self.inval();
    }

    fn after_full_shown(&mut self) {
        let fit = self.fit_px();
        let Some(v) = self.lb.as_mut() else { return };
        self.shown_token = v.token;
        // prefetch the next photo in the direction of travel
        if v.items.len() > 1 {
            let n = v.items.len() as i32;
            let ni = ((v.idx as i32 + v.dir) % n + n) % n;
            let np = v.items[ni as usize].path.clone();
            let l = np.to_lowercase();
            let heavy = l.ends_with(".heic") || l.ends_with(".heif") || l.ends_with(".tif") || l.ends_with(".tiff");
            if !heavy && !v.pre.iter().any(|x| x.0 == np) {
                thumbs::want_full(0, np, fit, true);
            }
        }
    }

    pub fn step(&mut self, d: i32) {
        let Some(v) = self.lb.as_mut() else { return };
        if v.items.is_empty() {
            return;
        }
        let n = v.items.len() as i32;
        v.dir = if d < 0 { -1 } else { 1 };
        v.img_t = 0.0;
        v.idx = (((v.idx as i32 + d) % n + n) % n) as usize;
        self.show_current();
    }

    pub fn close_viewer(&mut self) {
        if let Some(v) = self.lb.take() {
            unsafe {
                let _ = KillTimer(Some(self.hwnd), TIMER_SLIDE);
            }
            if v.external {
                self.list_dirty = true;
            }
        }
        crate::win::show_edit(self, true);
        crate::win::trim_soon(self);
        self.inval();
    }

    /// After the library list changed while the viewer is open (hide/delete), keep showing a valid photo.
    pub fn viewer_resync(&mut self) {
        let items: Vec<VItem> = self.list.iter().map(|&i| vitem(&self.photos[i])).collect();
        let Some(v) = self.lb.as_mut() else { return };
        if items.is_empty() {
            self.close_viewer();
            return;
        }
        let idx = v.idx.min(items.len() - 1);
        v.items = items;
        v.idx = idx;
        self.show_current();
    }

    pub fn rotate(&mut self, d: i32) {
        let Some(v) = self.lb.as_mut() else { return };
        let p = v.items[v.idx].path.clone();
        v.zoom = 1.0;
        v.tx = 0.0;
        v.ty = 0.0;
        let a = ((self.s.rot_of(&p) + d) % 360 + 360) % 360;
        self.s.set_rot(&p, a);
        self.s.save();
        self.inval();
    }

    pub fn zoom_at(&mut self, f: f32, hx: f32, hy: f32) {
        let stage = self.stage_rect();
        let fit = self.fit_px();
        let Some(v) = self.lb.as_mut() else { return };
        if f > 1.0 && !v.hi && v.dims.0.max(v.dims.1) > fit {
            v.hi = true;
            self.token += 1;
            v.token = self.token;
            thumbs::want_full(self.token, v.items[v.idx].path.clone(), 8192, false);
        }
        let ns = (v.zoom * f).clamp(1.0, 16.0);
        if ns == v.zoom {
            return;
        }
        let cx = hx - stage.cx();
        let cy = hy - stage.cy();
        v.tx = cx - (cx - v.tx) * (ns / v.zoom);
        v.ty = cy - (cy - v.ty) * (ns / v.zoom);
        v.zoom = ns;
        if v.zoom <= 1.0001 {
            v.zoom = 1.0;
            v.tx = 0.0;
            v.ty = 0.0;
        }
        self.inval();
    }

    pub fn stage_rect(&self) -> R {
        let info = self.lb.as_ref().map(|v| v.info).unwrap_or(false);
        R::new(0.0, TB_H, self.w - if info { 300.0 } else { 0.0 }, (self.h - TB_H - if self.s.filmstrip { 84.0 } else { 12.0 }).max(10.0))
    }

    pub fn toggle_slide(&mut self) {
        let Some(v) = self.lb.as_mut() else { return };
        if v.items.len() < 2 {
            return;
        }
        v.slide = !v.slide;
        if v.slide {
            unsafe { SetTimer(Some(self.hwnd), TIMER_SLIDE, self.s.slide_secs.max(1) * 1000, None) };
            self.toast("Slideshow. Press Esc to stop");
        } else {
            unsafe {
                let _ = KillTimer(Some(self.hwnd), TIMER_SLIDE);
            }
        }
        self.inval();
    }

    pub fn on_external_open(&mut self, path: &str) {
        crate::win::bring_to_front(self.hwnd);
        if path.is_empty() || !std::path::Path::new(path).is_file() {
            return;
        }
        if self.editor.is_some() {
            return;
        }
        let dir = std::path::Path::new(path).parent().map(|p| p.to_path_buf()).unwrap_or_default();
        let mut found = Vec::new();
        store::scan_dir(&dir, false, 0, &mut found);
        found.sort_by(|a, b| crate::win::logical_cmp(&a.path, &b.path));
        let Some(i) = found.iter().position(|f| f.path.eq_ignore_ascii_case(path)) else { return };
        let items: Vec<VItem> = found
            .into_iter()
            .map(|f| {
                let p = Photo::new(f.path, f.mtime, f.size, 0.0);
                vitem(&p)
            })
            .collect();
        self.start_viewer(items, i, true);
    }

    // ---------- input ----------
    pub fn hit_at(&self, x: f32, y: f32) -> Option<Hit> {
        self.hits.iter().rev().find(|(r, _)| r.contains(x, y)).map(|(_, h)| h.clone())
    }

    pub fn mouse_move(&mut self, x: f32, y: f32) {
        self.mx = x;
        self.my = y;
        if self.wn_sc.drag.is_some() || self.set_sc.drag.is_some() || self.side_sc.drag.is_some() {
            self.wn_sc.drag_to(y);
            self.set_sc.drag_to(y);
            self.side_sc.drag_to(y);
            self.inval();
            return;
        }
        if !self.tracking {
            self.tracking = true;
            crate::win::track_leave(self.hwnd);
        }
        if let Some((y0, s0)) = self.drag_sb {
            let cr = self.content_rect();
            let max = self.max_scroll();
            if max > 0.0 {
                let ratio = cr.h / self.content_h;
                let delta = (y - y0) / (cr.h * (1.0 - ratio).max(0.01)) * max;
                self.scroll = (s0 + delta).clamp(0.0, max);
                self.scroll_to = self.scroll;
                self.sb_seen = Instant::now();
                self.kick();
            }
            return;
        }
        if self.tb.drag.is_some() {
            self.kick();
            return;
        }
        if let Some(v) = self.lb.as_mut() {
            if let Some((px, py, tx, ty)) = v.pan {
                v.tx = tx + x - px;
                v.ty = ty + y - py;
                self.inval();
                return;
            }
        }
        if self.editor.is_some() && crate::editor::mouse_move(self, x, y) {
            return;
        }
        let h = self.hit_at(x, y);
        if h != self.hover {
            self.hover = h;
            crate::toolbar::hover_changed(self);
            self.kick();
        }
        let cr = self.content_rect();
        if self.lb.is_none() && x > cr.r() - 14.0 && y > cr.y {
            self.sb_seen = Instant::now();
            self.kick();
        }
    }

    pub fn mouse_leave(&mut self) {
        self.tracking = false;
        if self.hover.is_some() {
            self.hover = None;
            self.kick();
        }
    }

    pub fn lbutton_down(&mut self, x: f32, y: f32, dbl: bool) {
        self.mouse_move(x, y);
        let h = self.hit_at(x, y);
        if h == Some(Hit::Set("wn-sb")) || h == Some(Hit::Set("set-sb")) || h == Some(Hit::SideSb) {
            if h == Some(Hit::SideSb) {
                self.side_sc.start_drag(y);
            } else if h == Some(Hit::Set("wn-sb")) {
                self.wn_sc.start_drag(y);
            } else {
                self.set_sc.start_drag(y);
            }
            crate::win::capture(self.hwnd, true);
            self.inval();
            return;
        }
        if std::env::var("GALLERY_FRAMES").is_ok() {
            crate::perf::mark(&format!("lbutton_down {:.0},{:.0} hit={:?}", x, y, h));
        }
        self.press = h.clone();
        if self.editor.is_some() {
            crate::editor::mouse_down(self, x, y, h);
            return;
        }
        if self.tb.edit {
            if let Some(Hit::TbItem(id)) = h {
                self.tb.drag = Some(id);
                crate::win::capture(self.hwnd, true);
            }
            self.inval();
            return;
        }
        if self.menu.is_some() && !matches!(h, Some(Hit::Menu(_))) {
            self.menu = None;
            self.inval();
            return;
        }
        if self.theme_pop && !matches!(h, Some(Hit::Theme(_)) | Some(Hit::Tb("theme"))) {
            self.theme_pop = false;
            self.inval();
            if !matches!(h, Some(Hit::Tb(_))) {
                return;
            }
        }
        match h {
            Some(Hit::ScrollBar) => {
                let cr = self.content_rect();
                let (ty, th) = self.sb_thumb();
                if y < ty || y > ty + th {
                    // jump so the thumb centres on the click
                    let max = self.max_scroll();
                    let f = ((y - cr.y - th / 2.0) / (cr.h - th).max(1.0)).clamp(0.0, 1.0);
                    self.scroll = f * max;
                    self.scroll_to = self.scroll;
                }
                self.drag_sb = Some((y, self.scroll));
                crate::win::capture(self.hwnd, true);
            }
            None if self.lb.is_some() => {
                let stage = self.stage_rect();
                if stage.contains(x, y) {
                    let v = self.lb.as_mut().unwrap();
                    if dbl {
                        if v.zoom > 1.0 {
                            v.zoom = 1.0;
                            v.tx = 0.0;
                            v.ty = 0.0;
                            self.inval();
                        } else {
                            self.zoom_at(2.5, x, y);
                        }
                    } else if v.zoom > 1.0 {
                        v.pan = Some((x, y, v.tx, v.ty));
                        crate::win::capture(self.hwnd, true);
                    }
                }
            }
            Some(Hit::Tile(i)) if dbl => {
                if self.cleanup.is_some() {
                    self.open_from = self.hits.iter().rev().find(|(_, h)| *h == Hit::Tile(i)).map(|(r, _)| *r);
                    if let Some(pos) = self.list.iter().position(|&k| k == i) {
                        self.open_viewer(pos);
                    }
                }
            }
            _ => {}
        }
        self.inval();
    }

    pub fn lbutton_up(&mut self, x: f32, y: f32) {
        if std::env::var("GALLERY_FRAMES").is_ok() {
            crate::perf::mark(&format!("lbutton_up {:.0},{:.0} drag={} lb={} ed={}", x, y, self.drag_sb.is_some(), self.lb.is_some(), self.editor.is_some()));
        }
        crate::win::capture(self.hwnd, false);
        if self.tb.drag.is_some() {
            self.mx = x;
            self.my = y;
            crate::toolbar::drop_now(self);
            return;
        }
        if self.drag_sb.take().is_some() {
            return;
        }
        if self.wn_sc.drag.take().is_some() | self.set_sc.drag.take().is_some() | self.side_sc.drag.take().is_some() {
            self.inval();
            return;
        }
        if let Some(v) = self.lb.as_mut() {
            if v.pan.take().is_some() {
                return;
            }
        }
        if self.editor.is_some() {
            crate::editor::mouse_up(self, x, y);
            return;
        }
        let h = self.hit_at(x, y);
        let pressed = self.press.take();
        if std::env::var("GALLERY_FRAMES").is_ok() {
            crate::perf::mark(&format!("up at {:.0},{:.0} hit={:?} pressed={:?}", x, y, h, pressed));
        }
        if h.is_none() || h != pressed {
            self.inval();
            return;
        }
        self.click(h.unwrap(), x, y);
        self.inval();
    }

    fn click(&mut self, h: Hit, x: f32, y: f32) {
        let ctrl = key_down(VK_CONTROL);
        let shift = key_down(VK_SHIFT);
        match h {
            Hit::Cap(0) => unsafe {
                let _ = ShowWindow(self.hwnd, SW_MINIMIZE);
            },
            Hit::Cap(1) => crate::win::toggle_max(self.hwnd),
            Hit::Cap(_) => unsafe {
                let _ = PostMessageW(Some(self.hwnd), WM_CLOSE, WPARAM(0), LPARAM(0));
            },
            Hit::Side(v) => self.set_view(&v),
            Hit::SideAdd | Hit::EmptyAdd => self.add_folder(),
            Hit::Tb("sidebar") => {
                self.s.sidebar = !self.s.sidebar;
                self.s.save();
                self.kick();
            }
            Hit::Tb("back") => self.nav_back_step(),
            Hit::Tb("forward") => self.nav_forward_step(),
            Hit::Tb("tbdone") => crate::toolbar::exit_edit(self),
            Hit::Tb("tbreset") => crate::toolbar::reset(self),
            Hit::TbItem(_) => {}
            Hit::Tb("refresh") => self.refresh(),
            Hit::Tb("zoomout") => self.set_zoom(self.s.zoom - 40.0),
            Hit::Tb("zoomin") => self.set_zoom(self.s.zoom + 40.0),
            Hit::Tb("theme") => {
                self.theme_pop = !self.theme_pop;
            }
            Hit::Tb("clear") => {
                crate::win::set_edit_text(self.edit, "");
            }
            Hit::Theme("about") => crate::about::open(self),
            Hit::About(k) => crate::about::click(self, k),
            Hit::Tour(k) => crate::tour::click(self, k),
            Hit::Set("wn-close") => crate::whatsnew::close(self),
            Hit::Set(k) => crate::settings::click(self, k),
            Hit::Tb("settings") => crate::settings::open(self),
            Hit::Theme("add") => {
                self.theme_pop = false;
                self.add_folder();
            }
            Hit::Theme(t) => self.set_theme(t),
            Hit::Seg(m) => self.set_mode(m),
            Hit::Drive(r) => self.open_drive(&r),
            Hit::Dir(p) => self.enter_dir(&p),
            Hit::Tb("dupsel") => self.select_dup_extras(),
            Hit::Tb("dupclean") => self.start_cleanup(),
            Hit::Tb("dupgo") => self.go_cleanup(),
            Hit::Tb("dupcancel") => self.cancel_cleanup(),
            Hit::Tb("newalbum") => crate::win::open_prompt(self, "New Album", vec![]),
            Hit::SideSec(k) => {
                if let Some(at) = self.s.collapsed.iter().position(|c| c == k) {
                    self.s.collapsed.remove(at);
                } else {
                    self.s.collapsed.push(k.to_string());
                }
                self.s.save();
                self.kick();
            }
            Hit::Sort(k) => self.set_sort(k),
            Hit::Layout(l) => self.set_layout(l),
            Hit::Card(y, m) => self.drill(y, m),
            Hit::TileFav(i) => {
                let p = self.path_of(i);
                self.toggle_fav_path(&p);
            }
            Hit::TileDel(i) => {
                let p = self.path_of(i);
                self.delete_paths(vec![p], false);
            }
            Hit::Tile(i) if self.cleanup.is_some() => self.toggle_cleanup(i),
            Hit::Tile(i) => {
                if ctrl {
                    if !self.sel.remove(&i) {
                        self.sel.insert(i);
                    }
                    self.anchor = Some(i);
                } else if shift && self.anchor.is_some() {
                    let a = self.list.iter().position(|&k| Some(k) == self.anchor);
                    let b = self.list.iter().position(|&k| k == i);
                    if let (Some(a), Some(b)) = (a, b) {
                        self.sel.clear();
                        for k in a.min(b)..=a.max(b) {
                            self.sel.insert(self.list[k]);
                        }
                    }
                } else {
                    self.clear_sel();
                    self.anchor = Some(i);
                    self.open_from = self.hits.iter().rev().find(|(_, h)| *h == Hit::Tile(i)).map(|(r, _)| *r);
                    if let Some(pos) = self.list.iter().position(|&k| k == i) {
                        self.open_viewer(pos);
                    }
                }
            }
            Hit::Menu(k) => {
                if let Some(m) = self.menu.take() {
                    if let Some(a) = m.items.get(k).and_then(|it| it.act) {
                        self.run_act(a, m.targets, m.arg, m.x, m.y);
                    }
                }
            }
            Hit::PromptOk => crate::win::prompt_submit(self),
            Hit::PromptCancel => crate::win::prompt_close(self),
            Hit::Lb("close") => self.close_viewer(),
            Hit::Lb("prev") => self.step(-1),
            Hit::Lb("next") => self.step(1),
            Hit::Lb("slide") => self.toggle_slide(),
            Hit::Lb("rotl") => self.rotate(-90),
            Hit::Lb("rotr") => self.rotate(90),
            Hit::Lb("fav") => {
                if let Some(p) = self.cur_path() {
                    self.toggle_fav_path(&p);
                }
            }
            Hit::Lb("info") => {
                if let Some(v) = self.lb.as_mut() {
                    v.info = !v.info;
                }
            }
            Hit::Lb("share") => {
                if let Some(p) = self.cur_path() {
                    self.run_act(Act::Share, vec![p], String::new(), x, y);
                }
            }
            Hit::Lb("del") => {
                if let Some(p) = self.cur_path() {
                    self.delete_paths(vec![p], shift);
                }
            }
            Hit::Lb("edit") => {
                if let Some(p) = self.cur_path() {
                    crate::editor::open(self, &p);
                }
            }
            Hit::Lb("reveal") => {
                if let Some(p) = self.cur_path() {
                    crate::sys::reveal(&p);
                }
            }
            Hit::Strip(k) => {
                if let Some(v) = self.lb.as_mut() {
                    v.dir = if k >= v.idx { 1 } else { -1 };
                    v.idx = k;
                    self.show_current();
                }
            }
            _ => {}
        }
    }

    pub fn cur_path(&self) -> Option<String> {
        self.lb.as_ref().and_then(|v| v.items.get(v.idx).map(|i| i.path.clone()))
    }

    pub fn rbutton_up(&mut self, x: f32, y: f32) {
        if self.editor.is_some() || self.prompt.is_some() {
            return;
        }
        self.menu = None;
        if self.tb.edit {
            return;
        }
        let h = self.hit_at(x, y);
        match h {
            Some(Hit::Drag) | Some(Hit::Tb(_)) | Some(Hit::Layout(_)) | Some(Hit::Seg(_)) | Some(Hit::TbItem(_)) if y < TB_H && y > TITLE_H && self.lb.is_none() && !self.settings_open && !self.about && !self.whatsnew && self.tour.is_none() => {
                let items = vec![
                    MenuItem { label: "Customize Toolbar\u{2026}".into(), act: Some(Act::EditToolbar), danger: false, hint: "Ctrl+Shift+T" },
                    MenuItem { label: String::new(), act: None, danger: false, hint: "" },
                    MenuItem { label: "Reset Toolbar".into(), act: Some(Act::ResetToolbar), danger: false, hint: "" },
                ];
                self.menu = Some(Menu { x, y, items, targets: vec![], arg: String::new() });
            }
            Some(Hit::Tile(i)) | Some(Hit::TileFav(i)) | Some(Hit::TileDel(i)) => self.open_menu_for(i, x, y),
            Some(Hit::Dir(p)) => {
                let items = vec![MenuItem { label: "Open in Explorer".into(), act: Some(Act::FolderReveal), danger: false, hint: "" }];
                self.menu = Some(Menu { x, y, items, targets: vec![], arg: p.trim_end_matches('\\').to_string() });
            }
            Some(Hit::Drive(r)) => {
                let mut items = vec![MenuItem { label: "Open in Explorer".into(), act: Some(Act::FolderReveal), danger: false, hint: "" }];
                if self.s.folders.iter().any(|f| f.eq_ignore_ascii_case(&r)) {
                    items.push(MenuItem { label: "Remove from Library".into(), act: Some(Act::FolderRemove), danger: true, hint: "" });
                }
                self.menu = Some(Menu { x, y, items, targets: vec![], arg: r });
            }
            Some(Hit::Side(v)) => {
                if let Some(f) = v.strip_prefix("f:") {
                    let items = vec![MenuItem { label: "Open in Explorer".into(), act: Some(Act::FolderReveal), danger: false, hint: "" }, MenuItem { label: "Remove from Library".into(), act: Some(Act::FolderRemove), danger: true, hint: "" }];
                    self.menu = Some(Menu { x, y, items, targets: vec![], arg: f.to_string() });
                } else if let Some(a) = v.strip_prefix("a:") {
                    let items = vec![MenuItem { label: "Rename Album\u{2026}".into(), act: Some(Act::AlbumRename), danger: false, hint: "" }, MenuItem { label: "Delete Album".into(), act: Some(Act::AlbumDelete), danger: true, hint: "" }];
                    self.menu = Some(Menu { x, y, items, targets: vec![], arg: a.to_string() });
                }
            }
            _ => {
                if let Some(p) = self.cur_path() {
                    if self.stage_rect().contains(x, y) {
                        let it = |l: &str, a: Act, hint: &'static str| MenuItem { label: l.to_string(), act: Some(a), danger: false, hint };
                        let items = vec![
                            it("Edit", Act::Edit, "E"),
                            it("Rotate Left", Act::RotL, "Shift+R"),
                            it("Rotate Right", Act::RotR, "R"),
                            it("Share\u{2026}", Act::Share, "S"),
                            it("Show in Explorer", Act::Reveal, ""),
                            it("Copy Image", Act::CopyImage, "Ctrl+C"),
                            it("Copy Path", Act::CopyPath, ""),
                            it("Set as Desktop Background", Act::SetWallpaper, ""),
                            MenuItem { label: String::new(), act: None, danger: false, hint: "" },
                            MenuItem { label: "Move to Recycle Bin".into(), act: Some(Act::Recycle), danger: false, hint: "Del" },
                            MenuItem { label: "Delete Permanently".into(), act: Some(Act::DeleteForever), danger: true, hint: "Shift+Del" },
                        ];
                        self.menu = Some(Menu { x, y, items, targets: vec![p], arg: String::new() });
                    }
                }
            }
        }
        self.inval();
    }

    pub fn wheel(&mut self, delta: f32, x: f32, y: f32) {
        if self.whatsnew {
            crate::whatsnew::wheel(self, delta);
            return;
        }
        if self.settings_open {
            crate::settings::wheel(self, delta, x, y);
            return;
        }
        if self.editor.is_some() {
            crate::editor::wheel(self, delta, x);
            return;
        }
        if self.menu.is_some() {
            self.menu = None;
        }
        if self.lb.is_some() {
            let stage = self.stage_rect();
            if stage.contains(x, y) {
                if key_down(VK_CONTROL) || true {
                    self.zoom_at(if delta > 0.0 { 1.25 } else { 0.8 }, x, y);
                }
            }
            return;
        }
        if x < SIDE_W * ease_out(self.side_t) && y > TB_H {
            self.side_sc.wheel(delta);
            self.kick();
            return;
        }
        if key_down(VK_CONTROL) {
            self.set_zoom(self.s.zoom + if delta > 0.0 { 30.0 } else { -30.0 });
            return;
        }
        let max = self.max_scroll();
        self.scroll_to = (self.scroll_to - delta / 120.0 * 110.0).clamp(0.0, max);
        self.sb_seen = Instant::now();
        self.kick();
    }

    pub fn key(&mut self, vk: u16) -> bool {
        let ctrl = key_down(VK_CONTROL);
        let shift = key_down(VK_SHIFT);
        if self.editor.is_some() {
            return crate::editor::key(self, vk);
        }
        if self.prompt.is_some() {
            if vk == VK_ESCAPE.0 {
                crate::win::prompt_close(self);
            }
            return true;
        }
        if self.whatsnew {
            if vk == VK_ESCAPE.0 || vk == VK_RETURN.0 {
                crate::whatsnew::close(self);
            } else {
                sheet_keys(&mut self.wn_sc, vk);
                self.kick();
            }
            return true;
        }
        if self.settings_open {
            if vk == VK_ESCAPE.0 {
                crate::settings::close(self);
            } else {
                sheet_keys(&mut self.set_sc, vk);
                self.kick();
            }
            return true;
        }
        if self.tb.edit {
            if vk == VK_ESCAPE.0 || vk == VK_RETURN.0 {
                crate::toolbar::exit_edit(self);
            }
            return true;
        }
        if self.tour.is_some() {
            crate::tour::key(self, vk);
            return true;
        }
        if self.about {
            if vk == VK_ESCAPE.0 {
                crate::about::close(self);
            }
            return true;
        }
        if vk == VK_F1.0 {
            crate::about::open(self);
            return true;
        }
        if self.menu.is_some() && vk == VK_ESCAPE.0 {
            self.menu = None;
            self.inval();
            return true;
        }
        if self.theme_pop && vk == VK_ESCAPE.0 {
            self.theme_pop = false;
            self.inval();
            return true;
        }
        if self.lb.is_some() {
            let k = vk;
            match k {
                _ if k == VK_ESCAPE.0 => {
                    let v = self.lb.as_mut().unwrap();
                    if v.slide {
                        self.toggle_slide();
                    } else if v.zoom > 1.0 {
                        v.zoom = 1.0;
                        v.tx = 0.0;
                        v.ty = 0.0;
                    } else {
                        self.close_viewer();
                    }
                }
                _ if k == VK_BACK.0 => self.close_viewer(),
                _ if k == VK_LEFT.0 => self.step(-1),
                _ if k == VK_RIGHT.0 || k == VK_SPACE.0 => self.step(1),
                _ if k == VK_HOME.0 => {
                    if let Some(v) = self.lb.as_mut() {
                        v.idx = 0;
                    }
                    self.show_current();
                }
                _ if k == VK_END.0 => {
                    if let Some(v) = self.lb.as_mut() {
                        v.idx = v.items.len().saturating_sub(1);
                    }
                    self.show_current();
                }
                0x45 => {
                    if let Some(p) = self.cur_path() {
                        crate::editor::open(self, &p);
                    }
                }
                0x46 => {
                    if let Some(p) = self.cur_path() {
                        self.toggle_fav_path(&p);
                    }
                }
                0x52 => self.rotate(if shift { -90 } else { 90 }),
                0x49 => {
                    if let Some(v) = self.lb.as_mut() {
                        v.info = !v.info;
                    }
                }
                0x53 => {
                    if let Some(p) = self.cur_path() {
                        self.run_act(Act::Share, vec![p], String::new(), 0.0, 0.0);
                    }
                }
                0x43 if ctrl => {
                    if let Some(p) = self.cur_path() {
                        self.copy_image(&p);
                    }
                }
                _ if k == VK_DELETE.0 => {
                    if let Some(p) = self.cur_path() {
                        self.delete_paths(vec![p], shift);
                    }
                }
                _ if k == VK_F5.0 => self.refresh(),
                _ if k == VK_OEM_PLUS.0 || k == VK_ADD.0 => {
                    let s = self.stage_rect();
                    self.zoom_at(1.25, s.cx(), s.cy());
                }
                _ if k == VK_OEM_MINUS.0 || k == VK_SUBTRACT.0 => {
                    let s = self.stage_rect();
                    self.zoom_at(0.8, s.cx(), s.cy());
                }
                0x30 | 0x60 => {
                    if let Some(v) = self.lb.as_mut() {
                        v.zoom = 1.0;
                        v.tx = 0.0;
                        v.ty = 0.0;
                    }
                }
                _ => return false,
            }
            self.inval();
            return true;
        }
        match vk {
            0x41 if ctrl => {
                for &i in &self.list {
                    self.sel.insert(i);
                }
            }
            0x46 if ctrl => {
                if self.tb.has("search") {
                    crate::win::focus_edit(self)
                } else {
                    self.toast("Add the Search box to the toolbar to search (right-click the toolbar)");
                }
            }
            _ if vk == VK_BACK.0 && !ctrl => self.nav_back_step(),
            0x42 if ctrl => {
                self.s.sidebar = !self.s.sidebar;
                self.s.save();
            }
            0x52 if ctrl => self.refresh(),
            0x54 if ctrl && shift => crate::toolbar::enter_edit(self),
            0x31 | 0x32 | 0x33 if ctrl => self.set_layout(["grid", "list", "folders"][(vk - 0x31) as usize]),
            0x31..=0x34 | 0x61..=0x64 if !ctrl && !shift => {
                let n = if vk >= 0x61 { vk - 0x61 } else { vk - 0x31 } as usize;
                self.set_mode(["years", "months", "days", "all"][n]);
            }
            0x30 | 0x60 if ctrl => self.set_zoom(220.0),
            0x46 if !self.sel.is_empty() => {
                let mut v: Vec<usize> = self.sel.iter().copied().collect();
                v.sort();
                let paths: Vec<String> = v.into_iter().map(|i| self.path_of(i)).collect();
                let was = paths.iter().all(|p| self.favs.contains(&lower(p)));
                self.set_fav_many(&paths);
                let n = paths.len();
                self.toast(&format!("{} {}", if was { "Removed from Favorites:" } else { "Added to Favorites:" }, if n == 1 { "1 photo".to_string() } else { format!("{} photos", n) }));
            }
            0xBC if ctrl => crate::settings::open(self),
            _ if vk == VK_DELETE.0 && !self.sel.is_empty() => {
                let mut v: Vec<usize> = self.sel.iter().copied().collect();
                v.sort();
                let paths = v.into_iter().map(|i| self.path_of(i)).collect();
                self.delete_paths(paths, shift);
            }
            _ if vk == VK_ESCAPE.0 => {
                if self.cleanup.is_some() {
                    self.cancel_cleanup();
                    self.kick();
                    return true;
                }
                if !self.sel.is_empty() {
                    self.clear_sel();
                } else if self.drill_y.is_some() || self.can_go_up() {
                    self.back();
                }
            }
            _ if vk == VK_RETURN.0 => {
                if let Some(a) = self.anchor {
                    if let Some(pos) = self.list.iter().position(|&k| k == a) {
                        self.open_viewer(pos);
                    }
                }
            }
            _ if vk == VK_F5.0 => self.refresh(),
            _ if vk == VK_HOME.0 => self.scroll_to = 0.0,
            _ if vk == VK_END.0 => self.scroll_to = self.max_scroll(),
            _ if vk == VK_NEXT.0 => self.scroll_to = (self.scroll_to + self.content_rect().h * 0.9).min(self.max_scroll()),
            _ if vk == VK_PRIOR.0 => self.scroll_to = (self.scroll_to - self.content_rect().h * 0.9).max(0.0),
            _ if vk == VK_DOWN.0 => self.scroll_to = (self.scroll_to + 120.0).min(self.max_scroll()),
            _ if vk == VK_UP.0 => self.scroll_to = (self.scroll_to - 120.0).max(0.0),
            _ if (vk == VK_OEM_PLUS.0 || vk == VK_ADD.0) && ctrl => self.set_zoom(self.s.zoom + 40.0),
            _ if (vk == VK_OEM_MINUS.0 || vk == VK_SUBTRACT.0) && ctrl => self.set_zoom(self.s.zoom - 40.0),
            _ => return false,
        }
        self.kick();
        true
    }

    pub fn sb_thumb(&self) -> (f32, f32) {
        let cr = self.content_rect();
        let ratio = (cr.h / self.content_h.max(1.0)).min(1.0);
        let th = (cr.h * ratio).max(36.0);
        let max = self.max_scroll().max(1.0);
        (cr.y + (cr.h - th) * (self.scroll / max), th)
    }

    pub fn on_timer_slide(&mut self) {
        if let Some(v) = self.lb.as_mut() {
            if v.slide {
                v.fade = 1.0;
                self.step(1);
                self.kick();
            }
        }
    }

    pub fn search_changed(&mut self, t: String) {
        if t == self.search {
            return;
        }
        self.search = t;
        self.clear_sel();
        self.list_dirty = true;
        self.scroll = 0.0;
        self.scroll_to = 0.0;
        self.inval();
    }

    pub fn save_bounds(&mut self) {
        if let Some((x, y, w, h, max)) = crate::win::placement(self.hwnd) {
            self.s.win = store::WinPos { x, y, w, h, max, valid: true };
        }
        self.s.save();
    }

    pub fn client_size(&mut self, pw: u32, ph: u32) {
        self.pw = pw;
        self.ph = ph;
        self.w = pw as f32 / self.g.scale;
        self.h = ph as f32 / self.g.scale;
        self.g.resize(pw, ph);
        self.layout_dirty = true;
    }

    pub fn rect_px(&self, r: R) -> RECT {
        let s = self.g.scale;
        RECT { left: (r.x * s).round() as i32, top: (r.y * s).round() as i32, right: (r.r() * s).round() as i32, bottom: (r.b() * s).round() as i32 }
    }
}

trait ToVecCards {
    fn to_vec_cards(&mut self) -> Vec<Card>;
}
impl ToVecCards for [Card] {
    fn to_vec_cards(&mut self) -> Vec<Card> {
        self.iter_mut().map(|c| Card { x: c.x, w: c.w, title: std::mem::take(&mut c.title), sub: std::mem::take(&mut c.sub), photos: std::mem::take(&mut c.photos), y: c.y, m: c.m }).collect()
    }
}

pub fn vitem(p: &Photo) -> VItem {
    VItem { path: p.path.clone(), name: p.name.clone(), size: p.size, dt: p.dt, shot: p.is_shot(), anim: p.is_anim() }
}

pub fn folder_name(f: &str) -> String {
    let t = f.trim_end_matches(['\\', '/']);
    std::path::Path::new(t).file_name().and_then(|n| n.to_str()).map(String::from).unwrap_or_else(|| t.to_string())
}

pub fn key_down(vk: VIRTUAL_KEY) -> bool {
    unsafe { (GetKeyState(vk.0 as i32) as u16 & 0x8000) != 0 }
}

fn bucket(need: f32) -> u32 {
    for b in [128u32, 256, 384, 512, 768, 1024] {
        if need <= b as f32 + 8.0 {
            return b;
        }
    }
    1024
}

pub fn ease_out(t: f32) -> f32 {
    let t = t.clamp(0.0, 1.0);
    1.0 - (1.0 - t).powi(3)
}

fn sheet_keys(sc: &mut crate::mscroll::MScroll, vk: u16) {
    let page = sc.track.h * 0.85;
    match vk {
        _ if vk == VK_DOWN.0 => sc.by(60.0),
        _ if vk == VK_UP.0 => sc.by(-60.0),
        _ if vk == VK_NEXT.0 || vk == VK_SPACE.0 => sc.by(page),
        _ if vk == VK_PRIOR.0 => sc.by(-page),
        _ if vk == VK_HOME.0 => sc.home(),
        _ if vk == VK_END.0 => sc.end(),
        _ => {}
    }
}
