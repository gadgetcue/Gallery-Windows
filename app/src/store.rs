// Settings, the photo list, folder scanning and the on-disk index.
use crate::json::{self, J};
use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use windows::Win32::Foundation::{FILETIME, SYSTEMTIME};
use windows::Win32::System::Time::{FileTimeToSystemTime, SystemTimeToTzSpecificLocalTime};

pub const EXTS: &[&str] = &["jpg", "jpeg", "jpe", "jfif", "png", "apng", "gif", "webp", "bmp", "dib", "ico", "avif", "heic", "heif", "tif", "tiff", "jxl", "dng", "cr2", "nef", "arw", "svg", "svgz", "raf", "orf", "rw2", "pef", "srw", "jp2", "jxr", "wdp", "dds", "icns", "tga", "icb", "vda", "vst", "qoi", "pbm", "pgm", "ppm", "pnm", "pam", "hdr", "psd", "cur"];

pub fn is_image(p: &Path) -> bool {
    p.extension().and_then(|e| e.to_str()).map(|e| EXTS.iter().any(|x| x.eq_ignore_ascii_case(e))).unwrap_or(false)
}

#[derive(Clone, Copy, Default, Debug)]
pub struct Dt {
    pub y: u16,
    pub m: u8, // 1..=12
    pub d: u8,
    pub wd: u8, // 0 = Sunday
    pub hh: u8,
    pub mi: u8,
}

/// Local date/time of a UTC timestamp in ms. The UTC offset is looked up once per hour
/// (DST-correct) and cached; the calendar maths is done here, which keeps loading 10k+ photos fast.
pub fn local_dt(ms: i64) -> Dt {
    use std::cell::RefCell;
    thread_local! { static OFF: RefCell<HashMap<i64, i64>> = RefCell::new(HashMap::new()); }
    let hour = ms.div_euclid(3_600_000);
    let off = OFF.with(|c| {
        if let Some(o) = c.borrow().get(&hour) {
            return *o;
        }
        let d = local_dt_api(hour * 3_600_000);
        // offset = local wall clock - utc, in ms
        let utc_days = hour.div_euclid(24);
        let local_days = days_from_civil(d.y as i64, d.m as i64, d.d as i64);
        let o = (local_days - utc_days) * 86_400_000 + (d.hh as i64 - hour.rem_euclid(24)) * 3_600_000 + d.mi as i64 * 60_000;
        c.borrow_mut().insert(hour, o);
        o
    });
    let l = ms + off;
    let days = l.div_euclid(86_400_000);
    let rem = l.rem_euclid(86_400_000);
    let (y, m, d) = civil_from_days(days);
    Dt { y: y as u16, m: m as u8, d: d as u8, wd: ((days + 4).rem_euclid(7)) as u8, hh: (rem / 3_600_000) as u8, mi: ((rem / 60_000) % 60) as u8 }
}

fn days_from_civil(y: i64, m: i64, d: i64) -> i64 {
    let y = if m <= 2 { y - 1 } else { y };
    let era = y.div_euclid(400);
    let yoe = y - era * 400;
    let doy = (153 * (if m > 2 { m - 3 } else { m + 9 }) + 2) / 5 + d - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    era * 146097 + doe - 719468
}
fn civil_from_days(z: i64) -> (i64, i64, i64) {
    let z = z + 719468;
    let era = z.div_euclid(146097);
    let doe = z - era * 146097;
    let yoe = (doe - doe / 1460 + doe / 36524 - doe / 146096) / 365;
    let y = yoe + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    (if m <= 2 { y + 1 } else { y }, m, d)
}

fn local_dt_api(ms: i64) -> Dt {
    let t = (ms.max(0) as u64) * 10_000 + 116_444_736_000_000_000;
    let ft = FILETIME { dwLowDateTime: t as u32, dwHighDateTime: (t >> 32) as u32 };
    let mut utc = SYSTEMTIME::default();
    let mut loc = SYSTEMTIME::default();
    unsafe {
        if FileTimeToSystemTime(&ft, &mut utc).is_err() {
            return Dt::default();
        }
        if SystemTimeToTzSpecificLocalTime(None, &utc, &mut loc).is_err() {
            loc = utc;
        }
    }
    Dt { y: loc.wYear, m: loc.wMonth as u8, d: loc.wDay as u8, wd: loc.wDayOfWeek as u8, hh: loc.wHour as u8, mi: loc.wMinute as u8 }
}

