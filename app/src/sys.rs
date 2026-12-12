// Small OS helpers: recycle bin, clipboard, share sheet, folder picker, Explorer, theme.
use windows::core::{w, Interface, HSTRING, PCWSTR};
use windows::ApplicationModel::DataTransfer::{DataRequestedEventArgs, DataTransferManager};
use windows::Foundation::TypedEventHandler;
use windows::Storage::{IStorageItem, StorageFile};
use windows::Win32::Foundation::{HANDLE, HGLOBAL, HWND};
use windows::Win32::System::Com::{CoCreateInstance, CoTaskMemFree, CLSCTX_INPROC_SERVER};
use windows::Win32::System::DataExchange::{CloseClipboard, EmptyClipboard, OpenClipboard, SetClipboardData};
use windows::Win32::System::Memory::{GlobalAlloc, GlobalLock, GlobalUnlock, GMEM_MOVEABLE};
use windows::Win32::System::Registry::{RegGetValueW, HKEY_CURRENT_USER, RRF_RT_REG_DWORD};
use windows::Win32::UI::Shell::{FileOpenDialog, IDataTransferManagerInterop, IFileOpenDialog, SHFileOperationW, ShellExecuteW, FOS_FORCEFILESYSTEM, FOS_PICKFOLDERS, SHFILEOPSTRUCTW, SIGDN_FILESYSPATH};
use windows::Win32::UI::WindowsAndMessaging::SW_SHOWNORMAL;

pub fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(std::iter::once(0)).collect()
}

/// Move to the Recycle Bin with every dialog suppressed. True on success.
pub fn recycle(path: &str) -> bool {
    let mut from: Vec<u16> = path.encode_utf16().collect();
    from.push(0);
    from.push(0);
    // FO_DELETE with ALLOWUNDO (Recycle Bin), NOCONFIRMATION, SILENT, and WANTNUKEWARNING: if the
    // Recycle Bin cannot take the file (network drive, file too big), Windows asks instead of deleting it for good.
    let mut op = SHFILEOPSTRUCTW { wFunc: 3, pFrom: PCWSTR(from.as_ptr()), fFlags: (0x4 | 0x10 | 0x40 | 0x4000) as u16, ..Default::default() };
    let rc = unsafe { SHFileOperationW(&mut op) };
    rc == 0 && !std::path::Path::new(path).exists()
}

pub fn reveal(path: &str) {
    let args = HSTRING::from(format!("/select,\"{}\"", path));
    unsafe {
        ShellExecuteW(None, w!("open"), w!("explorer.exe"), &args, PCWSTR::null(), SW_SHOWNORMAL);
    }
}

pub fn open_url(u: &str) {
    unsafe {
        ShellExecuteW(None, w!("open"), &HSTRING::from(u), PCWSTR::null(), PCWSTR::null(), SW_SHOWNORMAL);
    }
}

fn set_clip(fmt: u32, bytes: &[u8]) -> bool {
    unsafe {
        let Ok(h) = GlobalAlloc(GMEM_MOVEABLE, bytes.len()) else { return false };
        let p = GlobalLock(h);
        if p.is_null() {
            return false;
        }
        std::ptr::copy_nonoverlapping(bytes.as_ptr(), p as *mut u8, bytes.len());
        let _ = GlobalUnlock(h);
        if OpenClipboard(None).is_err() {
            return false;
        }
        let _ = EmptyClipboard();
        let ok = SetClipboardData(fmt, Some(HANDLE(h.0))).is_ok();
        let _ = CloseClipboard();
        ok
    }
}
#[allow(dead_code)]
fn _hg(_: HGLOBAL) {}

pub fn copy_text(s: &str) -> bool {
    let w = wide(s);
    let b: Vec<u8> = w.iter().flat_map(|c| c.to_le_bytes()).collect();
    set_clip(13, &b) // CF_UNICODETEXT
}

/// CF_HDROP with the given files (works as "copy files" for Explorer and most apps).
pub fn copy_files(paths: &[String]) -> bool {
    let mut b: Vec<u8> = Vec::new();
    // DROPFILES { pFiles: u32, pt: POINT, fNC: BOOL, fWide: BOOL }
    b.extend_from_slice(&20u32.to_le_bytes());
    b.extend_from_slice(&[0u8; 12]);
    b.extend_from_slice(&1u32.to_le_bytes());
    for p in paths {
        for c in p.encode_utf16().chain(std::iter::once(0)) {
            b.extend_from_slice(&c.to_le_bytes());
        }
    }
    b.extend_from_slice(&[0, 0]);
    set_clip(15, &b) // CF_HDROP
}

/// Copy a premultiplied BGRA image as CF_DIB (alpha flattened to opaque).
pub fn copy_image(w: u32, h: u32, px: &[u8]) -> bool {
    let mut b: Vec<u8> = Vec::with_capacity(40 + px.len());
    b.extend_from_slice(&40u32.to_le_bytes());
    b.extend_from_slice(&(w as i32).to_le_bytes());
    b.extend_from_slice(&(-(h as i32)).to_le_bytes());
    b.extend_from_slice(&1u16.to_le_bytes());
    b.extend_from_slice(&32u16.to_le_bytes());
    b.extend_from_slice(&[0u8; 24]);
    for c in px.chunks_exact(4) {
        b.extend_from_slice(&[c[0], c[1], c[2], 255]);
    }
    set_clip(8, &b) // CF_DIB
}

