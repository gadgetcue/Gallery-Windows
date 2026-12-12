// The app exe is its own installer. A file name containing "setup" (or --install) installs;
// --uninstall removes. /S or --silent skips all UI. Per-machine install goes to
// C:\Program Files\Gallery (one UAC prompt) and replaces the older WPF build in place;
// --user (or a declined UAC prompt) installs for the current user only.
use std::os::windows::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::Command;
use windows::core::{w, Interface, HSTRING, PCWSTR};
use windows::Win32::Foundation::{CloseHandle, HWND};
use windows::Win32::Security::{GetTokenInformation, TokenElevation, TOKEN_ELEVATION, TOKEN_QUERY};
use windows::Win32::System::Com::{CoCreateInstance, CoInitializeEx, IPersistFile, CLSCTX_INPROC_SERVER, COINIT_APARTMENTTHREADED};
use windows::Win32::System::Registry::*;
use windows::Win32::System::Threading::{GetCurrentProcess, OpenProcessToken, WaitForSingleObject, INFINITE};
use windows::Win32::UI::Shell::{IShellLinkW, SHChangeNotify, ShellExecuteExW, ShellLink, SHCNE_ASSOCCHANGED, SHCNF_IDLIST, SEE_MASK_NOCLOSEPROCESS, SHELLEXECUTEINFOW};
use windows::Win32::UI::WindowsAndMessaging::{MessageBoxW, MB_ICONINFORMATION, MB_ICONWARNING, MB_OK, MB_YESNO, IDYES, SW_SHOWNORMAL};

const VER: &str = env!("CARGO_PKG_VERSION");
const EXTS: &[&str] = &[".jpg", ".jpeg", ".jpe", ".jfif", ".png", ".apng", ".gif", ".webp", ".bmp", ".dib", ".ico", ".avif", ".heic", ".heif", ".tif", ".tiff", ".svg", ".svgz", ".jxl", ".dng", ".cr2", ".nef", ".arw", ".raf", ".orf", ".rw2", ".jp2", ".jxr", ".wdp", ".dds", ".icns", ".tga", ".qoi", ".ppm", ".pgm", ".pbm", ".pnm", ".hdr", ".psd", ".cur"];
const NO_WINDOW: u32 = 0x0800_0000;

/// Returns true when the process was an install/uninstall run and should exit.
pub fn handle(args: &[String]) -> bool {
    let exe = std::env::current_exe().unwrap_or_default();
    let name = exe.file_name().and_then(|n| n.to_str()).unwrap_or("").to_lowercase();
    let has = |f: &str| args.iter().any(|a| a.eq_ignore_ascii_case(f));
    let silent = has("/S") || has("--silent");
    let user = has("--user");
    if has("--uninstall") {
        uninstall(silent, user || !is_under_program_files(&exe));
        return true;
    }
    if has("--install") || name.contains("setup") {
        install(silent, user);
        return true;
    }
    false
}

fn is_under_program_files(p: &Path) -> bool {
    let pf = std::env::var("ProgramFiles").unwrap_or_else(|_| "C:\\Program Files".into()).to_lowercase();
    p.to_string_lossy().to_lowercase().starts_with(&pf)
}

pub fn elevated() -> bool {
    unsafe {
        let mut tok = Default::default();
        if OpenProcessToken(GetCurrentProcess(), TOKEN_QUERY, &mut tok).is_err() {
            return false;
        }
        let mut e = TOKEN_ELEVATION::default();
        let mut n = 0u32;
        let ok = GetTokenInformation(tok, TokenElevation, Some(&mut e as *mut _ as *mut _), std::mem::size_of::<TOKEN_ELEVATION>() as u32, &mut n).is_ok();
        let _ = CloseHandle(tok);
        ok && e.TokenIsElevated != 0
    }
}

