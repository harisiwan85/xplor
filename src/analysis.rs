use std::collections::HashMap;
use std::ffi::c_void;
use std::fs;
use std::os::windows::fs::MetadataExt;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::Sender;
use std::sync::Arc;
use std::thread;
use std::time::{Duration, Instant};

use windows::Win32::Foundation::{HWND, LPARAM, WPARAM};
use windows::Win32::Storage::FileSystem::FILE_ATTRIBUTE_REPARSE_POINT;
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

struct ScanCtx {
    hwnd_raw: isize,
    generation: u64,
    cancel: Arc<AtomicBool>,
    tx: Sender<AnalysisMsg>,
    files: u64,
    dirs: u64,
    bytes: u64,
    current: String,
    last_send: Instant,
    cancelled: bool,
    top_files: Vec<AnalysisFile>,
    top_folders: Vec<AnalysisFolder>,
    ext_stats: HashMap<String, (u64, u64)>,
}

impl ScanCtx {
    fn send_progress(&mut self) {
        let _ = self.tx.send(AnalysisMsg::Progress {
            generation: self.generation,
            files: self.files,
            dirs: self.dirs,
            bytes: self.bytes,
            current: self.current.clone(),
        });
        let _ = unsafe {
            PostMessageW(
                HWND(self.hwnd_raw as *mut c_void),
                WM_APP_ANALYSIS,
                WPARAM(0),
                LPARAM(0),
            )
        };
        self.last_send = Instant::now();
    }

    fn maybe_progress(&mut self) {
        if self.last_send.elapsed() > Duration::from_millis(110) {
            self.send_progress();
        }
    }

    fn record_file(&mut self, name: &str, path: &Path, size: u64) {
        if self.top_files.len() < 120 {
            self.top_files.push(AnalysisFile {
                name: name.to_string(),
                path: path.to_path_buf(),
                size,
            });
        } else if let Some((idx, _)) = self
            .top_files
            .iter()
            .enumerate()
            .min_by_key(|(_, f)| f.size)
        {
            if size > self.top_files[idx].size {
                self.top_files[idx] = AnalysisFile {
                    name: name.to_string(),
                    path: path.to_path_buf(),
                    size,
                };
            }
        }
    }

    fn record_folder(&mut self, name: &str, path: &Path, size: u64) {
        if size == 0 {
            return;
        }
        if self.top_folders.len() < 120 {
            self.top_folders.push(AnalysisFolder {
                name: name.to_string(),
                path: path.to_path_buf(),
                size,
            });
        } else if let Some((idx, _)) = self
            .top_folders
            .iter()
            .enumerate()
            .min_by_key(|(_, f)| f.size)
        {
            if size > self.top_folders[idx].size {
                self.top_folders[idx] = AnalysisFolder {
                    name: name.to_string(),
                    path: path.to_path_buf(),
                    size,
                };
            }
        }
    }
}

const MAX_DIR_CHILDREN: usize = 220;
const MAX_FILE_CHILDREN: usize = 400;

