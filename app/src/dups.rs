// Duplicate finder. Runs only when the Duplicates view is opened, on a low-priority background thread:
// group by exact size, then compare a fingerprint of the first and last 64 KB, then confirm the
// survivors with a hash of the whole file. Nothing is ever deleted here; the view only shows groups.
use std::collections::HashMap;
use std::io::Read;
use std::sync::{Arc, Mutex};

#[derive(Default)]
pub struct State {
    pub running: bool,
    /// groups of identical files (paths), largest waste first; None until the first run finishes
    pub groups: Option<Vec<Vec<String>>>,
    /// photo count the last run saw, to know when to look again
    pub seen: usize,
    /// progress of the running scan (files checked, files to check)
    pub done: usize,
    pub total: usize,
    /// 1 = reading file starts, 2 = comparing whole files
    pub phase: u8,
}

pub type Shared = Arc<Mutex<State>>;

fn fnv(h: &mut u64, b: &[u8]) {
    for &x in b {
        *h ^= x as u64;
        *h = h.wrapping_mul(0x100000001b3);
    }
}

/// One open per file: its identity (volume serial, file index; the same file seen through a subst drive or
/// junction is one file) and a hash of its first 16 KB (one short read: cheap even on a hard disk).
fn sample(path: &str, _size: u64) -> Option<((u32, u64), u64)> {
    const N: usize = 16 * 1024;
    // never read online-only (OneDrive) files: that would download them
    use std::os::windows::fs::MetadataExt;
    if std::fs::metadata(path).ok()?.file_attributes() & (0x0040_0000 | 0x0000_1000 | 0x0004_0000) != 0 {
        return None;
    }
    let mut f = std::fs::File::open(path).ok()?;
    let id = {
        use std::os::windows::io::AsRawHandle;
        use windows::Win32::Storage::FileSystem::{GetFileInformationByHandle, BY_HANDLE_FILE_INFORMATION};
        let mut i = BY_HANDLE_FILE_INFORMATION::default();
        unsafe { GetFileInformationByHandle(windows::Win32::Foundation::HANDLE(f.as_raw_handle()), &mut i) }.ok()?;
        (i.dwVolumeSerialNumber, ((i.nFileIndexHigh as u64) << 32) | i.nFileIndexLow as u64)
    };
    let mut h = 0xcbf29ce484222325u64;
    let mut buf = vec![0u8; N];
    let n = f.read(&mut buf).ok()?;
    fnv(&mut h, &buf[..n]);
    Some((id, h))
}

fn full_hash(path: &str) -> Option<u64> {
    let mut f = std::fs::File::open(path).ok()?;
    let mut h = 0xcbf29ce484222325u64;
    let mut buf = vec![0u8; 256 * 1024];
    loop {
        let n = f.read(&mut buf).ok()?;
        if n == 0 {
            break;
        }
        fnv(&mut h, &buf[..n]);
    }
    Some(h)
}

/// Only read files on ordinary local file systems: a cloud drive (Google Drive, etc.) would download them.
fn local_fs(path: &str, cache: &mut HashMap<String, bool>) -> bool {
    let root: String = path.chars().take(3).collect::<String>().to_uppercase();
    if !(root.len() == 3 && root.ends_with(":\\")) {
        return false; // network paths
    }
    *cache.entry(root.clone()).or_insert_with(|| {
        use windows::core::HSTRING;
        use windows::Win32::Storage::FileSystem::{GetDriveTypeW, GetVolumeInformationW};
        let hr = HSTRING::from(root.as_str());
        let t = unsafe { GetDriveTypeW(&hr) };
        if !(t == 2 || t == 3) {
            return false;
        }
        let mut fs = [0u16; 32];
        let mut label = [0u16; 64];
        if unsafe { GetVolumeInformationW(&hr, Some(&mut label), None, None, None, Some(&mut fs)) }.is_err() {
            return false;
        }
        // Google Drive for desktop shows up as a fixed FAT32 drive; its files stream from the cloud
        let label = String::from_utf16_lossy(&label[..label.iter().position(|c| *c == 0).unwrap_or(0)]).to_lowercase();
        if label.contains("google drive") || label.contains("onedrive") || label.contains("dropbox") {
            return false;
        }
        let fs = String::from_utf16_lossy(&fs[..fs.iter().position(|c| *c == 0).unwrap_or(0)]).to_uppercase();
        matches!(fs.as_str(), "NTFS" | "REFS" | "EXFAT" | "FAT32" | "FAT")
    })
}