/// Re-run this exe elevated with `args`; returns Some(exit ok) or None when the user declined.
fn run_elevated(args: &str) -> Option<bool> {
    let exe = HSTRING::from(std::env::current_exe().ok()?.to_string_lossy().as_ref());
    let params = HSTRING::from(args);
    let mut sei = SHELLEXECUTEINFOW { cbSize: std::mem::size_of::<SHELLEXECUTEINFOW>() as u32, fMask: SEE_MASK_NOCLOSEPROCESS, lpVerb: w!("runas"), lpFile: PCWSTR(exe.as_ptr()), lpParameters: PCWSTR(params.as_ptr()), nShow: SW_SHOWNORMAL.0, ..Default::default() };
    unsafe {
        ShellExecuteExW(&mut sei).ok()?;
        if !sei.hProcess.is_invalid() {
            WaitForSingleObject(sei.hProcess, INFINITE);
            let _ = CloseHandle(sei.hProcess);
        }
    }
    Some(true)
}

fn msg(text: &str, warn: bool) {
    unsafe {
        MessageBoxW(None, &HSTRING::from(text), w!("Gallery"), MB_OK | if warn { MB_ICONWARNING } else { MB_ICONINFORMATION });
    }
}

fn machine_dir() -> PathBuf {
    PathBuf::from(std::env::var("ProgramFiles").unwrap_or_else(|_| "C:\\Program Files".into())).join("Gallery")
}
fn user_dir() -> PathBuf {
    PathBuf::from(std::env::var("LOCALAPPDATA").unwrap_or_default()).join("Programs").join("Gallery")
}

fn install(silent: bool, user: bool) {
    let flags = if silent { " --silent" } else { "" };
    if !user && !elevated() {
        match run_elevated(&format!("--install{}", flags)) {
            Some(_) => {
                if Path::new(&machine_dir().join("Gallery.exe")).exists() {
                    return;
                }
                if !silent {
                    msg("Gallery couldn't be installed.", true);
                }
                return;
            }
            None => {
                // UAC declined: install just for this user instead
                return install(silent, true);
            }
        }
    }
    let dir = if user { user_dir() } else { machine_dir() };
    kill_running();
    let _ = std::fs::create_dir_all(&dir);
    // the old NSIS (Electron) build had its own uninstaller name; the old WPF one leaves Uninstall.exe
    if !user {
        let old = dir.join("Uninstall Gallery.exe");
        if old.exists() {
            let _ = Command::new(&old).args(["/S", "/allusers"]).creation_flags(NO_WINDOW).status();
            std::thread::sleep(std::time::Duration::from_millis(1500));
        }
        let _ = std::fs::remove_file(dir.join("Uninstall.exe"));
    }
    let exe = std::env::current_exe().unwrap_or_default();
    let dst = dir.join("Gallery.exe");
    let mut ok = false;
    for _ in 0..20 {
        if exe == dst || std::fs::copy(&exe, &dst).is_ok() {
            ok = true;
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(250));
    }
    if !ok {
        if !silent {
            msg(&format!("Couldn't write {}. Close Gallery and try again.", dst.display()), true);
        }
        return;
    }
    register(&dir, user);
    if !user {
        // a per-user copy from before would show up twice in Open with
        unregister(true);
        let _ = std::fs::remove_file(user_dir().join("Gallery.exe"));
    }
    shortcuts(&dst, user);
    unsafe { SHChangeNotify(SHCNE_ASSOCCHANGED, SHCNF_IDLIST, None, None) };
    if !silent {
        launch(&dst);
    }
}

fn launch(exe: &Path) {
    // through Explorer so the app never inherits elevation
    let _ = Command::new("explorer.exe").arg(exe).spawn();
}

fn kill_running() {
    let pid = std::process::id();
    let _ = Command::new("taskkill").args(["/F", "/IM", "Gallery.exe", "/FI", &format!("PID ne {}", pid)]).creation_flags(NO_WINDOW).status();
    std::thread::sleep(std::time::Duration::from_millis(300));
}

fn root(user: bool) -> HKEY {
    if user {
        HKEY_CURRENT_USER
    } else {
        HKEY_LOCAL_MACHINE
    }
}

