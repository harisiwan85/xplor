use std::collections::{HashMap, VecDeque};
use std::ffi::{c_void, OsString};
use std::fs;
use std::io::{self, Read};
use std::os::windows::ffi::{OsStrExt, OsStringExt};
use std::os::windows::fs::MetadataExt;
use std::os::windows::process::CommandExt;
use std::path::{Component, Path, PathBuf};
use std::process::Command;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::mpsc::Sender;
use std::sync::{Arc, Condvar, Mutex};
use std::thread;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use windows::core::{implement, HRESULT, PCSTR, PCWSTR, PWSTR};
use windows::Win32::Foundation::{
    GlobalFree, BOOL, DRAGDROP_S_CANCEL, DRAGDROP_S_DROP, DRAGDROP_S_USEDEFAULTCURSORS, ERROR_SUCCESS, FILETIME, HANDLE, HGLOBAL,
    HWND, LPARAM, LRESULT, S_OK, SYSTEMTIME, WPARAM,
};
use windows::Win32::Globalization::{
    GetDateFormatEx, GetTimeFormatEx, DATE_SHORTDATE, TIME_NOSECONDS,
};
use windows::Win32::Storage::FileSystem::{
    FileTimeToLocalFileTime, GetDiskFreeSpaceExW, GetDriveTypeW, GetLogicalDrives,
    GetVolumeInformationW,
    FILE_ATTRIBUTE_HIDDEN, FILE_ATTRIBUTE_REPARSE_POINT,
    FILE_ATTRIBUTE_SYSTEM,
};
use windows::core::Interface;
use windows::Win32::System::Com::{
    CoCreateInstance, CoInitializeEx, CoTaskMemFree, CoUninitialize, IDataObject, IPersistFile,
    CLSCTX_INPROC_SERVER, COINIT_APARTMENTTHREADED, COINIT_DISABLE_OLE1DDE, STGM_READ,
};
use windows::Win32::System::Time::FileTimeToSystemTime;
use windows::Win32::System::DataExchange::{
    CloseClipboard, EmptyClipboard, GetClipboardData, OpenClipboard, SetClipboardData,
};
use windows::Win32::System::Memory::{GlobalAlloc, GlobalLock, GlobalUnlock, GMEM_MOVEABLE};
use windows::Win32::System::Ole::{
    CF_HDROP, CF_UNICODETEXT, DROPEFFECT, DROPEFFECT_COPY, DROPEFFECT_LINK, DROPEFFECT_MOVE,
    IDropSource, IDropSource_Impl, OleInitialize, OleUninitialize,
};
use windows::Win32::System::SystemServices::{MK_LBUTTON, MODIFIERKEYS_FLAGS};
use windows::Win32::System::Registry::{RegGetValueW, HKEY_CURRENT_USER, RRF_RT_REG_DWORD};
use windows::Win32::UI::Shell::Common::ITEMIDLIST;
use windows::Win32::UI::Shell::{
    DefSubclassProc, IContextMenu, IContextMenu2, IShellFolder, RemoveWindowSubclass,
    CIDLData_CreateFromIDArray, ILClone, ILFindLastID, ILIsEqual, ILRemoveLastID, SHBindToParent, SHCreateDataObject, SHDoDragDrop, SHFileOperationW, SHGetKnownFolderPath,
    SHOpenWithDialog, SHParseDisplayName, SetWindowSubclass, ShellExecuteW, ShellLink,
    StrCmpLogicalW, CMINVOKECOMMANDINFO,
    CMINVOKECOMMANDINFOEX, CMF_EXPLORE, CMF_NORMAL, FOLDERID_Desktop, FOLDERID_Documents,
    FOLDERID_Downloads, FOLDERID_Music, FOLDERID_Pictures, FOLDERID_Profile, FOLDERID_Videos,
    FO_DELETE, FOF_ALLOWUNDO, FOF_NOCONFIRMATION, FOF_NOERRORUI, FOF_SILENT, IShellLinkW,
    KF_FLAG_DEFAULT, OAIF_ALLOW_REGISTRATION, OAIF_EXEC, OPENASINFO, SHFILEOPSTRUCTW,
};
use windows::Win32::UI::WindowsAndMessaging::{
    AppendMenuW, CreatePopupMenu, DestroyMenu, PostMessageW, TrackPopupMenuEx, MF_SEPARATOR,
    MF_STRING, SW_SHOWNORMAL, TPM_RETURNCMD, TPM_RIGHTBUTTON, WM_DRAWITEM, WM_INITMENUPOPUP,
    WM_MEASUREITEM, WM_MENUCHAR,
};

use crate::icons::glyph;
use crate::theme::ThemeMode;

const DRIVE_REMOVABLE: u32 = 2;
const DRIVE_FIXED: u32 = 3;
const DRIVE_REMOTE: u32 = 4;
const DRIVE_CDROM: u32 = 5;
const DRIVE_RAMDISK: u32 = 6;

pub const WM_APP_SEARCH: u32 = 0x8000 + 1;
pub const WM_APP_SIZES: u32 = 0x8000 + 2;
pub const WM_APP_HASH: u32 = 0x8000 + 3;
pub const WM_APP_GALLERY: u32 = 0x8000 + 4;

#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub enum Location {
    Home,
    Gallery,
    ThisPc,
    Folder(PathBuf),
    Analysis(PathBuf),
}

impl Location {
    pub fn folder(path: PathBuf) -> Self {
        Location::Folder(path)
    }

    pub fn path(&self) -> Option<&Path> {
        match self {
            Location::Folder(p) => Some(p.as_path()),
            _ => None,
        }
    }

    pub fn analysis_root(&self) -> Option<&Path> {
        match self {
            Location::Analysis(p) => Some(p.as_path()),
            _ => None,
        }
    }

