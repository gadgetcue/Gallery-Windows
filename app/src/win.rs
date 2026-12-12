// Window procedure, custom title bar, native edit controls and small Win32 helpers.
use crate::app::*;
use crate::gfx::R;
use std::time::Instant;
use windows::core::{w, BOOL, HSTRING, PCWSTR};
use windows::Win32::Foundation::*;
use windows::Win32::Graphics::Dwm::{DwmSetWindowAttribute, DWMWINDOWATTRIBUTE};
use windows::Win32::Graphics::Gdi::*;
use windows::Win32::System::DataExchange::COPYDATASTRUCT;
use windows::Win32::System::ProcessStatus::EmptyWorkingSet;
use windows::Win32::System::Threading::GetCurrentProcess;
use windows::Win32::UI::Controls::{EM_SETCUEBANNER, EM_SETMARGINS};
use windows::Win32::UI::HiDpi::{GetDpiForWindow, GetSystemMetricsForDpi};
use windows::Win32::UI::Input::KeyboardAndMouse::*;
use windows::Win32::UI::Shell::{DefSubclassProc, SetWindowSubclass, StrCmpLogicalW};
use windows::Win32::UI::WindowsAndMessaging::*;

pub static mut APP: *mut App = std::ptr::null_mut();
pub const CLASS: PCWSTR = w!("GadgetCue.Gallery.Window");
pub const WM_APP_LATE: u32 = 0x8000 + 3;
pub const COPY_OPEN: usize = 0x6A1;

#[allow(static_mut_refs)]
pub fn app() -> Option<&'static mut App> {
    unsafe {
        if APP.is_null() {
            None
        } else {
            Some(&mut *APP)
        }
    }
}

fn lo(l: isize) -> i32 {
    (l & 0xFFFF) as i16 as i32
}
fn hi(l: isize) -> i32 {
    ((l >> 16) & 0xFFFF) as i16 as i32
}

pub fn is_max(h: HWND) -> bool {
    unsafe { IsZoomed(h).as_bool() }
}
pub fn toggle_max(h: HWND) {
    unsafe {
        let _ = ShowWindow(h, if is_max(h) { SW_RESTORE } else { SW_MAXIMIZE });
    }
}

pub fn capture(h: HWND, on: bool) {
    unsafe {
        if on {
            SetCapture(h);
        } else {
            let _ = ReleaseCapture();
        }
    }
}

pub fn track_leave(h: HWND) {
    let mut t = TRACKMOUSEEVENT { cbSize: std::mem::size_of::<TRACKMOUSEEVENT>() as u32, dwFlags: TME_LEAVE, hwndTrack: h, dwHoverTime: 0 };
    unsafe {
        let _ = TrackMouseEvent(&mut t);
    }
}

pub fn logical_cmp(a: &str, b: &str) -> std::cmp::Ordering {
    let r = unsafe { StrCmpLogicalW(&HSTRING::from(a), &HSTRING::from(b)) };
    r.cmp(&0)
}

pub fn confirm(h: HWND, title: &str, text: &str) -> bool {
    unsafe { MessageBoxW(Some(h), &HSTRING::from(text), &HSTRING::from(title), MB_YESNO | MB_ICONWARNING | MB_DEFBUTTON2) == IDYES }
}

pub fn set_wallpaper(p: &str) -> bool {
    let mut w: Vec<u16> = crate::sys::wide(p);
    unsafe { SystemParametersInfoW(SPI_SETDESKWALLPAPER, 0, Some(w.as_mut_ptr() as *mut _), SPIF_UPDATEINIFILE | SPIF_SENDCHANGE).is_ok() }
}

pub fn bring_to_front(h: HWND) {
    unsafe {
        if IsIconic(h).as_bool() {
            let _ = ShowWindow(h, SW_RESTORE);
        }
        let _ = ShowWindow(h, SW_SHOW);
        let _ = SetForegroundWindow(h);
    }
}

