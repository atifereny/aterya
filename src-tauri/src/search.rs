//! Quick search from the top bar: apps (the Start menu's list) and every file and folder name on the fixed drives.
//! The names are kept in memory (scanned in the background, no administrator rights needed), so a query is a scan of
//! a few million short strings: tens of milliseconds, no disk access.
use crate::popup::Popup;
use serde::Serialize;

use std::collections::BinaryHeap;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{OnceLock, RwLock};
use std::time::Duration;
use tauri::AppHandle;

static POPUP: Popup = Popup::new("search", 680, "search://open").glass();
static APP: OnceLock<AppHandle> = OnceLock::new();

#[derive(Debug, Clone, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Hit {
    /// "app", "folder" or "file".
    pub kind: &'static str,
    pub name: String,
    /// The folder a file is in; "Uygulama" for apps.
    pub detail: String,
    /// What opens it: the full path, or an app's AppUserModelId.
    pub target: String,
    /// What the icon is looked up by (`apps::icons::icon_for`).
    pub icon_id: String,
}

// ---- apps ----

#[derive(Debug, Clone)]
struct AppEntry {
    name: String,
    lower: String,
    id: String,
}

static APPS: RwLock<Vec<AppEntry>> = RwLock::new(Vec::new());

fn powershell_lines(script: &str) -> Vec<String> {
    use std::os::windows::process::CommandExt;
    let out = std::process::Command::new("powershell")
        .args(["-NoProfile", "-NonInteractive", "-Command", &format!("[Console]::OutputEncoding=[Text.Encoding]::UTF8; {script}")])
        .creation_flags(0x0800_0000)
        .output();
    match out {
        Ok(o) if o.status.success() => String::from_utf8_lossy(&o.stdout).lines().map(|l| l.trim_end_matches('\r').to_string()).collect(),
        _ => vec![],
    }
}

/// "Name<TAB>AppID" lines of `Get-StartApps`.
pub fn parse_apps(lines: &[String]) -> Vec<(String, String)> {
    let mut out: Vec<(String, String)> = Vec::new();
    for l in lines {
        let Some((name, id)) = l.split_once('\t') else { continue };
        let (name, id) = (name.trim(), id.trim());
        if name.is_empty() || id.is_empty() || out.iter().any(|(n, i)| n == name && i == id) {
            continue;
        }
        out.push((name.to_string(), id.to_string()));
    }
    out
}

fn refresh_apps() {
    let lines = powershell_lines("Get-StartApps | ForEach-Object { $_.Name + [char]9 + $_.AppID }");
    let mut list: Vec<AppEntry> = parse_apps(&lines).into_iter().map(|(name, id)| AppEntry { lower: name.to_lowercase(), name, id }).collect();
    list.sort_by(|a, b| a.lower.cmp(&b.lower));
    if !list.is_empty() {
        *APPS.write().unwrap_or_else(|e| e.into_inner()) = list;
    }
}

// ---- files ----

/// One drive: its directories (with their parents) and the files in them.
#[derive(Default)]
struct Drive {
    /// (parent index or u32::MAX, name); index 0 is the root ("C:\").
    dirs: Vec<(u32, Box<str>)>,
    /// (directory index, name)
    files: Vec<(u32, Box<str>)>,
    /// The same names lower-cased, in the same order, for matching.
    dirs_l: Vec<Box<str>>,
    files_l: Vec<Box<str>>,
}

static FILES: RwLock<Vec<Drive>> = RwLock::new(Vec::new());
static SCANNING: AtomicBool = AtomicBool::new(false);
static COUNT: AtomicUsize = AtomicUsize::new(0);

/// Skipped wherever they are: huge, regenerated, never what one looks for.
const SKIP_ANYWHERE: [&str; 12] = ["node_modules", ".git", "temp", "cache", "code cache", "gpucache", ".cache", "__pycache__", "site-packages", "localcache", "inetcache", ".gradle"];
/// Skipped at the top of a drive.
const SKIP_AT_ROOT: [&str; 7] = ["$recycle.bin", "system volume information", "windows", "windows.old", "$windows.~bt", "program files", "program files (x86)"];