pub const MONTHS: [&str; 12] = ["January", "February", "March", "April", "May", "June", "July", "August", "September", "October", "November", "December"];
pub const DAYS: [&str; 7] = ["Sunday", "Monday", "Tuesday", "Wednesday", "Thursday", "Friday", "Saturday"];

impl Dt {
    pub fn long(&self) -> String {
        format!("{} {} {} {}", DAYS[self.wd as usize % 7], self.d, MONTHS[(self.m.max(1) - 1) as usize % 12], self.y)
    }
    pub fn hm(&self) -> String {
        format!("{:02}:{:02}", self.hh, self.mi)
    }
    pub fn day_key(&self) -> u32 {
        self.y as u32 * 400 + self.m as u32 * 32 + self.d as u32
    }
}

pub struct Photo {
    pub path: String,
    pub name: String,
    pub mtime: i64,
    pub size: u64,
    pub ar: f32, // width / height, 0 = unknown yet
    pub fav: bool,
    pub dt: Dt,
    pub key: String, // lower-cased path: the lookup key everywhere
    pub shot: bool,
    pub anim: bool,
    pub w: u32, // pixel size (upright); 0 = not read yet, 1 = unknown
    pub h: u32,
}

impl Photo {
    pub fn new(path: String, mtime: i64, size: u64, ar: f32) -> Photo {
        let name = Path::new(&path).file_name().and_then(|n| n.to_str()).unwrap_or("").to_string();
        let key = path.to_lowercase();
        let n = name.to_lowercase();
        let shot = n.contains("screenshot") || n.contains("screen shot") || n.contains("capture") || {
            let p = key.replace('/', "\\");
            p.contains("\\screenshots\\") || p.contains("\\screenshot\\")
        };
        let anim = n.ends_with(".gif");
        Photo { dt: local_dt(mtime), path, name, mtime, size, ar, fav: false, key, shot, anim, w: 0, h: 0 }
    }
    pub fn is_shot(&self) -> bool {
        self.shot
    }
    pub fn is_anim(&self) -> bool {
        self.anim
    }
}

#[derive(Clone, Copy, Default)]
pub struct WinPos {
    pub x: f64,
    pub y: f64,
    pub w: f64,
    pub h: f64,
    pub max: bool,
    pub valid: bool,
}

pub struct Settings {
    pub folders: Vec<String>,
    pub favs: Vec<String>,
    pub hidden: Vec<String>,
    pub rot: Vec<(String, i32)>,
    pub albums: Vec<(String, Vec<String>)>,
    pub theme: String,
    pub variant: u8,
    pub accent: u8,
    pub zoom: f32,
    pub mode: String,
    pub win: WinPos,
    pub sidebar: bool,
    pub onboarded: bool,
    pub slide_secs: u32,
    pub filmstrip: bool,
    pub confirm_recycle: bool,
    pub hw_accel: bool,
    pub idle_trim: bool,
    pub text_scale: u8,
    pub last_version: String,
    pub layout: String, // "grid" | "list" | "folders"
    pub collapsed: Vec<String>, // sidebar sections the user folded away
    pub sort: String,   // list view: "date" | "name" | "size" | "dims" | "folder"
    pub sort_desc: bool,
    pub toolbar: String, // toolbar layout, see toolbar.rs (empty = default)
}

pub fn data_dir() -> PathBuf {
    if let Ok(d) = std::env::var("GALLERY_DATA") {
        if !d.is_empty() {
            return PathBuf::from(d);
        }
    }
    PathBuf::from(std::env::var("APPDATA").unwrap_or_else(|_| ".".into())).join("GalleryNative")
}
pub fn cache_dir() -> PathBuf {
    if let Ok(d) = std::env::var("GALLERY_DATA") {
        if !d.is_empty() {
            return PathBuf::from(d);
        }
    }
    PathBuf::from(std::env::var("LOCALAPPDATA").unwrap_or_else(|_| ".".into())).join("GalleryNative")
}

