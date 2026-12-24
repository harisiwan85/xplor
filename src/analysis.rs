use std::cell::RefCell;
use std::collections::{HashMap, VecDeque};
use std::ffi::c_void;
use std::fs;
use std::os::windows::ffi::OsStrExt;
use std::os::windows::fs::MetadataExt;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::mpsc::Sender;
use std::sync::{Arc, Condvar, Mutex, OnceLock};
use std::thread;
use std::time::{Duration, Instant};

use windows::core::{PCSTR, PCWSTR};
use windows::Win32::Foundation::{CloseHandle, HANDLE, HWND, LPARAM, WPARAM};
use windows::Win32::Storage::FileSystem::{
    CreateFileW, FILE_ATTRIBUTE_DIRECTORY, FILE_ATTRIBUTE_REPARSE_POINT, FILE_FLAG_BACKUP_SEMANTICS,
    FILE_LIST_DIRECTORY, FILE_SHARE_DELETE, FILE_SHARE_READ, FILE_SHARE_WRITE, OPEN_EXISTING,
};
use windows::Win32::System::LibraryLoader::{GetModuleHandleW, GetProcAddress};
use windows::Win32::UI::WindowsAndMessaging::PostMessageW;

pub const WM_APP_ANALYSIS: u32 = 0x8000 + 5;

#[derive(Clone, Debug)]
pub struct AnalysisNode {
    pub name: String,
    pub path: PathBuf,
    pub is_dir: bool,
    pub size: u64,
    pub children: Vec<AnalysisNode>,
}

#[derive(Clone, Debug)]
pub struct AnalysisFile {
    pub name: String,
    pub path: PathBuf,
    pub size: u64,
}

#[derive(Clone, Debug)]
pub struct AnalysisFolder {
    pub name: String,
    pub path: PathBuf,
    pub size: u64,
}

#[derive(Clone, Debug)]
pub struct ExtStat {
    pub ext: String,
    pub size: u64,
    pub count: u64,
}

#[derive(Debug)]
pub enum AnalysisMsg {
    Progress {
        generation: u64,
        files: u64,
        dirs: u64,
        bytes: u64,
        current: String,
    },
    Done {
        generation: u64,
        root: Option<AnalysisNode>,
        top_files: Vec<AnalysisFile>,
        top_folders: Vec<AnalysisFolder>,
        ext_stats: Vec<ExtStat>,
        files: u64,
        dirs: u64,
        bytes: u64,
        elapsed_ms: u64,
        cancelled: bool,
        error: Option<String>,
    },
}

const MAX_DIR_CHILDREN: usize = 220;
const MAX_FILE_CHILDREN: usize = 400;
const MAX_TOP_FILES: usize = 120;
const MAX_TOP_FOLDERS: usize = 120;
const NT_FILE_FULL_DIRECTORY_INFORMATION: u32 = 2;
const STATUS_NO_MORE_FILES: i32 = 0x80000006u32 as i32;
const STATUS_BUFFER_OVERFLOW: i32 = 0x80000005u32 as i32;
const DIRECTORY_BUFFER_BYTES: usize = 4 * 1024 * 1024;

#[repr(C)]
struct IoStatusBlock {
    status: isize,
    information: usize,
}

type NtQueryDirectoryFileFn = unsafe extern "system" fn(
    HANDLE,
    HANDLE,
    *mut c_void,
    *mut c_void,
    *mut IoStatusBlock,
    *mut c_void,
    u32,
    u32,
    u8,
    *mut c_void,
    u8,
) -> i32;

fn nt_query_directory_file() -> Option<NtQueryDirectoryFileFn> {
    static FN: OnceLock<Option<NtQueryDirectoryFileFn>> = OnceLock::new();
    *FN.get_or_init(|| unsafe {
        let name: Vec<u16> = "ntdll.dll".encode_utf16().chain(std::iter::once(0)).collect();
        let module = GetModuleHandleW(PCWSTR(name.as_ptr())).ok()?;
        let proc = GetProcAddress(module, PCSTR(b"NtQueryDirectoryFile\0".as_ptr()));
        proc.map(|p| std::mem::transmute::<unsafe extern "system" fn() -> isize, NtQueryDirectoryFileFn>(p))
    })
}

