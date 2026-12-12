#![windows_subsystem = "windows"]
mod about;
mod dups;
mod app;
mod editor;
mod gfx;
mod icons;
mod install;
mod json;
mod paint;
mod perf;
mod store;
mod sys;
mod thumbs;
mod mscroll;
mod settings;
mod toolbar;
mod tour;
mod whatsnew;
mod win;

use std::time::Instant;
use windows::core::{w, HSTRING};
use windows::Win32::Foundation::*;
use windows::Win32::Graphics::Gdi::{MonitorFromRect, UpdateWindow, MONITOR_DEFAULTTONULL};
use windows::Win32::System::Com::{CoInitializeEx, COINIT_APARTMENTTHREADED, COINIT_DISABLE_OLE1DDE};
use windows::Win32::System::DataExchange::COPYDATASTRUCT;
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::System::Threading::CreateMutexW;
use windows::Win32::UI::HiDpi::{GetDpiForSystem, GetDpiForWindow};
use windows::Win32::UI::WindowsAndMessaging::*;

/// Copy a photo to the clipboard as a bitmap (decoded at up to 8192 px).
pub fn thumbs_copy(path: &str) -> bool {
    unsafe {
        let Ok(f) = windows::Win32::System::Com::CoCreateInstance::<_, windows::Win32::Graphics::Imaging::IWICImagingFactory>(&windows::Win32::Graphics::Imaging::CLSID_WICImagingFactory, None, windows::Win32::System::Com::CLSCTX_INPROC_SERVER) else { return false };
        match thumbs::decode(&f, path, 8192) {
            Some((img, _, _)) => sys::copy_image(img.w, img.h, &img.px),
            None => false,
        }
    }
}

