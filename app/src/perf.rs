// Timing and the scripted performance run (GALLERY_PERF=<log file>). Also GALLERY_PROFILE=<log file>
// logs the first-frame time on a normal launch.
use crate::app::{App, TIMER_PERF};
use std::time::Instant;
use windows::Win32::Foundation::FILETIME;
use windows::Win32::System::ProcessStatus::{GetProcessMemoryInfo, PROCESS_MEMORY_COUNTERS, PROCESS_MEMORY_COUNTERS_EX};
use windows::Win32::System::SystemInformation::GetSystemTimePreciseAsFileTime;
use windows::Win32::System::Threading::{GetCurrentProcess, GetProcessTimes};
use windows::Win32::UI::WindowsAndMessaging::{PostMessageW, SetTimer, WM_CLOSE};

fn ft(f: FILETIME) -> u64 {
    ((f.dwHighDateTime as u64) << 32) | f.dwLowDateTime as u64
}

fn times() -> (u64, u64) {
    let (mut c, mut e, mut k, mut u) = (FILETIME::default(), FILETIME::default(), FILETIME::default(), FILETIME::default());
    unsafe {
        let _ = GetProcessTimes(GetCurrentProcess(), &mut c, &mut e, &mut k, &mut u);
    }
    (ft(c), ft(k) + ft(u))
}

pub fn since_start_ms() -> f64 {
    let now = unsafe { GetSystemTimePreciseAsFileTime() };
    (ft(now).saturating_sub(times().0)) as f64 / 10_000.0
}

pub fn cpu_ms() -> f64 {
    times().1 as f64 / 10_000.0
}

pub fn mem_mb() -> (f64, f64) {
    let mut m = PROCESS_MEMORY_COUNTERS_EX::default();
    unsafe {
        let _ = GetProcessMemoryInfo(GetCurrentProcess(), &mut m as *mut _ as *mut PROCESS_MEMORY_COUNTERS, std::mem::size_of::<PROCESS_MEMORY_COUNTERS_EX>() as u32);
    }
    (m.PrivateUsage as f64 / 1048576.0, m.WorkingSetSize as f64 / 1048576.0)
}

fn log_file() -> Option<String> {
    std::env::var("GALLERY_PERF").ok().or_else(|| std::env::var("GALLERY_PROFILE").ok()).filter(|s| !s.is_empty())
}

pub fn mark(label: &str) {
    if log_file().is_some() {
        log(&format!("  {:>6.1} ms  {}", since_start_ms(), label));
    }
}

pub fn log(s: &str) {
    if let Some(f) = log_file() {
        use std::io::Write;
        if let Ok(mut fh) = std::fs::OpenOptions::new().create(true).append(true).open(f) {
            let _ = writeln!(fh, "{}", s);
        }
    }
}

/// GALLERY_VIEW="mode=months;theme=light;view=fav;open=0;info=1;edit=1;tab=2;menu=1;pop=1;search=x"
/// puts the app into a given state for screenshots.
pub fn test_view(a: &mut App) {
    let Ok(t) = std::env::var("GALLERY_VIEW") else { return };
    for kv in t.split(';') {
        let mut it = kv.splitn(2, '=');
        let (Some(k), Some(v)) = (it.next(), it.next()) else { continue };
        match k {
            "theme" => {
                a.s.theme = v.into();
                a.apply_theme();
            }
            "variant" => {
                a.s.variant = v.parse().unwrap_or(0);
                a.apply_theme();
            }
            "accent" => {
                a.s.accent = v.parse().unwrap_or(0);
                a.apply_theme();
            }
            "ts" => {
                a.s.text_scale = v.parse().unwrap_or(1);
                a.apply_theme();
            }
            "cat" => crate::settings::set_cat(v.parse().unwrap_or(0)),
            "mode" => a.set_mode(v),
            "layout" => a.set_layout(v),
            "sort" => {
                let (k, d) = v.split_once(',').unwrap_or((v, "1"));
                a.s.sort = k.to_string();
                a.s.sort_desc = d == "1";
                a.list_dirty = true;
            }
            "sidescroll" => a.side_sc.to = v.parse().unwrap_or(0.0),
            "view" => a.set_view(v),
            "zoom" => a.set_zoom(v.parse().unwrap_or(220.0)),
            "sidebar" => a.s.sidebar = v == "1",
            "search" => crate::win::set_edit_text(a.edit, v),
            "open" => {
                a.relayout();
                a.open_viewer(v.parse().unwrap_or(0));
            }
            "info" => {
                if let Some(l) = a.lb.as_mut() {
                    l.info = v == "1";
                }
            }
            "edit" => {
                if let Some(p) = a.cur_path().or_else(|| a.list.first().map(|&i| a.photos[i].path.clone())) {
                    crate::editor::open(a, &p);
                }
            }
            "tab" => crate::editor::set_tab(a, v.parse().unwrap_or(0)),
            "menu" => {
                a.relayout();
                if let Some(&i) = a.list.get(v.parse::<usize>().unwrap_or(0)) {
                    a.open_menu_for(i, 500.0, 300.0);
                }
            }
            "pop" => a.theme_pop = v == "1",
            "tbedit" => crate::toolbar::enter_edit(a),
            "toolbar" => {
                a.tb.groups = crate::toolbar::parse(v);
                crate::toolbar::apply_edit_vis(a);
            }
            "about" => crate::about::open(a),
            "settings" => crate::settings::open(a),
            "whatsnew" => crate::whatsnew::open(a),
            "tour" => {
                crate::tour::open(a);
                a.tour = v.parse().ok();
            }
            "prompt" => crate::win::open_prompt(a, "New Album", vec![]),
            "toast" => a.toast(v),
            _ => {}
        }
    }
    a.inval();
}