pub fn pictures_dir() -> String {
    let up = std::env::var("USERPROFILE").unwrap_or_default();
    // Known folder lookup without pulling the KnownFolders API: Pictures may be redirected to OneDrive
    let od = std::env::var("OneDrive").unwrap_or_default();
    if !od.is_empty() && Path::new(&od).join("Pictures").is_dir() && !Path::new(&up).join("Pictures").join("desktop.ini").exists() {
        return Path::new(&od).join("Pictures").to_string_lossy().into_owned();
    }
    Path::new(&up).join("Pictures").to_string_lossy().into_owned()
}

impl Settings {
    pub fn load() -> Settings {
        let mut s = Settings { folders: vec![], favs: vec![], hidden: vec![], rot: vec![], albums: vec![], theme: "system".into(), variant: 0, accent: 0, zoom: 220.0, mode: "all".into(), win: WinPos::default(), sidebar: true, onboarded: false, slide_secs: 3, filmstrip: true, confirm_recycle: false, hw_accel: true, idle_trim: true, text_scale: 1, last_version: String::new(), layout: "grid".into(), collapsed: vec![], sort: "date".into(), sort_desc: true, toolbar: String::new() };
        let own = data_dir().join("settings.json");
        let appdata = PathBuf::from(std::env::var("APPDATA").unwrap_or_default());
        let mut src = None;
        for (f, is_own) in [(own.clone(), true), (appdata.join("GalleryWpf").join("settings.json"), false), (appdata.join("gallery-windows").join("settings.json"), false)] {
            if let Ok(t) = std::fs::read_to_string(&f) {
                if let Some(j) = json::parse(&t) {
                    src = Some((j, is_own));
                    break;
                }
            }
        }
        if let Some((j, is_own)) = src {
            s.folders = j.get("folders").map(|a| a.strings()).unwrap_or_default();
            s.favs = j.get("favs").map(|a| a.strings()).unwrap_or_default();
            s.hidden = j.get("hidden").map(|a| a.strings()).unwrap_or_default();
            s.collapsed = j.get("collapsed").map(|a| a.strings()).unwrap_or_default();
            if let Some(r) = j.get("rot") {
                s.rot = r.obj().iter().filter_map(|(k, v)| v.num().map(|n| (k.clone(), n as i32))).collect();
            }
            if let Some(a) = j.get("albums") {
                s.albums = a.obj().iter().map(|(k, v)| (k.clone(), v.strings())).collect();
            }
            if let Some(t) = j.get("theme").and_then(J::str) {
                s.theme = t.to_string();
            }
            if let Some(v) = j.get("variant").and_then(J::num) {
                s.variant = (v as u8).min(11);
            }
            if let Some(v) = j.get("accent").and_then(J::num) {
                s.accent = (v as u8).min(17);
            }
            if let Some(z) = j.get("zoom").and_then(J::num) {
                s.zoom = (z as f32).clamp(120.0, 420.0);
            }
            if let Some(m) = j.get("mode").and_then(J::str) {
                if matches!(m, "years" | "months" | "days" | "all") {
                    s.mode = m.to_string();
                }
            }
            if let Some(b) = j.get("onboarded").and_then(J::bool) {
                s.onboarded = b && is_own;
            }
            if let Some(b) = j.get("sidebar").and_then(J::bool) {
                s.sidebar = b;
            }
            if is_own {
                let gb = |k: &str| j.get(k).and_then(J::bool);
                if let Some(v) = j.get("slideSecs").and_then(J::num) {
                    s.slide_secs = (v as u32).clamp(1, 60);
                }
                if let Some(b) = gb("filmstrip") {
                    s.filmstrip = b;
                }
                if let Some(b) = gb("confirmRecycle") {
                    s.confirm_recycle = b;
                }
                if let Some(b) = gb("hwAccel") {
                    s.hw_accel = b;
                }
                if let Some(b) = gb("idleTrim") {
                    s.idle_trim = b;
                }
                if let Some(v) = j.get("textScale").and_then(J::num) {
                    s.text_scale = (v as u8).min(3);
                }
                if let Some(v) = j.get("lastVersion").and_then(J::str) {
                    s.last_version = v.to_string();
                }
                if let Some(v) = j.get("layout").and_then(J::str) {
                    if v == "list" || v == "grid" || v == "folders" {
                        s.layout = v.to_string();
                    }
                }
                if let Some(v) = j.get("sort").and_then(J::str) {
                    if matches!(v, "date" | "name" | "size" | "dims" | "folder") {
                        s.sort = v.to_string();
                    }
                }
                if let Some(v) = j.get("toolbar").and_then(J::str) {
                    s.toolbar = v.to_string();
                }
                if let Some(b) = j.get("sortDesc").and_then(J::bool) {
                    s.sort_desc = b;
                }
                if let Some(w) = j.get("win") {
                    let g = |k: &str| w.get(k).and_then(J::num);
                    if let (Some(x), Some(y), Some(ww), Some(hh)) = (g("x"), g("y"), g("width"), g("height")) {
                        s.win = WinPos { x, y, w: ww, h: hh, max: w.get("maximized").and_then(J::bool).unwrap_or(false), valid: true };
                    }
                }
            }
        }
        s.folders.retain(|f| !f.is_empty());
        if s.folders.is_empty() {
            s.folders.push(pictures_dir());
        }
        s
    }