fn skip(name: &str, at_root: bool) -> bool {
    let l = name.to_lowercase();
    SKIP_ANYWHERE.contains(&l.as_str()) || l == "appdata" || (at_root && (SKIP_AT_ROOT.contains(&l.as_str()) || l == "programdata"))
}

fn scan_drive(root: &str) -> Drive {
    let mut d = Drive::default();
    d.dirs.push((u32::MAX, root.into()));
    let mut stack: Vec<(u32, PathBuf)> = vec![(0, PathBuf::from(root))];
    while let Some((idx, path)) = stack.pop() {
        let Ok(rd) = std::fs::read_dir(&path) else { continue };
        for e in rd.flatten() {
            let Ok(t) = e.file_type() else { continue };
            if t.is_symlink() {
                continue;
            }
            let name = e.file_name().to_string_lossy().into_owned();
            if t.is_dir() {
                if skip(&name, idx == 0) {
                    continue;
                }
                let new = d.dirs.len() as u32;
                d.dirs.push((idx, name.clone().into_boxed_str()));
                stack.push((new, e.path()));
            } else {
                d.files.push((idx, name.into_boxed_str()));
            }
        }
    }
    d.dirs_l = d.dirs.iter().map(|(_, n)| n.to_lowercase().into_boxed_str()).collect();
    d.files_l = d.files.iter().map(|(_, n)| n.to_lowercase().into_boxed_str()).collect();
    d.dirs.shrink_to_fit();
    d.files.shrink_to_fit();
    d
}

fn fixed_drives() -> Vec<String> {
    use windows::Win32::Storage::FileSystem::{GetDriveTypeW, GetLogicalDrives};
    let mask = unsafe { GetLogicalDrives() };
    (0..26u32)
        .filter(|i| mask & (1 << i) != 0)
        .map(|i| format!("{}:\\", (b'A' + i as u8) as char))
        .filter(|root| {
            let w: Vec<u16> = root.encode_utf16().chain(Some(0)).collect();
            let kind = unsafe { GetDriveTypeW(windows::core::PCWSTR(w.as_ptr())) };
            kind == 3 // DRIVE_FIXED
        })
        .collect()
}

fn scan_all() {
    use windows::Win32::System::Threading::{GetCurrentThread, SetThreadPriority, THREAD_PRIORITY_BELOW_NORMAL};
    SCANNING.store(true, Ordering::SeqCst);
    let started = std::time::Instant::now();
    let handles: Vec<_> = fixed_drives()
        .into_iter()
        .map(|root| {
            std::thread::spawn(move || {
                unsafe {
                    let _ = SetThreadPriority(GetCurrentThread(), THREAD_PRIORITY_BELOW_NORMAL); // keep the machine responsive
                }
                scan_drive(&root)
            })
        })
        .collect();
    let drives: Vec<Drive> = handles.into_iter().filter_map(|h| h.join().ok()).collect();
    let n: usize = drives.iter().map(|d| d.dirs.len() + d.files.len()).sum();
    COUNT.store(n, Ordering::SeqCst);
    *FILES.write().unwrap_or_else(|e| e.into_inner()) = drives;
    SCANNING.store(false, Ordering::SeqCst);
    log::info!("[search] indexed {n} names in {:.1} s", started.elapsed().as_secs_f32());
}

/// Starts the background indexing: apps first (a second), the files a little later, everything again every 20 minutes.
pub fn start(app: AppHandle) {
    let _ = APP.set(app);
    std::thread::spawn(|| {
        std::thread::sleep(Duration::from_secs(4));
        refresh_apps();
        std::thread::sleep(Duration::from_secs(12));
        loop {
            scan_all();
            std::thread::sleep(Duration::from_secs(20 * 60));
            refresh_apps();
        }
    });
}