fn set(root: HKEY, key: &str, name: &str, val: &str) {
    unsafe {
        let mut h = HKEY::default();
        if RegCreateKeyExW(root, &HSTRING::from(key), None, PCWSTR::null(), REG_OPTION_NON_VOLATILE, KEY_WRITE, None, &mut h, None).is_ok() {
            let v: Vec<u16> = val.encode_utf16().chain(std::iter::once(0)).collect();
            let b = std::slice::from_raw_parts(v.as_ptr() as *const u8, v.len() * 2);
            let n = if name.is_empty() { HSTRING::new() } else { HSTRING::from(name) };
            let _ = RegSetValueExW(h, &n, None, REG_SZ, Some(b));
            let _ = RegCloseKey(h);
        }
    }
}
fn set_dw(root: HKEY, key: &str, name: &str, val: u32) {
    unsafe {
        let mut h = HKEY::default();
        if RegCreateKeyExW(root, &HSTRING::from(key), None, PCWSTR::null(), REG_OPTION_NON_VOLATILE, KEY_WRITE, None, &mut h, None).is_ok() {
            let _ = RegSetValueExW(h, &HSTRING::from(name), None, REG_DWORD, Some(&val.to_le_bytes()));
            let _ = RegCloseKey(h);
        }
    }
}
fn del_tree(root: HKEY, key: &str) {
    unsafe {
        let _ = RegDeleteTreeW(root, &HSTRING::from(key));
        let _ = RegDeleteKeyW(root, &HSTRING::from(key));
    }
}
fn del_val(root: HKEY, key: &str, name: &str) {
    unsafe {
        let mut h = HKEY::default();
        if RegOpenKeyExW(root, &HSTRING::from(key), None, KEY_WRITE, &mut h).is_ok() {
            let _ = RegDeleteValueW(h, &HSTRING::from(name));
            let _ = RegCloseKey(h);
        }
    }
}

const UNINST: &str = "Software\\Microsoft\\Windows\\CurrentVersion\\Uninstall\\GalleryWpf";

fn register(dir: &Path, user: bool) {
    let r = root(user);
    let exe = dir.join("Gallery.exe").to_string_lossy().into_owned();
    let open = format!("\"{}\" \"%1\"", exe);
    let size_kb = std::fs::metadata(&exe).map(|m| (m.len() / 1024) as u32).unwrap_or(0);
    set(r, UNINST, "DisplayName", "Gallery");
    set(r, UNINST, "DisplayVersion", VER);
    set(r, UNINST, "DisplayIcon", &format!("{},0", exe));
    set(r, UNINST, "UninstallString", &format!("\"{}\" --uninstall{}", exe, if user { " --user" } else { "" }));
    set(r, UNINST, "QuietUninstallString", &format!("\"{}\" --uninstall --silent{}", exe, if user { " --user" } else { "" }));
    set(r, UNINST, "InstallLocation", &dir.to_string_lossy());
    set(r, UNINST, "Publisher", "GadgetCue");
    set_dw(r, UNINST, "NoModify", 1);
    set_dw(r, UNINST, "NoRepair", 1);
    set_dw(r, UNINST, "EstimatedSize", size_kb);
    set(r, "Software\\Classes\\Gallery.Image", "", "Gallery Image");
    set(r, "Software\\Classes\\Gallery.Image\\DefaultIcon", "", &format!("{},0", exe));
    set(r, "Software\\Classes\\Gallery.Image\\shell\\open\\command", "", &open);
    set(r, "Software\\Classes\\Gallery.Image\\shell\\edit", "", "Edit with Gallery");
    set(r, "Software\\Classes\\Gallery.Image\\shell\\edit\\command", "", &format!("\"{}\" --edit \"%1\"", exe));
    set(r, "Software\\Classes\\Applications\\Gallery.exe", "FriendlyAppName", "Gallery");
    set(r, "Software\\Classes\\Applications\\Gallery.exe\\DefaultIcon", "", &format!("{},0", exe));
    set(r, "Software\\Classes\\Applications\\Gallery.exe\\shell\\open\\command", "", &open);
    set(r, "Software\\Gallery\\Capabilities", "ApplicationName", "Gallery");
    set(r, "Software\\Gallery\\Capabilities", "ApplicationDescription", "Fast, tiny photo gallery and viewer");
    for e in EXTS {
        set(r, &format!("Software\\Classes\\{}\\OpenWithProgids", e), "Gallery.Image", "");
        set(r, "Software\\Classes\\Applications\\Gallery.exe\\SupportedTypes", e, "");
        set(r, "Software\\Gallery\\Capabilities\\FileAssociations", e, "Gallery.Image");
    }
    set(r, "Software\\RegisteredApplications", "Gallery", "Software\\Gallery\\Capabilities");
}