pub fn placement(h: HWND) -> Option<(f64, f64, f64, f64, bool)> {
    let mut wp = WINDOWPLACEMENT { length: std::mem::size_of::<WINDOWPLACEMENT>() as u32, ..Default::default() };
    unsafe {
        GetWindowPlacement(h, &mut wp).ok()?;
    }
    let r = wp.rcNormalPosition;
    Some((r.left as f64, r.top as f64, (r.right - r.left) as f64, (r.bottom - r.top) as f64, wp.showCmd == SW_SHOWMAXIMIZED.0 as u32))
}

pub fn dwm_theme(h: HWND, p: &Pal) {
    if h.is_invalid() {
        return;
    }
    unsafe {
        let dark: i32 = p.dark as i32;
        let _ = DwmSetWindowAttribute(h, DWMWINDOWATTRIBUTE(20), &dark as *const _ as *const _, 4);
        let border: u32 = p.toolbar.colorref();
        let _ = DwmSetWindowAttribute(h, DWMWINDOWATTRIBUTE(34), &border as *const _ as *const _, 4);
    }
}

pub fn trim_soon(a: &App) {
    unsafe { SetTimer(Some(a.hwnd), TIMER_TRIM, 2000, None) };
}

pub fn trim_now() {
    unsafe {
        let _ = EmptyWorkingSet(GetCurrentProcess());
    }
}

// ---------- edit controls ----------
fn make_font(scale: f32, size: f32) -> HFONT {
    unsafe { CreateFontW(-((size * scale).round() as i32), 0, 0, 0, 400, 0, 0, 0, DEFAULT_CHARSET, OUT_DEFAULT_PRECIS, CLIP_DEFAULT_PRECIS, CLEARTYPE_QUALITY, (DEFAULT_PITCH.0 | FF_DONTCARE.0) as u32, w!("Segoe UI Variable Text")) }
}

pub fn create_search(a: &mut App) {
    unsafe {
        let Ok(e) = CreateWindowExW(WINDOW_EX_STYLE(0), w!("EDIT"), PCWSTR::null(), WS_CHILD | WS_VISIBLE | WINDOW_STYLE(ES_AUTOHSCROLL as u32), 0, 0, 10, 10, Some(a.hwnd), Some(HMENU(100 as *mut _)), None, None) else { return };
        a.edit = e;
        let _ = SetWindowSubclass(e, Some(edit_proc), 1, 0);
        let cue = crate::sys::wide("Search");
        SendMessageW(e, EM_SETCUEBANNER, Some(WPARAM(1)), Some(LPARAM(cue.as_ptr() as isize)));
        style_edit(a);
    }
}

pub fn style_edit(a: &mut App) {
    if a.edit.is_invalid() {
        return;
    }
    unsafe {
        if !a.edit_font.is_invalid() {
            let _ = DeleteObject(a.edit_font.into());
        }
        a.edit_font = make_font(a.g.scale, 13.0);
        SendMessageW(a.edit, WM_SETFONT, Some(WPARAM(a.edit_font.0 as usize)), Some(LPARAM(1)));
        SendMessageW(a.edit, EM_SETMARGINS, Some(WPARAM(3)), Some(LPARAM(0)));
        if !a.edit_brush.is_invalid() {
            let _ = DeleteObject(a.edit_brush.into());
        }
        a.edit_brush = CreateSolidBrush(COLORREF(a.pal.pill.colorref()));
        let _ = InvalidateRect(Some(a.edit), None, true);
        if let Some(p) = &a.prompt {
            SendMessageW(p.edit, WM_SETFONT, Some(WPARAM(a.edit_font.0 as usize)), Some(LPARAM(1)));
        }
    }
}

static mut LAST_EDIT: RECT = RECT { left: 0, top: 0, right: 0, bottom: 0 };

#[allow(static_mut_refs)]
pub fn place_edit(a: &App) {
    if a.edit.is_invalid() {
        return;
    }
    let s = a.g.scale;
    let lh = (19.0 * s).round();
    let r = a.edit_rect;
    let x = (r.x * s).round() as i32;
    let y = ((r.cy() * s) - lh / 2.0).round() as i32;
    let rc = RECT { left: x, top: y, right: x + (r.w * s).round() as i32, bottom: y + lh as i32 };
    unsafe {
        if rc != LAST_EDIT {
            LAST_EDIT = rc;
            let _ = SetWindowPos(a.edit, None, rc.left, rc.top, rc.right - rc.left, rc.bottom - rc.top, SWP_NOZORDER | SWP_NOACTIVATE);
        }
    }
}