type Sample = (i64, (u32, u64), u64); // mtime it was taken at, file identity, head hash

fn cache_file() -> std::path::PathBuf {
    crate::store::cache_dir().join("dups.tsv")
}

fn load_cache() -> HashMap<String, Sample> {
    let mut m = HashMap::new();
    let Ok(t) = std::fs::read_to_string(cache_file()) else { return m };
    for line in t.lines() {
        let v: Vec<&str> = line.splitn(5, '\t').collect();
        if v.len() == 5 {
            if let (Ok(mt), Ok(vs), Ok(ix), Ok(h)) = (v[0].parse(), v[1].parse(), v[2].parse(), v[3].parse()) {
                m.insert(v[4].to_string(), (mt, (vs, ix), h));
            }
        }
    }
    m
}

fn save_cache(m: &HashMap<String, Sample>) {
    let mut o = String::with_capacity(m.len() * 80);
    for (p, (mt, (vs, ix), h)) in m {
        o.push_str(&format!("{}\t{}\t{}\t{}\t{}\n", mt, vs, ix, h, p));
    }
    let _ = std::fs::create_dir_all(crate::store::cache_dir());
    let _ = std::fs::write(cache_file(), o);
}

type Full = (i64, u64, u64); // mtime, size, hash of the whole file

fn full_cache_file() -> std::path::PathBuf {
    crate::store::cache_dir().join("dups-full.tsv")
}

fn load_full() -> HashMap<String, Full> {
    let mut m = HashMap::new();
    let Ok(t) = std::fs::read_to_string(full_cache_file()) else { return m };
    for line in t.lines() {
        let v: Vec<&str> = line.splitn(4, '\t').collect();
        if v.len() == 4 {
            if let (Ok(mt), Ok(s), Ok(h)) = (v[0].parse(), v[1].parse(), v[2].parse()) {
                m.insert(v[3].to_string(), (mt, s, h));
            }
        }
    }
    m
}

fn save_full(m: &HashMap<String, Full>) {
    let mut o = String::with_capacity(m.len() * 70);
    for (p, (mt, s, h)) in m {
        o.push_str(&format!("{}\t{}\t{}\t{}\n", mt, s, h, p));
    }
    let _ = std::fs::create_dir_all(crate::store::cache_dir());
    let _ = std::fs::write(full_cache_file(), o);
}

/// Publish the sets confirmed so far (every group here is verified identical), largest saving first.
fn publish(st: &Shared, by_hash: &HashMap<(u64, u64), Vec<String>>, meta: &HashMap<String, (i64, u64)>) {
    let mut groups: Vec<Vec<String>> = by_hash.values().filter(|g| g.len() > 1).cloned().collect();
    for g in groups.iter_mut() {
        g.sort_by_cached_key(|p| p.to_lowercase());
    }
    groups.sort_by_cached_key(|g| std::cmp::Reverse(meta.get(&g[0]).map(|m| m.1 * (g.len() as u64 - 1)).unwrap_or(0)));
    st.lock().unwrap().groups = Some(groups);
    READY.store(true, std::sync::atomic::Ordering::Relaxed);
}