    pub fn is_folder(&self) -> bool {
        matches!(self, Location::Folder(_))
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum FileKind {
    Folder,
    Document,
    Image,
    Video,
    Audio,
    Archive,
    Code,
    Executable,
    Shortcut,
    Other,
}

impl FileKind {
    pub fn label(&self) -> &'static str {
        match self {
            FileKind::Folder => "Folder",
            FileKind::Document => "Document",
            FileKind::Image => "Image",
            FileKind::Video => "Video",
            FileKind::Audio => "Audio",
            FileKind::Archive => "Archive",
            FileKind::Code => "Code",
            FileKind::Executable => "App",
            FileKind::Shortcut => "Shortcut",
            FileKind::Other => "Other",
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum SortKey {
    Name,
    Modified,
    Type,
    Size,
    Created,
    Folder,
}

impl SortKey {
    pub fn label(&self) -> &'static str {
        match self {
            SortKey::Name => "Name",
            SortKey::Modified => "Date modified",
            SortKey::Type => "Type",
            SortKey::Size => "Size",
            SortKey::Created => "Date created",
            SortKey::Folder => "Folder",
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum Column {
    Name,
    Folder,
    Modified,
    Type,
    Size,
    Created,
}

impl Column {
    pub const ALL: [Column; 6] = [
        Column::Name,
        Column::Folder,
        Column::Modified,
        Column::Type,
        Column::Size,
        Column::Created,
    ];

    pub fn label(&self) -> &'static str {
        match self {
            Column::Name => "Name",
            Column::Folder => "Folder",
            Column::Modified => "Date modified",
            Column::Type => "Type",
            Column::Size => "Size",
            Column::Created => "Date created",
        }
    }

    pub fn sort_key(&self) -> SortKey {
        match self {
            Column::Name => SortKey::Name,
            Column::Folder => SortKey::Folder,
            Column::Modified => SortKey::Modified,
            Column::Type => SortKey::Type,
            Column::Size => SortKey::Size,
            Column::Created => SortKey::Created,
        }
    }

    pub fn default_width(&self) -> f32 {
        match self {
            Column::Name => 280.0,
            Column::Folder => 220.0,
            Column::Modified => 170.0,
            Column::Type => 160.0,
            Column::Size => 100.0,
            Column::Created => 170.0,
        }
    }

    pub fn as_key(&self) -> &'static str {
        match self {
            Column::Name => "Name",
            Column::Folder => "Folder",
            Column::Modified => "Modified",
            Column::Type => "Type",
            Column::Size => "Size",
            Column::Created => "Created",
        }
    }

    pub fn from_key(s: &str) -> Option<Column> {
        match s.trim() {
            "Name" => Some(Column::Name),
            "Folder" => Some(Column::Folder),
            "Modified" => Some(Column::Modified),
            "Type" => Some(Column::Type),
            "Size" => Some(Column::Size),
            "Created" => Some(Column::Created),
            _ => None,
        }
    }
}

pub fn default_columns() -> Vec<Column> {
    vec![Column::Name, Column::Folder, Column::Modified, Column::Type, Column::Size]
}

pub fn default_column_widths() -> HashMap<Column, f32> {
    let mut m = HashMap::new();
    for c in Column::ALL {
        m.insert(c, c.default_width());
    }
    m
}

pub fn encode_columns(cols: &[Column]) -> String {
    cols.iter().map(|c| c.as_key()).collect::<Vec<_>>().join(",")
}

pub fn decode_columns(s: &str) -> Vec<Column> {
    let mut out = Vec::new();
    for part in s.split(',') {
        if let Some(c) = Column::from_key(part) {
            if !out.contains(&c) {
                out.push(c);
            }
        }
    }
    if !out.contains(&Column::Name) {
        out.insert(0, Column::Name);
    }
    out
}

pub fn encode_widths(widths: &HashMap<Column, f32>) -> String {
    let mut parts = Vec::new();
    for c in Column::ALL {
        if let Some(w) = widths.get(&c) {
            parts.push(format!("{}:{:.0}", c.as_key(), w));
        }
    }
    parts.join(",")
}

pub fn decode_widths(s: &str) -> HashMap<Column, f32> {
    let mut out = default_column_widths();
    for part in s.split(',') {
        if let Some((k, v)) = part.split_once(':') {
            if let (Some(c), Ok(w)) = (Column::from_key(k), v.trim().parse::<f32>()) {
                out.insert(c, w.clamp(50.0, 900.0));
            }
        }
    }
    out
}

#[derive(Clone, Debug)]
pub struct FolderView {
    pub view: ViewMode,
    pub sort: SortKey,
    pub sort_asc: bool,
    pub columns: Vec<Column>,
    pub column_widths: HashMap<Column, f32>,
}

impl FolderView {
    pub fn from_config(cfg: &Config) -> Self {
        Self {
            view: cfg.view,
            sort: cfg.sort,
            sort_asc: cfg.sort_asc,
            columns: cfg.columns.clone(),
            column_widths: cfg.column_widths.clone(),
        }
    }

    pub fn encode(&self) -> String {
        format!(
            "{}|{}|{}|{}|{}",
            view_key(self.view),
            sort_key(self.sort),
            if self.sort_asc { 1 } else { 0 },
            encode_columns(&self.columns),
            encode_widths(&self.column_widths)
        )
    }

    pub fn decode(s: &str) -> Option<Self> {
        let parts: Vec<&str> = s.split('|').collect();
        if parts.len() < 3 {
            return None;
        }
        let view = view_from_key(parts[0]);
        let sort = sort_from_key(parts[1]);
        let sort_asc = parts[2] == "1";
        let columns = if parts.len() > 3 && !parts[3].is_empty() {
            decode_columns(parts[3])
        } else {
            default_columns()
        };
        let column_widths = if parts.len() > 4 && !parts[4].is_empty() {
            decode_widths(parts[4])
        } else {
            default_column_widths()
        };
        Some(Self { view, sort, sort_asc, columns, column_widths })
    }
}

pub fn view_key(v: ViewMode) -> &'static str {
    match v {
        ViewMode::Details => "details",
        ViewMode::List => "list",
        ViewMode::Tiles => "tiles",
        ViewMode::MediumIcons => "medium",
        ViewMode::LargeIcons => "large",
    }
}

pub fn view_from_key(s: &str) -> ViewMode {
    match s.trim() {
        "list" => ViewMode::List,
        "tiles" => ViewMode::Tiles,
        "medium" => ViewMode::MediumIcons,
        "large" => ViewMode::LargeIcons,
        _ => ViewMode::Details,
    }
}

pub fn sort_key(k: SortKey) -> &'static str {
    match k {
        SortKey::Name => "name",
        SortKey::Modified => "modified",
        SortKey::Type => "type",
        SortKey::Size => "size",
        SortKey::Created => "created",
        SortKey::Folder => "folder",
    }
}

pub fn sort_from_key(s: &str) -> SortKey {
    match s.trim() {
        "modified" => SortKey::Modified,
        "type" => SortKey::Type,
        "size" => SortKey::Size,
        "created" => SortKey::Created,
        "folder" => SortKey::Folder,
        _ => SortKey::Name,
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum ViewMode {
    Details,
    List,
    Tiles,
    MediumIcons,
    LargeIcons,
}

impl ViewMode {
    pub fn label(&self) -> &'static str {
        match self {
            ViewMode::Details => "Details",
            ViewMode::List => "List",
            ViewMode::Tiles => "Tiles",
            ViewMode::MediumIcons => "Medium icons",
            ViewMode::LargeIcons => "Large icons",
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Filter {
    pub kind: Option<FileKind>,
    pub large_only: bool,
    pub recent_week: bool,
}

impl Filter {
    pub fn none() -> Self {
        Self { kind: None, large_only: false, recent_week: false }
    }
    pub fn is_active(&self) -> bool {
        self.kind.is_some() || self.large_only || self.recent_week
    }
    pub fn matches(&self, e: &Entry) -> bool {
        if let Some(k) = self.kind {
            if e.kind != k {
                return false;
            }
        }
        if self.large_only {
            let size = if e.is_dir { e.folder_size.unwrap_or(0) } else { e.size };
            if size < 100 * 1024 * 1024 {
                return false;
            }
        }
        if self.recent_week {
            let week = Duration::from_secs(7 * 24 * 3600);
            match e.modified.and_then(|m| SystemTime::now().duration_since(m).ok()) {
                Some(age) if age <= week => {}
                _ => return false,
            }
        }
        true
    }
}

#[derive(Clone, Debug)]
pub struct DriveInfo {
    pub letter: char,
    pub path: PathBuf,
    pub label: String,
    pub fs: String,
    pub total: u64,
    pub free: u64,
    pub drive_type: u32,
}

impl DriveInfo {
    pub fn display_name(&self) -> String {
        if !self.label.is_empty() {
            format!("{} ({}:)", self.label, self.letter)
        } else {
            format!("{} ({}:)", self.type_name(), self.letter)
        }
    }
    pub fn type_name(&self) -> &'static str {
        match self.drive_type {
            DRIVE_FIXED => "Local Disk",
            DRIVE_REMOVABLE => "USB Drive",
            DRIVE_REMOTE => "Network Drive",
            DRIVE_CDROM => "DVD Drive",
            DRIVE_RAMDISK => "RAM Disk",
            _ => "Drive",
        }
    }
    pub fn used(&self) -> u64 {
        self.total.saturating_sub(self.free)
    }
    pub fn usage(&self) -> f32 {
        if self.total == 0 {
            0.0
        } else {
            self.used() as f32 / self.total as f32
        }
    }
}

#[derive(Clone, Debug)]
pub struct Entry {
    pub name: String,
    pub path: PathBuf,
    pub is_dir: bool,
    pub size: u64,
    pub modified: Option<SystemTime>,
    pub created: Option<SystemTime>,
    pub kind: FileKind,
    pub type_name: String,
    pub is_hidden: bool,
    pub is_system: bool,
    pub is_symlink: bool,
    pub folder_size: Option<u64>,
    pub parent: Option<PathBuf>,
    pub drive: Option<DriveInfo>,
}

impl Entry {
    pub fn display_size(&self) -> String {
        if self.is_dir {
            match self.folder_size {
                Some(s) => format_size(s),
                None => String::new(),
            }
        } else {
            format_size(self.size)
        }
    }
    pub fn effective_size(&self) -> u64 {
        if self.is_dir {
            self.folder_size.unwrap_or(0)
        } else {
            self.size
        }
    }
}

#[derive(Clone, Debug)]
pub struct KnownFolder {
    pub key: &'static str,
    pub name: String,
    pub path: PathBuf,
    pub glyph: char,
}

#[derive(Clone, Debug)]
pub struct RecentItem {
    pub name: String,
    pub path: PathBuf,
    pub modified: Option<SystemTime>,
    pub kind: FileKind,
}

#[derive(Clone, Debug)]
pub struct GalleryItem {
    pub path: PathBuf,
    pub name: String,
    pub modified: Option<SystemTime>,
    pub size: u64,
}

pub fn known_folder(id: &windows::core::GUID) -> Option<PathBuf> {
    unsafe {
        let pw: PWSTR = SHGetKnownFolderPath(id, KF_FLAG_DEFAULT, None).ok()?;
        let s = pw.to_string().ok()?;
        CoTaskMemFree(Some(pw.0 as *const c_void));
        if s.is_empty() {
            None
        } else {
            Some(PathBuf::from(s))
        }
    }
}

pub fn known_folders() -> Vec<KnownFolder> {
    let defs: [(&'static str, &'static str, &windows::core::GUID, char); 6] = [
        ("desktop", "Desktop", &FOLDERID_Desktop, glyph::DESKTOP),
        ("downloads", "Downloads", &FOLDERID_Downloads, glyph::DOWNLOAD),
        ("documents", "Documents", &FOLDERID_Documents, glyph::DOCUMENT),
        ("pictures", "Pictures", &FOLDERID_Pictures, glyph::PICTURE),
        ("music", "Music", &FOLDERID_Music, glyph::MUSIC),
        ("videos", "Videos", &FOLDERID_Videos, glyph::VIDEO),
    ];
    let mut out = Vec::new();
    for (key, name, id, g) in defs {
        if let Some(path) = known_folder(id) {
            out.push(KnownFolder { key, name: name.to_string(), path, glyph: g });
        }
    }
    out
}

pub fn user_profile() -> PathBuf {
    known_folder(&FOLDERID_Profile).unwrap_or_else(|| PathBuf::from("C:\\Users\\User"))
}

pub fn recent_folder() -> PathBuf {
    if let Ok(appdata) = std::env::var("APPDATA") {
        PathBuf::from(appdata).join("Microsoft\\Windows\\Recent")
    } else {
        user_profile().join("AppData\\Roaming\\Microsoft\\Windows\\Recent")
    }
}

pub fn config_dir() -> PathBuf {
    if let Ok(appdata) = std::env::var("APPDATA") {
        PathBuf::from(appdata).join("Xplor")
    } else {
        user_profile().join("AppData\\Roaming\\Xplor")
    }
}

pub fn drives() -> Vec<DriveInfo> {
    let mut out = Vec::new();
    let mask = unsafe { GetLogicalDrives() };
    for i in 0..26u32 {
        if mask & (1 << i) == 0 {
            continue;
        }
        let letter = (b'A' + i as u8) as char;
        let root = format!("{}:\\", letter);
        let wide: Vec<u16> = root.encode_utf16().chain(std::iter::once(0)).collect();
        let dtype = unsafe { GetDriveTypeW(PCWSTR(wide.as_ptr())) };
        if dtype == 0 || dtype == 1 {
            continue;
        }
        let mut label_buf = [0u16; 261];
        let mut fs_buf = [0u16; 64];
        let _ = unsafe {
            GetVolumeInformationW(
                PCWSTR(wide.as_ptr()),
                Some(&mut label_buf),
                None,
                None,
                None,
                Some(&mut fs_buf),
            )
        };
        let label = String::from_utf16_lossy(
            &label_buf[..label_buf.iter().position(|&c| c == 0).unwrap_or(0)],
        );
        let fs = String::from_utf16_lossy(
            &fs_buf[..fs_buf.iter().position(|&c| c == 0).unwrap_or(0)],
        );
        let mut free = 0u64;
        let mut total = 0u64;
        let _ = unsafe {
            GetDiskFreeSpaceExW(
                PCWSTR(wide.as_ptr()),
                Some(&mut free),
                Some(&mut total),
                None,
            )
        };
        out.push(DriveInfo {
            letter,
            path: PathBuf::from(&root),
            label,
            fs,
            total,
            free,
            drive_type: dtype,
        });
    }
    out
}

pub fn extension_of(name: &str) -> String {
    match name.rfind('.') {
        Some(idx) if idx > 0 && idx + 1 < name.len() => name[idx + 1..].to_ascii_lowercase(),
        _ => String::new(),
    }
}

pub fn split_name_ext(name: &str, is_dir: bool) -> (&str, &str) {
    if is_dir {
        return (name, "");
    }
    match name.rfind('.') {
        Some(idx) if idx > 0 => (&name[..idx], &name[idx..]),
        _ => (name, ""),
    }
}

pub fn is_image_ext(ext: &str) -> bool {
    matches!(ext, "png" | "jpg" | "jpeg" | "jfif" | "gif" | "bmp" | "webp" | "tif" | "tiff" | "ico" | "heic" | "heif")
}
pub fn is_video_ext(ext: &str) -> bool {
    matches!(ext, "mp4" | "mkv" | "avi" | "mov" | "wmv" | "flv" | "webm" | "m4v" | "mpg" | "mpeg" | "3gp" | "ts")
}
pub fn is_audio_ext(ext: &str) -> bool {
    matches!(ext, "mp3" | "wav" | "flac" | "aac" | "ogg" | "m4a" | "wma" | "opus" | "aiff" | "mid" | "midi")
}
pub fn is_archive_ext(ext: &str) -> bool {
    matches!(ext, "zip" | "rar" | "7z" | "tar" | "gz" | "bz2" | "xz" | "iso" | "cab" | "tgz" | "zst")
}
pub fn is_code_ext(ext: &str) -> bool {
    matches!(ext, "rs" | "js" | "jsx" | "ts" | "tsx" | "py" | "java" | "c" | "cpp" | "cc" | "h" | "hpp" | "cs" | "go" | "rb" | "php" | "html" | "htm" | "css" | "scss" | "json" | "xml" | "yaml" | "yml" | "toml" | "sql" | "sh" | "bat" | "cmd" | "ps1" | "lua" | "swift" | "kt" | "dart" | "vue" | "svelte" | "md" | "mdx")
}
pub fn is_text_ext(ext: &str) -> bool {
    matches!(ext, "txt" | "md" | "markdown" | "log" | "ini" | "cfg" | "conf" | "csv" | "tsv" | "json" | "xml" | "yaml" | "yml" | "toml" | "rs" | "js" | "jsx" | "ts" | "tsx" | "py" | "java" | "c" | "cpp" | "h" | "hpp" | "cs" | "go" | "rb" | "php" | "html" | "htm" | "css" | "scss" | "sql" | "sh" | "bat" | "cmd" | "ps1" | "lua" | "swift" | "kt" | "dart" | "vue" | "svelte" | "gitignore" | "env" | "editorconfig" | "lock" | "srt" | "vtt")
}
pub fn is_executable_ext(ext: &str) -> bool {
    matches!(ext, "exe" | "msi" | "com" | "scr" | "appx" | "msix" | "lnk" | "url")
}

pub fn kind_for(name: &str, is_dir: bool) -> FileKind {
    if is_dir {
        return FileKind::Folder;
    }
    let ext = extension_of(name);
    if ext == "lnk" || ext == "url" {
        return FileKind::Shortcut;
    }
    if is_image_ext(&ext) {
        return FileKind::Image;
    }
    if is_video_ext(&ext) {
        return FileKind::Video;
    }
    if is_audio_ext(&ext) {
        return FileKind::Audio;
    }
    if is_archive_ext(&ext) {
        return FileKind::Archive;
    }
    if is_executable_ext(&ext) {
        return FileKind::Executable;
    }
    if is_code_ext(&ext) {
        return FileKind::Code;
    }
    if is_text_ext(&ext) || matches!(ext.as_str(), "pdf" | "doc" | "docx" | "xls" | "xlsx" | "ppt" | "pptx" | "rtf" | "odt" | "ods" | "odp" | "epub" | "mobi") {
        return FileKind::Document;
    }
    FileKind::Other
}

pub fn type_name_for(name: &str, is_dir: bool, kind: FileKind) -> String {
    if is_dir {
        return "File folder".to_string();
    }
    let ext = extension_of(name);
    let s = match ext.as_str() {
        "txt" => "Text Document",
        "md" | "markdown" => "Markdown File",
        "pdf" => "PDF Document",
        "doc" => "Microsoft Word 97-2003 Document",
        "docx" => "Microsoft Word Document",
        "xls" => "Microsoft Excel 97-2003 Worksheet",
        "xlsx" => "Microsoft Excel Worksheet",
        "ppt" => "Microsoft PowerPoint 97-2003 Presentation",
        "pptx" => "Microsoft PowerPoint Presentation",
        "rtf" => "Rich Text Format",
        "odt" => "OpenDocument Text",
        "ods" => "OpenDocument Spreadsheet",
        "odp" => "OpenDocument Presentation",
        "epub" => "EPUB Document",
        "png" => "PNG File",
        "jpg" | "jpeg" | "jfif" => "JPEG Image",
        "gif" => "GIF Image",
        "bmp" => "Bitmap Image",
        "webp" => "WebP Image",
        "tif" | "tiff" => "TIFF Image",
        "ico" => "Icon",
        "svg" => "SVG Document",
        "heic" | "heif" => "HEIF Image",
        "mp4" | "m4v" => "MP4 Video",
        "mkv" => "MKV Video",
        "avi" => "AVI Video",
        "mov" => "QuickTime Movie",
        "wmv" => "Windows Media Video",
        "webm" => "WebM Video",
        "flv" => "Flash Video",
        "mp3" => "MP3 Audio",
        "wav" => "WAV Audio",
        "flac" => "FLAC Audio",
        "aac" => "AAC Audio",
        "ogg" => "OGG Audio",
        "m4a" => "M4A Audio",
        "wma" => "Windows Media Audio",
        "zip" => "Compressed (zipped) Folder",
        "rar" => "RAR Archive",
        "7z" => "7-Zip Archive",
        "tar" => "TAR Archive",
        "gz" => "GZip Archive",
        "iso" => "Disc Image File",
        "exe" => "Application",
        "msi" => "Windows Installer Package",
        "dll" => "Application Extension",
        "sys" => "System File",
        "lnk" => "Shortcut",
        "url" => "Internet Shortcut",
        "bat" => "Windows Batch File",
        "cmd" => "Windows Command Script",
        "ps1" => "PowerShell Script",
        "sh" => "Shell Script",
        "js" | "mjs" | "cjs" => "JavaScript File",
        "jsx" => "React JavaScript File",
        "ts" => "TypeScript File",
        "tsx" => "React TypeScript File",
        "json" => "JSON File",
        "xml" => "XML Document",
        "html" | "htm" => "HTML Document",
        "css" => "CSS File",
        "scss" => "SCSS File",
        "py" => "Python Source File",
        "rs" => "Rust Source File",
        "go" => "Go Source File",
        "java" => "Java Source File",
        "c" => "C Source File",
        "cpp" | "cc" => "C++ Source File",
        "h" | "hpp" => "C/C++ Header File",
        "cs" => "C# Source File",
        "rb" => "Ruby Source File",
        "php" => "PHP File",
        "sql" => "SQL File",
        "yaml" | "yml" => "YAML File",
        "toml" => "TOML File",
        "ini" | "cfg" | "conf" => "Configuration Settings",
        "log" => "Log File",
        "csv" => "CSV File",
        "ttf" | "otf" => "Font File",
        "woff" | "woff2" => "Web Font",
        "reg" => "Registration Entries",
        "db" | "sqlite" => "Database File",
        "apk" => "Android Package",
        "torrent" => "Torrent File",
        _ => {
            return match kind {
                FileKind::Folder => "File folder".to_string(),
                FileKind::Image => "Image File".to_string(),
                FileKind::Video => "Video File".to_string(),
                FileKind::Audio => "Audio File".to_string(),
                FileKind::Archive => "Archive".to_string(),
                FileKind::Code => "Source File".to_string(),
                FileKind::Executable => "Application".to_string(),
                FileKind::Shortcut => "Shortcut".to_string(),
                FileKind::Document => "Document".to_string(),
                _ => {
                    if ext.is_empty() {
                        "File".to_string()
                    } else {
                        format!("{} File", ext.to_ascii_uppercase())
                    }
                }
            };
        }
    };
    s.to_string()
}

fn entry_from_meta(name: String, path: PathBuf, meta: fs::Metadata, parent: Option<PathBuf>) -> Entry {
    let attrs = meta.file_attributes();
    let is_dir = meta.is_dir();
    let is_hidden = attrs & FILE_ATTRIBUTE_HIDDEN.0 != 0;
    let is_system = attrs & FILE_ATTRIBUTE_SYSTEM.0 != 0;
    let is_symlink = meta.file_type().is_symlink() || (attrs & FILE_ATTRIBUTE_REPARSE_POINT.0 != 0);
    let kind = kind_for(&name, is_dir);
    let type_name = type_name_for(&name, is_dir, kind);
    Entry {
        name,
        path,
        is_dir,
        size: if is_dir { 0 } else { meta.len() },
        modified: meta.modified().ok(),
        created: meta.created().ok(),
        kind,
        type_name,
        is_hidden,
        is_system,
        is_symlink,
        folder_size: None,
        parent,
        drive: None,
    }
}

pub fn entry_for_path(path: &Path) -> Option<Entry> {
    let meta = fs::metadata(path).ok()?;
    let name = path.file_name()?.to_string_lossy().into_owned();
    Some(entry_from_meta(
        name,
        path.to_path_buf(),
        meta,
        path.parent().map(|p| p.to_path_buf()),
    ))
}

fn entry_from_dir_entry(entry: &fs::DirEntry, parent: Option<PathBuf>) -> Option<Entry> {
    let name = entry.file_name().to_string_lossy().into_owned();
    let meta = match entry.metadata() {
        Ok(m) => m,
        Err(_) => match fs::symlink_metadata(entry.path()) {
            Ok(m) => m,
            Err(_) => return None,
        },
    };
    Some(entry_from_meta(name, entry.path(), meta, parent))
}

pub fn list_directory(path: &Path, show_hidden: bool) -> Result<Vec<Entry>, String> {
    let rd = fs::read_dir(path).map_err(|e| friendly_io_error(&e, path))?;
    let mut out = Vec::new();
    for item in rd.flatten() {
        if let Some(e) = entry_from_dir_entry(&item, None) {
            if !show_hidden && (e.is_hidden || e.is_system) {
                continue;
            }
            out.push(e);
        }
    }
    Ok(out)
}

pub fn list_subfolders(path: &Path, limit: usize) -> Vec<PathBuf> {
    let Ok(rd) = fs::read_dir(path) else {
        return Vec::new();
    };
    let mut out: Vec<(String, PathBuf)> = Vec::new();
    for item in rd.flatten() {
        let Ok(meta) = item.metadata() else {
            continue;
        };
        if !meta.is_dir() {
            continue;
        }
        let attrs = meta.file_attributes();
        if attrs & FILE_ATTRIBUTE_REPARSE_POINT.0 != 0 {
            continue;
        }
        if attrs & (FILE_ATTRIBUTE_HIDDEN.0 | FILE_ATTRIBUTE_SYSTEM.0) != 0 {
            continue;
        }
        let name = item.file_name().to_string_lossy().into_owned();
        out.push((name, item.path()));
        if out.len() >= limit * 2 {
            break;
        }
    }
    out.sort_by(|a, b| cmp_logical(&a.0, &b.0));
    out.truncate(limit);
    out.into_iter().map(|(_, p)| p).collect()
}

pub fn has_subdirs(path: &Path) -> bool {
    let Ok(rd) = fs::read_dir(path) else {
        return false;
    };
    for item in rd.flatten() {
        let Ok(meta) = item.metadata() else {
            continue;
        };
        if !meta.is_dir() {
            continue;
        }
        let attrs = meta.file_attributes();
        if attrs & FILE_ATTRIBUTE_REPARSE_POINT.0 != 0 {
            continue;
        }
        if attrs & (FILE_ATTRIBUTE_HIDDEN.0 | FILE_ATTRIBUTE_SYSTEM.0) != 0 {
            continue;
        }
        return true;
    }
    false
}

pub fn friendly_io_error(e: &io::Error, path: &Path) -> String {
    match e.kind() {
        io::ErrorKind::PermissionDenied => format!(
            "You don't have permission to access '{}'.",
            path.display()
        ),
        io::ErrorKind::NotFound => format!("'{}' could not be found.", path.display()),
        _ => format!("{}", e),
    }
}

pub fn sort_entries(entries: &mut Vec<Entry>, key: SortKey, asc: bool) {
    entries.sort_by(|a, b| {
        // Folders always come first, like Windows Explorer.
        let dir_ord = b.is_dir.cmp(&a.is_dir);
        if dir_ord != std::cmp::Ordering::Equal {
            return dir_ord;
        }
        let ord = match key {
            SortKey::Name => cmp_logical(&a.name, &b.name),
            SortKey::Modified => a.modified.cmp(&b.modified),
            SortKey::Created => a.created.cmp(&b.created),
            SortKey::Type => a
                .type_name
                .to_lowercase()
                .cmp(&b.type_name.to_lowercase())
                .then_with(|| cmp_logical(&a.name, &b.name)),
            SortKey::Size => a.effective_size().cmp(&b.effective_size()).then_with(|| cmp_logical(&a.name, &b.name)),
            SortKey::Folder => {
                let pa = a.parent.as_ref().map(|p| display_path(p)).unwrap_or_default();
                let pb = b.parent.as_ref().map(|p| display_path(p)).unwrap_or_default();
                cmp_logical(&pa, &pb).then_with(|| cmp_logical(&a.name, &b.name))
            }
        };
        if asc {
            ord
        } else {
            ord.reverse()
        }
    });
}

pub fn cmp_logical(a: &str, b: &str) -> std::cmp::Ordering {
    let wa: Vec<u16> = a.encode_utf16().chain(std::iter::once(0)).collect();
    let wb: Vec<u16> = b.encode_utf16().chain(std::iter::once(0)).collect();
    let r = unsafe { StrCmpLogicalW(PCWSTR(wa.as_ptr()), PCWSTR(wb.as_ptr())) };
    r.cmp(&0)
}

pub fn format_size(bytes: u64) -> String {
    if bytes == 0 {
        return "0 KB".to_string();
    }
    if bytes < 1024 {
        return "1 KB".to_string();
    }
    let units = ["KB", "MB", "GB", "TB", "PB"];
    let mut value = bytes as f64 / 1024.0;
    let mut idx = 0usize;
    while value >= 1024.0 && idx + 1 < units.len() {
        value /= 1024.0;
        idx += 1;
    }
    if value < 10.0 {
        format!("{:.1} {}", value, units[idx])
    } else if value < 100.0 {
        format!("{:.1} {}", value, units[idx])
    } else {
        format!("{} {}", format_count(value.round() as usize), units[idx])
    }
}

pub fn format_count(n: usize) -> String {
    let s = n.to_string();
    let mut out = String::new();
    let len = s.len();
    for (i, ch) in s.chars().enumerate() {
        if i > 0 && (len - i) % 3 == 0 {
            out.push(',');
        }
        out.push(ch);
    }
    out
}

pub fn format_datetime(t: Option<SystemTime>) -> String {
    let Some(t) = t else {
        return String::new();
    };
    let d = match t.duration_since(UNIX_EPOCH) {
        Ok(d) => d,
        Err(_) => return String::new(),
    };
    let ticks = d.as_secs() * 10_000_000 + d.subsec_nanos() as u64 / 100 + 116_444_736_000_000_000;
    let ft = FILETIME {
        dwLowDateTime: ticks as u32,
        dwHighDateTime: (ticks >> 32) as u32,
    };
    unsafe {
        let mut local = FILETIME::default();
        if FileTimeToLocalFileTime(&ft, &mut local).is_err() {
            return fallback_datetime(t);
        }
        let mut st = SYSTEMTIME::default();
        if FileTimeToSystemTime(&local, &mut st).is_err() {
            return fallback_datetime(t);
        }
        let mut date_buf = [0u16; 128];
        let mut time_buf = [0u16; 128];
        let n_date = GetDateFormatEx(
            PCWSTR::null(),
            DATE_SHORTDATE,
            Some(&st),
            PCWSTR::null(),
            Some(&mut date_buf),
            None,
        );
        let n_time = GetTimeFormatEx(
            PCWSTR::null(),
            TIME_NOSECONDS,
            Some(&st),
            PCWSTR::null(),
            Some(&mut time_buf),
        );
        if n_date > 0 && n_time > 0 {
            let d = String::from_utf16_lossy(&date_buf[..(n_date as usize).saturating_sub(1)]);
            let tm = String::from_utf16_lossy(&time_buf[..(n_time as usize).saturating_sub(1)]);
            format!("{} {}", d, tm)
        } else {
            fallback_datetime(t)
        }
    }
}

fn fallback_datetime(t: SystemTime) -> String {
    let d = t.duration_since(UNIX_EPOCH).unwrap_or_default();
    let secs = d.as_secs();
    let days = secs / 86400;
    let rem = secs % 86400;
    let (h, m) = (rem / 3600, (rem % 3600) / 60);
    // Civil date from days since 1970-01-01 (Howard Hinnant's algorithm).
    let z = days as i64 + 719468;
    let era = if z >= 0 { z } else { z - 146096 } / 146097;
    let doe = (z - era * 146097) as u64;
    let yoe = (doe - doe / 1460 + doe / 36524 - doe / 146096) / 365;
    let y = yoe as i64 + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let day = doy - (153 * mp + 2) / 5 + 1;
    let month = if mp < 10 { mp + 3 } else { mp - 9 };
    let year = y + if month <= 2 { 1 } else { 0 };
    format!("{:04}-{:02}-{:02} {:02}:{:02}", year, month, day, h, m)
}

pub fn format_relative(t: Option<SystemTime>) -> String {
    let Some(t) = t else {
        return String::new();
    };
    let now = SystemTime::now();
    match now.duration_since(t) {
        Ok(age) => {
            let secs = age.as_secs();
            if secs < 60 {
                "Just now".to_string()
            } else if secs < 3600 {
                format!("{} min ago", secs / 60)
            } else if secs < 86400 {
                let h = secs / 3600;
                format!("{} hour{} ago", h, if h == 1 { "" } else { "s" })
            } else if secs < 86400 * 2 {
                "Yesterday".to_string()
            } else if secs < 86400 * 7 {
                format!("{} days ago", secs / 86400)
            } else {
                format_datetime(Some(t))
            }
        }
        Err(_) => format_datetime(Some(t)),
    }
}

pub fn display_path(path: &Path) -> String {
    let s = path.to_string_lossy();
    s.strip_prefix("\\\\?\\").unwrap_or(&s).to_string()
}

pub fn location_title(loc: &Location) -> String {
    match loc {
        Location::Home => "Home".to_string(),
        Location::Gallery => "Gallery".to_string(),
        Location::ThisPc => "This PC".to_string(),
        Location::Analysis(_) => "Disk Analysis".to_string(),
        Location::Folder(p) => {
            if let Some(name) = p.file_name() {
                let n = name.to_string_lossy().into_owned();
                if !n.is_empty() {
                    return n;
                }
            }
            // Drive root
            let s = display_path(p);
            let letter = s.chars().next().unwrap_or('C');
            if let Some(d) = drives().into_iter().find(|d| d.letter == letter) {
                d.display_name()
            } else {
                s
            }
        }
    }
}

pub fn parent_location(path: &Path) -> Option<PathBuf> {
    path.parent().map(|p| {
        if p.as_os_str().is_empty() {
            PathBuf::from("C:\\")
        } else {
            p.to_path_buf()
        }
    })
}

#[derive(Clone, Debug)]
pub struct Breadcrumb {
    pub name: String,
    pub path: PathBuf,
    pub is_drive: bool,
}

pub fn breadcrumbs(path: &Path) -> Vec<Breadcrumb> {
    let mut out = Vec::new();
    let s = display_path(path);
    let bytes = s.as_bytes();
    if bytes.len() >= 2 && bytes[1] == b':' {
        let letter = s.chars().next().unwrap_or('C');
        let root = format!("{}:\\", letter);
        let name = drives()
            .into_iter()
            .find(|d| d.letter == letter)
            .map(|d| d.display_name())
            .unwrap_or_else(|| format!("Local Disk ({}:)", letter));
        out.push(Breadcrumb { name, path: PathBuf::from(&root), is_drive: true });
        let rest = s[3..].trim_matches('\\');
        let mut cur = PathBuf::from(&root);
        for part in rest.split('\\').filter(|p| !p.is_empty()) {
            cur.push(part);
            out.push(Breadcrumb { name: part.to_string(), path: cur.clone(), is_drive: false });
        }
    } else if s.starts_with("\\\\") {
        let parts: Vec<&str> = s.trim_start_matches('\\').split('\\').filter(|p| !p.is_empty()).collect();
        if parts.len() >= 2 {
            let root = format!("\\\\{}\\{}", parts[0], parts[1]);
            out.push(Breadcrumb { name: format!("{}\\{}", parts[0], parts[1]), path: PathBuf::from(&root), is_drive: true });
            let mut cur = PathBuf::from(&root);
            for part in &parts[2..] {
                cur.push(part);
                out.push(Breadcrumb { name: part.to_string(), path: cur.clone(), is_drive: false });
            }
        }
    } else {
        let mut cur = PathBuf::new();
        for comp in path.components() {
            cur.push(comp.as_os_str());
            let name = match comp {
                Component::Prefix(_) => display_path(&cur),
                Component::RootDir => "\\".to_string(),
                Component::Normal(n) => n.to_string_lossy().into_owned(),
                _ => continue,
            };
            out.push(Breadcrumb { name, path: cur.clone(), is_drive: false });
        }
    }
    out
}

pub fn resolve_path(input: &str, current: &Path) -> Option<PathBuf> {
    let mut s = input.trim().trim_matches('"').to_string();
    if s.is_empty() {
        return None;
    }
    // Expand %ENV% variables.
    while let Some(start) = s.find('%') {
        if let Some(end_rel) = s[start + 1..].find('%') {
            let end = start + 1 + end_rel;
            let var = &s[start + 1..end];
            if !var.is_empty() {
                if let Ok(val) = std::env::var(var) {
                    s.replace_range(start..=end, &val);
                    continue;
                }
            }
        }
        break;
    }
    if s == "~" || s.starts_with("~\\") || s.starts_with("~/") {
        let home = user_profile();
        s = if s.len() <= 1 {
            home.to_string_lossy().into_owned()
        } else {
            format!("{}\\{}", home.display(), &s[2..])
        };
    }
    let p = PathBuf::from(&s);
    let candidate = if p.is_absolute() {
        p
    } else {
        current.join(p)
    };
    if candidate.exists() {
        Some(candidate)
    } else {
        None
    }
}

pub fn unique_destination(dir: &Path, name: &str, is_dir: bool) -> PathBuf {
    let first = dir.join(name);
    if !first.exists() {
        return first;
    }
    let (base, ext) = if is_dir {
        (name, "")
    } else {
        match name.rfind('.') {
            Some(idx) if idx > 0 => (&name[..idx], &name[idx..]),
            _ => (name, ""),
        }
    };
    for i in 1..10000 {
        let candidate_name = if i == 1 {
            format!("{} - Copy{}", base, ext)
        } else {
            format!("{} - Copy ({}){}", base, i, ext)
        };
        let p = dir.join(candidate_name);
        if !p.exists() {
            return p;
        }
    }
    dir.join(format!("{} - Copy {}", base, std::process::id()))
}

pub fn copy_recursive(src: &Path, dst: &Path) -> io::Result<()> {
    let meta = fs::symlink_metadata(src)?;
    if meta.is_dir() {
        fs::create_dir_all(dst)?;
        for entry in fs::read_dir(src)? {
            let entry = entry?;
            let name = entry.file_name();
            copy_recursive(&entry.path(), &dst.join(name))?;
        }
        Ok(())
    } else {
        if let Some(parent) = dst.parent() {
            fs::create_dir_all(parent)?;
        }
        fs::copy(src, dst)?;
        Ok(())
    }
}

pub fn paste_paths(sources: &[PathBuf], dest_dir: &Path, cut: bool) -> Result<Vec<PathBuf>, String> {
    let mut created = Vec::new();
    let mut errors = Vec::new();
    for src in sources {
        if !src.exists() {
            errors.push(format!("'{}' no longer exists", src.display()));
            continue;
        }
        let name = src.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
        if name.is_empty() {
            continue;
        }
        let is_dir = src.is_dir();
        if cut {
            if let Some(parent) = src.parent() {
                if parent == dest_dir {
                    created.push(src.clone());
                    continue;
                }
            }
            if is_dir && dest_dir.starts_with(src) {
                errors.push(format!("Cannot move '{}' into itself", name));
                continue;
            }
            let target = if dest_dir.join(&name).exists() {
                unique_destination(dest_dir, &name, is_dir)
            } else {
                dest_dir.join(&name)
            };
            match fs::rename(src, &target) {
                Ok(_) => created.push(target),
                Err(_) => match copy_recursive(src, &target) {
                    Ok(_) => {
                        if is_dir {
                            let _ = fs::remove_dir_all(src);
                        } else {
                            let _ = fs::remove_file(src);
                        }
                        created.push(target);
                    }
                    Err(e) => errors.push(format!("{}: {}", name, e)),
                },
            }
        } else {
            if is_dir && dest_dir.starts_with(src) {
                errors.push(format!("Cannot copy '{}' into itself", name));
                continue;
            }
            let target = unique_destination(dest_dir, &name, is_dir);
            match copy_recursive(src, &target) {
                Ok(_) => created.push(target),
                Err(e) => errors.push(format!("{}: {}", name, e)),
            }
        }
    }
    if errors.is_empty() {
        Ok(created)
    } else {
        Err(errors.join("\n"))
    }
}

pub fn delete_to_recycle_bin(hwnd: HWND, paths: &[PathBuf]) -> Result<(), String> {
    if paths.is_empty() {
        return Ok(());
    }
    let mut buf: Vec<u16> = Vec::new();
    for p in paths {
        let s = display_path(p);
        buf.extend(s.encode_utf16());
        buf.push(0);
    }
    buf.push(0);
    let flags = (FOF_ALLOWUNDO.0 | FOF_NOCONFIRMATION.0 | FOF_NOERRORUI.0 | FOF_SILENT.0) as u16;
    let mut op = SHFILEOPSTRUCTW {
        hwnd,
        wFunc: FO_DELETE,
        pFrom: PCWSTR(buf.as_ptr()),
        pTo: PCWSTR::null(),
        fFlags: flags,
        ..Default::default()
    };
    let r = unsafe { SHFileOperationW(&mut op) };
    if r == 0 {
        Ok(())
    } else {
        Err(format!("Could not move the item(s) to the Recycle Bin (code {}).", r))
    }
}

pub fn delete_permanent(paths: &[PathBuf]) -> Result<(), String> {
    let mut errors = Vec::new();
    for p in paths {
        let res = if p.is_dir() {
            fs::remove_dir_all(p)
        } else {
            fs::remove_file(p)
        };
        if let Err(e) = res {
            errors.push(format!("{}: {}", p.display(), e));
        }
    }
    if errors.is_empty() {
        Ok(())
    } else {
        Err(errors.join("\n"))
    }
}

pub fn open_with_shell(path: &Path) -> Result<(), String> {
    let file: Vec<u16> = path.as_os_str().encode_wide().chain(std::iter::once(0)).collect();
    let op: Vec<u16> = "open\0".encode_utf16().collect();
    let h = unsafe {
        ShellExecuteW(
            HWND(std::ptr::null_mut()),
            PCWSTR(op.as_ptr()),
            PCWSTR(file.as_ptr()),
            PCWSTR::null(),
            PCWSTR::null(),
            SW_SHOWNORMAL,
        )
    };
    if h.0 as isize > 32 {
        Ok(())
    } else {
        Err(format!("Windows could not open '{}'.", path.display()))
    }
}

pub fn open_with_dialog(path: &Path) -> Result<(), String> {
    let file: Vec<u16> = path.as_os_str().encode_wide().chain(std::iter::once(0)).collect();
    let info = OPENASINFO {
        pcszFile: PCWSTR(file.as_ptr()),
        pcszClass: PCWSTR::null(),
        oaifInFlags: OAIF_ALLOW_REGISTRATION | OAIF_EXEC,
    };
    let hr = unsafe { SHOpenWithDialog(HWND(std::ptr::null_mut()), &info) };
    if hr.is_ok() {
        Ok(())
    } else {
        Err(format!("Windows could not open 'Open with' for '{}'.", path.display()))
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum NativeMenuAction {
    Invoked,
    Dismissed,
    OpenInXplor,
    QuickLook,
    OpenWith,
    OpenInNewTab,
    CopyPath,
    Analyze,
    CustomMenu,
}

const NATIVE_CMD_OPEN_IN_XPLOR: usize = 0x8001;
const NATIVE_CMD_OPEN_WITH: usize = 0x8002;
const NATIVE_CMD_OPEN_IN_NEW_TAB: usize = 0x8003;
const NATIVE_CMD_COPY_PATH: usize = 0x8004;
const NATIVE_CMD_ANALYZE: usize = 0x8005;
const NATIVE_CMD_CUSTOM_MENU: usize = 0x8006;
const NATIVE_CMD_QUICK_LOOK: usize = 0x8007;
const MENU_SUBCLASS_ID: usize = 0x5850;

thread_local! {
    static MENU_CONTEXT: std::cell::RefCell<Option<IContextMenu2>> = const { std::cell::RefCell::new(None) };
}

unsafe extern "system" fn menu_subclass_proc(
    hwnd: HWND,
    umsg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
    _uidsubclass: usize,
    _dwrefdata: usize,
) -> LRESULT {
    if matches!(umsg, WM_INITMENUPOPUP | WM_DRAWITEM | WM_MEASUREITEM | WM_MENUCHAR) {
        let handled = MENU_CONTEXT.with(|cell| {
            let borrow = cell.borrow();
            let Some(cm2) = borrow.as_ref() else {
                return None;
            };
            if cm2.HandleMenuMsg(umsg, WPARAM(wparam.0), LPARAM(lparam.0)).is_ok() {
                return Some(LRESULT(0));
            }
            None
        });
        if let Some(result) = handled {
            return result;
        }
    }
    DefSubclassProc(hwnd, umsg, wparam, lparam)
}

pub fn show_windows_context_menu(
    hwnd_raw: isize,
    paths: &[PathBuf],
    x: i32,
    y: i32,
) -> Result<NativeMenuAction, String> {
    if paths.is_empty() {
        return Err("No items selected.".to_string());
    }
    let first_parent = paths[0].parent().map(|p| p.to_path_buf());
    if paths.iter().any(|p| p.parent().map(|q| q.to_path_buf()) != first_parent) {
        return Err("Native menu needs items from one folder.".to_string());
    }
    let hwnd = HWND(hwnd_raw as *mut c_void);
    unsafe {
        let init = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
        let should_uninit = init.is_ok();
        let result = (|| -> Result<NativeMenuAction, String> {
            let mut full_pidls: Vec<*mut ITEMIDLIST> = Vec::new();
            let mut child_pidls: Vec<*const ITEMIDLIST> = Vec::new();
            let mut parent: Option<IShellFolder> = None;
            let parse_result = (|| -> Result<(), String> {
                for path in paths {
                    let wide: Vec<u16> = path.as_os_str().encode_wide().chain(std::iter::once(0)).collect();
                    let mut pidl: *mut ITEMIDLIST = std::ptr::null_mut();
                    SHParseDisplayName(
                        PCWSTR(wide.as_ptr()),
                        None::<&windows::Win32::System::Com::IBindCtx>,
                        &mut pidl,
                        0,
                        None,
                    )
                    .map_err(|e| format!("Could not resolve '{}': {}", path.display(), e))?;
                    if pidl.is_null() {
                        return Err(format!("Could not resolve '{}'.", path.display()));
                    }
                    full_pidls.push(pidl);
                    let mut child: *mut ITEMIDLIST = std::ptr::null_mut();
                    let p: IShellFolder = SHBindToParent(pidl, Some(&mut child))
                        .map_err(|e| format!("Could not bind '{}': {}", path.display(), e))?;
                    if parent.is_none() {
                        parent = Some(p);
                    }
                    child_pidls.push(child as *const ITEMIDLIST);
                }
                Ok(())
            })();
            if let Err(err) = parse_result {
                for pidl in full_pidls {
                    CoTaskMemFree(Some(pidl as *const c_void));
                }
                return Err(err);
            }
            let parent = parent.ok_or_else(|| "Could not resolve the parent folder.".to_string())?;
            let cm2: Option<IContextMenu2> = parent.GetUIObjectOf(hwnd, &child_pidls, None).ok();
            let cm: IContextMenu = parent
                .GetUIObjectOf(hwnd, &child_pidls, None)
                .map_err(|e| format!("Could not open the Windows context menu: {}", e))?;
            let hmenu = CreatePopupMenu().map_err(|e| format!("Could not create menu: {}", e))?;
            let query = cm.QueryContextMenu(hmenu, 0, 1, 0x7FFF, CMF_NORMAL | CMF_EXPLORE);
            if let Err(e) = query {
                let _ = DestroyMenu(hmenu);
                for pidl in full_pidls {
                    CoTaskMemFree(Some(pidl as *const c_void));
                }
                return Err(format!("Could not build the Windows context menu: {}", e));
            }
            let first_is_dir = paths[0].is_dir();
            let w_open_xplor: Vec<u16> = "Open in Xplor\0".encode_utf16().collect();
            let w_quick_look: Vec<u16> = "Quick Look\0".encode_utf16().collect();
            let w_open_with: Vec<u16> = "Open with...\0".encode_utf16().collect();
            let w_new_tab: Vec<u16> = "Open in new tab\0".encode_utf16().collect();
            let w_copy_path: Vec<u16> = "Copy path\0".encode_utf16().collect();
            let w_analyze: Vec<u16> = "Analyze disk usage\0".encode_utf16().collect();
            let w_more: Vec<u16> = "More Xplor actions...\0".encode_utf16().collect();
            let _ = AppendMenuW(hmenu, MF_SEPARATOR, 0, PCWSTR::null());
            if first_is_dir {
                let _ = AppendMenuW(hmenu, MF_STRING, NATIVE_CMD_OPEN_IN_XPLOR, PCWSTR(w_open_xplor.as_ptr()));
                let _ = AppendMenuW(hmenu, MF_STRING, NATIVE_CMD_OPEN_IN_NEW_TAB, PCWSTR(w_new_tab.as_ptr()));
            } else {
                let _ = AppendMenuW(hmenu, MF_STRING, NATIVE_CMD_QUICK_LOOK, PCWSTR(w_quick_look.as_ptr()));
                let _ = AppendMenuW(hmenu, MF_STRING, NATIVE_CMD_OPEN_WITH, PCWSTR(w_open_with.as_ptr()));
            }
            let _ = AppendMenuW(hmenu, MF_STRING, NATIVE_CMD_COPY_PATH, PCWSTR(w_copy_path.as_ptr()));
            if first_is_dir {
                let _ = AppendMenuW(hmenu, MF_STRING, NATIVE_CMD_ANALYZE, PCWSTR(w_analyze.as_ptr()));
            }
            let _ = AppendMenuW(hmenu, MF_SEPARATOR, 0, PCWSTR::null());
            let _ = AppendMenuW(hmenu, MF_STRING, NATIVE_CMD_CUSTOM_MENU, PCWSTR(w_more.as_ptr()));

            let mut subclassed = false;
            if let Some(c) = cm2 {
                MENU_CONTEXT.with(|cell| {
                    *cell.borrow_mut() = Some(c);
                });
                subclassed = SetWindowSubclass(hwnd, Some(menu_subclass_proc), MENU_SUBCLASS_ID, 0).as_bool();
            }
            let cmd = TrackPopupMenuEx(
                hmenu,
                (TPM_RETURNCMD | TPM_RIGHTBUTTON).0,
                x,
                y,
                hwnd,
                None,
            )
            .0;
            if subclassed {
                let _ = RemoveWindowSubclass(hwnd, Some(menu_subclass_proc), MENU_SUBCLASS_ID);
            }
            MENU_CONTEXT.with(|cell| {
                *cell.borrow_mut() = None;
            });
            let action = if cmd == 0 {
                NativeMenuAction::Dismissed
            } else if cmd >= 0x8000 {
                match cmd as usize {
                    NATIVE_CMD_OPEN_IN_XPLOR => NativeMenuAction::OpenInXplor,
                    NATIVE_CMD_QUICK_LOOK => NativeMenuAction::QuickLook,
                    NATIVE_CMD_OPEN_WITH => NativeMenuAction::OpenWith,
                    NATIVE_CMD_OPEN_IN_NEW_TAB => NativeMenuAction::OpenInNewTab,
                    NATIVE_CMD_COPY_PATH => NativeMenuAction::CopyPath,
                    NATIVE_CMD_ANALYZE => NativeMenuAction::Analyze,
                    NATIVE_CMD_CUSTOM_MENU => NativeMenuAction::CustomMenu,
                    _ => NativeMenuAction::Dismissed,
                }
            } else {
                let info = CMINVOKECOMMANDINFOEX {
                    cbSize: std::mem::size_of::<CMINVOKECOMMANDINFOEX>() as u32,
                    fMask: 0,
                    hwnd,
                    lpVerb: PCSTR((cmd - 1) as usize as *const u8),
                    nShow: SW_SHOWNORMAL.0,
                    ..Default::default()
                };
                let _ = cm.InvokeCommand(&info as *const CMINVOKECOMMANDINFOEX as *const CMINVOKECOMMANDINFO);
                NativeMenuAction::Invoked
            };
            let _ = DestroyMenu(hmenu);
            for pidl in full_pidls {
                CoTaskMemFree(Some(pidl as *const c_void));
            }
            Ok(action)
        })();
        if should_uninit {
            CoUninitialize();
        }
        result
    }
}

pub fn open_in_windows_explorer(path: &Path) -> Result<(), String> {
    let file: Vec<u16> = "explorer.exe\0".encode_utf16().collect();
    let params = format!("/select,\"{}\"", display_path(path));
    let params_w: Vec<u16> = params.encode_utf16().chain(std::iter::once(0)).collect();
    let h = unsafe {
        ShellExecuteW(
            HWND(std::ptr::null_mut()),
            PCWSTR::null(),
            PCWSTR(file.as_ptr()),
            PCWSTR(params_w.as_ptr()),
            PCWSTR::null(),
            SW_SHOWNORMAL,
        )
    };
    if h.0 as isize > 32 {
        Ok(())
    } else {
        Err("Could not open Windows Explorer.".to_string())
    }
}

pub fn open_terminal(path: &Path) -> Result<(), String> {
    if Command::new("wt.exe").arg("-d").arg(path).spawn().is_ok() {
        return Ok(());
    }
    let escaped = display_path(path).replace('\'', "''");
    let script = format!("Set-Location -LiteralPath '{}'", escaped);
    Command::new("powershell.exe")
        .args(["-NoLogo", "-NoExit", "-Command", &script])
        .creation_flags(0x00000010)
        .spawn()
        .map(|_| ())
        .map_err(|e| format!("Could not open a terminal: {}", e))
}

pub fn open_in_vscode(path: &Path) -> Result<(), String> {
    Command::new("code.cmd")
        .arg(path)
        .spawn()
        .map(|_| ())
        .map_err(|e| format!("Could not launch VS Code: {}", e))
}

pub fn clipboard_set_text(text: &str) {
    unsafe {
        if OpenClipboard(HWND(std::ptr::null_mut())).is_err() {
            return;
        }
        let _ = EmptyClipboard();
        let wide: Vec<u16> = text.encode_utf16().chain(std::iter::once(0)).collect();
        let bytes = wide.len() * 2;
        if let Ok(h) = GlobalAlloc(GMEM_MOVEABLE, bytes) {
            let ptr = GlobalLock(h) as *mut u16;
            if !ptr.is_null() {
                std::ptr::copy_nonoverlapping(wide.as_ptr(), ptr, wide.len());
                let _ = GlobalUnlock(h);
                if SetClipboardData(CF_UNICODETEXT.0 as u32, HANDLE(h.0)).is_err() {
                    let _ = GlobalFree(h);
                }
            } else {
                let _ = GlobalFree(h);
            }
        }
        let _ = CloseClipboard();
    }
}

pub fn clipboard_get_text() -> Option<String> {
    unsafe {
        if OpenClipboard(HWND(std::ptr::null_mut())).is_err() {
            return None;
        }
        let mut out = None;
        if let Ok(h) = GetClipboardData(CF_UNICODETEXT.0 as u32) {
            let ptr = GlobalLock(HGLOBAL(h.0)) as *const u16;
            if !ptr.is_null() {
                let mut len = 0usize;
                while *ptr.add(len) != 0 && len < 1_000_000 {
                    len += 1;
                }
                let slice = std::slice::from_raw_parts(ptr, len);
                out = Some(String::from_utf16_lossy(slice));
                let _ = GlobalUnlock(HGLOBAL(h.0));
            }
        }
        let _ = CloseClipboard();
        out
    }
}

#[repr(C)]
struct DropFiles {
    p_files: u32,
    pt_x: i32,
    pt_y: i32,
    f_nc: i32,
    f_wide: i32,
}

pub fn clipboard_set_files(paths: &[PathBuf]) {
    if paths.is_empty() {
        return;
    }
    unsafe {
        if OpenClipboard(HWND(std::ptr::null_mut())).is_err() {
            return;
        }
        let _ = EmptyClipboard();
        let mut wide: Vec<u16> = Vec::new();
        for p in paths {
            wide.extend(display_path(p).encode_utf16());
            wide.push(0);
        }
        wide.push(0);
        let header = DropFiles {
            p_files: std::mem::size_of::<DropFiles>() as u32,
            pt_x: 0,
            pt_y: 0,
            f_nc: 0,
            f_wide: 1,
        };
        let bytes = std::mem::size_of::<DropFiles>() + wide.len() * 2;
        if let Ok(h) = GlobalAlloc(GMEM_MOVEABLE, bytes) {
            let base = GlobalLock(h) as *mut u8;
            if !base.is_null() {
                std::ptr::copy_nonoverlapping(
                    &header as *const DropFiles as *const u8,
                    base,
                    std::mem::size_of::<DropFiles>(),
                );
                std::ptr::copy_nonoverlapping(
                    wide.as_ptr() as *const u8,
                    base.add(std::mem::size_of::<DropFiles>()),
                    wide.len() * 2,
                );
                let _ = GlobalUnlock(h);
                if SetClipboardData(CF_HDROP.0 as u32, HANDLE(h.0)).is_err() {
                    let _ = GlobalFree(h);
                }
            } else {
                let _ = GlobalFree(h);
            }
        }
        // Also expose a plain-text list so pasting into text fields works.
        let text = paths
            .iter()
            .map(|p| display_path(p))
            .collect::<Vec<_>>()
            .join("\r\n");
        let text_w: Vec<u16> = text.encode_utf16().chain(std::iter::once(0)).collect();
        if let Ok(h) = GlobalAlloc(GMEM_MOVEABLE, text_w.len() * 2) {
            let ptr = GlobalLock(h) as *mut u16;
            if !ptr.is_null() {
                std::ptr::copy_nonoverlapping(text_w.as_ptr(), ptr, text_w.len());
                let _ = GlobalUnlock(h);
                if SetClipboardData(CF_UNICODETEXT.0 as u32, HANDLE(h.0)).is_err() {
                    let _ = GlobalFree(h);
                }
            } else {
                let _ = GlobalFree(h);
            }
        }
        let _ = CloseClipboard();
    }
}

pub fn clipboard_get_files() -> Vec<PathBuf> {
    let mut out = Vec::new();
    unsafe {
        if OpenClipboard(HWND(std::ptr::null_mut())).is_err() {
            return out;
        }
        if let Ok(h) = GetClipboardData(CF_HDROP.0 as u32) {
            let base = GlobalLock(HGLOBAL(h.0)) as *const u8;
            if !base.is_null() {
                let header = &*(base as *const DropFiles);
                let start = base.add(header.p_files as usize);
                if header.f_wide != 0 {
                    let ptr = start as *const u16;
                    let mut idx = 0usize;
                    let mut current: Vec<u16> = Vec::new();
                    loop {
                        let c = *ptr.add(idx);
                        idx += 1;
                        if c == 0 {
                            if current.is_empty() {
                                break;
                            }
                            let s = OsString::from_wide(&current);
                            out.push(PathBuf::from(s));
                            current.clear();
                        } else {
                            current.push(c);
                        }
                        if idx > 2_000_000 {
                            break;
                        }
                    }
                }
                let _ = GlobalUnlock(HGLOBAL(h.0));
            }
        }
        let _ = CloseClipboard();
    }
    out
}

pub fn clipboard_has_files() -> bool {
    !clipboard_get_files().is_empty()
}

// ---------------------------------------------------------------------------
// Search
// ---------------------------------------------------------------------------

#[derive(Clone, Debug)]
pub struct SearchQuery {
    pub raw: String,
    pub terms: Vec<String>,
    pub ext: Option<String>,
    pub kind: Option<FileKind>,
    pub min_size: Option<u64>,
    pub max_size: Option<u64>,
}

impl SearchQuery {
    pub fn parse(raw: &str) -> Self {
        let mut q = Self {
            raw: raw.trim().to_string(),
            terms: Vec::new(),
            ext: None,
            kind: None,
            min_size: None,
            max_size: None,
        };
        for token in split_query_tokens(&q.raw) {
            let lower = token.to_ascii_lowercase();
            if let Some(v) = lower.strip_prefix("ext:") {
                let v = v.trim_start_matches('.').trim_start_matches("*.");
                if !v.is_empty() {
                    q.ext = Some(v.to_string());
                }
            } else if let Some(v) = lower.strip_prefix("*.") {
                if !v.is_empty() {
                    q.ext = Some(v.to_string());
                }
            } else if let Some(v) = lower.strip_prefix("kind:") {
                q.kind = match v {
                    "folder" | "folders" => Some(FileKind::Folder),
                    "image" | "images" | "photo" | "photos" => Some(FileKind::Image),
                    "video" | "videos" => Some(FileKind::Video),
                    "audio" | "music" => Some(FileKind::Audio),
                    "doc" | "document" | "documents" => Some(FileKind::Document),
                    "archive" | "archives" | "zip" => Some(FileKind::Archive),
                    "code" | "source" => Some(FileKind::Code),
                    "app" | "exe" | "program" => Some(FileKind::Executable),
                    _ => None,
                };
            } else if let Some(v) = lower.strip_prefix("size:") {
                let (op, rest) = if let Some(r) = v.strip_prefix(">=") {
                    (">=", r)
                } else if let Some(r) = v.strip_prefix("<=") {
                    ("<=", r)
                } else if let Some(r) = v.strip_prefix('>') {
                    (">", r)
                } else if let Some(r) = v.strip_prefix('<') {
                    ("<", r)
                } else {
                    ("", v)
                };
                if let Some(bytes) = parse_size(rest) {
                    match op {
                        ">=" | ">" => q.min_size = Some(bytes),
                        "<=" | "<" => q.max_size = Some(bytes),
                        _ => {
                            q.min_size = Some(bytes);
                            q.max_size = Some(bytes);
                        }
                    }
                }
            } else {
                q.terms.push(lower);
            }
        }
        q
    }

    pub fn is_empty(&self) -> bool {
        self.raw.is_empty()
    }

    pub fn matches_fields(&self, name: &str, is_dir: bool, size: u64, kind: FileKind) -> bool {
        if let Some(ext) = &self.ext {
            if is_dir || extension_of(name) != *ext {
                return false;
            }
        }
        if let Some(k) = self.kind {
            if kind != k {
                return false;
            }
        }
        if self.min_size.is_some() || self.max_size.is_some() {
            if is_dir {
                return false;
            }
            if let Some(min) = self.min_size {
                if size < min {
                    return false;
                }
            }
            if let Some(max) = self.max_size {
                if size > max {
                    return false;
                }
            }
        }
        if !self.terms.is_empty() {
            let lower = name.to_lowercase();
            for term in &self.terms {
                if !lower.contains(term) {
                    return false;
                }
            }
        }
        true
    }

    pub fn matches(&self, e: &Entry) -> bool {
        self.matches_fields(&e.name, e.is_dir, e.size, e.kind)
    }
}

fn split_query_tokens(raw: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut cur = String::new();
    let mut in_quote = false;
    for ch in raw.chars() {
        if ch == '"' {
            in_quote = !in_quote;
            continue;
        }
        if ch.is_whitespace() && !in_quote {
            if !cur.is_empty() {
                out.push(std::mem::take(&mut cur));
            }
        } else {
            cur.push(ch);
        }
    }
    if !cur.is_empty() {
        out.push(cur);
    }
    out
}

fn parse_size(s: &str) -> Option<u64> {
    let s = s.trim();
    if s.is_empty() {
        return None;
    }
    let split = s.find(|c: char| !c.is_ascii_digit() && c != '.').unwrap_or(s.len());
    let num: f64 = s[..split].parse().ok()?;
    let unit = s[split..].trim();
    let mult = match unit {
        "" | "b" => 1.0,
        "k" | "kb" => 1024.0,
        "m" | "mb" => 1024.0 * 1024.0,
        "g" | "gb" => 1024.0 * 1024.0 * 1024.0,
        "t" | "tb" => 1024.0 * 1024.0 * 1024.0 * 1024.0,
        _ => return None,
    };
    Some((num * mult) as u64)
}

#[derive(Debug)]
pub struct SearchMsg {
    pub generation: u64,
    pub batch: Vec<Entry>,
    pub done: bool,
    pub scanned: usize,
    pub error: Option<String>,
}

pub fn spawn_search(
    hwnd_raw: isize,
    generation: u64,
    roots: Vec<PathBuf>,
    query: SearchQuery,
    show_hidden: bool,
    cancel: Arc<AtomicBool>,
    tx: Sender<SearchMsg>,
) {
    struct QueueState {
        queue: VecDeque<PathBuf>,
        active: usize,
        done: bool,
    }
    let shared = Arc::new((
        Mutex::new(QueueState {
            queue: roots.into_iter().collect(),
            active: 0,
            done: false,
        }),
        Condvar::new(),
    ));
    let scanned = Arc::new(AtomicUsize::new(0));
    let total = Arc::new(AtomicUsize::new(0));
    let stop = Arc::new(AtomicBool::new(false));
    let capped = Arc::new(AtomicBool::new(false));
    let finished = Arc::new(AtomicUsize::new(0));
    let workers = std::thread::available_parallelism()
        .map(|n| n.get().clamp(2, 8))
        .unwrap_or(4);
    let max_results = 50_000usize;
    let query = Arc::new(query);
    for _ in 0..workers {
        let shared = shared.clone();
        let scanned = scanned.clone();
        let total = total.clone();
        let stop = stop.clone();
        let capped = capped.clone();
        let finished = finished.clone();
        let cancel = cancel.clone();
        let tx = tx.clone();
        let query = query.clone();
        thread::spawn(move || {
            let mut batch: Vec<Entry> = Vec::new();
            let mut last_send = Instant::now();
            let mut local_scanned = 0usize;
            loop {
                if cancel.load(Ordering::Relaxed) || stop.load(Ordering::Relaxed) {
                    break;
                }
                let dir = {
                    let (lock, cvar) = &*shared;
                    let mut st = lock.lock().unwrap();
                    loop {
                        if cancel.load(Ordering::Relaxed) || stop.load(Ordering::Relaxed) {
                            break None;
                        }
                        if let Some(d) = st.queue.pop_front() {
                            st.active += 1;
                            break Some(d);
                        }
                        if st.active == 0 {
                            st.done = true;
                            cvar.notify_all();
                            break None;
                        }
                        st = cvar.wait(st).unwrap();
                    }
                };
                let Some(dir) = dir else {
                    break;
                };
                let mut subdirs: Vec<PathBuf> = Vec::new();
                if let Ok(rd) = fs::read_dir(&dir) {
                    for item in rd.flatten() {
                        if cancel.load(Ordering::Relaxed) || stop.load(Ordering::Relaxed) {
                            break;
                        }
                        local_scanned += 1;
                        if local_scanned >= 64 {
                            scanned.fetch_add(local_scanned, Ordering::Relaxed);
                            local_scanned = 0;
                        }
                        let name = item.file_name().to_string_lossy().into_owned();
                        let meta = match item.metadata() {
                            Ok(m) => m,
                            Err(_) => match fs::symlink_metadata(item.path()) {
                                Ok(m) => m,
                                Err(_) => continue,
                            },
                        };
                        let attrs = meta.file_attributes();
                        let is_dir = meta.is_dir();
                        let is_hidden = attrs & FILE_ATTRIBUTE_HIDDEN.0 != 0;
                        let is_system = attrs & FILE_ATTRIBUTE_SYSTEM.0 != 0;
                        if !show_hidden && (is_hidden || is_system) {
                            continue;
                        }
                        let is_symlink = meta.file_type().is_symlink()
                            || (attrs & FILE_ATTRIBUTE_REPARSE_POINT.0 != 0);
                        if is_dir && !is_symlink {
                            subdirs.push(item.path());
                        }
                        let size = if is_dir { 0 } else { meta.len() };
                        let kind = kind_for(&name, is_dir);
                        if query.matches_fields(&name, is_dir, size, kind) {
                            let prev = total.fetch_add(1, Ordering::Relaxed);
                            if prev >= max_results {
                                capped.store(true, Ordering::Relaxed);
                                stop.store(true, Ordering::Relaxed);
                                break;
                            }
                            batch.push(entry_from_meta(name, item.path(), meta, Some(dir.clone())));
                        }
                        if batch.len() >= 80 || last_send.elapsed() > Duration::from_millis(120) {
                            let _ = tx.send(SearchMsg {
                                generation,
                                batch: std::mem::take(&mut batch),
                                done: false,
                                scanned: scanned.load(Ordering::Relaxed) + local_scanned,
                                error: None,
                            });
                            let _ = unsafe {
                                PostMessageW(
                                    HWND(hwnd_raw as *mut c_void),
                                    WM_APP_SEARCH,
                                    windows::Win32::Foundation::WPARAM(0),
                                    windows::Win32::Foundation::LPARAM(0),
                                )
                            };
                            last_send = Instant::now();
                        }
                    }
                }
                if !subdirs.is_empty() {
                    let (lock, cvar) = &*shared;
                    let mut st = lock.lock().unwrap();
                    for d in subdirs {
                        st.queue.push_back(d);
                    }
                    cvar.notify_all();
                }
                let (lock, cvar) = &*shared;
                let mut st = lock.lock().unwrap();
                st.active -= 1;
                if st.queue.is_empty() && st.active == 0 {
                    st.done = true;
                }
                cvar.notify_all();
            }
            scanned.fetch_add(local_scanned, Ordering::Relaxed);
            if !batch.is_empty() {
                let _ = tx.send(SearchMsg {
                    generation,
                    batch,
                    done: false,
                    scanned: scanned.load(Ordering::Relaxed),
                    error: None,
                });
                let _ = unsafe {
                    PostMessageW(
                        HWND(hwnd_raw as *mut c_void),
                        WM_APP_SEARCH,
                        windows::Win32::Foundation::WPARAM(0),
                        windows::Win32::Foundation::LPARAM(0),
                    )
                };
            }
            let done_count = finished.fetch_add(1, Ordering::SeqCst) + 1;
            if done_count == workers {
                let error = if capped.load(Ordering::Relaxed) {
                    Some(format!(
                        "Showing the first {} matches. Narrow the search to see more.",
                        max_results
                    ))
                } else {
                    None
                };
                let _ = tx.send(SearchMsg {
                    generation,
                    batch: Vec::new(),
                    done: true,
                    scanned: scanned.load(Ordering::Relaxed),
                    error,
                });
                let _ = unsafe {
                    PostMessageW(
                        HWND(hwnd_raw as *mut c_void),
                        WM_APP_SEARCH,
                        windows::Win32::Foundation::WPARAM(0),
                        windows::Win32::Foundation::LPARAM(0),
                    )
                };
            }
        });
    }
}

// ---------------------------------------------------------------------------
// Folder sizes
// ---------------------------------------------------------------------------

#[derive(Debug)]
pub struct SizeMsg {
    pub generation: u64,
    pub path: PathBuf,
    pub size: u64,
}

pub fn dir_size(path: &Path, cancel: &AtomicBool) -> u64 {
    let mut total = 0u64;
    let mut stack = vec![path.to_path_buf()];
    let mut seen = 0usize;
    while let Some(dir) = stack.pop() {
        if cancel.load(Ordering::Relaxed) {
            return total;
        }
        let Ok(rd) = fs::read_dir(&dir) else {
            continue;
        };
        for item in rd.flatten() {
            seen += 1;
            if seen % 256 == 0 && cancel.load(Ordering::Relaxed) {
                return total;
            }
            let Ok(meta) = item.metadata() else {
                continue;
            };
            let attrs = meta.file_attributes();
            if attrs & FILE_ATTRIBUTE_REPARSE_POINT.0 != 0 {
                continue;
            }
            if meta.is_dir() {
                stack.push(item.path());
            } else {
                total = total.saturating_add(meta.len());
            }
        }
    }
    total
}

pub fn spawn_folder_sizes(
    hwnd_raw: isize,
    generation: u64,
    folders: Vec<PathBuf>,
    cancel: Arc<AtomicBool>,
    tx: Sender<SizeMsg>,
) {
    thread::spawn(move || {
        for folder in folders {
            if cancel.load(Ordering::Relaxed) {
                break;
            }
            let size = dir_size(&folder, &cancel);
            if cancel.load(Ordering::Relaxed) {
                break;
            }
            let _ = tx.send(SizeMsg { generation, path: folder, size });
            let _ = unsafe {
                PostMessageW(
                    HWND(hwnd_raw as *mut c_void),
                    WM_APP_SIZES,
                    windows::Win32::Foundation::WPARAM(0),
                    windows::Win32::Foundation::LPARAM(0),
                )
            };
        }
    });
}

// ---------------------------------------------------------------------------
// SHA-256
// ---------------------------------------------------------------------------

const K: [u32; 64] = [
    0x428a2f98, 0x71374491, 0xb5c0fbcf, 0xe9b5dba5, 0x3956c25b, 0x59f111f1, 0x923f82a4, 0xab1c5ed5,
    0xd807aa98, 0x12835b01, 0x243185be, 0x550c7dc3, 0x72be5d74, 0x80deb1fe, 0x9bdc06a7, 0xc19bf174,
    0xe49b69c1, 0xefbe4786, 0x0fc19dc6, 0x240ca1cc, 0x2de92c6f, 0x4a7484aa, 0x5cb0a9dc, 0x76f988da,
    0x983e5152, 0xa831c66d, 0xb00327c8, 0xbf597fc7, 0xc6e00bf3, 0xd5a79147, 0x06ca6351, 0x14292967,
    0x27b70a85, 0x2e1b2138, 0x4d2c6dfc, 0x53380d13, 0x650a7354, 0x766a0abb, 0x81c2c92e, 0x92722c85,
    0xa2bfe8a1, 0xa81a664b, 0xc24b8b70, 0xc76c51a3, 0xd192e819, 0xd6990624, 0xf40e3585, 0x106aa070,
    0x19a4c116, 0x1e376c08, 0x2748774c, 0x34b0bcb5, 0x391c0cb3, 0x4ed8aa4a, 0x5b9cca4f, 0x682e6ff3,
    0x748f82ee, 0x78a5636f, 0x84c87814, 0x8cc70208, 0x90befffa, 0xa4506ceb, 0xbef9a3f7, 0xc67178f2,
];

fn sha256_transform(state: &mut [u32; 8], block: &[u8; 64]) {
    let mut w = [0u32; 64];
    for i in 0..16 {
        w[i] = u32::from_be_bytes([
            block[i * 4],
            block[i * 4 + 1],
            block[i * 4 + 2],
            block[i * 4 + 3],
        ]);
    }
    for i in 16..64 {
        let s0 = w[i - 15].rotate_right(7) ^ w[i - 15].rotate_right(18) ^ (w[i - 15] >> 3);
        let s1 = w[i - 2].rotate_right(17) ^ w[i - 2].rotate_right(19) ^ (w[i - 2] >> 10);
        w[i] = w[i - 16].wrapping_add(s0).wrapping_add(w[i - 7]).wrapping_add(s1);
    }
    let mut a = state[0];
    let mut b = state[1];
    let mut c = state[2];
    let mut d = state[3];
    let mut e = state[4];
    let mut f = state[5];
    let mut g = state[6];
    let mut h = state[7];
    for i in 0..64 {
        let s1 = e.rotate_right(6) ^ e.rotate_right(11) ^ e.rotate_right(25);
        let ch = (e & f) ^ ((!e) & g);
        let temp1 = h.wrapping_add(s1).wrapping_add(ch).wrapping_add(K[i]).wrapping_add(w[i]);
        let s0 = a.rotate_right(2) ^ a.rotate_right(13) ^ a.rotate_right(22);
        let maj = (a & b) ^ (a & c) ^ (b & c);
        let temp2 = s0.wrapping_add(maj);
        h = g;
        g = f;
        f = e;
        e = d.wrapping_add(temp1);
        d = c;
        c = b;
        b = a;
        a = temp1.wrapping_add(temp2);
    }
    state[0] = state[0].wrapping_add(a);
    state[1] = state[1].wrapping_add(b);
    state[2] = state[2].wrapping_add(c);
    state[3] = state[3].wrapping_add(d);
    state[4] = state[4].wrapping_add(e);
    state[5] = state[5].wrapping_add(f);
    state[6] = state[6].wrapping_add(g);
    state[7] = state[7].wrapping_add(h);
}

pub fn sha256_file(path: &Path, cancel: &AtomicBool) -> Result<String, String> {
    let mut file = fs::File::open(path).map_err(|e| e.to_string())?;
    let mut state: [u32; 8] = [
        0x6a09e667, 0xbb67ae85, 0x3c6ef372, 0xa54ff53a, 0x510e527f, 0x9b05688c, 0x1f83d9ab,
        0x5be0cd19,
    ];
    let mut buf = [0u8; 64 * 1024];
    let mut pending: Vec<u8> = Vec::with_capacity(64 * 1024 + 64);
    let mut total: u64 = 0;
    loop {
        if cancel.load(Ordering::Relaxed) {
            return Err("Cancelled".to_string());
        }
        let n = file.read(&mut buf).map_err(|e| e.to_string())?;
        if n == 0 {
            break;
        }
        total += n as u64;
        pending.extend_from_slice(&buf[..n]);
        let full = pending.len() / 64 * 64;
        for chunk in pending[..full].chunks_exact(64) {
            let mut block = [0u8; 64];
            block.copy_from_slice(chunk);
            sha256_transform(&mut state, &block);
        }
        pending.drain(..full);
    }
    let bit_len = total * 8;
    pending.push(0x80);
    while pending.len() % 64 != 56 {
        pending.push(0);
    }
    pending.extend_from_slice(&bit_len.to_be_bytes());
    for chunk in pending.chunks_exact(64) {
        let mut block = [0u8; 64];
        block.copy_from_slice(chunk);
        sha256_transform(&mut state, &block);
    }
    let mut out = String::with_capacity(64);
    for word in state {
        out.push_str(&format!("{:08x}", word));
    }
    Ok(out)
}

#[derive(Debug)]
pub struct HashMsg {
    pub generation: u64,
    pub path: PathBuf,
    pub result: Result<String, String>,
}

pub fn spawn_hash(
    hwnd_raw: isize,
    generation: u64,
    path: PathBuf,
    cancel: Arc<AtomicBool>,
    tx: Sender<HashMsg>,
) {
    thread::spawn(move || {
        let result = sha256_file(&path, &cancel);
        let _ = tx.send(HashMsg { generation, path, result });
        let _ = unsafe {
            PostMessageW(
                HWND(hwnd_raw as *mut c_void),
                WM_APP_HASH,
                windows::Win32::Foundation::WPARAM(0),
                windows::Win32::Foundation::LPARAM(0),
            )
        };
    });
}

// ---------------------------------------------------------------------------
// Recent files, gallery, preview
// ---------------------------------------------------------------------------

pub fn recent_files(limit: usize) -> Vec<RecentItem> {
    let dir = recent_folder();
    let Ok(rd) = fs::read_dir(&dir) else {
        return Vec::new();
    };
    let mut links: Vec<(PathBuf, Option<SystemTime>)> = Vec::new();
    for item in rd.flatten() {
        let path = item.path();
        if extension_of(&path.to_string_lossy()) != "lnk" {
            continue;
        }
        let modified = item.metadata().ok().and_then(|m| m.modified().ok());
        links.push((path, modified));
    }
    links.sort_by(|a, b| b.1.cmp(&a.1));
    let mut out = Vec::new();
    let mut seen: HashMap<PathBuf, ()> = HashMap::new();
    unsafe {
        for (lnk, _) in links {
            if out.len() >= limit {
                break;
            }
            let Ok(link) = CoCreateInstance::<_, IShellLinkW>(&ShellLink, None, CLSCTX_INPROC_SERVER) else {
                continue;
            };
            let Ok(persist) = link.cast::<IPersistFile>() else {
                continue;
            };
            let wide: Vec<u16> = lnk.as_os_str().encode_wide().chain(std::iter::once(0)).collect();
            if persist.Load(PCWSTR(wide.as_ptr()), STGM_READ).is_err() {
                continue;
            }
            let mut buf = [0u16; 1024];
            if link.GetPath(&mut buf, std::ptr::null_mut(), 0).is_err() {
                continue;
            }
            let len = buf.iter().position(|&c| c == 0).unwrap_or(0);
            if len == 0 {
                continue;
            }
            let target = PathBuf::from(String::from_utf16_lossy(&buf[..len]));
            if !target.is_file() {
                continue;
            }
            if seen.contains_key(&target) {
                continue;
            }
            seen.insert(target.clone(), ());
            let name = target
                .file_name()
                .map(|n| n.to_string_lossy().into_owned())
                .unwrap_or_else(|| "File".to_string());
            let modified = fs::metadata(&target).ok().and_then(|m| m.modified().ok());
            let kind = kind_for(&name, false);
            out.push(RecentItem { name, path: target, modified, kind });
        }
    }
    out
}

pub fn gallery_images(limit: usize) -> Vec<GalleryItem> {
    let Some(pictures) = known_folder(&FOLDERID_Pictures) else {
        return Vec::new();
    };
    let mut out = Vec::new();
    let mut stack = vec![(pictures, 0usize)];
    while let Some((dir, depth)) = stack.pop() {
        let Ok(rd) = fs::read_dir(&dir) else {
            continue;
        };
        for item in rd.flatten() {
            let Ok(meta) = item.metadata() else {
                continue;
            };
            let attrs = meta.file_attributes();
            if attrs & FILE_ATTRIBUTE_REPARSE_POINT.0 != 0 {
                continue;
            }
            if meta.is_dir() {
                if depth < 4 {
                    stack.push((item.path(), depth + 1));
                }
                continue;
            }
            let name = item.file_name().to_string_lossy().into_owned();
            let ext = extension_of(&name);
            if is_image_ext(&ext) && ext != "ico" && ext != "heic" && ext != "heif" {
                out.push(GalleryItem {
                    path: item.path(),
                    name,
                    modified: meta.modified().ok(),
                    size: meta.len(),
                });
            }
        }
    }
    out.sort_by(|a, b| b.modified.cmp(&a.modified));
    out.truncate(limit);
    out
}

#[derive(Debug)]
pub struct GalleryMsg {
    pub generation: u64,
    pub items: Vec<GalleryItem>,
}

pub fn spawn_gallery(
    hwnd_raw: isize,
    generation: u64,
    limit: usize,
    tx: Sender<GalleryMsg>,
) {
    thread::spawn(move || {
        let items = gallery_images(limit);
        let _ = tx.send(GalleryMsg { generation, items });
        let _ = unsafe {
            PostMessageW(
                HWND(hwnd_raw as *mut c_void),
                WM_APP_GALLERY,
                windows::Win32::Foundation::WPARAM(0),
                windows::Win32::Foundation::LPARAM(0),
            )
        };
    });
}

pub fn read_text_preview(path: &Path, max_bytes: usize) -> Option<String> {
    let mut f = fs::File::open(path).ok()?;
    let mut buf = vec![0u8; max_bytes];
    let n = f.read(&mut buf).ok()?;
    buf.truncate(n);
    if buf.is_empty() {
        return Some(String::new());
    }
    let probe = &buf[..buf.len().min(2048)];
    if probe.contains(&0) {
        return None;
    }
    let text = String::from_utf8_lossy(&buf).into_owned();
    let text = text.strip_prefix('\u{feff}').unwrap_or(&text).to_string();
    Some(text)
}

pub fn validate_filename(name: &str) -> Result<(), String> {
    let trimmed = name.trim();
    if trimmed.is_empty() {
        return Err("The file name can't be empty.".to_string());
    }
    if name == "." || name == ".." {
        return Err("That name is reserved.".to_string());
    }
    if name.ends_with(' ') || name.ends_with('.') {
        return Err("File names can't end with a space or a period.".to_string());
    }
    if let Some(c) = name.chars().find(|c| matches!(c, '<' | '>' | ':' | '"' | '/' | '\\' | '|' | '?' | '*') || (*c as u32) < 32) {
        return Err(format!("A file name can't contain the character '{}'.", c));
    }
    let base = name.split('.').next().unwrap_or(name).to_ascii_uppercase();
    if matches!(base.as_str(), "CON" | "PRN" | "AUX" | "NUL" | "COM1" | "COM2" | "COM3" | "COM4" | "COM5" | "COM6" | "COM7" | "COM8" | "COM9" | "LPT1" | "LPT2" | "LPT3" | "LPT4" | "LPT5" | "LPT6" | "LPT7" | "LPT8" | "LPT9") {
        return Err("That name is reserved by Windows.".to_string());
    }
    Ok(())
}

pub fn system_theme_dark() -> bool {
    let subkey: Vec<u16> = "Software\\Microsoft\\Windows\\CurrentVersion\\Themes\\Personalize\0"
        .encode_utf16()
        .collect();
    let value: Vec<u16> = "AppsUseLightTheme\0".encode_utf16().collect();
    let mut data: u32 = 1;
    let mut size = std::mem::size_of::<u32>() as u32;
    let res = unsafe {
        RegGetValueW(
            HKEY_CURRENT_USER,
            PCWSTR(subkey.as_ptr()),
            PCWSTR(value.as_ptr()),
            RRF_RT_REG_DWORD,
            None,
            Some(&mut data as *mut u32 as *mut c_void),
            Some(&mut size),
        )
    };
    res == ERROR_SUCCESS && data == 0
}

pub fn com_init() -> bool {
    unsafe { OleInitialize(None).is_ok() }
}

pub fn com_uninit() {
    unsafe {
        OleUninitialize();
    }
}

// ---------------------------------------------------------------------------
// Config
// ---------------------------------------------------------------------------

#[derive(Clone, Debug)]
pub struct Config {
    pub theme: ThemeMode,
    pub accent: Option<[u8; 3]>,
    pub tint: Option<[u8; 3]>,
    pub open_single_click: bool,
    pub show_hidden: bool,
    pub show_extensions: bool,
    pub show_folder_sizes: bool,
    pub preview_pane: bool,
    pub sidebar_visible: bool,
    pub sidebar_width: f32,
    pub analysis_graphical: bool,
    pub this_pc_expanded: bool,
    pub view: ViewMode,
    pub sort: SortKey,
    pub sort_asc: bool,
    pub columns: Vec<Column>,
    pub column_widths: HashMap<Column, f32>,
    pub folder_views: HashMap<PathBuf, FolderView>,
    pub tree_expanded: Vec<PathBuf>,
    pub pinned: Vec<PathBuf>,
    pub unpinned_known: Vec<String>,
    pub recent: Vec<PathBuf>,
    pub window_w: f32,
    pub window_h: f32,
    pub last_folder: Option<PathBuf>,
}

impl Default for Config {
    fn default() -> Self {
        Self {
            theme: if system_theme_dark() { ThemeMode::Dark } else { ThemeMode::Light },
            accent: None,
            tint: None,
            open_single_click: false,
            show_hidden: false,
            show_extensions: true,
            show_folder_sizes: true,
            preview_pane: false,
            sidebar_visible: true,
            sidebar_width: 220.0,
            analysis_graphical: true,
            this_pc_expanded: true,
            view: ViewMode::Details,
            sort: SortKey::Name,
            sort_asc: true,
            columns: default_columns(),
            column_widths: default_column_widths(),
            folder_views: HashMap::new(),
            tree_expanded: Vec::new(),
            pinned: Vec::new(),
            unpinned_known: Vec::new(),
            recent: Vec::new(),
            window_w: 1280.0,
            window_h: 800.0,
            last_folder: None,
        }
    }
}

fn parse_hex_rgb(s: &str) -> Option<[u8; 3]> {
    let s = s.trim().trim_start_matches('#');
    if s.len() != 6 {
        return None;
    }
    let r = u8::from_str_radix(&s[0..2], 16).ok()?;
    let g = u8::from_str_radix(&s[2..4], 16).ok()?;
    let b = u8::from_str_radix(&s[4..6], 16).ok()?;
    Some([r, g, b])
}

fn hex_rgb(c: [u8; 3]) -> String {
    format!("{:02x}{:02x}{:02x}", c[0], c[1], c[2])
}

impl Config {
    pub fn load() -> Self {
        let mut cfg = Self::default();
        let path = config_dir().join("config.txt");
        let Ok(text) = fs::read_to_string(&path) else {
            return cfg;
        };
        for line in text.lines() {
            let Some((k, v)) = line.split_once('=') else {
                continue;
            };
            let v = v.trim();
            match k.trim() {
                "theme" => cfg.theme = if v == "dark" { ThemeMode::Dark } else { ThemeMode::Light },
                "accent" => cfg.accent = parse_hex_rgb(v),
                "tint" => cfg.tint = parse_hex_rgb(v),
                "open_single_click" => cfg.open_single_click = v == "1",
                "show_hidden" => cfg.show_hidden = v == "1",
                "show_extensions" => cfg.show_extensions = v == "1",
                "show_folder_sizes" => cfg.show_folder_sizes = v == "1",
                "preview_pane" => cfg.preview_pane = v == "1",
                "sidebar_visible" => cfg.sidebar_visible = v == "1",
                "sidebar_width" => cfg.sidebar_width = v.parse().unwrap_or(220.0),
                "analysis_graphical" => cfg.analysis_graphical = v != "0",
                "this_pc_expanded" => cfg.this_pc_expanded = v == "1",
                "view" => cfg.view = view_from_key(v),
                "sort" => cfg.sort = sort_from_key(v),
                "sort_asc" => cfg.sort_asc = v == "1",
                "columns" => {
                    if !v.is_empty() {
                        cfg.columns = decode_columns(v);
                    }
                }
                "colw" => {
                    if !v.is_empty() {
                        cfg.column_widths = decode_widths(v);
                    }
                }
                "folder_view" => {
                    if let Some((path, rest)) = v.split_once('|') {
                        if let Some(fv) = FolderView::decode(rest) {
                            cfg.folder_views.insert(PathBuf::from(path), fv);
                        }
                    }
                }
                "tree_expanded" => {
                    if !v.is_empty() {
                        cfg.tree_expanded.push(PathBuf::from(v));
                    }
                }
                "window_w" => cfg.window_w = v.parse().unwrap_or(1280.0),
                "window_h" => cfg.window_h = v.parse().unwrap_or(800.0),
                "last_folder" => {
                    if !v.is_empty() {
                        cfg.last_folder = Some(PathBuf::from(v));
                    }
                }
                "pin" => {
                    if !v.is_empty() {
                        cfg.pinned.push(PathBuf::from(v));
                    }
                }
                "unpinned" => {
                    if !v.is_empty() {
                        cfg.unpinned_known.push(v.to_string());
                    }
                }
                "recent" => {
                    if !v.is_empty() {
                        cfg.recent.push(PathBuf::from(v));
                    }
                }
                _ => {}
            }
        }
        cfg
    }

    pub fn save(&self) {
        let dir = config_dir();
        let _ = fs::create_dir_all(&dir);
        let mut out = String::new();
        out.push_str(&format!("theme={}\n", if self.theme == ThemeMode::Dark { "dark" } else { "light" }));
        if let Some(c) = self.accent {
            out.push_str(&format!("accent={}\n", hex_rgb(c)));
        }
        if let Some(c) = self.tint {
            out.push_str(&format!("tint={}\n", hex_rgb(c)));
        }
        out.push_str(&format!("open_single_click={}\n", if self.open_single_click { 1 } else { 0 }));
        out.push_str(&format!("show_hidden={}\n", if self.show_hidden { 1 } else { 0 }));
        out.push_str(&format!("show_extensions={}\n", if self.show_extensions { 1 } else { 0 }));
        out.push_str(&format!("show_folder_sizes={}\n", if self.show_folder_sizes { 1 } else { 0 }));
        out.push_str(&format!("preview_pane={}\n", if self.preview_pane { 1 } else { 0 }));
        out.push_str(&format!("sidebar_visible={}\n", if self.sidebar_visible { 1 } else { 0 }));
        out.push_str(&format!("sidebar_width={:.0}\n", self.sidebar_width));
        out.push_str(&format!("analysis_graphical={}\n", if self.analysis_graphical { 1 } else { 0 }));
        out.push_str(&format!("this_pc_expanded={}\n", if self.this_pc_expanded { 1 } else { 0 }));
        out.push_str(&format!("view={}\n", view_key(self.view)));
        out.push_str(&format!("sort={}\n", sort_key(self.sort)));
        out.push_str(&format!("sort_asc={}\n", if self.sort_asc { 1 } else { 0 }));
        out.push_str(&format!("columns={}\n", encode_columns(&self.columns)));
        out.push_str(&format!("colw={}\n", encode_widths(&self.column_widths)));
        for (path, fv) in &self.folder_views {
            out.push_str(&format!("folder_view={}|{}\n", display_path(path), fv.encode()));
        }
        for p in &self.tree_expanded {
            out.push_str(&format!("tree_expanded={}\n", display_path(p)));
        }
        out.push_str(&format!("window_w={:.0}\n", self.window_w));
        out.push_str(&format!("window_h={:.0}\n", self.window_h));
        if let Some(last) = &self.last_folder {
            out.push_str(&format!("last_folder={}\n", display_path(last)));
        }
        for p in &self.pinned {
            out.push_str(&format!("pin={}\n", display_path(p)));
        }
        for k in &self.unpinned_known {
            out.push_str(&format!("unpinned={}\n", k));
        }
        for p in &self.recent {
            out.push_str(&format!("recent={}\n", display_path(p)));
        }
        let _ = fs::write(dir.join("config.txt"), out);
    }
}

pub fn add_recent(cfg: &mut Config, path: &Path) {
    cfg.recent.retain(|p| p != path);
    cfg.recent.insert(0, path.to_path_buf());
    cfg.recent.truncate(12);
}

pub fn is_drive_root(path: &Path) -> bool {
    let s = display_path(path);
    let b = s.as_bytes();
    b.len() == 3 && b[1] == b':' && (b[2] == b'\\' || b[2] == b'/')
}

#[implement(IDropSource)]
struct XplorDropSource;

impl IDropSource_Impl for XplorDropSource_Impl {
    fn QueryContinueDrag(&self, fescapepressed: BOOL, grfkeystate: MODIFIERKEYS_FLAGS) -> HRESULT {
        if fescapepressed.as_bool() {
            DRAGDROP_S_CANCEL
        } else if (grfkeystate.0 & MK_LBUTTON.0) == 0 {
            DRAGDROP_S_DROP
        } else {
            S_OK
        }
    }

    fn GiveFeedback(&self, _dweffect: DROPEFFECT) -> HRESULT {
        DRAGDROP_S_USEDEFAULTCURSORS
    }
}

pub fn start_outbound_drag(hwnd_raw: isize, paths: &[PathBuf]) -> Result<(), String> {
    if paths.is_empty() {
        return Ok(());
    }
    unsafe {
        let init = OleInitialize(None);
        let should_uninit = init.is_ok();
        let result = (|| -> Result<(), String> {
            let mut full_pidls: Vec<*mut ITEMIDLIST> = Vec::new();
            let parse_result = (|| -> Result<(), String> {
                for path in paths {
                    let wide: Vec<u16> = path.as_os_str().encode_wide().chain(std::iter::once(0)).collect();
                    let mut pidl: *mut ITEMIDLIST = std::ptr::null_mut();
                    SHParseDisplayName(
                        PCWSTR(wide.as_ptr()),
                        None::<&windows::Win32::System::Com::IBindCtx>,
                        &mut pidl,
                        0,
                        None,
                    )
                    .map_err(|e| format!("Could not resolve '{}': {}", path.display(), e))?;
                    if pidl.is_null() {
                        return Err(format!("Could not resolve '{}'.", path.display()));
                    }
                    full_pidls.push(pidl);
                }
                Ok(())
            })();
            if let Err(err) = parse_result {
                for pidl in full_pidls {
                    CoTaskMemFree(Some(pidl as *const c_void));
                }
                return Err(err);
            }
            let pidls: Vec<*const ITEMIDLIST> = full_pidls.iter().map(|p| *p as *const ITEMIDLIST).collect();
            let mut parent_pidls: Vec<*mut ITEMIDLIST> = Vec::new();
            let mut child_pidls: Vec<*const ITEMIDLIST> = Vec::new();
            let mut same_parent = true;
            for full in &full_pidls {
                let parent = ILClone(*full as *const ITEMIDLIST);
                if parent.is_null() {
                    same_parent = false;
                    break;
                }
                ILRemoveLastID(Some(parent));
                if let Some(first) = parent_pidls.first() {
                    if !ILIsEqual(*first as *const ITEMIDLIST, parent as *const ITEMIDLIST).as_bool() {
                        same_parent = false;
                    }
                }
                parent_pidls.push(parent);
                child_pidls.push(ILFindLastID(*full as *const ITEMIDLIST) as *const ITEMIDLIST);
            }
            let data_obj: IDataObject = if same_parent && !parent_pidls.is_empty() {
                let parent = parent_pidls[0] as *const ITEMIDLIST;
                SHCreateDataObject(Some(parent), Some(&child_pidls), None::<&IDataObject>)
                    .map_err(|e| format!("Could not create drag data: {}", e))?
            } else {
                CIDLData_CreateFromIDArray(std::ptr::null(), Some(&pidls))
                    .map_err(|e| format!("Could not create drag data: {}", e))?
            };
            for p in &parent_pidls {
                CoTaskMemFree(Some(*p as *const c_void));
            }
            let drop_source: IDropSource = XplorDropSource.into();
            let effects = DROPEFFECT_COPY | DROPEFFECT_MOVE | DROPEFFECT_LINK;
            let drop_result = SHDoDragDrop(
                HWND(hwnd_raw as *mut c_void),
                &data_obj,
                &drop_source,
                effects,
            );
            for pidl in full_pidls {
                CoTaskMemFree(Some(pidl as *const c_void));
            }
            drop_result.map(|_| ()).map_err(|e| format!("Drag and drop failed: {}", e))
        })();
        if should_uninit {
            OleUninitialize();
        }
        result
    }
}

pub fn move_exact(src: &Path, dst: &Path) -> Result<(), String> {
    if let Some(parent) = dst.parent() {
        let _ = fs::create_dir_all(parent);
    }
    if dst.exists() {
        return Err(format!("'{}' already exists.", display_path(dst)));
    }
    match fs::rename(src, dst) {
        Ok(_) => Ok(()),
        Err(_) => {
            copy_recursive(src, dst).map_err(|e| format!("Could not move '{}': {}", display_path(src), e))?;
            let removed = if src.is_dir() {
                fs::remove_dir_all(src)
            } else {
                fs::remove_file(src)
            };
            removed.map_err(|e| format!("Could not finish moving '{}': {}", display_path(src), e))
        }
    }
}

fn parse_recycle_info(data: &[u8]) -> Option<String> {
    if data.len() < 28 {
        return None;
    }
    let version = u64::from_le_bytes(data[0..8].try_into().ok()?);
    let (offset, len) = if version >= 2 {
        let chars = u32::from_le_bytes(data[24..28].try_into().ok()?) as usize;
        (28usize, chars)
    } else {
        (24usize, 0usize)
    };
    if offset >= data.len() {
        return None;
    }
    let bytes = &data[offset..];
    let mut units: Vec<u16> = Vec::new();
    if version >= 2 && len > 0 {
        for chunk in bytes.chunks_exact(2).take(len) {
            let u = u16::from_le_bytes([chunk[0], chunk[1]]);
            if u == 0 {
                break;
            }
            units.push(u);
        }
    } else {
        for chunk in bytes.chunks_exact(2) {
            let u = u16::from_le_bytes([chunk[0], chunk[1]]);
            if u == 0 {
                break;
            }
            units.push(u);
        }
    }
    if units.is_empty() {
        return None;
    }
    Some(String::from_utf16_lossy(&units))
}

pub fn restore_from_recycle_bin(paths: &[PathBuf]) -> Result<Vec<PathBuf>, String> {
    let mut wanted: Vec<(String, PathBuf)> = paths
        .iter()
        .map(|p| (display_path(p).to_lowercase(), p.clone()))
        .collect();
    let mut restored: Vec<PathBuf> = Vec::new();
    let mut errors: Vec<String> = Vec::new();
    let mut roots: Vec<PathBuf> = Vec::new();
    for p in paths {
        if let Some(std::path::Component::Prefix(prefix)) = p.components().next() {
            let drive = format!("{}\\$Recycle.Bin", prefix.as_os_str().to_string_lossy());
            let root = PathBuf::from(drive);
            if root.is_dir() && !roots.contains(&root) {
                roots.push(root);
            }
        }
    }
    for root in roots {
        let Ok(sids) = fs::read_dir(&root) else {
            continue;
        };
        for sid in sids.flatten() {
            let dir = sid.path();
            if !dir.is_dir() {
                continue;
            }
            let Ok(files) = fs::read_dir(&dir) else {
                continue;
            };
            for entry in files.flatten() {
                let name = entry.file_name().to_string_lossy().into_owned();
                if !name.starts_with("$I") {
                    continue;
                }
                let info_path = entry.path();
                let Ok(data) = fs::read(&info_path) else {
                    continue;
                };
                let Some(original) = parse_recycle_info(&data) else {
                    continue;
                };
                let original_lower = original.to_lowercase();
                let Some(pos) = wanted.iter().position(|(w, _)| *w == original_lower) else {
                    continue;
                };
                let r_name = format!("$R{}", &name[2..]);
                let content_path = dir.join(r_name);
                if !content_path.exists() {
                    continue;
                }
                let target = wanted[pos].1.clone();
                match move_exact(&content_path, &target) {
                    Ok(_) => {
                        let _ = fs::remove_file(&info_path);
                        restored.push(target);
                        wanted.remove(pos);
                    }
                    Err(e) => errors.push(e),
                }
            }
        }
    }
    if wanted.is_empty() {
        Ok(restored)
    } else if restored.is_empty() {
        Err("Could not find the deleted item(s) in the Recycle Bin.".to_string())
    } else {
        Err(format!(
            "Restored {} item(s), but {} could not be restored: {}",
            restored.len(),
            wanted.len(),
            errors.first().cloned().unwrap_or_default()
        ))
    }
}