pub fn show_edit(a: &App, on: bool) {
    show_edit_raw(a, on && a.tb.has("search") && !a.tb.edit);
}

pub fn show_edit_raw(a: &App, on: bool) {
    unsafe {
        let _ = ShowWindow(a.edit, if on { SW_SHOWNA } else { SW_HIDE });
        if !on && GetFocus() == a.edit {
            let _ = SetFocus(Some(a.hwnd));
        }
    }
}

pub fn focus_edit(a: &App) {
    unsafe {
        let _ = SetFocus(Some(a.edit));
        SendMessageW(a.edit, 0x00B1, Some(WPARAM(0)), Some(LPARAM(-1))); // EM_SETSEL
    }
}

pub fn set_edit_text(e: HWND, t: &str) {
    unsafe {
        let _ = SetWindowTextW(e, &HSTRING::from(t));
    }
}

pub fn edit_text(e: HWND) -> String {
    unsafe {
        let n = GetWindowTextLengthW(e);
        let mut b = vec![0u16; n as usize + 1];
        let k = GetWindowTextW(e, &mut b);
        String::from_utf16_lossy(&b[..k as usize])
    }
}

unsafe extern "system" fn edit_proc(h: HWND, msg: u32, wp: WPARAM, lp: LPARAM, _id: usize, _data: usize) -> LRESULT {
    if let Some(a) = app() {
        let is_prompt = a.prompt.as_ref().map(|p| p.edit == h).unwrap_or(false);
        match msg {
            WM_KEYDOWN => {
                let vk = wp.0 as u16;
                if vk == VK_ESCAPE.0 {
                    if is_prompt {
                        prompt_close(a);
                    } else if !edit_text(h).is_empty() {
                        set_edit_text(h, "");
                    } else {
                        let _ = SetFocus(Some(a.hwnd));
                    }
                    return LRESULT(0);
                }
                if vk == VK_RETURN.0 {
                    if is_prompt {
                        prompt_submit(a);
                    } else {
                        let _ = SetFocus(Some(a.hwnd));
                    }
                    return LRESULT(0);
                }
                if vk == VK_F5.0 && !is_prompt {
                    a.refresh();
                    return LRESULT(0);
                }
            }
            WM_CHAR => {
                let c = wp.0 as u32;
                if c == 13 || c == 27 {
                    return LRESULT(0);
                }
                // Ctrl+Backspace deletes the previous word instead of inserting a box character
                if c == 127 {
                    return LRESULT(0);
                }
            }
            WM_SETFOCUS => {
                a.theme_pop = false;
                a.menu = None;
                a.inval();
            }
            WM_KILLFOCUS => a.inval(),
            _ => {}
        }
    }
    DefSubclassProc(h, msg, wp, lp)
}

// ---------- prompt ----------
pub fn open_prompt(a: &mut App, title: &str, targets: Vec<String>) {
    unsafe {
        let Ok(e) = CreateWindowExW(WINDOW_EX_STYLE(0), w!("EDIT"), PCWSTR::null(), WS_CHILD | WS_VISIBLE | WINDOW_STYLE(ES_AUTOHSCROLL as u32), 0, 0, 10, 10, Some(a.hwnd), Some(HMENU(101 as *mut _)), None, None) else { return };
        let _ = SetWindowSubclass(e, Some(edit_proc), 2, 0);
        SendMessageW(e, WM_SETFONT, Some(WPARAM(a.edit_font.0 as usize)), Some(LPARAM(1)));
        SendMessageW(e, EM_SETMARGINS, Some(WPARAM(3)), Some(LPARAM(0)));
        let cue = crate::sys::wide("Album name");
        SendMessageW(e, EM_SETCUEBANNER, Some(WPARAM(1)), Some(LPARAM(cue.as_ptr() as isize)));
        if title == "Rename Album" {
            if let Some(old) = targets.first() {
                let _ = SetWindowTextW(e, &HSTRING::from(old.as_str()));
                SendMessageW(e, 0x00B1, Some(WPARAM(0)), Some(LPARAM(-1)));
            }
        }
        a.prompt = Some(Prompt { title: title.to_string(), targets, edit: e });
        let _ = SetFocus(Some(e));
    }
    // the search box is a child window: it would show un-dimmed above the scrim
    let _ = unsafe { ShowWindow(a.edit, SW_HIDE) };
    a.inval();
}