/// Start a run over (path, size, mtime) entries. `ping` is called on the worker now and then (progress)
/// and at the end. Both the head samples and the whole-file hashes are cached by path, size and mtime, so
/// only the first run reads every candidate.
pub fn start(st: &Shared, files: Vec<(String, u64, i64)>, seen: usize, ping: impl Fn() + Send + 'static) {
    {
        let mut g = st.lock().unwrap();
        if g.running {
            return;
        }
        g.running = true;
        g.done = 0;
        g.total = 0;
        g.phase = 1;
    }
    let st = st.clone();
    std::thread::spawn(move || {
        unsafe {
            // low CPU priority, but normal disk priority: background I/O mode makes a big scan crawl
            use windows::Win32::System::Threading::*;
            let _ = SetThreadPriority(GetCurrentThread(), THREAD_PRIORITY_LOWEST);
        }
        // identical files have the same size
        let mut by_size: HashMap<u64, Vec<(String, i64)>> = HashMap::new();
        for (p, s, mt) in files {
            if s >= 2048 {
                by_size.entry(s).or_default().push((p, mt));
            }
        }
        let mut fs_cache = HashMap::new();
        let mut cands: Vec<(String, i64, u64)> = Vec::new();
        for (s, v) in by_size {
            let v: Vec<(String, i64)> = v.into_iter().filter(|(p, _)| local_fs(p, &mut fs_cache)).collect();
            if v.len() > 1 {
                cands.extend(v.into_iter().map(|(p, mt)| (p, mt, s)));
            }
        }
        // read in folder order, so a hard disk is not seeking back and forth
        cands.sort_by(|a, b| a.0.cmp(&b.0));
        let total = cands.len();
        st.lock().unwrap().total = total;
        crate::perf::mark(&format!("dups: {} files share a size with another", total));
        // stage 1: identity + head hash (cached)
        let old = load_cache();
        let mut cache: HashMap<String, Sample> = HashMap::with_capacity(total);
        let mut meta: HashMap<String, (i64, u64)> = HashMap::with_capacity(total);
        let mut keyed: HashMap<(u64, u64), Vec<(String, (u32, u64))>> = HashMap::new();
        for (n, (p, mt, s)) in cands.into_iter().enumerate() {
            if n % 250 == 0 {
                st.lock().unwrap().done = n;
                ping();
            }
            let smp = match old.get(&p) {
                Some(c) if c.0 == mt => Some((c.1, c.2)),
                _ => sample(&p, s),
            };
            if let Some((id, h)) = smp {
                cache.insert(p.clone(), (mt, id, h));
                meta.insert(p.clone(), (mt, s));
                keyed.entry((s, h)).or_default().push((p, id));
            }
        }
        save_cache(&cache);
        // the same physical file seen through two paths (a subst drive, a junction) counts once
        let stage1: Vec<Vec<String>> = keyed
            .into_values()
            .map(|v| {
                let mut ids = std::collections::HashSet::new();
                v.into_iter().filter(|(_, id)| ids.insert(*id)).map(|(p, _)| p).collect::<Vec<_>>()
            })
            .filter(|g| g.len() > 1)
            .collect();
        crate::perf::mark(&format!("dups: {} groups after samples", stage1.len()));
        // stage 2: confirm with the whole file, in folder order (cached)
        let mut flat: Vec<String> = stage1.into_iter().flatten().collect();
        flat.sort();
        {
            let mut g = st.lock().unwrap();
            g.phase = 2;
            g.done = 0;
            g.total = flat.len();
        }
        ping();
        let oldf = load_full();
        let mut newf: HashMap<String, Full> = HashMap::with_capacity(flat.len());
        let mut by_hash: HashMap<(u64, u64), Vec<String>> = HashMap::new();
        for (n, p) in flat.into_iter().enumerate() {
            if n % 50 == 0 {
                st.lock().unwrap().done = n;
                // show what is confirmed so far, and keep the hashes so a stopped run is not wasted
                if n % 200 == 0 {
                    publish(&st, &by_hash, &meta);
                }
                if n % 1000 == 0 && n > 0 {
                    save_full(&newf);
                }
                ping();
            }
            let Some(&(mt, s)) = meta.get(&p) else { continue };
            let h = match oldf.get(&p) {
                Some(c) if c.0 == mt && c.1 == s => Some(c.2),
                _ => full_hash(&p),
            };
            if let Some(h) = h {
                newf.insert(p.clone(), (mt, s, h));
                by_hash.entry((s, h)).or_default().push(p);
            }
        }
        save_full(&newf);
        let mut groups: Vec<Vec<String>> = by_hash.into_values().filter(|g| g.len() > 1).collect();
        crate::perf::mark(&format!("dups: {} groups confirmed", groups.len()));
        for g in groups.iter_mut() {
            g.sort_by_cached_key(|p| p.to_lowercase());
        }
        // biggest space saving first
        let size_of = |g: &Vec<String>| meta.get(&g[0]).map(|m| m.1 * (g.len() as u64 - 1)).unwrap_or(0);
        groups.sort_by_cached_key(|g| std::cmp::Reverse(size_of(g)));
        {
            let mut g = st.lock().unwrap();
            g.groups = Some(groups);
            g.running = false;
            g.seen = seen;
        }
        READY.store(true, std::sync::atomic::Ordering::Relaxed);
        ping();
    });
}