    pub fn save(&self) {
        let mut o = String::with_capacity(4096);
        o.push_str("{\"folders\":");
        json::str_arr(&self.folders, &mut o);
        o.push_str(",\"favs\":");
        json::str_arr(&self.favs, &mut o);
        o.push_str(",\"hidden\":");
        json::str_arr(&self.hidden, &mut o);
        o.push_str(",\"collapsed\":");
        json::str_arr(&self.collapsed, &mut o);
        o.push_str(",\"rot\":{");
        for (i, (k, v)) in self.rot.iter().enumerate() {
            if i > 0 {
                o.push(',');
            }
            json::esc(k, &mut o);
            o.push_str(&format!(":{}", v));
        }
        o.push_str("},\"albums\":{");
        for (i, (k, v)) in self.albums.iter().enumerate() {
            if i > 0 {
                o.push(',');
            }
            json::esc(k, &mut o);
            o.push(':');
            json::str_arr(v, &mut o);
        }
        o.push_str("},\"theme\":");
        json::esc(&self.theme, &mut o);
        o.push_str(&format!(",\"variant\":{},\"accent\":{}", self.variant, self.accent));
        o.push_str(&format!(",\"zoom\":{},\"mode\":", self.zoom));
        json::esc(&self.mode, &mut o);
        o.push_str(&format!(",\"sidebar\":{},\"onboarded\":{}", self.sidebar, self.onboarded));
        o.push_str(&format!(",\"slideSecs\":{},\"filmstrip\":{},\"confirmRecycle\":{},\"hwAccel\":{},\"idleTrim\":{},\"textScale\":{},\"lastVersion\":", self.slide_secs, self.filmstrip, self.confirm_recycle, self.hw_accel, self.idle_trim, self.text_scale));
        json::esc(&self.last_version, &mut o);
        o.push_str(",\"layout\":");
        json::esc(&self.layout, &mut o);
        o.push_str(",\"sort\":");
        json::esc(&self.sort, &mut o);
        o.push_str(&format!(",\"sortDesc\":{}", self.sort_desc));
        o.push_str(",\"toolbar\":");
        json::esc(&self.toolbar, &mut o);
        if self.win.valid {
            o.push_str(&format!(",\"win\":{{\"x\":{},\"y\":{},\"width\":{},\"height\":{},\"maximized\":{}}}", self.win.x, self.win.y, self.win.w, self.win.h, self.win.max));
        }
        o.push('}');
        let d = data_dir();
        let _ = std::fs::create_dir_all(&d);
        let tmp = d.join("settings.json.tmp");
        if std::fs::write(&tmp, o).is_ok() {
            let _ = std::fs::rename(&tmp, d.join("settings.json"));
        }
    }