pub struct Perf {
    stage: u32,
    t: Instant,
    k: u32,
    acc: f64,
    wanted: usize,
    quiet: u32,
    cpu0: f64,
}

pub fn start(a: &mut App) {
    if std::env::var("GALLERY_PERF").map(|v| v.is_empty()).unwrap_or(true) {
        return;
    }
    a.perf = Some(Perf { stage: 0, t: Instant::now(), k: 0, acc: 0.0, wanted: usize::MAX, quiet: 0, cpu0: 0.0 });
    unsafe { SetTimer(Some(a.hwnd), TIMER_PERF, 40, None) };
}

impl Perf {
    pub fn frame(&mut self, wanted: usize) {
        self.wanted = wanted;
    }
}

fn settled(p: &mut Perf) -> bool {
    if p.wanted == 0 {
        p.quiet += 1;
    } else {
        p.quiet = 0;
    }
    p.quiet >= 3
}

pub fn tick(a: &mut App) {
    let Some(mut p) = a.perf.take() else { return };
    a.inval();
    match p.stage {
        0 => {
            if (settled(&mut p) && !a.scanning && !a.photos.is_empty()) || p.t.elapsed().as_secs() > 90 {
                log(&format!("photos={} rows={} first screen thumbnails settled at {:.0} ms after process start", a.photos.len(), a.rows.len(), since_start_ms() - 120.0));
                let (pr, ws) = mem_mb();
                log(&format!("memory after first screen: private {:.1} MB, working set {:.1} MB", pr, ws));
                p.stage = 1;
                p.k = 0;
                p.t = Instant::now();
            }
        }
        1 => {
            if p.k < 40 {
                a.scroll_to = (a.scroll_to + 700.0).min(a.max_scroll());
                a.scroll = a.scroll_to;
                p.k += 1;
            } else {
                p.acc = p.t.elapsed().as_secs_f64() * 1000.0;
                p.stage = 2;
                p.t = Instant::now();
                p.quiet = 0;
            }
        }
        2 => {
            if settled(&mut p) || p.t.elapsed().as_secs() > 60 {
                log(&format!("fast scroll 40 steps took {:.0} ms; thumbnails settled {:.0} ms after", p.acc, p.t.elapsed().as_secs_f64() * 1000.0 - 120.0));
                let (pr, ws) = mem_mb();
                log(&format!("memory after fast scroll: private {:.1} MB, working set {:.1} MB", pr, ws));
                a.scroll_to = 0.0;
                a.scroll = 0.0;
                p.stage = 3;
                p.k = 0;
                p.t = Instant::now();
            }
        }
        3 => {
            // open 4 different photos from a cold viewer
            if p.k == 0 || a.shown_token == a.lb.as_ref().map(|v| v.token).unwrap_or(0) || p.t.elapsed().as_secs() > 15 {
                if p.k > 0 {
                    log(&format!("viewer open photo #{} full image shown in {:.0} ms", (p.k - 1) * 3, p.t.elapsed().as_secs_f64() * 1000.0));
                    a.close_viewer();
                }
                if p.k < 4 && a.list.len() > (p.k * 3) as usize {
                    p.t = Instant::now();
                    a.open_viewer((p.k * 3) as usize);
                    p.k += 1;
                } else {
                    p.stage = 4;
                    p.k = 0;
                    p.acc = 0.0;
                    a.open_viewer(0);
                    p.t = Instant::now();
                }
            }
        }
        4 => {
            let tok = a.lb.as_ref().map(|v| v.token).unwrap_or(0);
            if a.shown_token == tok || p.t.elapsed().as_secs() > 15 {
                if p.k > 0 {
                    p.acc += p.t.elapsed().as_secs_f64() * 1000.0;
                }
                if p.k < 6 {
                    p.k += 1;
                    p.t = Instant::now();
                    a.step(1);
                } else {
                    log(&format!("6 next-photo steps avg {:.0} ms each", p.acc / 6.0));
                    let (pr, ws) = mem_mb();
                    log(&format!("memory with viewer open: private {:.1} MB, working set {:.1} MB", pr, ws));
                    a.close_viewer();
                    p.stage = 5;
                    p.t = Instant::now();
                }
            }
        }
        5 => {
            if p.t.elapsed().as_secs_f64() > 3.0 {
                // idle measurement: stop the perf timer's own wakeups for 5 s
                p.stage = 6;
                p.cpu0 = cpu_ms();
                p.t = Instant::now();
                unsafe {
                    let _ = windows::Win32::UI::WindowsAndMessaging::KillTimer(Some(a.hwnd), TIMER_PERF);
                    SetTimer(Some(a.hwnd), TIMER_PERF, 5000, None);
                }
                let (pr, ws) = mem_mb();
                log(&format!("memory idle after closing viewer: private {:.1} MB, working set {:.1} MB", pr, ws));
                a.perf = Some(p);
                return;
            }
        }
        _ => {
            let used = cpu_ms() - p.cpu0;
            let el = p.t.elapsed().as_secs_f64() * 1000.0;
            log(&format!("idle CPU over {:.1} s: {:.2} ms CPU ({:.3}% of one core)", el / 1000.0, used, used / el * 100.0));
            let (pr, ws) = mem_mb();
            log(&format!("memory idle: private {:.1} MB, working set {:.1} MB", pr, ws));
            log("DONE");
            unsafe {
                let _ = PostMessageW(Some(a.hwnd), WM_CLOSE, Default::default(), Default::default());
            }
            return;
        }
    }
    a.perf = Some(p);
}