// ---------- clean-up: move the extra copies to the Recycle Bin ----------

#[derive(Default)]
pub struct CleanRun {
    pub running: bool,
    pub finished: bool,
    pub done: usize,
    pub total: usize,
    pub moved: Vec<String>,
    pub skipped_cloud: usize,
    pub skipped_other: usize,
    pub failed: usize,
    pub stopped: bool, // Windows asked about permanent deletion and the batch was stopped
}

pub type CleanShared = Arc<Mutex<CleanRun>>;

/// Move the files to the Recycle Bin on a worker thread. Only local fixed disks, files under 1 GB and files that
/// are really on this PC (never online-only cloud placeholders) are touched; anything else is skipped and counted.
pub fn run_cleanup(st: &CleanShared, paths: Vec<String>, ping: impl Fn() + Send + 'static) {
    {
        let mut g = st.lock().unwrap();
        if g.running {
            return;
        }
        *g = CleanRun { running: true, total: paths.len(), ..Default::default() };
    }
    let st = st.clone();
    std::thread::spawn(move || {
        unsafe {
            use windows::Win32::System::Com::{CoInitializeEx, COINIT_APARTMENTTHREADED};
            let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
        }
        use std::os::windows::fs::MetadataExt;
        let mut fs_cache = HashMap::new();
        let mut ok: Vec<String> = Vec::new();
        for p in paths {
            let Ok(md) = std::fs::metadata(&p) else {
                st.lock().unwrap().skipped_other += 1;
                continue;
            };
            let a = md.file_attributes();
            if a & (0x0040_0000 | 0x0000_1000 | 0x0004_0000) != 0 {
                st.lock().unwrap().skipped_cloud += 1;
            } else if md.len() > 1 << 30 || !local_fs(&p, &mut fs_cache) || !is_fixed_disk(&p) {
                st.lock().unwrap().skipped_other += 1;
            } else {
                ok.push(p);
            }
        }
        let mut aborted = false;
        for batch in ok.chunks(40) {
            if aborted {
                break;
            }
            let (done, ab) = crate::sys::recycle_many(batch);
            let mut g = st.lock().unwrap();
            g.failed += batch.len() - done.len();
            g.done += batch.len();
            g.moved.extend(done);
            if ab {
                g.stopped = true;
                aborted = true;
            }
            drop(g);
            ping();
        }
        {
            let mut g = st.lock().unwrap();
            g.running = false;
            g.finished = true;
        }
        ping();
    });
}

fn is_fixed_disk(path: &str) -> bool {
    use windows::core::HSTRING;
    use windows::Win32::Storage::FileSystem::GetDriveTypeW;
    let root: String = path.chars().take(3).collect();
    root.len() == 3 && unsafe { GetDriveTypeW(&HSTRING::from(root.as_str())) } == 3
}

/// Set by the worker when a run finishes; the UI thread rebuilds the view on its next paint.
pub static READY: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