pub fn place_prompt_edit(a: &App, r: R) {
    let Some(p) = &a.prompt else { return };
    let s = a.g.scale;
    let lh = (19.0 * s).round();
    unsafe {
        let _ = SetWindowPos(p.edit, Some(HWND_TOP), (r.x * s).round() as i32, ((r.cy() * s) - lh / 2.0).round() as i32, (r.w * s).round() as i32, lh as i32, SWP_NOACTIVATE);
    }
}

pub fn prompt_submit(a: &mut App) {
    let Some(p) = a.prompt.take() else { return };
    let name = edit_text(p.edit);
    unsafe {
        let _ = DestroyWindow(p.edit);
        let _ = SetFocus(Some(a.hwnd));
    }
    let name = name.trim();
    if !name.is_empty() {
        if p.title == "Rename Album" {
            a.rename_album(p.targets.first().map(|s| s.as_str()).unwrap_or(""), name);
        } else {
            a.add_to_album(name, &p.targets);
        }
    }
    if a.lb.is_none() && a.editor.is_none() {
        show_edit(a, true);
    }
    a.inval();
}

pub fn prompt_close(a: &mut App) {
    if let Some(p) = a.prompt.take() {
        unsafe {
            let _ = DestroyWindow(p.edit);
            let _ = SetFocus(Some(a.hwnd));
        }
    }
    if a.lb.is_none() && a.editor.is_none() {
        show_edit(a, true);
    }
    a.inval();
}