pub fn warm(app: &AppHandle) {
    POPUP.warm(app);
}

// ---- matching ----

/// Position of `needle` (already lower case) in `hay`, ignoring case; ASCII names never allocate.
#[cfg(test)]
fn find_ci(hay: &str, needle: &str) -> Option<usize> {
    if hay.is_ascii() {
        let (h, n) = (hay.as_bytes(), needle.as_bytes());
        if n.is_empty() || n.len() > h.len() {
            return if n.is_empty() { Some(0) } else { None };
        }
        'outer: for i in 0..=h.len() - n.len() {
            for j in 0..n.len() {
                if h[i + j].to_ascii_lowercase() != n[j] {
                    continue 'outer;
                }
            }
            return Some(i);
        }
        None
    } else {
        hay.to_lowercase().find(needle)
    }
}

/// Lower is better: exact name, name starts with the first word, a word starts with it, it is somewhere inside.
/// `lower` is the name already lower-cased; None when a word of the query is missing.
fn score_lower(lower: &str, words: &[String]) -> Option<u32> {
    let mut first = None;
    for (i, w) in words.iter().enumerate() {
        let pos = lower.find(w.as_str())?;
        if i == 0 {
            first = Some(pos);
        }
    }
    let pos = first?;
    let class = if words.len() == 1 && lower.len() == words[0].len() {
        0
    } else if pos == 0 {
        1
    } else if lower[..pos].chars().last().is_some_and(|c| !c.is_alphanumeric()) {
        2
    } else {
        3
    };
    Some(class * 1000 + lower.len().min(999) as u32)
}

#[cfg(test)]
fn score(name: &str, words: &[String]) -> Option<u32> {
    score_lower(&name.to_lowercase(), words)
}

fn words(q: &str) -> Vec<String> {
    q.split_whitespace().map(|w| w.to_lowercase()).collect()
}

fn dir_path(d: &Drive, mut idx: u32) -> String {
    let mut parts: Vec<&str> = Vec::new();
    while idx != u32::MAX {
        let (p, n) = &d.dirs[idx as usize];
        parts.push(n);
        idx = *p;
    }
    let mut s = String::new();
    for (i, p) in parts.iter().rev().enumerate() {
        if i > 0 && !s.ends_with('\\') {
            s.push('\\');
        }
        s.push_str(p);
    }
    s
}