fn unregister(user: bool) {
    let r = root(user);
    for e in EXTS {
        del_val(r, &format!("Software\\Classes\\{}\\OpenWithProgids", e), "Gallery.Image");
    }
    del_val(r, "Software\\RegisteredApplications", "Gallery");
    del_tree(r, "Software\\Gallery");
    del_tree(r, "Software\\Classes\\Gallery.Image");
    del_tree(r, "Software\\Classes\\Applications\\Gallery.exe");
    del_tree(r, UNINST);
}

fn start_menu(user: bool) -> PathBuf {
    if user {
        PathBuf::from(std::env::var("APPDATA").unwrap_or_default()).join("Microsoft\\Windows\\Start Menu\\Programs")
    } else {
        PathBuf::from(std::env::var("ProgramData").unwrap_or_else(|_| "C:\\ProgramData".into())).join("Microsoft\\Windows\\Start Menu\\Programs")
    }
}
fn desktop(user: bool) -> PathBuf {
    if user {
        PathBuf::from(std::env::var("USERPROFILE").unwrap_or_default()).join("Desktop")
    } else {
        PathBuf::from(std::env::var("PUBLIC").unwrap_or_else(|_| "C:\\Users\\Public".into())).join("Desktop")
    }
}

fn make_link(lnk: &Path, target: &Path) {
    unsafe {
        let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
        let Ok(l): windows::core::Result<IShellLinkW> = CoCreateInstance(&ShellLink, None, CLSCTX_INPROC_SERVER) else { return };
        let _ = l.SetPath(&HSTRING::from(target.to_string_lossy().as_ref()));
        if let Some(d) = target.parent() {
            let _ = l.SetWorkingDirectory(&HSTRING::from(d.to_string_lossy().as_ref()));
        }
        let _ = l.SetDescription(w!("Gallery"));
        if let Ok(pf) = l.cast::<IPersistFile>() {
            let _ = pf.Save(&HSTRING::from(lnk.to_string_lossy().as_ref()), true);
        }
    }
}

fn shortcuts(exe: &Path, user: bool) {
    let sm = start_menu(user).join("Gallery.lnk");
    let _ = std::fs::create_dir_all(start_menu(user));
    make_link(&sm, exe);
    let dk = desktop(user).join("Gallery.lnk");
    if !user || !dk.exists() {
        make_link(&dk, exe);
    }
}

fn uninstall(silent: bool, user: bool) {
    if !user && !elevated() {
        let _ = run_elevated(&format!("--uninstall{}", if silent { " --silent" } else { "" }));
        return;
    }
    if !silent {
        let r = unsafe { MessageBoxW(Some(HWND::default()), w!("Remove Gallery from this PC? Your photos are not touched."), w!("Gallery"), MB_YESNO | MB_ICONWARNING) };
        if r != IDYES {
            return;
        }
    }
    kill_running();
    unregister(user);
    let _ = std::fs::remove_file(start_menu(user).join("Gallery.lnk"));
    let _ = std::fs::remove_file(desktop(user).join("Gallery.lnk"));
    unsafe { SHChangeNotify(SHCNE_ASSOCCHANGED, SHCNF_IDLIST, None, None) };
    // the running exe can't delete itself: a hidden cmd waits a moment, then removes it and the folder
    let dir = if user { user_dir() } else { machine_dir() };
    let exe = dir.join("Gallery.exe");
    let cmd = format!("/c ping -n 3 127.0.0.1 >nul & del /f /q \"{}\" & rmdir \"{}\"", exe.display(), dir.display());
    let _ = Command::new("cmd.exe").raw_arg(cmd).creation_flags(NO_WINDOW).spawn();
    if !silent {
        msg("Gallery was removed.", false);
    }
}