// ---------- window procedure ----------
pub unsafe extern "system" fn wndproc(h: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    let Some(a) = app() else { return DefWindowProcW(h, msg, wp, lp) };
    if a.frames_log && !matches!(msg, WM_PAINT | WM_MOUSEMOVE | WM_NCHITTEST | WM_SETCURSOR | WM_NCMOUSEMOVE) {
        crate::perf::mark(&format!("msg 0x{:04X} wp={}", msg, wp.0));
    }
    match msg {
        WM_NCCALCSIZE if wp.0 != 0 => {
            let p = lp.0 as *mut NCCALCSIZE_PARAMS;
            let top = (*p).rgrc[0].top;
            let r = DefWindowProcW(h, msg, wp, lp);
            (*p).rgrc[0].top = top;
            if is_max(h) {
                let dpi = GetDpiForWindow(h);
                (*p).rgrc[0].top += GetSystemMetricsForDpi(SM_CYFRAME, dpi) + GetSystemMetricsForDpi(SM_CXPADDEDBORDER, dpi);
            }
            r
        }
        WM_NCHITTEST => {
            let d = DefWindowProcW(h, msg, wp, lp);
            if d.0 != HTCLIENT as isize {
                return d;
            }
            let mut pt = POINT { x: lo(lp.0), y: hi(lp.0) };
            let _ = ScreenToClient(h, &mut pt);
            let s = a.g.scale;
            if !is_max(h) && pt.y < (5.0 * s) as i32 {
                let cw = a.pw as i32;
                return LRESULT(if pt.x < (12.0 * s) as i32 {
                    HTTOPLEFT
                } else if pt.x > cw - (12.0 * s) as i32 {
                    HTTOPRIGHT
                } else {
                    HTTOP
                } as isize);
            }
            let (x, y) = (pt.x as f32 / s, pt.y as f32 / s);
            match a.hit_at(x, y) {
                Some(Hit::Drag) => LRESULT(HTCAPTION as isize),
                Some(Hit::Cap(1)) => LRESULT(HTMAXBUTTON as isize),
                _ => LRESULT(HTCLIENT as isize),
            }
        }
        WM_NCMOUSEMOVE => {
            let c = if wp.0 as u32 == HTMAXBUTTON { 1 } else { -1 };
            if c != a.cap_hover {
                a.cap_hover = c;
                if c == 1 {
                    let mut t = TRACKMOUSEEVENT { cbSize: std::mem::size_of::<TRACKMOUSEEVENT>() as u32, dwFlags: TME_LEAVE | TME_NONCLIENT, hwndTrack: h, dwHoverTime: 0 };
                    let _ = TrackMouseEvent(&mut t);
                }
                a.kick();
            }
            DefWindowProcW(h, msg, wp, lp)
        }
        WM_NCMOUSELEAVE => {
            if a.cap_hover != -1 {
                a.cap_hover = -1;
                a.kick();
            }
            LRESULT(0)
        }
        // right-click on the toolbar's empty space: Customize Toolbar menu (the title strip keeps the system menu)
        WM_NCRBUTTONUP if wp.0 as u32 == HTCAPTION as u32 => {
            let mut pt = POINT { x: lo(lp.0), y: hi(lp.0) };
            let _ = ScreenToClient(h, &mut pt);
            let s = a.g.scale;
            let (x, y) = (pt.x as f32 / s, pt.y as f32 / s);
            if y > TITLE_H && y < TB_H && a.editor.is_none() && a.lb.is_none() {
                a.rbutton_up(x, y);
                LRESULT(0)
            } else {
                DefWindowProcW(h, msg, wp, lp)
            }
        }
        WM_NCLBUTTONDOWN if wp.0 as u32 == HTMAXBUTTON => LRESULT(0),
        WM_NCLBUTTONUP if wp.0 as u32 == HTMAXBUTTON => {
            toggle_max(h);
            LRESULT(0)
        }
        WM_GETMINMAXINFO => {
            let mi = lp.0 as *mut MINMAXINFO;
            let s = GetDpiForWindow(h) as f32 / 96.0;
            (*mi).ptMinTrackSize = POINT { x: (760.0 * s) as i32, y: (520.0 * s) as i32 };
            LRESULT(0)
        }
        WM_ERASEBKGND => LRESULT(1),
        WM_PAINT => {
            let mut ps = PAINTSTRUCT::default();
            let dc = BeginPaint(h, &mut ps);
            if a.rt_pending {
                // the renderer is still starting: paint the window's skeleton with GDI so it appears at once
                let s = a.g.scale;
                let fill = |r: RECT, c: crate::gfx::C| {
                    let b = CreateSolidBrush(COLORREF(c.colorref()));
                    FillRect(dc, &r, b);
                    let _ = DeleteObject(b.into());
                };
                let (cw, ch) = (a.pw as i32, a.ph as i32);
                let tb = (TB_H * s) as i32;
                fill(RECT { left: 0, top: 0, right: cw, bottom: tb }, a.pal.toolbar);
                let sw = if a.s.sidebar && a.lb.is_none() { (SIDE_W * s) as i32 } else { 0 };
                fill(RECT { left: 0, top: tb, right: sw, bottom: ch }, a.pal.side);
                fill(RECT { left: sw, top: tb, right: cw, bottom: ch }, if a.lb.is_some() { a.pal.lb } else { a.pal.bg });
                crate::perf::mark("skeleton painted (window visible)");
            } else {
                a.paint();
            }
            let _ = EndPaint(h, &ps);
            LRESULT(0)
        }
        WM_SIZE => {
            let (cw, ch) = ((lp.0 & 0xFFFF) as u32, ((lp.0 >> 16) & 0xFFFF) as u32);
            if wp.0 as u32 == SIZE_MINIMIZED {
                trim_soon(a);
            } else if cw > 0 && ch > 0 {
                a.client_size(cw, ch);
                a.inval();
            }
            LRESULT(0)
        }
        WM_DPICHANGED => {
            let dpi = (wp.0 >> 16) & 0xFFFF;
            a.g.set_scale(dpi as f32 / 96.0);
            style_edit(a);
            let r = &*(lp.0 as *const RECT);
            let _ = SetWindowPos(h, None, r.left, r.top, r.right - r.left, r.bottom - r.top, SWP_NOZORDER | SWP_NOACTIVATE);
            a.layout_dirty = true;
            a.thumbs.retain(|_, _| true);
            a.inval();
            LRESULT(0)
        }
        WM_MOUSEMOVE => {
            let s = a.g.scale;
            a.mouse_move(lo(lp.0) as f32 / s, hi(lp.0) as f32 / s);
            LRESULT(0)
        }
        0x02A3 => {
            // WM_MOUSELEAVE
            a.mouse_leave();
            LRESULT(0)
        }
        WM_LBUTTONDOWN | WM_LBUTTONDBLCLK => {
            if GetFocus() != h && a.prompt.is_none() {
                let _ = SetFocus(Some(h));
            }
            let s = a.g.scale;
            a.lbutton_down(lo(lp.0) as f32 / s, hi(lp.0) as f32 / s, msg == WM_LBUTTONDBLCLK);
            LRESULT(0)
        }
        WM_LBUTTONUP => {
            let s = a.g.scale;
            a.lbutton_up(lo(lp.0) as f32 / s, hi(lp.0) as f32 / s);
            LRESULT(0)
        }
        WM_RBUTTONUP => {
            let s = a.g.scale;
            a.rbutton_up(lo(lp.0) as f32 / s, hi(lp.0) as f32 / s);
            LRESULT(0)
        }
        WM_MOUSEWHEEL => {
            let mut pt = POINT { x: lo(lp.0), y: hi(lp.0) };
            let _ = ScreenToClient(h, &mut pt);
            let s = a.g.scale;
            let delta = ((wp.0 >> 16) & 0xFFFF) as i16 as f32;
            a.wheel(delta, pt.x as f32 / s, pt.y as f32 / s);
            LRESULT(0)
        }
        WM_KEYDOWN => {
            if a.key(wp.0 as u16) {
                LRESULT(0)
            } else {
                DefWindowProcW(h, msg, wp, lp)
            }
        }
        // Alt+Left / Alt+Right: back and forward
        WM_SYSKEYDOWN if (wp.0 as u16 == VK_LEFT.0 || wp.0 as u16 == VK_RIGHT.0) && a.editor.is_none() && a.lb.is_none() && a.prompt.is_none() && !a.settings_open && !a.whatsnew && !a.about && a.tour.is_none() && !a.tb.edit => {
            if wp.0 as u16 == VK_LEFT.0 {
                a.nav_back_step();
            } else {
                a.nav_forward_step();
            }
            LRESULT(0)
        }
        // mouse back / forward buttons
        0x020C => {
            // WM_XBUTTONUP
            if a.editor.is_none() && a.lb.is_none() && a.prompt.is_none() && !a.settings_open && !a.whatsnew && !a.about && a.tour.is_none() && !a.tb.edit {
                match (wp.0 >> 16) & 0xFFFF {
                    1 => a.nav_back_step(),
                    2 => a.nav_forward_step(),
                    _ => {}
                }
            } else if (wp.0 >> 16) & 0xFFFF == 1 && a.lb.is_some() {
                a.close_viewer();
            }
            LRESULT(1)
        }
        WM_KEYUP => {
            if a.editor.is_some() {
                crate::editor::key_up(a, wp.0 as u16);
            }
            DefWindowProcW(h, msg, wp, lp)
        }
        crate::editor::WM_APP_SAVED => {
            let r = *Box::from_raw(lp.0 as *mut Option<String>);
            crate::editor::on_saved(a, r);
            LRESULT(0)
        }
        WM_TIMER => {
            match wp.0 {
                TIMER_ANIM => a.inval(),
                TIMER_SLIDE => a.on_timer_slide(),
                TIMER_SAVE => {
                    let _ = KillTimer(Some(h), TIMER_SAVE);
                    a.s.save();
                }
                TIMER_TRIM => {
                    let _ = KillTimer(Some(h), TIMER_TRIM);
                    // only when nothing is loading and no button is held
                    if a.thumb_wanted == 0 && a.press.is_none() && a.editor.is_none() {
                        a.idle_trim();
                    } else {
                        trim_soon(a);
                    }
                }
                TIMER_PERF => crate::perf::tick(a),
                TIMER_TIP => {
                    let _ = KillTimer(Some(h), TIMER_TIP);
                    a.inval();
                }
                _ => {}
            }
            LRESULT(0)
        }
        WM_COMMAND => {
            let code = ((wp.0 >> 16) & 0xFFFF) as u32;
            if code == EN_CHANGE && HWND(lp.0 as *mut _) == a.edit {
                let t = edit_text(a.edit);
                a.search_changed(t);
            }
            LRESULT(0)
        }
        WM_CTLCOLOREDIT => {
            let dc = HDC(wp.0 as *mut _);
            let _ = SetTextColor(dc, COLORREF(a.pal.text.colorref()));
            let is_prompt = a.prompt.as_ref().map(|p| p.edit.0 as isize == lp.0).unwrap_or(false);
            if is_prompt {
                let _ = SetBkColor(dc, COLORREF(a.pal.field.colorref()));
                static mut PB: HBRUSH = HBRUSH(std::ptr::null_mut());
                static mut PBC: u32 = u32::MAX;
                let c = a.pal.field.colorref();
                #[allow(static_mut_refs)]
                if PBC != c {
                    if !PB.is_invalid() {
                        let _ = DeleteObject(PB.into());
                    }
                    PB = CreateSolidBrush(COLORREF(c));
                    PBC = c;
                }
                #[allow(static_mut_refs)]
                return LRESULT(PB.0 as isize);
            }
            let _ = SetBkColor(dc, COLORREF(a.pal.pill.colorref()));
            LRESULT(a.edit_brush.0 as isize)
        }
        WM_SETTINGCHANGE => {
            if lp.0 != 0 {
                let s = PCWSTR(lp.0 as *const u16).to_string().unwrap_or_default();
                if s == "ImmersiveColorSet" && a.s.theme == "system" {
                    a.apply_theme();
                }
            }
            DefWindowProcW(h, msg, wp, lp)
        }
        WM_COPYDATA => {
            let cd = &*(lp.0 as *const COPYDATASTRUCT);
            if cd.dwData == COPY_OPEN {
                let n = cd.cbData as usize / 2;
                let s = String::from_utf16_lossy(std::slice::from_raw_parts(cd.lpData as *const u16, n));
                let s = s.trim_end_matches('\0').to_string();
                // handle after returning so the sender isn't blocked
                let b = Box::into_raw(Box::new(s));
                let _ = PostMessageW(Some(h), WM_APP_LATE + 1, WPARAM(0), LPARAM(b as isize));
            }
            LRESULT(1)
        }
        m if m == WM_APP_LATE + 1 => {
            let s = *Box::from_raw(lp.0 as *mut String);
            bring_to_front(h);
            if let Some(e) = &a.editor {
                let _ = e;
            } else {
                a.on_external_open(&s);
            }
            LRESULT(0)
        }
        WM_APP_LATE => {
            // the viewer was opened from a file: load the library behind it now
            a.load_index();
            a.rescan();
            a.inval();
            LRESULT(0)
        }
        crate::thumbs::WM_APP_DONE => {
            let d = *Box::from_raw(lp.0 as *mut crate::thumbs::Done);
            a.on_done(d);
            LRESULT(0)
        }
        WM_APP_SCAN => {
            let v = *Box::from_raw(lp.0 as *mut Vec<crate::store::Found>);
            a.on_scan(v);
            LRESULT(0)
        }
        WM_ACTIVATE => {
            a.inval();
            DefWindowProcW(h, msg, wp, lp)
        }
        WM_CLOSE => {
            if a.editor.is_some() && !crate::editor::can_close(a) {
                return LRESULT(0);
            }
            a.save_bounds();
            let _ = DestroyWindow(h);
            LRESULT(0)
        }
        WM_DESTROY => {
            PostQuitMessage(0);
            LRESULT(0)
        }
        _ => DefWindowProcW(h, msg, wp, lp),
    }
}

#[allow(dead_code)]
fn _unused(_: BOOL, _: Instant) {}