/// The best `limit` hits for `q`: matching apps first, then folders and files by score.
pub fn run_query(q: &str, limit: usize) -> Vec<Hit> {
    let w = words(q);
    if w.is_empty() {
        return vec![];
    }
    let mut hits: Vec<Hit> = Vec::new();
    // Apps.
    let mut apps: Vec<(u32, &AppEntry)> = Vec::new();
    let list = APPS.read().unwrap_or_else(|e| e.into_inner());
    for a in list.iter() {
        if let Some(s) = score_lower(&a.lower, &w) {
            apps.push((s, a));
        }
    }
    apps.sort_by_key(|(s, _)| *s);
    for (_, a) in apps.into_iter().take(8) {
        hits.push(Hit { kind: "app", name: a.name.clone(), detail: "Uygulama".into(), target: a.id.clone(), icon_id: format!("aumid:{}", a.id) });
    }
    drop(list);
    // Files and folders: keep the best `limit`.
    let drives = FILES.read().unwrap_or_else(|e| e.into_inner());
    let mut heap: BinaryHeap<(u32, usize, bool, u32)> = BinaryHeap::new(); // (score, drive, is_dir, index): the worst on top
    // Each drive's lists are scanned in chunks on all the cores; every chunk keeps its own best `limit`.
    let cores = std::thread::available_parallelism().map_or(4, |n| n.get()).min(16);
    let found: Vec<Vec<(u32, usize, bool, u32)>> = std::thread::scope(|sc| {
        let mut jobs = Vec::new();
        for (di, d) in drives.iter().enumerate() {
            for (is_dir, names) in [(true, &d.dirs_l), (false, &d.files_l)] {
                let chunk = names.len().div_ceil(cores).max(1);
                for (c, part) in names.chunks(chunk).enumerate() {
                    let (w, base) = (&w, c * chunk);
                    jobs.push(sc.spawn(move || {
                        let mut h: BinaryHeap<(u32, usize, bool, u32)> = BinaryHeap::new();
                        for (i, n) in part.iter().enumerate() {
                            let idx = base + i;
                            if is_dir && idx == 0 {
                                continue; // the drive root
                            }
                            if let Some(s) = score_lower(n, w) {
                                if h.len() < limit || s < h.peek().map_or(u32::MAX, |t| t.0) {
                                    h.push((s, di, is_dir, idx as u32));
                                    if h.len() > limit {
                                        h.pop();
                                    }
                                }
                            }
                        }
                        h.into_vec()
                    }));
                }
            }
        }
        jobs.into_iter().filter_map(|j| j.join().ok()).collect()
    });
    for v in found {
        for t in v {
            heap.push(t);
            if heap.len() > limit {
                heap.pop();
            }
        }
    }
    let mut best: Vec<_> = heap.into_vec();
    best.sort_by_key(|t| (t.0, t.2));
    for (_, di, is_dir, i) in best {
        let d = &drives[di];
        if is_dir {
            let path = dir_path(d, i);
            let name = d.dirs[i as usize].1.to_string();
            let parent = dir_path(d, d.dirs[i as usize].0);
            hits.push(Hit { kind: "folder", name, detail: parent, icon_id: path.clone(), target: path });
        } else {
            let (dir, name) = &d.files[i as usize];
            let parent = dir_path(d, *dir);
            let path = if parent.ends_with('\\') { format!("{parent}{name}") } else { format!("{parent}\\{name}") };
            hits.push(Hit { kind: "file", name: name.to_string(), detail: parent, icon_id: path.clone(), target: path });
        }
    }
    hits
}

// ---- commands ----

#[tauri::command]
pub async fn search_query(q: String) -> Vec<Hit> {
    tauri::async_runtime::spawn_blocking(move || {
        let t = std::time::Instant::now();
        let r = run_query(&q, 40);
        log::info!("[search] \"{q}\": {} hits in {} ms (apps {}, drives {})", r.len(), t.elapsed().as_millis(), APPS.read().map(|a| a.len()).unwrap_or(0), FILES.read().map(|f| f.len()).unwrap_or(0));
        r
    })
    .await
    .unwrap_or_default()
}

/// Every app, by name: shown as a grid while nothing is typed.
#[tauri::command]
pub fn search_apps() -> Vec<Hit> {
    APPS.read()
        .unwrap_or_else(|e| e.into_inner())
        .iter()
        .map(|a| Hit { kind: "app", name: a.name.clone(), detail: "Uygulama".into(), target: a.id.clone(), icon_id: format!("aumid:{}", a.id) })
        .collect()
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Status {
    pub indexing: bool,
    pub count: usize,
}

#[tauri::command]
pub fn search_status() -> Status {
    Status { indexing: SCANNING.load(Ordering::SeqCst), count: COUNT.load(Ordering::SeqCst) }
}

#[tauri::command]
pub async fn search_icon(id: String) -> String {
    tauri::async_runtime::spawn_blocking(move || {
        use windows::Win32::System::Com::{COINIT_MULTITHREADED, CoInitializeEx};
        let _ = unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) };
        crate::apps::icons::icon_for(&id, None)
    })
    .await
    .unwrap_or_default()
}

fn cmd(args: &[&str]) {
    use std::os::windows::process::CommandExt;
    let _ = std::process::Command::new("explorer").args(args).creation_flags(0x0800_0000).spawn();
}