    pub fn rot_of(&self, p: &str) -> i32 {
        self.rot.iter().find(|(k, _)| k.eq_ignore_ascii_case(p)).map(|(_, v)| *v).unwrap_or(0)
    }
    pub fn set_rot(&mut self, p: &str, a: i32) {
        self.rot.retain(|(k, _)| !k.eq_ignore_ascii_case(p));
        if a != 0 {
            self.rot.push((p.to_string(), a));
        }
    }
}

pub fn lower_set(v: &[String]) -> HashSet<String> {
    v.iter().map(|s| s.to_lowercase()).collect()
}

// ---------- scanning ----------
pub struct Found {
    pub path: String,
    pub mtime: i64,
    pub size: u64,
}

fn skip_dir(n: &str) -> bool {
    const SKIP: [&str; 16] = ["$recycle.bin", "system volume information", "windows", "program files", "program files (x86)", "programdata", "appdata", "$windows.~bt", "$windows.~ws", "$winreagent", "recovery", "msocache", "node_modules", "windowsapps", "perflogs", "intel"];
    let l = n.to_ascii_lowercase();
    SKIP.contains(&l.as_str())
}

/// The PC's drives for the sidebar: (root like "D:\\", label, free bytes, total bytes, removable).
pub fn drives() -> Vec<(String, String, u64, u64, bool)> {
    use windows::core::HSTRING;
    use windows::Win32::Storage::FileSystem::{GetDiskFreeSpaceExW, GetDriveTypeW, GetLogicalDrives, GetVolumeInformationW};
    let mut v = Vec::new();
    let mask = unsafe { GetLogicalDrives() };
    for i in 0..26u32 {
        if mask & (1 << i) == 0 {
            continue;
        }
        let root = format!("{}:\\", (b'A' + i as u8) as char);
        let hr = HSTRING::from(root.as_str());
        let t = unsafe { GetDriveTypeW(&hr) };
        // 2 removable, 3 fixed, 4 network; skip CD-ROM (5), RAM disk and unknown
        if !(t == 2 || t == 3 || t == 4) {
            continue;
        }
        // a subst drive (W: -> D:\Something) shows the same files twice; skip it
        {
            use windows::Win32::Storage::FileSystem::QueryDosDeviceW;
            let mut tgt = [0u16; 512];
            let dev = HSTRING::from(&root[..2]);
            let n = unsafe { QueryDosDeviceW(&dev, Some(&mut tgt)) } as usize;
            if n > 0 && String::from_utf16_lossy(&tgt[..n.min(4)]) == "\\??\\" {
                continue;
            }
        }
        let (mut free, mut total) = (0u64, 0u64);
        if unsafe { GetDiskFreeSpaceExW(&hr, None, Some(&mut total), Some(&mut free)) }.is_err() {
            continue; // empty card reader etc.
        }
        if t == 3 && total < 2_000_000_000 {
            continue; // recovery / system-reserved partitions that happen to have a letter
        }
        let mut name = [0u16; 64];
        let _ = unsafe { GetVolumeInformationW(&hr, Some(&mut name), None, None, None, None) };
        let label = String::from_utf16_lossy(&name[..name.iter().position(|c| *c == 0).unwrap_or(0)]);
        let label = if label.is_empty() { if t == 2 { "USB Drive".to_string() } else { "Local Disk".to_string() } } else { label };
        v.push((root, label, free, total, t == 2));
    }
    v
}