fn main() {
    let t0 = Instant::now();
    let args: Vec<String> = std::env::args().skip(1).collect();
    if install::handle(&args) {
        return;
    }
    if let Ok(d) = std::env::var("GALLERY_SCANTEST") {
        let t = std::time::Instant::now();
        let mut out = Vec::new();
        store::scan_dir(std::path::Path::new(&d), true, 0, &mut out);
        eprintln!("scanned {} files in {:?}", out.len(), t.elapsed());
        return;
    }
    let file = args.iter().find(|a| !a.starts_with('-') && !a.starts_with('/') && std::path::Path::new(a).is_file()).map(|a| std::path::absolute(a).map(|p| p.to_string_lossy().into_owned()).unwrap_or(a.clone()));

    unsafe {
        // single instance: hand the file to the running window and quit
        let _mutex = CreateMutexW(None, true, w!("GadgetCue.Gallery.Single"));
        // a test copy with its own data folder runs beside the real one
        if GetLastError() == ERROR_ALREADY_EXISTS && std::env::var_os("GALLERY_DATA").is_none() {
            for _ in 0..20 {
                if let Ok(h) = FindWindowW(win::CLASS, None) {
                    let mut pid = 0u32;
                    GetWindowThreadProcessId(h, Some(&mut pid));
                    let _ = AllowSetForegroundWindow(pid);
                    let s: Vec<u16> = file.clone().unwrap_or_default().encode_utf16().chain(std::iter::once(0)).collect();
                    let cd = COPYDATASTRUCT { dwData: win::COPY_OPEN, cbData: (s.len() * 2) as u32, lpData: s.as_ptr() as *mut _ };
                    SendMessageTimeoutW(h, WM_COPYDATA, WPARAM(0), LPARAM(&cd as *const _ as isize), SMTO_ABORTIFHUNG, 3000, None);
                    return;
                }
                std::thread::sleep(std::time::Duration::from_millis(100));
            }
            return;
        }
        perf::mark("main: single-instance check done");
        // the UI thread is a COM STA: the folder picker and the share sheet need it
        let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED | COINIT_DISABLE_OLE1DDE);

        // warm DirectWrite (font cache) on its own thread: it is thread-safe and the shared factory is process-wide
        std::thread::spawn(|| { gfx::warm_dwrite(); perf::mark("dwrite warmed (thread)"); });
        // load and initialise the GPU driver now; the window's render target reuses it a moment later
        let gpu_warm = std::thread::spawn(|| { let d = gfx::warm_gpu(); perf::mark("gpu driver warmed (thread)"); d });
        // decoding work starts before the window exists: a double-clicked photo decodes while D2D starts up
        thumbs::start();
        let sys_scale = GetDpiForSystem() as f32 / 96.0;
        if let Some(f) = &file {
            let sw = GetSystemMetrics(SM_CXSCREEN).max(GetSystemMetrics(SM_CYSCREEN)) as f32;
            let fit = ((sw / 64.0).ceil() * 64.0).clamp(1280.0, 2560.0) as u32;
            thumbs::want_full(1, f.clone(), fit, false);
        }
        perf::mark("workers started");
        let s = store::Settings::load();
        perf::mark("settings loaded");
        // the library index loads on its own thread while the window and renderer come up
        let index_th = if file.is_none() {
            let folders = s.folders.clone();
            Some(std::thread::spawn(move || { perf::mark("index thread start"); let r = store::load_index(&folders); perf::mark("index parsed"); let v = r.into_iter().map(store::photo_from).collect::<Vec<_>>(); perf::mark("index photos built"); v }))
        } else {
            None
        };

        let hinst: HINSTANCE = GetModuleHandleW(None).unwrap_or_default().into();
        let wc = WNDCLASSEXW {
            cbSize: std::mem::size_of::<WNDCLASSEXW>() as u32,
            style: CS_DBLCLKS,
            lpfnWndProc: Some(win::wndproc),
            hInstance: hinst,
            hIcon: LoadIconW(Some(hinst), PCWSTR_ID(1)).unwrap_or_default(),
            hCursor: LoadCursorW(None, IDC_ARROW).unwrap_or_default(),
            lpszClassName: win::CLASS,
            ..Default::default()
        };
        RegisterClassExW(&wc);

        // window position: saved placement if it is still on a monitor, else 1280x820 centred
        let (mut x, mut y, mut ww, mut wh) = (CW_USEDEFAULT, CW_USEDEFAULT, (1280.0 * sys_scale) as i32, (820.0 * sys_scale) as i32);
        let mut maximize = false;
        if s.win.valid {
            let r = RECT { left: s.win.x as i32, top: s.win.y as i32, right: (s.win.x + s.win.w) as i32, bottom: (s.win.y + s.win.h) as i32 };
            if !MonitorFromRect(&r, MONITOR_DEFAULTTONULL).is_invalid() && s.win.w > 300.0 {
                x = r.left;
                y = r.top;
                ww = r.right - r.left;
                wh = r.bottom - r.top;
                maximize = s.win.max;
            }
        }
        if x == CW_USEDEFAULT {
            let (sw, sh) = (GetSystemMetrics(SM_CXSCREEN), GetSystemMetrics(SM_CYSCREEN));
            ww = ww.min(sw - 40);
            wh = wh.min(sh - 80);
            x = (sw - ww) / 2;
            y = (sh - wh) / 2;
        }
        let Ok(hwnd) = CreateWindowExW(WINDOW_EX_STYLE(0), win::CLASS, w!("Gallery"), WS_OVERLAPPEDWINDOW | WS_CLIPCHILDREN, x, y, ww, wh, None, None, Some(hinst), None) else { return };

        perf::mark("window created");
        let mut g = gfx::Gfx::new();
        perf::mark("d2d + dwrite factories");
        g.scale = GetDpiForWindow(hwnd) as f32 / 96.0;
        // render target (GPU driver start-up is the slowest step) on a helper thread
        let rt_th = {
            let mut rc = RECT::default();
            let _ = GetClientRect(hwnd, &mut rc);
            let f = gfx::SendPtr(g.factory.clone());
            let h = gfx::SendPtr(hwnd);
            let (pw, ph, sc) = ((rc.right - rc.left).max(1) as u32, (rc.bottom - rc.top).max(1) as u32, g.scale);
            let sw = std::env::var("GALLERY_SW").map(|v| v == "1").unwrap_or(false) || !s.hw_accel;
            std::thread::spawn(move || {
                let (f, h) = (f, h);
                gfx::SendPtr(gfx::Gfx::create_rt(&f.0, h.0, pw, ph, sc, sw))
            })
        };
        let soft_pref = !s.hw_accel;
        let app = Box::new(app::App::new(hwnd, g, s, t0));
        win::APP = Box::into_raw(app);
        let a = win::app().unwrap();
        a.software |= soft_pref;
        a.apply_theme();
        a.load_drives();
        thumbs::set_window(hwnd);
        perf::mark("app state + theme");
        win::create_search(a);
        perf::mark("search box");
        let mut rc = RECT::default();
        let _ = GetClientRect(hwnd, &mut rc);
        a.client_size((rc.right - rc.left).max(1) as u32, (rc.bottom - rc.top).max(1) as u32);
        // recompute the frame now that NCCALCSIZE is ours
        let _ = SetWindowPos(hwnd, None, 0, 0, 0, 0, SWP_FRAMECHANGED | SWP_NOMOVE | SWP_NOSIZE | SWP_NOZORDER);
        // show the window right away (GDI skeleton) while the renderer finishes starting
        a.rt_pending = true;
        let _ = GetClientRect(hwnd, &mut rc);
        a.client_size((rc.right - rc.left).max(1) as u32, (rc.bottom - rc.top).max(1) as u32);
        let _ = ShowWindow(hwnd, if maximize { SW_SHOWMAXIMIZED } else { SW_SHOW });
        let _ = UpdateWindow(hwnd);
        if let Some(f) = &file {
            a.preload = Some(f.clone());
            a.on_external_open(f);
            if args.iter().any(|x| x == "--edit") {
                editor::open(a, f);
            }
            let _ = PostMessageW(Some(hwnd), win::WM_APP_LATE, WPARAM(0), LPARAM(0));
        } else if let Some(t) = index_th {
            a.set_photos(t.join().unwrap_or_default());
        }
        perf::mark("index loaded");
        if let Ok(rt) = rt_th.join() {
            if let Some(rt) = rt.0 {
                a.g.attach(rt);
            }
        }
        perf::mark("render target joined");
        drop(gpu_warm.join());
        a.rt_pending = false;
        let _ = GetClientRect(hwnd, &mut rc);
        a.client_size((rc.right - rc.left).max(1) as u32, (rc.bottom - rc.top).max(1) as u32);
        a.inval();
        let _ = UpdateWindow(hwnd);
        perf::mark("shown + first paint returned");
        if file.is_none() {
            a.rescan();
            a.start_probe();
        }
        if args.iter().any(|x| x == "--installed") {
            a.toast(&format!("Gallery {} is installed", env!("CARGO_PKG_VERSION")));
        }
        perf::start(a);
        perf::test_view(a);
        let scripted = std::env::var("GALLERY_VIEW").is_ok() || std::env::var("GALLERY_PERF").map(|v| !v.is_empty()).unwrap_or(false);
        if !a.s.onboarded && file.is_none() && !scripted {
            tour::open(a);
        }
        if !scripted && file.is_none() {
            whatsnew::check_on_start(a);
        }

        let mut msg = MSG::default();
        while GetMessageW(&mut msg, None, 0, 0).as_bool() {
            let _ = TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }
        let _ = HSTRING::new();
    }
}

#[allow(non_snake_case)]
fn PCWSTR_ID(id: u16) -> windows::core::PCWSTR {
    windows::core::PCWSTR(id as usize as *const u16)
}