/// Opens an app (by AppUserModelId) or a file / folder (by path), then closes the card.
#[tauri::command]
pub fn search_open(app: AppHandle, kind: String, target: String) {
    if kind == "app" {
        cmd(&[&format!(r"shell:AppsFolder\{target}")]);
    } else {
        cmd(&[&target]);
    }
    search_close(app);
}

/// Shows a file in its folder.
#[tauri::command]
pub fn search_reveal(app: AppHandle, target: String) {
    cmd(&[&format!("/select,{target}")]);
    search_close(app);
}

#[tauri::command]
pub fn search_close(app: AppHandle) {
    let a = app.clone();
    let _ = app.run_on_main_thread(move || POPUP.hide(&a));
}

/// Opens or closes the card, centered under the bar.
pub async fn toggle(app: AppHandle) -> Result<(), String> {
    crate::shell::set_anchor(true);
    let mon = crate::shell::primary_monitor();
    let cx = ((mon.right - mon.left) as f64 / 2.0) / crate::shell::anchor_k();
    POPUP.toggle(app, cx, 440.0).await
}

#[tauri::command]
pub async fn search_toggle(app: AppHandle) -> Result<(), String> {
    toggle(app).await
}

#[tauri::command]
pub async fn search_fit(app: AppHandle, height: f64) -> Result<(), String> {
    POPUP.fit(app, height).await
}

/// Whether the card is on screen: the keyboard hook asks before it takes Esc.
pub fn is_open() -> bool {
    POPUP.is_open()
}

/// Esc was pressed while the card is open.
pub fn close_from_key() {
    if let Some(app) = APP.get() {
        let a = app.clone();
        let _ = app.run_on_main_thread(move || POPUP.hide(&a));
    }
}

/// The keyboard shortcut (Alt+Space) asks for the card.
pub fn hotkey() {
    if let Some(app) = APP.get() {
        let a = app.clone();
        tauri::async_runtime::spawn(async move {
            let _ = toggle(a).await;
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn w(s: &str) -> Vec<String> {
        words(s)
    }

    #[test]
    fn matching_ignores_case_and_ranks_by_position() {
        assert_eq!(score("Notepad", &w("notepad")), Some(7));
        let exact = score("chrome", &w("chrome")).unwrap();
        let prefix = score("chrome canary", &w("chrome")).unwrap();
        let word = score("google chrome", &w("chrome")).unwrap();
        let inside = score("unchromed", &w("chrome")).unwrap();
        assert!(exact < prefix && prefix < word && word < inside);
        assert_eq!(score("report.docx", &w("xyz")), None);
    }

    #[test]
    fn every_word_must_be_there() {
        assert!(score("Quarterly Report 2024.xlsx", &w("report 2024")).is_some());
        assert!(score("Quarterly Report 2023.xlsx", &w("report 2024")).is_none());
    }

    #[test]
    fn non_ascii_names_match_too() {
        assert!(find_ci("Şarkılar", "şarkı").is_some());
        assert_eq!(find_ci("abc", "bc"), Some(1));
        assert_eq!(find_ci("abc", "abcd"), None);
    }

    #[test]
    fn start_apps_lines_parse() {
        let lines = vec!["Visual Studio Code\t{6D80}\\Code.exe".to_string(), "no tab".to_string(), "Visual Studio Code\t{6D80}\\Code.exe".to_string(), "Hesap Makinesi\tMicrosoft.WindowsCalculator_8wekyb3d8bbwe!App".to_string()];
        let apps = parse_apps(&lines);
        assert_eq!(apps.len(), 2, "no tab, and the repeat, are dropped");
        assert_eq!(apps[1].0, "Hesap Makinesi");
    }

    #[test]
    fn paths_are_rebuilt_from_the_parents() {
        let mut d = Drive::default();
        d.dirs.push((u32::MAX, r"C:\".into()));
        d.dirs.push((0, "Users".into()));
        d.dirs.push((1, "me".into()));
        assert_eq!(dir_path(&d, 2), r"C:\Users\me");
        assert_eq!(dir_path(&d, 0), r"C:\");
    }
}