pub fn pick_folder(hwnd: HWND) -> Option<String> {
    unsafe {
        let d: IFileOpenDialog = CoCreateInstance(&FileOpenDialog, None, CLSCTX_INPROC_SERVER).ok()?;
        let o = d.GetOptions().ok()?;
        d.SetOptions(o | FOS_PICKFOLDERS | FOS_FORCEFILESYSTEM).ok()?;
        let _ = d.SetTitle(w!("Add Folder"));
        d.Show(Some(hwnd)).ok()?;
        let it = d.GetResult().ok()?;
        let p = it.GetDisplayName(SIGDN_FILESYSPATH).ok()?;
        let s = p.to_string().ok();
        CoTaskMemFree(Some(p.0 as *const _));
        s
    }
}

pub fn system_light() -> bool {
    let mut v: u32 = 1;
    let mut n = 4u32;
    unsafe {
        let _ = RegGetValueW(HKEY_CURRENT_USER, w!("Software\\Microsoft\\Windows\\CurrentVersion\\Themes\\Personalize"), w!("AppsUseLightTheme"), RRF_RT_REG_DWORD, None, Some(&mut v as *mut _ as *mut _), Some(&mut n));
    }
    v != 0
}

// ---------- share sheet ----------
static mut SHARE_TOKEN: i64 = 0;

/// Open the Windows share sheet for these files. Falls back to copying them to the clipboard.
/// Returns a short message for a toast when the fallback was used.
pub fn share(hwnd: HWND, paths: Vec<String>) -> Option<&'static str> {
    let r: windows::core::Result<()> = (|| unsafe {
        let interop = windows::core::factory::<DataTransferManager, IDataTransferManagerInterop>()?;
        let dtm: DataTransferManager = interop.GetForWindow(hwnd)?;
        #[allow(static_mut_refs)]
        if SHARE_TOKEN != 0 {
            let _ = dtm.RemoveDataRequested(SHARE_TOKEN);
        }
        let ps = paths.clone();
        let tok = dtm.DataRequested(&TypedEventHandler::<DataTransferManager, DataRequestedEventArgs>::new(move |_, a| {
            let Some(a) = a.as_ref() else { return Ok(()) };
            let req = a.Request()?;
            let def = req.GetDeferral()?;
            let data = req.Data()?;
            let title = if ps.len() == 1 { std::path::Path::new(&ps[0]).file_name().and_then(|n| n.to_str()).unwrap_or("Photo").to_string() } else { format!("{} photos", ps.len()) };
            data.Properties()?.SetTitle(&HSTRING::from(title))?;
            let mut items: Vec<Option<IStorageItem>> = Vec::new();
            for p in &ps {
                if let Ok(op) = StorageFile::GetFileFromPathAsync(&HSTRING::from(p.as_str())) {
                    if let Ok(f) = op.join() {
                        items.push(f.cast::<IStorageItem>().ok());
                    }
                }
            }
            if items.is_empty() {
                req.FailWithDisplayText(&HSTRING::from("Couldn't share this photo"))?;
            } else {
                let it: windows_collections::IIterable<IStorageItem> = items.into();
                data.SetStorageItemsReadOnly(&it)?;
            }
            def.Complete()?;
            Ok(())
        }))?;
        SHARE_TOKEN = tok;
        interop.ShowShareUIForWindow(hwnd)?;
        Ok(())
    })();
    if r.is_err() {
        if copy_files(&paths) {
            return Some("Share isn't available, so the photos were copied. Paste them into any app.");
        }
        if let Some(p) = paths.first() {
            reveal(p);
        }
        return Some("Share isn't available, showing in Explorer");
    }
    None
}

/// Windows accent colour (HKCU\Software\Microsoft\Windows\DWM\AccentColor, 0xAABBGGRR) as 0xRRGGBB.
pub fn windows_accent() -> u32 {
    let mut v: u32 = 0;
    let mut n = 4u32;
    let ok = unsafe { RegGetValueW(HKEY_CURRENT_USER, w!("Software\\Microsoft\\Windows\\DWM"), w!("AccentColor"), RRF_RT_REG_DWORD, None, Some(&mut v as *mut _ as *mut _), Some(&mut n)) };
    if ok.is_err() || v == 0 {
        return 0x0A78F5;
    }
    ((v & 0xFF) << 16) | (v & 0xFF00) | ((v >> 16) & 0xFF)
}

/// Move several files to the Recycle Bin in one shell call. Returns the paths that are gone, and whether
/// Windows aborted the batch (it asks first when a file would be deleted for good instead of recycled).
pub fn recycle_many(paths: &[String]) -> (Vec<String>, bool) {
    let mut from: Vec<u16> = Vec::new();
    for p in paths {
        from.extend(p.encode_utf16());
        from.push(0);
    }
    from.push(0);
    let mut op = SHFILEOPSTRUCTW { wFunc: 3, pFrom: PCWSTR(from.as_ptr()), fFlags: (0x4 | 0x10 | 0x40 | 0x4000) as u16, ..Default::default() };
    let _ = unsafe { SHFileOperationW(&mut op) };
    let aborted = op.fAnyOperationsAborted.as_bool();
    (paths.iter().filter(|p| !std::path::Path::new(p).exists()).cloned().collect(), aborted)
}