pub fn scan_dir(dir: &Path, recursive: bool, depth: u32, out: &mut Vec<Found>) {
    let Ok(rd) = std::fs::read_dir(dir) else { return };
    for e in rd.flatten() {
        let name = e.file_name();
        let n = name.to_string_lossy();
        if n.starts_with('.') {
            continue;
        }
        let Ok(ft) = e.file_type() else { continue };
        if ft.is_dir() {
            // whole drives can be added, so skip system, program and app-data trees (they are full of UI images)
            // junctions and symlinks loop back on themselves (Rust reports both as symlinks); OneDrive folders
            // are reparse points too but must be scanned, so the plain reparse attribute is not enough
            if recursive && depth < 10 && !ft.is_symlink() && !skip_dir(&n) {
                if let Ok(md) = e.metadata() {
                    use std::os::windows::fs::MetadataExt;
                    // hidden and system folders
                    if md.file_attributes() & (0x2 | 0x4) != 0 {
                        continue;
                    }
                }
                scan_dir(&e.path(), true, depth + 1, out);
            }
        } else if ft.is_file() {
            let p = e.path();
            if !is_image(&p) {
                continue;
            }
            if let Ok(md) = e.metadata() {
                let vector = p.extension().and_then(|x| x.to_str()).map_or(false, |x| x.eq_ignore_ascii_case("svg") || x.eq_ignore_ascii_case("svgz") || x.eq_ignore_ascii_case("icns") || x.eq_ignore_ascii_case("cur"));
                if md.len() < if vector { 100 } else { 2048 } {
                    continue; // icons and UI bits, not photos
                }
                let mtime = md.modified().ok().and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok()).map(|d| d.as_millis() as i64).unwrap_or(0);
                out.push(Found { path: p.to_string_lossy().into_owned(), mtime, size: md.len() });
            }
        }
    }
}

// ---------- index (fast startup) ----------
fn index_file() -> PathBuf {
    cache_dir().join("index.tsv")
}

/// One index entry: path, mtime, size, aspect, width, height.
pub type IndexItem = (String, i64, u64, f32, u32, u32);

pub fn load_index(folders: &[String]) -> Vec<IndexItem> {
    let Ok(t) = std::fs::read_to_string(index_file()) else { return vec![] };
    let fl: Vec<String> = folders.iter().map(|f| f.to_lowercase()).collect();
    let mut seen = HashSet::new();
    let mut v = Vec::new();
    for line in t.lines() {
        let mut it = line.splitn(4, '\t');
        let (Some(m), Some(s), Some(a), Some(p)) = (it.next(), it.next(), it.next(), it.next()) else { continue };
        let pl = p.to_lowercase();
        if !fl.iter().any(|f| pl.starts_with(f.as_str())) || !seen.insert(pl) {
            continue;
        }
        // third column is "aspect" (old files) or "aspect|width|height"
        let mut f = a.split('|');
        let ar = f.next().and_then(|x| x.parse().ok()).unwrap_or(0.0);
        let w = f.next().and_then(|x| x.parse().ok()).unwrap_or(0);
        let h = f.next().and_then(|x| x.parse().ok()).unwrap_or(0);
        v.push((p.to_string(), m.parse().unwrap_or(0), s.parse().unwrap_or(0), ar, w, h));
    }
    v
}

pub fn photo_from(it: IndexItem) -> Photo {
    let (p, m, s, a, w, h) = it;
    let mut x = Photo::new(p, m, s, a);
    x.w = w;
    x.h = h;
    x
}

pub fn save_index(items: Vec<IndexItem>) {
    std::thread::spawn(move || {
        let mut o = String::with_capacity(items.len() * 100);
        for (p, m, s, a, w, h) in &items {
            o.push_str(&format!("{}\t{}\t{:.4}|{}|{}\t{}\n", m, s, a, w, h, p));
        }
        let d = cache_dir();
        let _ = std::fs::create_dir_all(&d);
        let tmp = d.join("index.tsv.tmp");
        if std::fs::write(&tmp, o).is_ok() {
            let _ = std::fs::rename(&tmp, index_file());
        }
    });
}

pub fn map_by_lower(photos: &[Photo]) -> HashMap<String, usize> {
    photos.iter().enumerate().map(|(i, p)| (p.key.clone(), i)).collect()
}