fn scan_dir(dir: &Path, ctx: &mut ScanCtx) -> AnalysisNode {
    let name = dir
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_else(|| crate::fs::display_path(dir));
    let mut node = AnalysisNode {
        name,
        path: dir.to_path_buf(),
        is_dir: true,
        size: 0,
        children: Vec::new(),
    };
    if ctx.cancelled || ctx.cancel.load(Ordering::Relaxed) {
        ctx.cancelled = true;
        return node;
    }
    ctx.dirs += 1;
    ctx.current = crate::fs::display_path(dir);
    ctx.maybe_progress();
    let Ok(rd) = fs::read_dir(dir) else {
        return node;
    };
    let mut dirs: Vec<AnalysisNode> = Vec::new();
    let mut files: Vec<AnalysisNode> = Vec::new();
    let mut other_dirs_size = 0u64;
    let mut other_dirs_count = 0usize;
    let mut other_files_size = 0u64;
    let mut other_files_count = 0usize;
    let mut seen = 0usize;
    for item in rd.flatten() {
        if ctx.cancel.load(Ordering::Relaxed) {
            ctx.cancelled = true;
            break;
        }
        seen += 1;
        if seen % 256 == 0 {
            ctx.maybe_progress();
        }
        let Ok(meta) = item.metadata() else {
            continue;
        };
        let attrs = meta.file_attributes();
        if attrs & FILE_ATTRIBUTE_REPARSE_POINT.0 != 0 {
            continue;
        }
        let entry_name = item.file_name().to_string_lossy().into_owned();
        let path = item.path();
        if meta.is_dir() {
            let child = scan_dir(&path, ctx);
            let sz = child.size;
            node.size = node.size.saturating_add(sz);
            ctx.record_folder(&child.name, &child.path, sz);
            if dirs.len() < MAX_DIR_CHILDREN {
                dirs.push(child);
            } else {
                other_dirs_size = other_dirs_size.saturating_add(sz);
                other_dirs_count += 1;
            }
            if ctx.cancelled {
                break;
            }
        } else {
            let sz = meta.len();
            ctx.files += 1;
            ctx.bytes = ctx.bytes.saturating_add(sz);
            node.size = node.size.saturating_add(sz);
            ctx.record_file(&entry_name, &path, sz);
            let ext = crate::fs::extension_of(&entry_name).to_lowercase();
            let key = if ext.is_empty() { "(none)".to_string() } else { ext };
            let stat = ctx.ext_stats.entry(key).or_insert((0, 0));
            stat.0 = stat.0.saturating_add(sz);
            stat.1 += 1;
            if files.len() < MAX_FILE_CHILDREN {
                files.push(AnalysisNode {
                    name: entry_name,
                    path,
                    is_dir: false,
                    size: sz,
                    children: Vec::new(),
                });
            } else {
                other_files_size = other_files_size.saturating_add(sz);
                other_files_count += 1;
            }
        }
    }
    dirs.sort_by(|a, b| b.size.cmp(&a.size).then_with(|| a.name.cmp(&b.name)));
    files.sort_by(|a, b| b.size.cmp(&a.size).then_with(|| a.name.cmp(&b.name)));
    if other_dirs_count > 0 {
        dirs.push(AnalysisNode {
            name: format!("Other folders ({})", other_dirs_count),
            path: PathBuf::new(),
            is_dir: true,
            size: other_dirs_size,
            children: Vec::new(),
        });
    }
    if other_files_count > 0 {
        files.push(AnalysisNode {
            name: format!("Other files ({})", other_files_count),
            path: PathBuf::new(),
            is_dir: false,
            size: other_files_size,
            children: Vec::new(),
        });
    }
    node.children = dirs;
    node.children.extend(files);
    node.children.sort_by(|a, b| b.size.cmp(&a.size).then_with(|| a.name.cmp(&b.name)));
    node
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
        let mut ctx = ScanCtx {
            hwnd_raw,
            generation,
            cancel,
            tx,
            files: 0,
            dirs: 0,
            bytes: 0,
            current: crate::fs::display_path(&root),
            last_send: Instant::now(),
            cancelled: false,
            top_files: Vec::new(),
            top_folders: Vec::new(),
            ext_stats: HashMap::new(),
        };
        ctx.send_progress();
        let mut error: Option<String> = None;
        let node = if root.is_dir() {
            Some(scan_dir(&root, &mut ctx))
        } else {
            error = Some(format!("'{}' is not a folder.", crate::fs::display_path(&root)));
            None
        };
        ctx.top_files.sort_by(|a, b| b.size.cmp(&a.size));
        ctx.top_files.truncate(100);
        ctx.top_folders.sort_by(|a, b| b.size.cmp(&a.size));
        ctx.top_folders.truncate(100);
        let mut ext_stats: Vec<ExtStat> = ctx
            .ext_stats
            .into_iter()
            .map(|(ext, (size, count))| ExtStat { ext, size, count })
            .collect();
        ext_stats.sort_by(|a, b| b.size.cmp(&a.size).then_with(|| a.ext.cmp(&b.ext)));
        ext_stats.truncate(80);
        let _ = ctx.tx.send(AnalysisMsg::Done {
            generation,
            root: node,
            top_files: ctx.top_files,
            top_folders: ctx.top_folders,
            ext_stats,
            files: ctx.files,
            dirs: ctx.dirs,
            bytes: ctx.bytes,
            elapsed_ms: started.elapsed().as_millis() as u64,
            cancelled: ctx.cancelled,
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