fn wide_path(path: &Path) -> Vec<u16> {
    let s = path.as_os_str().to_string_lossy();
    let mut out = String::new();
    if !path.is_absolute() || s.starts_with(r"\\?\") {
        out.push_str(&s);
    } else if let Some(rest) = s.strip_prefix(r"\\") {
        out.push_str(r"\\?\UNC\");
        out.push_str(rest);
    } else {
        out.push_str(r"\\?\");
        out.push_str(&s);
    }
    out.encode_utf16().chain(std::iter::once(0)).collect()
}

struct EntryInfo {
    name: String,
    is_dir: bool,
    size: u64,
    attrs: u32,
}

fn read_dir_entries(path: &Path) -> Vec<EntryInfo> {
    if let Some(nt) = nt_query_directory_file() {
        if let Ok(entries) = read_dir_nt(path, nt) {
            return entries;
        }
    }
    read_dir_fallback(path)
}

thread_local! {
    static DIR_BUFFER: RefCell<Vec<u64>> = RefCell::new(vec![0; DIRECTORY_BUFFER_BYTES / 8]);
}

fn read_dir_nt(path: &Path, nt: NtQueryDirectoryFileFn) -> Result<Vec<EntryInfo>, ()> {
    unsafe {
        let wide = wide_path(path);
        let handle = CreateFileW(
            PCWSTR(wide.as_ptr()),
            FILE_LIST_DIRECTORY.0,
            FILE_SHARE_READ | FILE_SHARE_WRITE | FILE_SHARE_DELETE,
            None,
            OPEN_EXISTING,
            FILE_FLAG_BACKUP_SEMANTICS,
            HANDLE::default(),
        )
        .map_err(|_| ())?;
        let mut out = Vec::new();
        let query_result: Result<(), ()> = DIR_BUFFER.with(|cell| {
            let mut buf = cell.borrow_mut();
            let mut iosb = IoStatusBlock { status: 0, information: 0 };
            let mut first = true;
            loop {
                let status = nt(
                    handle,
                    HANDLE::default(),
                    std::ptr::null_mut(),
                    std::ptr::null_mut(),
                    &mut iosb,
                    buf.as_mut_ptr() as *mut c_void,
                    DIRECTORY_BUFFER_BYTES as u32,
                    NT_FILE_FULL_DIRECTORY_INFORMATION,
                    0,
                    std::ptr::null_mut(),
                    if first { 1 } else { 0 },
                );
                if status == STATUS_NO_MORE_FILES {
                    break;
                }
                if status < 0 && status != STATUS_BUFFER_OVERFLOW {
                    if first {
                        return Err(());
                    }
                    break;
                }
                first = false;
                let len = iosb.information.min(DIRECTORY_BUFFER_BYTES);
                if len == 0 {
                    break;
                }
                let base = buf.as_ptr() as *const u8;
                let mut off = 0usize;
                while off + 68 <= len {
                    let p = base.add(off);
                    let next = (p as *const u32).read_unaligned() as usize;
                    let end_of_file = (p.add(40) as *const i64).read_unaligned() as u64;
                    let attrs = (p.add(56) as *const u32).read_unaligned();
                    let name_len = (p.add(60) as *const u32).read_unaligned() as usize;
                    if off + 68 + name_len > len {
                        break;
                    }
                    let name_chars = name_len / 2;
                    let name_ptr = p.add(68) as *const u16;
                    let name = String::from_utf16_lossy(std::slice::from_raw_parts(name_ptr, name_chars));
                    if name != "." && name != ".." {
                        let is_dir = (attrs & FILE_ATTRIBUTE_DIRECTORY.0) != 0;
                        out.push(EntryInfo {
                            name,
                            is_dir,
                            size: if is_dir { 0 } else { end_of_file },
                            attrs,
                        });
                    }
                    if next == 0 {
                        break;
                    }
                    off += next;
                }
            }
            Ok(())
        });
        let _ = CloseHandle(handle);
        query_result?;
        Ok(out)
    }
}

fn read_dir_fallback(path: &Path) -> Vec<EntryInfo> {
    let Ok(rd) = fs::read_dir(path) else {
        return Vec::new();
    };
    let mut out = Vec::new();
    for item in rd.flatten() {
        let Ok(meta) = item.metadata() else {
            continue;
        };
        let attrs = meta.file_attributes();
        let name = item.file_name().to_string_lossy().into_owned();
        let is_dir = meta.is_dir();
        out.push(EntryInfo {
            name,
            is_dir,
            size: if is_dir { 0 } else { meta.len() },
            attrs,
        });
    }
    out
}

struct DirResult {
    path: PathBuf,
    name: String,
    files: Vec<AnalysisNode>,
    other_files_size: u64,
    other_files_count: usize,
    subdirs: Vec<PathBuf>,
}

#[derive(Default)]
struct WorkerStats {
    top_files: Vec<AnalysisFile>,
    ext_stats: HashMap<String, (u64, u64)>,
}

struct Progress {
    hwnd_raw: isize,
    generation: u64,
    tx: Sender<AnalysisMsg>,
    files: AtomicU64,
    dirs: AtomicU64,
    bytes: AtomicU64,
    current: Mutex<String>,
    last_send: Mutex<Instant>,
}

impl Progress {
    fn maybe_send(&self, force: bool) {
        let mut last = self.last_send.lock().unwrap();
        if !force && last.elapsed() < Duration::from_millis(110) {
            return;
        }
        *last = Instant::now();
        let current = self.current.lock().unwrap().clone();
        let _ = self.tx.send(AnalysisMsg::Progress {
            generation: self.generation,
            files: self.files.load(Ordering::Relaxed),
            dirs: self.dirs.load(Ordering::Relaxed),
            bytes: self.bytes.load(Ordering::Relaxed),
            current,
        });
        let _ = unsafe {
            PostMessageW(
                HWND(self.hwnd_raw as *mut c_void),
                WM_APP_ANALYSIS,
                WPARAM(0),
                LPARAM(0),
            )
        };
    }
}

struct QueueState {
    queue: VecDeque<PathBuf>,
    active: usize,
}

fn record_top_file(stats: &mut WorkerStats, name: &str, path: &Path, size: u64) {
    if stats.top_files.len() < MAX_TOP_FILES {
        stats.top_files.push(AnalysisFile {
            name: name.to_string(),
            path: path.to_path_buf(),
            size,
        });
    } else if let Some((idx, _)) = stats.top_files.iter().enumerate().min_by_key(|(_, f)| f.size) {
        if size > stats.top_files[idx].size {
            stats.top_files[idx] = AnalysisFile {
                name: name.to_string(),
                path: path.to_path_buf(),
                size,
            };
        }
    }
}

fn scan_one_dir(
    path: &Path,
    queue: &Arc<(Mutex<QueueState>, Condvar)>,
    progress: &Progress,
    cancel: &AtomicBool,
    stats: &mut WorkerStats,
) -> DirResult {
    let name = path
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_else(|| crate::fs::display_path(path));
    progress.dirs.fetch_add(1, Ordering::Relaxed);
    if let Ok(mut cur) = progress.current.lock() {
        *cur = crate::fs::display_path(path);
    }
    progress.maybe_send(false);
    let entries = read_dir_entries(path);
    let mut subdirs: Vec<PathBuf> = Vec::new();
    let mut file_entries: Vec<(String, u64)> = Vec::new();
    for (idx, e) in entries.into_iter().enumerate() {
        if cancel.load(Ordering::Relaxed) {
            break;
        }
        if idx % 256 == 0 {
            progress.maybe_send(false);
        }
        if e.attrs & FILE_ATTRIBUTE_REPARSE_POINT.0 != 0 {
            continue;
        }
        if e.is_dir {
            subdirs.push(path.join(&e.name));
        } else {
            progress.files.fetch_add(1, Ordering::Relaxed);
            progress.bytes.fetch_add(e.size, Ordering::Relaxed);
            let ext = crate::fs::extension_of(&e.name).to_lowercase();
            let key = if ext.is_empty() { "(none)".to_string() } else { ext };
            let stat = stats.ext_stats.entry(key).or_insert((0, 0));
            stat.0 = stat.0.saturating_add(e.size);
            stat.1 += 1;
            file_entries.push((e.name, e.size));
        }
    }
    if !cancel.load(Ordering::Relaxed) && !subdirs.is_empty() {
        let (lock, cv) = &**queue;
        let mut st = lock.lock().unwrap();
        for d in &subdirs {
            st.queue.push_back(d.clone());
        }
        cv.notify_all();
    }
    file_entries.sort_by(|a, b| b.1.cmp(&a.1).then_with(|| a.0.cmp(&b.0)));
    let mut files = Vec::new();
    let mut other_files_size = 0u64;
    let mut other_files_count = 0usize;
    for (i, (name, size)) in file_entries.into_iter().enumerate() {
        if i < MAX_FILE_CHILDREN {
            let file_path = path.join(&name);
            if i < MAX_TOP_FILES {
                record_top_file(stats, &name, &file_path, size);
            }
            files.push(AnalysisNode {
                name,
                path: file_path,
                is_dir: false,
                size,
                children: Vec::new(),
            });
        } else {
            other_files_size = other_files_size.saturating_add(size);
            other_files_count += 1;
        }
    }
    DirResult {
        path: path.to_path_buf(),
        name,
        files,
        other_files_size,
        other_files_count,
        subdirs,
    }
}

fn worker_loop(
    queue: Arc<(Mutex<QueueState>, Condvar)>,
    results: &mut Vec<DirResult>,
    stats: &mut WorkerStats,
    progress: &Progress,
    cancel: &AtomicBool,
) {
    loop {
        let path = {
            let (lock, cv) = &*queue;
            let mut st = lock.lock().unwrap();
            loop {
                if cancel.load(Ordering::Relaxed) {
                    st.queue.clear();
                    cv.notify_all();
                    return;
                }
                if let Some(p) = st.queue.pop_front() {
                    st.active += 1;
                    break p;
                }
                if st.active == 0 {
                    cv.notify_all();
                    return;
                }
                st = cv.wait(st).unwrap();
            }
        };
        let res = scan_one_dir(&path, &queue, progress, cancel, stats);
        results.push(res);
        let (lock, cv) = &*queue;
        let mut st = lock.lock().unwrap();
        st.active = st.active.saturating_sub(1);
        if st.queue.is_empty() && st.active == 0 {
            cv.notify_all();
        }
    }
}

fn merge_stats(dst: &mut WorkerStats, src: WorkerStats) {
    dst.top_files.extend(src.top_files);
    for (ext, (size, count)) in src.ext_stats {
        let e = dst.ext_stats.entry(ext).or_insert((0, 0));
        e.0 = e.0.saturating_add(size);
        e.1 += count;
    }
}

fn build_tree(root: &Path, mut results: Vec<DirResult>) -> Option<AnalysisNode> {
    results.sort_by(|a, b| b.path.components().count().cmp(&a.path.components().count()));
    let mut map: HashMap<PathBuf, AnalysisNode> = HashMap::new();
    for res in results {
        let mut sub_nodes: Vec<AnalysisNode> = res
            .subdirs
            .iter()
            .filter_map(|p| map.remove(p))
            .collect();
        sub_nodes.sort_by(|a, b| b.size.cmp(&a.size).then_with(|| a.name.cmp(&b.name)));
        let mut total = res.other_files_size;
        for f in &res.files {
            total = total.saturating_add(f.size);
        }
        let mut dir_children: Vec<AnalysisNode> = Vec::new();
        let mut other_dirs_size = 0u64;
        let mut other_dirs_count = 0usize;
        for (i, child) in sub_nodes.into_iter().enumerate() {
            total = total.saturating_add(child.size);
            if i < MAX_DIR_CHILDREN {
                dir_children.push(child);
            } else {
                other_dirs_size = other_dirs_size.saturating_add(child.size);
                other_dirs_count += 1;
            }
        }
        if other_dirs_count > 0 {
            dir_children.push(AnalysisNode {
                name: format!("Other folders ({})", other_dirs_count),
                path: PathBuf::new(),
                is_dir: true,
                size: other_dirs_size,
                children: Vec::new(),
            });
        }
        let mut file_children = res.files;
        if res.other_files_count > 0 {
            file_children.push(AnalysisNode {
                name: format!("Other files ({})", res.other_files_count),
                path: PathBuf::new(),
                is_dir: false,
                size: res.other_files_size,
                children: Vec::new(),
            });
        }
        let mut children = dir_children;
        children.extend(file_children);
        children.sort_by(|a, b| b.size.cmp(&a.size).then_with(|| a.name.cmp(&b.name)));
        let node = AnalysisNode {
            name: res.name,
            path: res.path.clone(),
            is_dir: true,
            size: total,
            children,
        };
        map.insert(res.path, node);
    }
    map.remove(root)
}

fn collect_folders(node: &AnalysisNode, out: &mut Vec<AnalysisFolder>) {
    if node.is_dir && node.size > 0 && !node.path.as_os_str().is_empty() {
        out.push(AnalysisFolder {
            name: node.name.clone(),
            path: node.path.clone(),
            size: node.size,
        });
    }
    for child in &node.children {
        if child.is_dir {
            collect_folders(child, out);
        }
    }
}

pub fn spawn_analysis(
    hwnd_raw: isize,
    generation: u64,
    root: PathBuf,
    cancel: Arc<AtomicBool>,
    tx: Sender<AnalysisMsg>,
) {
    thread::spawn(move || {
        let started = Instant::now();
        let mut error: Option<String> = None;
        let mut root_node: Option<AnalysisNode> = None;
        let mut top_files: Vec<AnalysisFile> = Vec::new();
        let mut top_folders: Vec<AnalysisFolder> = Vec::new();
        let mut ext_stats: Vec<ExtStat> = Vec::new();
        let mut files = 0u64;
        let mut dirs = 0u64;
        let mut bytes = 0u64;
        let mut cancelled = false;

        if root.is_dir() {
            let progress = Arc::new(Progress {
                hwnd_raw,
                generation,
                tx: tx.clone(),
                files: AtomicU64::new(0),
                dirs: AtomicU64::new(0),
                bytes: AtomicU64::new(0),
                current: Mutex::new(crate::fs::display_path(&root)),
                last_send: Mutex::new(Instant::now() - Duration::from_secs(1)),
            });
            progress.maybe_send(true);
            let queue = Arc::new((
                Mutex::new(QueueState {
                    queue: VecDeque::from([root.clone()]),
                    active: 0,
                }),
                Condvar::new(),
            ));
            let threads = std::thread::available_parallelism()
                .map(|n| n.get())
                .unwrap_or(4)
                .clamp(2, 16);
            let mut results_all: Vec<DirResult> = Vec::new();
            let mut stats_all = WorkerStats::default();
            std::thread::scope(|scope| {
                let mut handles = Vec::new();
                for _ in 0..threads {
                    let queue = queue.clone();
                    let progress = progress.clone();
                    let cancel = cancel.clone();
                    handles.push(scope.spawn(move || {
                        let mut results = Vec::new();
                        let mut stats = WorkerStats::default();
                        worker_loop(queue, &mut results, &mut stats, &progress, &cancel);
                        (results, stats)
                    }));
                }
                for h in handles {
                    if let Ok((results, stats)) = h.join() {
                        results_all.extend(results);
                        merge_stats(&mut stats_all, stats);
                    }
                }
            });
            files = progress.files.load(Ordering::Relaxed);
            dirs = progress.dirs.load(Ordering::Relaxed);
            bytes = progress.bytes.load(Ordering::Relaxed);
            cancelled = cancel.load(Ordering::Relaxed);
            root_node = build_tree(&root, results_all);
            if let Some(node) = &root_node {
                collect_folders(node, &mut top_folders);
                top_folders.sort_by(|a, b| b.size.cmp(&a.size));
                top_folders.truncate(MAX_TOP_FOLDERS);
            }
            top_files = stats_all.top_files;
            top_files.sort_by(|a, b| b.size.cmp(&a.size));
            top_files.truncate(100);
            ext_stats = stats_all
                .ext_stats
                .into_iter()
                .map(|(ext, (size, count))| ExtStat { ext, size, count })
                .collect();
            ext_stats.sort_by(|a, b| b.size.cmp(&a.size).then_with(|| a.ext.cmp(&b.ext)));
            ext_stats.truncate(80);
        } else {
            error = Some(format!("'{}' is not a folder.", crate::fs::display_path(&root)));
        }

        let _ = tx.send(AnalysisMsg::Done {
            generation,
            root: root_node,
            top_files,
            top_folders,
            ext_stats,
            files,
            dirs,
            bytes,
            elapsed_ms: started.elapsed().as_millis() as u64,
            cancelled,
            error,
        });
        let _ = unsafe {
            PostMessageW(
                HWND(hwnd_raw as *mut c_void),
                WM_APP_ANALYSIS,
                WPARAM(0),
                LPARAM(0),
            )
        };
    });
}

pub fn find_node<'a>(root: &'a AnalysisNode, path: &Path) -> Option<&'a AnalysisNode> {
    if root.path == path {
        return Some(root);
    }
    for child in &root.children {
        if !child.path.as_os_str().is_empty() {
            if let Some(found) = find_node(child, path) {
                return Some(found);
            }
        }
    }
    None
}

