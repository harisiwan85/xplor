use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{channel, Receiver, Sender};
use std::sync::Arc;
use std::time::{Duration, Instant};

use eframe::egui::{self, Key, Pos2, ViewportCommand};
use windows::Win32::Foundation::{HWND, POINT, RECT};
use windows::Win32::Graphics::Gdi::ClientToScreen;
use windows::Win32::UI::Input::KeyboardAndMouse::{GetAsyncKeyState, VK_V};
use windows::Win32::UI::WindowsAndMessaging::{GetCursorPos, GetWindowRect};

use crate::analysis::{self, AnalysisFile, AnalysisFolder, AnalysisMsg, AnalysisNode, ExtStat};
use crate::fs::{
    self, add_recent, default_column_widths, default_columns, Config, DriveInfo, Entry, FileKind,
    Filter, FolderView, GalleryItem, GalleryMsg, HashMsg, KnownFolder, Location, RecentItem,
    SearchMsg, SearchQuery, SizeMsg, SortKey, ViewMode, Column,
};
use crate::icons::{glyph, IconCache, ThumbCache};
use crate::theme::{Theme, ThemeMode};
use crate::win;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Focus {
    Content,
    Address,
    Search,
    Rename,
    Palette,
    Dialog,
    Menu,
}

#[derive(Clone, Debug)]
pub enum UndoOp {
    Rename { from: PathBuf, to: PathBuf },
    Move { items: Vec<(PathBuf, PathBuf)> },
    Copy { sources: Vec<PathBuf>, created: Vec<PathBuf> },
    Delete { paths: Vec<PathBuf> },
    Create { path: PathBuf, is_dir: bool },
}

#[derive(Clone, Debug)]
pub struct Toast {
    pub text: String,
    pub until: Instant,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Action {
    None,
    WinMinimize,
    WinMaximize,
    WinClose,
    TabSelect(usize),
    TabClose(usize),
    NewTab,
    CloseOtherTabs(usize),
    DuplicateTab(usize),
    Back,
    Forward,
    Up,
    Refresh,
    AddressSegment(usize),
    AddressEdit,
    SearchFocus,
    SearchClear,
    CmdCut,
    CmdCopy,
    CmdPaste,
    Undo,
    Redo,
    WindowsContextMenu,
    CmdRename,
    CmdDelete,
    CmdPreview,
    CmdPalette,
    SidebarToggle,
    SidebarHome,
    SidebarGallery,
    SidebarThisPc,
    SidebarKnown(String),
    SidebarPath(PathBuf),
    SidebarDrive(PathBuf),
    SidebarPin(PathBuf),
    SidebarUnpinKnown(String),
    SidebarToggleThisPc,
    SidebarAnalysis,
    GoAnalysis(PathBuf),
    AnalyzePath(PathBuf),
    RescanAnalysis,
    CancelAnalysis,
    ShowSettings,
    ShowColumns,
    ToggleColumn(Column),
    ResetColumns,
    ToggleSingleClick,
    QuickLook,
    OpenPath(PathBuf),
    OpenInNewTab(PathBuf),
    PinFolder(PathBuf),
    UnpinFolder(PathBuf),
    UnpinKnown(String),
    CopyPath,
    CopyAsPath,
    CopySha256,
    BatchRename,
    OpenTerminal(PathBuf),
    OpenVSCode(PathBuf),
    OpenInExplorer(PathBuf),
    ToggleTheme,
    ToggleHidden,
    ToggleExtensions,
    ToggleFolderSizes,
    TogglePreview,
    ToggleSidebar,
    SetView(ViewMode),
    SetSort(SortKey, bool),
    SetFilterKind(Option<FileKind>),
    ToggleFilterLarge,
    ToggleFilterWeek,
    ClearFilter,
    ClearFilterKind,
    ClearFilterLarge,
    ClearFilterWeek,
    NewFolder,
    NewTextFile,
    NewMarkdownFile,
    OpenSelected,
    OpenWithSelected,
    PropertiesSelected,
    DeleteSelected,
    PermanentDeleteSelected,
    ShareCopyPath,
    ShareCopyAsPath,
    ShareEmail,
    GoHome,
    GoGallery,
    GoThisPc,
    GoKnown(String),
    GoFolder(PathBuf),
    ShowShortcuts,
    ShowAbout,
    OpenPalette,
    PinCurrentFolder,
    PreviewCopyHash,
    PreviewReveal,
    PreviewClose,
    DialogButton(usize),
    DialogClose,
    DialogCopyHash,
    DialogCopyPath,
    PalettePick(usize),
    DismissToast,
    ClearRecent,
    OpenTabLocation(usize),
}

#[derive(Clone, Debug)]
pub struct MenuItem {
    pub label: String,
    pub icon: Option<char>,
    pub shortcut: Option<String>,
    pub action: Action,
    pub enabled: bool,
    pub checked: bool,
    pub danger: bool,
    pub sep_before: bool,
}

impl MenuItem {
    pub fn new(label: &str, action: Action) -> Self {
        Self {
            label: label.to_string(),
            icon: None,
            shortcut: None,
            action,
            enabled: true,
            checked: false,
            danger: false,
            sep_before: false,
        }
    }
    pub fn icon(mut self, c: char) -> Self {
        self.icon = Some(c);
        self
    }
    pub fn shortcut(mut self, s: &str) -> Self {
        self.shortcut = Some(s.to_string());
        self
    }
    pub fn checked(mut self, v: bool) -> Self {
        self.checked = v;
        self
    }
    pub fn enabled(mut self, v: bool) -> Self {
        self.enabled = v;
        self
    }
    pub fn danger(mut self) -> Self {
        self.danger = true;
        self
    }
    pub fn sep(mut self) -> Self {
        self.sep_before = true;
        self
    }
}

#[derive(Clone, Debug)]
pub struct MenuState {
    pub pos: Pos2,
    pub width: f32,
    pub items: Vec<MenuItem>,
    pub title: Option<String>,
}

impl MenuState {
    pub fn height(&self) -> f32 {
        let mut h = 12.0;
        if self.title.is_some() {
            h += 28.0;
        }
        for it in &self.items {
            if it.sep_before {
                h += 9.0;
            }
            h += 32.0;
        }
        h + 4.0
    }
}

#[derive(Clone)]
pub struct RenameState {
    pub index: usize,
    pub text: String,
    pub original: String,
    pub focus: bool,
}

#[derive(Clone)]
pub struct SearchState {
    pub query: String,
    pub scope: String,
    pub active: bool,
    pub results: Vec<Entry>,
    pub searching: bool,
    pub done: bool,
    pub scanned: usize,
    pub generation: u64,
    pub cancel: Option<Arc<AtomicBool>>,
    pub error: Option<String>,
}

impl Default for SearchState {
    fn default() -> Self {
        Self {
            query: String::new(),
            scope: String::new(),
            active: false,
            results: Vec::new(),
            searching: false,
            done: false,
            scanned: 0,
            generation: 0,
            cancel: None,
            error: None,
        }
    }
}

#[derive(Clone)]
pub struct Tab {
    pub location: Location,
    pub history: Vec<Location>,
    pub history_idx: usize,
    pub raw_entries: Vec<Entry>,
    pub entries: Vec<Entry>,
    pub selected: HashSet<PathBuf>,
    pub anchor_idx: Option<usize>,
    pub sort: SortKey,
    pub sort_asc: bool,
    pub view: ViewMode,
    pub columns: Vec<Column>,
    pub column_widths: HashMap<Column, f32>,
    pub filter: Filter,
    pub search: SearchState,
    pub error: Option<String>,
    pub folder_sizes: HashMap<PathBuf, Option<u64>>,
    pub drives: Vec<DriveInfo>,
    pub rename: Option<RenameState>,
    pub size_generation: u64,
    pub size_cancel: Option<Arc<AtomicBool>>,
    pub scroll_epoch: u64,
    pub scroll_to: Option<usize>,
}

impl Tab {
    pub fn new(location: Location, cfg: &Config) -> Self {
        Self {
            history: vec![location.clone()],
            history_idx: 0,
            location,
            raw_entries: Vec::new(),
            entries: Vec::new(),
            selected: HashSet::new(),
            anchor_idx: None,
            sort: cfg.sort,
            sort_asc: cfg.sort_asc,
            view: cfg.view,
            columns: cfg.columns.clone(),
            column_widths: cfg.column_widths.clone(),
            filter: Filter::none(),
            search: SearchState::default(),
            error: None,
            folder_sizes: HashMap::new(),
            drives: Vec::new(),
            rename: None,
            size_generation: 0,
            size_cancel: None,
            scroll_epoch: 0,
            scroll_to: None,
        }
    }
}

#[derive(Clone)]
pub struct PaletteItem {
    pub title: String,
    pub subtitle: String,
    pub icon: char,
    pub shortcut: String,
    pub action: Action,
    pub is_file: bool,
}

pub struct PaletteState {
    pub query: String,
    pub items: Vec<PaletteItem>,
    pub filtered: Vec<usize>,
    pub sel: usize,
    pub focus: bool,
}

pub enum Dialog {
    ConfirmDelete {
        paths: Vec<PathBuf>,
        permanent: bool,
    },
    Properties {
        path: PathBuf,
        entry: Option<Entry>,
        count: usize,
        total_size: u64,
        hash: Option<String>,
        hash_pending: bool,
        hash_error: Option<String>,
        tab: usize,
    },
    BatchRename {
        pattern: String,
        preview: Vec<(String, String)>,
        error: Option<String>,
        focus: bool,
    },
    Shortcuts,
    About,
    Settings,
    Columns,
    QuickLook {
        path: PathBuf,
        entry: Option<Entry>,
    },
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum AnalysisStatus {
    Idle,
    Scanning,
    Done,
    Error,
}

pub struct AnalysisState {
    pub root: PathBuf,
    pub status: AnalysisStatus,
    pub node: Option<AnalysisNode>,
    pub top_files: Vec<AnalysisFile>,
    pub top_folders: Vec<AnalysisFolder>,
    pub ext_stats: Vec<ExtStat>,
    pub expanded: HashSet<PathBuf>,
    pub show_large_files: bool,
    pub started: Instant,
    pub files: u64,
    pub dirs: u64,
    pub bytes: u64,
    pub current: String,
    pub elapsed_ms: u64,
    pub generation: u64,
    pub cancel: Option<Arc<AtomicBool>>,
    pub rx: Option<Receiver<AnalysisMsg>>,
    pub focus_path: Option<PathBuf>,
    pub selected: Option<PathBuf>,
    pub cancelled: bool,
    pub error: Option<String>,
}

pub struct App {
    pub ctx: egui::Context,
    pub theme_mode: ThemeMode,
    pub theme: Theme,
    pub config: Config,
    pub tabs: Vec<Tab>,
    pub active_tab: usize,
    pub closed_tabs: Vec<Location>,
    pub drives: Vec<DriveInfo>,
    pub known: Vec<KnownFolder>,
    pub recent: Vec<RecentItem>,
    pub recent_loaded: bool,
    pub gallery: Option<Vec<GalleryItem>>,
    pub gallery_loading: bool,
    pub gallery_rx: Option<Receiver<GalleryMsg>>,
    pub gallery_generation: u64,
    pub tree_expanded: HashSet<PathBuf>,
    pub tree_children: HashMap<PathBuf, Vec<PathBuf>>,
    pub tree_has_children: HashMap<PathBuf, bool>,
    pub analysis: Option<AnalysisState>,
    pub settings_accent: [u8; 3],
    pub settings_accent_custom: bool,
    pub settings_accent_hex: String,
    pub settings_tint: [u8; 3],
    pub settings_tint_on: bool,
    pub settings_tint_hex: String,
    pub icons: IconCache,
    pub thumbs: ThumbCache,
    pub menu: Option<MenuState>,
    pub dialog: Option<Dialog>,
    pub palette: Option<PaletteState>,
    pub toast: Option<Toast>,
    pub address_edit: Option<String>,
    pub address_focus: bool,
    pub search_text: String,
    pub search_focus: bool,
    pub search_debounce: Option<Instant>,
    pub clipboard_files: Vec<PathBuf>,
    pub clipboard_cut: bool,
    pub search_rx: Option<Receiver<SearchMsg>>,
    pub sizes_rx: Option<Receiver<SizeMsg>>,
    pub hash_rx: Option<Receiver<HashMsg>>,
    pub hash_generation: u64,
    pub hash_copy_path: Option<PathBuf>,
    pub preview_hash: HashMap<PathBuf, String>,
    pub preview_hash_pending: Option<PathBuf>,
    pub preview_hash_rx: Option<Receiver<HashMsg>>,
    pub preview_hash_gen: u64,
    pub hwnd: isize,
    pub dwm_applied: bool,
    pub menu_rect: Option<egui::Rect>,
    pub dialog_rect: Option<egui::Rect>,
    pub palette_rect: Option<egui::Rect>,
    pub rename_focus: bool,
    pub type_buffer: String,
    pub type_buffer_time: Option<Instant>,
    pub last_save: Instant,
    pub drag_hover: bool,
    pub undo_stack: Vec<UndoOp>,
    pub redo_stack: Vec<UndoOp>,
    pub last_click: Option<(PathBuf, Instant)>,
    pub prev_ctrl_v_down: bool,
    pub band_start: Option<Pos2>,
    pub last_context_pos: Pos2,
    pub drag_paths: Vec<PathBuf>,
    pub drag_active: bool,
    pub drop_target: Option<PathBuf>,
    pub sidebar_resize_start: Option<(f32, f32)>,
    pub column_resize_start: Option<(Column, f32, f32)>,
    pub window_maximized: bool,
    pub last_theme_mode: ThemeMode,
    pub focus: Focus,
}

impl App {
    pub fn new(cc: &eframe::CreationContext<'_>, initial: Option<PathBuf>) -> Self {
        let cfg = Config::load();
        let theme_mode = cfg.theme;
        let theme = Theme::for_mode_custom(theme_mode, cfg.accent, cfg.tint);
        theme.apply(&cc.egui_ctx);
        let drives = fs::drives();
        let known = fs::known_folders();
        let tree_expanded: HashSet<PathBuf> = cfg.tree_expanded.iter().cloned().collect();
        let settings_accent = cfg.accent.unwrap_or([theme.accent.r(), theme.accent.g(), theme.accent.b()]);
        let settings_tint = cfg.tint.unwrap_or([theme.content.r(), theme.content.g(), theme.content.b()]);

        let mut app = Self {
            ctx: cc.egui_ctx.clone(),
            theme_mode,
            theme,
            config: cfg.clone(),
            tabs: Vec::new(),
            active_tab: 0,
            closed_tabs: Vec::new(),
            drives,
            known,
            recent: Vec::new(),
            recent_loaded: false,
            gallery: None,
            gallery_loading: false,
            gallery_rx: None,
            gallery_generation: 0,
            tree_expanded,
            tree_children: HashMap::new(),
            tree_has_children: HashMap::new(),
            analysis: None,
            settings_accent,
            settings_accent_custom: cfg.accent.is_some(),
            settings_accent_hex: format!("{:02x}{:02x}{:02x}", settings_accent[0], settings_accent[1], settings_accent[2]),
            settings_tint,
            settings_tint_on: cfg.tint.is_some(),
            settings_tint_hex: format!("{:02x}{:02x}{:02x}", settings_tint[0], settings_tint[1], settings_tint[2]),
            icons: IconCache::new(),
            thumbs: ThumbCache::new(cc.egui_ctx.clone()),
            menu: None,
            dialog: None,
            palette: None,
            toast: None,
            address_edit: None,
            address_focus: false,
            search_text: String::new(),
            search_focus: false,
            search_debounce: None,
            clipboard_files: Vec::new(),
            clipboard_cut: false,
            search_rx: None,
            sizes_rx: None,
            hash_rx: None,
            hash_generation: 0,
            hash_copy_path: None,
            preview_hash: HashMap::new(),
            preview_hash_pending: None,
            preview_hash_rx: None,
            preview_hash_gen: 0,
            hwnd: 0,
            dwm_applied: false,
            menu_rect: None,
            dialog_rect: None,
            palette_rect: None,
            rename_focus: false,
            type_buffer: String::new(),
            type_buffer_time: None,
            last_save: Instant::now(),
            drag_hover: false,
            undo_stack: Vec::new(),
            redo_stack: Vec::new(),
            last_click: None,
            prev_ctrl_v_down: false,
            band_start: None,
            last_context_pos: Pos2::ZERO,
            drag_paths: Vec::new(),
            drag_active: false,
            drop_target: None,
            sidebar_resize_start: None,
            column_resize_start: None,
            window_maximized: false,
            last_theme_mode: theme_mode,
            focus: Focus::Content,
        };

        let mut start_loc = Location::Home;
        let mut select_after: Option<PathBuf> = None;
        if let Some(p) = initial {
            if p.is_dir() {
                start_loc = Location::Folder(p);
            } else if p.is_file() {
                if let Some(parent) = p.parent() {
                    start_loc = Location::Folder(parent.to_path_buf());
                    select_after = Some(p);
                }
            }
        }
        let tab = Tab::new(start_loc, &cfg);
        app.tabs.push(tab);
        app.load_tab(0, true);
        if let Some(p) = select_after {
            if let Some(i) = app.tabs[0].entries.iter().position(|e| e.path == p) {
                let path = app.tabs[0].entries[i].path.clone();
                app.tabs[0].selected.insert(path);
                app.tabs[0].anchor_idx = Some(i);
                app.tabs[0].scroll_to = Some(i);
            }
        }
        app
    }

    pub fn apply_dwm_once(&mut self) {
        if self.dwm_applied {
            return;
        }
        if self.hwnd == 0 {
            let h = win::find_window("Xplor");
            if !h.0.is_null() {
                self.hwnd = h.0 as isize;
            }
        }
        if self.hwnd != 0 {
            win::apply_dwm(HWND(self.hwnd as *mut std::ffi::c_void), self.theme.dark);
            self.dwm_applied = true;
        }
    }

    pub fn active(&self) -> &Tab {
        &self.tabs[self.active_tab.min(self.tabs.len() - 1)]
    }

    pub fn active_mut(&mut self) -> &mut Tab {
        let idx = self.active_tab.min(self.tabs.len() - 1);
        &mut self.tabs[idx]
    }

    pub fn current_folder(&self) -> Option<PathBuf> {
        self.active().location.path().map(|p| p.to_path_buf())
    }

    pub fn toast(&mut self, text: &str) {
        self.toast = Some(Toast {
            text: text.to_string(),
            until: Instant::now() + Duration::from_millis(3000),
        });
        self.ctx.request_repaint();
    }

    pub fn save_config(&mut self) {
        self.config.theme = self.theme_mode;
        let mut tree: Vec<PathBuf> = self.tree_expanded.iter().cloned().collect();
        tree.sort();
        self.config.tree_expanded = tree;
        self.config.save();
        self.last_save = Instant::now();
    }

    pub fn save_config_if_due(&mut self) {
        if self.last_save.elapsed() > Duration::from_secs(2) {
            self.save_config();
        }
    }

    pub fn apply_theme(&mut self) {
        self.theme = Theme::for_mode_custom(self.theme_mode, self.config.accent, self.config.tint);
        self.theme.apply(&self.ctx);
        if self.hwnd != 0 {
            win::apply_dwm(HWND(self.hwnd as *mut std::ffi::c_void), self.theme.dark);
        }
        self.last_theme_mode = self.theme_mode;
    }

    pub fn apply_folder_view(&mut self, idx: usize, path: &Path) {
        if idx >= self.tabs.len() {
            return;
        }
        if let Some(fv) = self.config.folder_views.get(path).cloned() {
            let tab = &mut self.tabs[idx];
            tab.view = fv.view;
            tab.sort = fv.sort;
            tab.sort_asc = fv.sort_asc;
            tab.columns = fv.columns;
            tab.column_widths = fv.column_widths;
        } else {
            let tab = &mut self.tabs[idx];
            tab.view = self.config.view;
            tab.sort = self.config.sort;
            tab.sort_asc = self.config.sort_asc;
            tab.columns = self.config.columns.clone();
            tab.column_widths = self.config.column_widths.clone();
        }
    }

    pub fn sync_folder_view(&mut self) {
        let idx = self.active_tab;
        let Some(tab) = self.tabs.get(idx) else {
            return;
        };
        let fv = FolderView {
            view: tab.view,
            sort: tab.sort,
            sort_asc: tab.sort_asc,
            columns: tab.columns.clone(),
            column_widths: tab.column_widths.clone(),
        };
        let folder_path = match &tab.location {
            Location::Folder(p) => Some(p.clone()),
            _ => None,
        };
        self.config.view = fv.view;
        self.config.sort = fv.sort;
        self.config.sort_asc = fv.sort_asc;
        self.config.columns = fv.columns.clone();
        self.config.column_widths = fv.column_widths.clone();
        if let Some(path) = folder_path {
            self.config.folder_views.insert(path, fv);
        }
    }

    pub fn set_view(&mut self, v: ViewMode) {
        self.active_mut().view = v;
        self.sync_folder_view();
        self.save_config();
    }

    pub fn set_sort(&mut self, k: SortKey, asc: bool) {
        let tab = self.active_mut();
        tab.sort = k;
        tab.sort_asc = asc;
        let idx = self.active_tab;
        self.apply_filter_sort(idx);
        self.sync_folder_view();
        self.save_config();
    }

    pub fn toggle_column(&mut self, col: Column) {
        if col == Column::Name {
            return;
        }
        let idx = self.active_tab;
        let cols = &mut self.tabs[idx].columns;
        if let Some(pos) = cols.iter().position(|c| *c == col) {
            cols.remove(pos);
        } else {
            cols.push(col);
        }
        if !cols.contains(&Column::Name) {
            cols.insert(0, Column::Name);
        }
        self.sync_folder_view();
        self.save_config();
    }

    pub fn reset_columns(&mut self) {
        let idx = self.active_tab;
        self.tabs[idx].columns = default_columns();
        self.tabs[idx].column_widths = default_column_widths();
        self.sync_folder_view();
        self.save_config();
    }

    pub fn set_column_width(&mut self, col: Column, width: f32) {
        let idx = self.active_tab;
        self.tabs[idx].column_widths.insert(col, width.clamp(50.0, 900.0));
        self.sync_folder_view();
    }

    pub fn reorder_column(&mut self, dragged: Column, target: Column) {
        if dragged == target {
            return;
        }
        let idx = self.active_tab;
        let cols = &mut self.tabs[idx].columns;
        let Some(from) = cols.iter().position(|c| *c == dragged) else {
            return;
        };
        let Some(to) = cols.iter().position(|c| *c == target) else {
            return;
        };
        let c = cols.remove(from);
        let to = if from < to { to } else { to };
        cols.insert(to.min(cols.len()), c);
        if !cols.contains(&Column::Name) {
            cols.insert(0, Column::Name);
        }
        self.sync_folder_view();
        self.save_config();
    }

    pub fn load_tree_children(&mut self, path: &Path) {
        if self.tree_children.contains_key(path) {
            return;
        }
        let children = fs::list_subfolders(path, 400);
        self.tree_has_children.insert(path.to_path_buf(), !children.is_empty());
        self.tree_children.insert(path.to_path_buf(), children);
    }

    pub fn toggle_tree_node(&mut self, path: &Path) {
        if self.tree_expanded.contains(path) {
            self.tree_expanded.remove(path);
        } else {
            self.tree_expanded.insert(path.to_path_buf());
            self.load_tree_children(path);
        }
        self.save_config();
    }

    pub fn start_gallery(&mut self) {
        if self.gallery_loading {
            return;
        }
        self.gallery_generation += 1;
        let generation = self.gallery_generation;
        self.gallery_loading = true;
        let (tx, rx): (Sender<GalleryMsg>, Receiver<GalleryMsg>) = channel();
        self.gallery_rx = Some(rx);
        fs::spawn_gallery(self.hwnd, generation, 500, tx);
    }

    pub fn poll_gallery(&mut self) {
        let mut msgs = Vec::new();
        if let Some(rx) = &self.gallery_rx {
            while let Ok(m) = rx.try_recv() {
                msgs.push(m);
            }
        }
        if msgs.is_empty() {
            return;
        }
        for msg in msgs {
            if msg.generation == self.gallery_generation {
                self.gallery = Some(msg.items);
                self.gallery_loading = false;
                self.ctx.request_repaint();
            }
        }
    }

    pub fn start_analysis(&mut self, root: PathBuf) {
        if let Some(old) = &self.analysis {
            if let Some(c) = &old.cancel {
                c.store(true, Ordering::Relaxed);
            }
        }
        let generation = self.analysis.as_ref().map(|a| a.generation).unwrap_or(0) + 1;
        let cancel = Arc::new(AtomicBool::new(false));
        let (tx, rx): (Sender<AnalysisMsg>, Receiver<AnalysisMsg>) = channel();
        let mut expanded = HashSet::new();
        expanded.insert(root.clone());
        self.analysis = Some(AnalysisState {
            root: root.clone(),
            status: AnalysisStatus::Scanning,
            node: None,
            top_files: Vec::new(),
            top_folders: Vec::new(),
            ext_stats: Vec::new(),
            expanded,
            show_large_files: false,
            started: Instant::now(),
            files: 0,
            dirs: 0,
            bytes: 0,
            current: fs::display_path(&root),
            elapsed_ms: 0,
            generation,
            cancel: Some(cancel.clone()),
            rx: Some(rx),
            focus_path: None,
            selected: None,
            cancelled: false,
            error: None,
        });
        analysis::spawn_analysis(self.hwnd, generation, root, cancel, tx);
    }

    pub fn ensure_analysis(&mut self, root: &Path) {
        if let Some(a) = &self.analysis {
            if a.root == root && matches!(a.status, AnalysisStatus::Scanning | AnalysisStatus::Done) {
                return;
            }
        }
        self.start_analysis(root.to_path_buf());
    }

    pub fn cancel_analysis(&mut self) {
        if let Some(a) = &mut self.analysis {
            if let Some(c) = &a.cancel {
                c.store(true, Ordering::Relaxed);
            }
        }
    }

    pub fn poll_analysis(&mut self) {
        let mut msgs = Vec::new();
        if let Some(a) = &self.analysis {
            if let Some(rx) = &a.rx {
                while let Ok(m) = rx.try_recv() {
                    msgs.push(m);
                }
            }
        }
        if msgs.is_empty() {
            return;
        }
        let mut changed = false;
        if let Some(a) = &mut self.analysis {
            for msg in msgs {
                match msg {
                    AnalysisMsg::Progress { generation, files, dirs, bytes, current } => {
                        if generation == a.generation {
                            a.files = files;
                            a.dirs = dirs;
                            a.bytes = bytes;
                            a.current = current;
                            changed = true;
                        }
                    }
                    AnalysisMsg::Done {
                        generation,
                        root,
                        top_files,
                        top_folders,
                        ext_stats,
                        files,
                        dirs,
                        bytes,
                        elapsed_ms,
                        cancelled,
                        error,
                    } => {
                        if generation == a.generation {
                            a.node = root;
                            a.top_files = top_files;
                            a.top_folders = top_folders;
                            a.ext_stats = ext_stats;
                            a.files = files;
                            a.dirs = dirs;
                            a.bytes = bytes;
                            a.elapsed_ms = elapsed_ms;
                            a.cancelled = cancelled;
                            a.error = error;
                            a.status = if a.error.is_some() && a.node.is_none() {
                                AnalysisStatus::Error
                            } else {
                                AnalysisStatus::Done
                            };
                            a.cancel = None;
                            a.rx = None;
                            changed = true;
                        }
                    }
                }
            }
        }
        if changed {
            self.ctx.request_repaint();
        }
    }

    pub fn open_settings(&mut self) {
        let accent = self.config.accent.unwrap_or([self.theme.accent.r(), self.theme.accent.g(), self.theme.accent.b()]);
        self.settings_accent = accent;
        self.settings_accent_custom = self.config.accent.is_some();
        self.settings_accent_hex = format!("{:02x}{:02x}{:02x}", accent[0], accent[1], accent[2]);
        let tint = self.config.tint.unwrap_or([self.theme.content.r(), self.theme.content.g(), self.theme.content.b()]);
        self.settings_tint = tint;
        self.settings_tint_on = self.config.tint.is_some();
        self.settings_tint_hex = format!("{:02x}{:02x}{:02x}", tint[0], tint[1], tint[2]);
        self.dialog = Some(Dialog::Settings);
        self.focus = Focus::Dialog;
    }

    pub fn apply_settings_live(&mut self) {
        self.config.accent = if self.settings_accent_custom { Some(self.settings_accent) } else { None };
        self.config.tint = if self.settings_tint_on { Some(self.settings_tint) } else { None };
        self.apply_theme();
        self.save_config();
    }

    pub fn set_accent(&mut self, rgb: [u8; 3], custom: bool) {
        self.settings_accent = rgb;
        self.settings_accent_custom = custom;
        self.settings_accent_hex = format!("{:02x}{:02x}{:02x}", rgb[0], rgb[1], rgb[2]);
        self.apply_settings_live();
    }

    pub fn set_tint(&mut self, rgb: [u8; 3], on: bool) {
        self.settings_tint = rgb;
        self.settings_tint_on = on;
        self.settings_tint_hex = format!("{:02x}{:02x}{:02x}", rgb[0], rgb[1], rgb[2]);
        self.apply_settings_live();
    }

    pub fn toggle_single_click(&mut self) {
        self.config.open_single_click = !self.config.open_single_click;
        self.save_config();
        self.toast(if self.config.open_single_click {
            "Single-click to open is on"
        } else {
            "Double-click to open"
        });
    }

    // -----------------------------------------------------------------------
    // Tabs and navigation
    // -----------------------------------------------------------------------

    pub fn load_tab(&mut self, idx: usize, reset_scroll: bool) {
        if idx >= self.tabs.len() {
            return;
        }
        if let Some(cancel) = self.tabs[idx].size_cancel.take() {
            cancel.store(true, Ordering::Relaxed);
        }
        if let Some(cancel) = self.tabs[idx].search.cancel.take() {
            cancel.store(true, Ordering::Relaxed);
        }
        self.tabs[idx].size_generation += 1;
        self.tabs[idx].search = SearchState::default();
        self.tabs[idx].selected.clear();
        self.tabs[idx].anchor_idx = None;
        self.tabs[idx].rename = None;
        self.tabs[idx].error = None;
        self.tabs[idx].filter = Filter::none();
        self.tabs[idx].scroll_to = None;
        if reset_scroll {
            self.tabs[idx].scroll_epoch += 1;
        }
        let loc = self.tabs[idx].location.clone();
        match loc {
            Location::Home => {
                self.tabs[idx].raw_entries.clear();
                self.tabs[idx].entries.clear();
                if !self.recent_loaded {
                    self.recent = fs::recent_files(10);
                    self.recent_loaded = true;
                }
            }
            Location::Gallery => {
                self.tabs[idx].raw_entries.clear();
                self.tabs[idx].entries.clear();
                if self.gallery.is_none() && !self.gallery_loading {
                    self.start_gallery();
                }
            }
            Location::ThisPc => {
                self.tabs[idx].raw_entries.clear();
                self.tabs[idx].entries.clear();
                self.drives = fs::drives();
                self.tabs[idx].drives = self.drives.clone();
            }
            Location::Analysis(root) => {
                self.tabs[idx].raw_entries.clear();
                self.tabs[idx].entries.clear();
                self.ensure_analysis(&root);
            }
            Location::Folder(path) => {
                self.apply_folder_view(idx, &path);
                match fs::list_directory(&path, self.config.show_hidden) {
                    Ok(entries) => {
                        self.tabs[idx].raw_entries = entries;
                        self.tabs[idx].error = None;
                    }
                    Err(e) => {
                        self.tabs[idx].raw_entries.clear();
                        self.tabs[idx].error = Some(e);
                    }
                }
                self.apply_filter_sort(idx);
                self.start_folder_sizes(idx);
            }
        }
        if self.tabs[idx].location.is_folder() {
            if let Some(p) = self.tabs[idx].location.path() {
                self.config.last_folder = Some(p.to_path_buf());
            }
        }
    }

    pub fn apply_filter_sort(&mut self, idx: usize) {
        if idx >= self.tabs.len() {
            return;
        }
        let show_ext = self.config.show_extensions;
        let show_hidden = self.config.show_hidden;
        let tab = &mut self.tabs[idx];
        let source: Vec<Entry> = if tab.search.active {
            tab.search.results.clone()
        } else {
            tab.raw_entries.clone()
        };
        let mut out: Vec<Entry> = source
            .into_iter()
            .filter(|e| tab.filter.matches(e) && (show_hidden || !e.is_hidden))
            .map(|mut e| {
                if e.is_dir {
                    if let Some(sz) = tab.folder_sizes.get(&e.path) {
                        e.folder_size = *sz;
                    }
                }
                if !show_ext && !e.is_dir {
                    if let Some((base, _)) = e.name.rsplit_once('.') {
                        if !base.is_empty() {
                            e.name = base.to_string();
                        }
                    }
                }
                e
            })
            .collect();
        fs::sort_entries(&mut out, tab.sort, tab.sort_asc);
        let valid: HashSet<PathBuf> = out.iter().map(|e| e.path.clone()).collect();
        tab.selected.retain(|p| valid.contains(p));
        tab.entries = out;
    }

    pub fn start_folder_sizes(&mut self, idx: usize) {
        if idx >= self.tabs.len() || !self.config.show_folder_sizes {
            return;
        }
        let folders: Vec<PathBuf> = self.tabs[idx]
            .raw_entries
            .iter()
            .filter(|e| e.is_dir && !e.is_symlink)
            .map(|e| e.path.clone())
            .collect();
        if folders.is_empty() {
            return;
        }
        if let Some(cancel) = self.tabs[idx].size_cancel.take() {
            cancel.store(true, Ordering::Relaxed);
        }
        self.tabs[idx].size_generation += 1;
        let generation = self.tabs[idx].size_generation;
        let cancel = Arc::new(AtomicBool::new(false));
        self.tabs[idx].size_cancel = Some(cancel.clone());
        for p in &folders {
            self.tabs[idx].folder_sizes.insert(p.clone(), None);
        }
        let (tx, rx): (Sender<SizeMsg>, Receiver<SizeMsg>) = channel();
        self.sizes_rx = Some(rx);
        let hwnd_raw = self.hwnd;
        fs::spawn_folder_sizes(hwnd_raw, generation, folders, cancel, tx);
    }

    pub fn poll_sizes(&mut self) {
        let mut updates: Vec<SizeMsg> = Vec::new();
        if let Some(rx) = &self.sizes_rx {
            while let Ok(msg) = rx.try_recv() {
                updates.push(msg);
            }
        }
        if updates.is_empty() {
            return;
        }
        let active_idx = self.active_tab;
        let mut changed = false;
        for msg in updates {
            for (i, tab) in self.tabs.iter_mut().enumerate() {
                if tab.size_generation == msg.generation {
                    tab.folder_sizes.insert(msg.path.clone(), Some(msg.size));
                    if i == active_idx {
                        changed = true;
                    }
                }
            }
        }
        if changed {
            let idx = self.active_tab;
            self.apply_filter_sort(idx);
            self.ctx.request_repaint();
        }
    }

    pub fn navigate(&mut self, loc: Location, add_history: bool, new_tab: bool) {
        if new_tab {
            let tab = Tab::new(loc, &self.config);
            self.tabs.push(tab);
            self.active_tab = self.tabs.len() - 1;
            self.load_tab(self.active_tab, true);
            self.focus = Focus::Content;
            self.address_edit = None;
            self.search_text.clear();
            return;
        }
        let idx = self.active_tab;
        if add_history {
            let tab = &mut self.tabs[idx];
            if tab.history_idx + 1 < tab.history.len() {
                tab.history.truncate(tab.history_idx + 1);
            }
            if tab.history.last() != Some(&loc) {
                tab.history.push(loc.clone());
                tab.history_idx = tab.history.len() - 1;
            }
        }
        self.tabs[idx].location = loc;
        self.address_edit = None;
        self.address_focus = false;
        self.search_text.clear();
        self.search_focus = false;
        self.focus = Focus::Content;
        self.ctx.memory_mut(|m| m.stop_text_input());
        self.band_start = None;
        self.last_click = None;
        self.load_tab(idx, true);
    }

    pub fn go_back(&mut self) {
        let idx = self.active_tab;
        if self.tabs[idx].history_idx > 0 {
            self.tabs[idx].history_idx -= 1;
            let loc = self.tabs[idx].history[self.tabs[idx].history_idx].clone();
            self.tabs[idx].location = loc;
            self.address_edit = None;
            self.search_text.clear();
            self.focus = Focus::Content;
            self.load_tab(idx, true);
        }
    }

    pub fn go_forward(&mut self) {
        let idx = self.active_tab;
        if self.tabs[idx].history_idx + 1 < self.tabs[idx].history.len() {
            self.tabs[idx].history_idx += 1;
            let loc = self.tabs[idx].history[self.tabs[idx].history_idx].clone();
            self.tabs[idx].location = loc;
            self.address_edit = None;
            self.search_text.clear();
            self.focus = Focus::Content;
            self.load_tab(idx, true);
        }
    }

    pub fn go_up(&mut self) {
        if let Location::Analysis(root) = self.active().location.clone() {
            self.navigate(Location::Folder(root), true, false);
            return;
        }
        let Some(path) = self.current_folder() else {
            return;
        };
        if let Some(parent) = fs::parent_location(&path) {
            if parent != path {
                self.navigate(Location::Folder(parent), true, false);
            }
        }
    }

    pub fn refresh(&mut self) {
        self.drives = fs::drives();
        self.known = fs::known_folders();
        self.recent_loaded = false;
        self.tree_children.clear();
        self.tree_has_children.clear();
        if matches!(self.active().location, Location::Gallery) {
            self.gallery = None;
            self.gallery_loading = false;
        }
        if let Location::Analysis(root) = self.active().location.clone() {
            self.start_analysis(root);
            self.toast("Rescanning…");
            return;
        }
        let idx = self.active_tab;
        self.load_tab(idx, false);
        self.toast("Refreshed");
    }

    pub fn close_tab(&mut self, idx: usize) {
        if idx >= self.tabs.len() {
            return;
        }
        if self.tabs.len() == 1 {
            self.ctx.send_viewport_cmd(ViewportCommand::Close);
            return;
        }
        let loc = self.tabs[idx].location.clone();
        self.closed_tabs.push(loc);
        if self.closed_tabs.len() > 12 {
            self.closed_tabs.remove(0);
        }
        if let Some(cancel) = self.tabs[idx].size_cancel.take() {
            cancel.store(true, Ordering::Relaxed);
        }
        if let Some(cancel) = self.tabs[idx].search.cancel.take() {
            cancel.store(true, Ordering::Relaxed);
        }
        self.tabs.remove(idx);
        if self.active_tab >= self.tabs.len() {
            self.active_tab = self.tabs.len() - 1;
        } else if idx < self.active_tab {
            self.active_tab -= 1;
        }
        self.focus = Focus::Content;
        self.address_edit = None;
        self.search_text.clear();
    }

    pub fn reopen_closed_tab(&mut self) {
        if let Some(loc) = self.closed_tabs.pop() {
            self.navigate(loc, true, true);
        }
    }

    pub fn new_tab(&mut self) {
        self.navigate(Location::Home, true, true);
    }

    // -----------------------------------------------------------------------
    // Selection and opening
    // -----------------------------------------------------------------------

    pub fn selected_entries(&self) -> Vec<Entry> {
        let tab = self.active();
        tab.entries.iter().filter(|e| tab.selected.contains(&e.path)).cloned().collect()
    }

    pub fn selected_paths(&self) -> Vec<PathBuf> {
        let tab = self.active();
        if matches!(tab.location, Location::Gallery) {
            return tab.selected.iter().cloned().collect();
        }
        tab.entries.iter().filter(|e| tab.selected.contains(&e.path)).map(|e| e.path.clone()).collect()
    }

    pub fn select_only(&mut self, path: PathBuf) {
        let tab = self.active_mut();
        tab.selected.clear();
        tab.selected.insert(path);
    }

    pub fn select_index(&mut self, idx: usize, ctrl: bool, shift: bool) {
        let tab_idx = self.active_tab;
        let Some(entry) = self.tabs[tab_idx].entries.get(idx).cloned() else {
            return;
        };
        if shift {
            let anchor = self.tabs[tab_idx].anchor_idx.unwrap_or(idx);
            let (a, b) = if anchor <= idx { (anchor, idx) } else { (idx, anchor) };
            let paths: Vec<PathBuf> = self.tabs[tab_idx].entries[a..=b].iter().map(|e| e.path.clone()).collect();
            if !ctrl {
                self.tabs[tab_idx].selected.clear();
            }
            for p in paths {
                self.tabs[tab_idx].selected.insert(p);
            }
        } else if ctrl {
            if self.tabs[tab_idx].selected.contains(&entry.path) {
                self.tabs[tab_idx].selected.remove(&entry.path);
            } else {
                self.tabs[tab_idx].selected.insert(entry.path.clone());
            }
            self.tabs[tab_idx].anchor_idx = Some(idx);
        } else {
            self.tabs[tab_idx].selected.clear();
            self.tabs[tab_idx].selected.insert(entry.path.clone());
            self.tabs[tab_idx].anchor_idx = Some(idx);
        }
        self.focus = Focus::Content;
        self.last_click = None;
        self.ctx.memory_mut(|m| m.stop_text_input());
    }

    pub fn select_all(&mut self) {
        let tab = self.active_mut();
        for e in &tab.entries {
            tab.selected.insert(e.path.clone());
        }
        self.last_click = None;
    }

    pub fn select_indices(&mut self, indices: &[usize], additive: bool) {
        let tab_idx = self.active_tab;
        let paths: Vec<PathBuf> = indices
            .iter()
            .filter_map(|&i| self.tabs[tab_idx].entries.get(i).map(|e| e.path.clone()))
            .collect();
        if !additive {
            self.tabs[tab_idx].selected.clear();
        }
        for p in paths {
            self.tabs[tab_idx].selected.insert(p);
        }
        if let Some(&first) = indices.first() {
            self.tabs[tab_idx].anchor_idx = Some(first);
        }
        self.focus = Focus::Content;
        self.last_click = None;
        self.ctx.memory_mut(|m| m.stop_text_input());
    }

    pub fn clear_selection(&mut self) {
        self.active_mut().selected.clear();
        self.last_click = None;
        self.focus = Focus::Content;
        self.ctx.memory_mut(|m| m.stop_text_input());
    }

    pub fn item_clicked(&mut self, idx: usize, entry: &Entry, ctrl: bool, shift: bool) -> bool {
        if !ctrl && !shift && self.active().selected.len() == 1 && self.active().selected.contains(&entry.path) {
            if let Some((path, at)) = &self.last_click {
                if path == &entry.path && at.elapsed() >= Duration::from_millis(500) {
                    self.last_click = None;
                    self.start_rename(idx);
                    return true;
                }
            }
        }
        self.select_index(idx, ctrl, shift);
        self.last_click = Some((entry.path.clone(), Instant::now()));
        false
    }

    pub fn open_entry(&mut self, entry: &Entry) {
        if entry.is_dir {
            self.navigate(Location::Folder(entry.path.clone()), true, false);
        } else if let Err(e) = fs::open_with_shell(&entry.path) {
            self.toast(&e);
        } else {
            add_recent(&mut self.config, &entry.path);
        }
    }

    pub fn open_path(&mut self, path: &Path) {
        if path.is_dir() {
            self.navigate(Location::Folder(path.to_path_buf()), true, false);
        } else if path.is_file() {
            if let Err(e) = fs::open_with_shell(path) {
                self.toast(&e);
            } else {
                add_recent(&mut self.config, path);
            }
        } else {
            self.toast("That item no longer exists.");
        }
    }

    pub fn open_selected(&mut self) {
        if matches!(self.active().location, Location::Gallery) {
            if let Some(p) = self.active().selected.iter().next().cloned() {
                self.open_path(&p);
            }
            return;
        }
        let sel = self.selected_entries();
        if sel.len() == 1 {
            self.open_entry(&sel[0]);
        } else if sel.len() > 1 {
            for e in sel.iter().take(12) {
                if !e.is_dir {
                    let _ = fs::open_with_shell(&e.path);
                }
            }
        }
    }

    // -----------------------------------------------------------------------
    // File operations
    // -----------------------------------------------------------------------

    pub fn new_folder(&mut self) {
        let Some(dir) = self.current_folder() else {
            self.toast("Open a folder first to create items here.");
            return;
        };
        let target = fs::unique_destination(&dir, "New folder", true);
        match std::fs::create_dir(&target) {
            Ok(_) => {
                self.push_undo(UndoOp::Create { path: target.clone(), is_dir: true });
                self.reload_active();
                if let Some(idx) = self.active().entries.iter().position(|e| e.path == target) {
                    self.select_only(target.clone());
                    self.start_rename(idx);
                }
            }
            Err(e) => self.toast(&format!("Could not create folder: {}", e)),
        }
    }

    pub fn new_text_file(&mut self, markdown: bool) {
        let Some(dir) = self.current_folder() else {
            self.toast("Open a folder first to create items here.");
            return;
        };
        let base = if markdown { "New Markdown File.md" } else { "New Text Document.txt" };
        let target = fs::unique_destination(&dir, base, false);
        let content = if markdown { "# New document\n" } else { "" };
        match std::fs::write(&target, content) {
            Ok(_) => {
                self.push_undo(UndoOp::Create { path: target.clone(), is_dir: false });
                self.reload_active();
                if let Some(idx) = self.active().entries.iter().position(|e| e.path == target) {
                    self.select_only(target.clone());
                    self.start_rename(idx);
                }
            }
            Err(e) => self.toast(&format!("Could not create file: {}", e)),
        }
    }

    pub fn reload_active(&mut self) {
        let idx = self.active_tab;
        let loc = self.tabs[idx].location.clone();
        if let Location::Folder(path) = loc {
            match fs::list_directory(&path, self.config.show_hidden) {
                Ok(entries) => {
                    self.tabs[idx].raw_entries = entries;
                    self.tabs[idx].error = None;
                }
                Err(e) => {
                    self.tabs[idx].raw_entries.clear();
                    self.tabs[idx].error = Some(e);
                }
            }
            self.apply_filter_sort(idx);
            self.start_folder_sizes(idx);
        }
    }

    pub fn start_rename(&mut self, idx: usize) {
        let Some(entry) = self.active().entries.get(idx).cloned() else {
            return;
        };
        self.active_mut().rename = Some(RenameState {
            index: idx,
            text: entry.name.clone(),
            original: entry.name.clone(),
            focus: true,
        });
        self.rename_focus = true;
        self.focus = Focus::Rename;
    }

    pub fn cancel_rename(&mut self) {
        self.active_mut().rename = None;
        self.focus = Focus::Content;
    }

    pub fn commit_rename(&mut self) {
        let tab_idx = self.active_tab;
        let Some(rename) = self.tabs[tab_idx].rename.take() else {
            return;
        };
        let new_name = rename.text.trim().to_string();
        let Some(entry) = self.tabs[tab_idx].entries.get(rename.index).cloned() else {
            self.focus = Focus::Content;
            return;
        };
        if new_name == rename.original {
            self.focus = Focus::Content;
            return;
        }
        if let Err(e) = fs::validate_filename(&new_name) {
            self.tabs[tab_idx].rename = Some(rename);
            self.toast(&e);
            return;
        }
        let parent = entry.path.parent().map(|p| p.to_path_buf()).unwrap_or_default();
        let new_path = parent.join(&new_name);
        if new_path.exists() {
            self.tabs[tab_idx].rename = Some(rename);
            self.toast("An item with that name already exists.");
            return;
        }
        match std::fs::rename(&entry.path, &new_path) {
            Ok(_) => {
                self.push_undo(UndoOp::Rename { from: entry.path.clone(), to: new_path.clone() });
                if let Some(e) = self.tabs[tab_idx].raw_entries.iter_mut().find(|e| e.path == entry.path) {
                    e.name = new_name.clone();
                    e.path = new_path.clone();
                    e.kind = fs::kind_for(&new_name, e.is_dir);
                    e.type_name = fs::type_name_for(&new_name, e.is_dir, e.kind);
                }
                if let Some(e) = self.tabs[tab_idx].search.results.iter_mut().find(|e| e.path == entry.path) {
                    e.name = new_name.clone();
                    e.path = new_path.clone();
                }
                self.tabs[tab_idx].selected.clear();
                self.tabs[tab_idx].selected.insert(new_path.clone());
                self.apply_filter_sort(tab_idx);
                self.focus = Focus::Content;
            }
            Err(e) => {
                self.tabs[tab_idx].rename = Some(rename);
                self.toast(&format!("Could not rename: {}", e));
            }
        }
    }

    pub fn request_delete(&mut self, permanent: bool) {
        let paths = self.selected_paths();
        if paths.is_empty() {
            return;
        }
        self.dialog = Some(Dialog::ConfirmDelete { paths, permanent });
        self.focus = Focus::Dialog;
    }

    pub fn confirm_delete(&mut self) {
        let Some(Dialog::ConfirmDelete { paths, permanent }) = self.dialog.take() else {
            return;
        };
        let n = paths.len();
        let result = if permanent {
            fs::delete_permanent(&paths)
        } else {
            fs::delete_to_recycle_bin(HWND(self.hwnd as *mut std::ffi::c_void), &paths)
        };
        self.focus = Focus::Content;
        match result {
            Ok(_) => {
                if !permanent {
                    self.push_undo(UndoOp::Delete { paths: paths.clone() });
                }
                self.reload_active();
                if permanent {
                    self.toast(&format!("Deleted {} item{}", n, if n == 1 { "" } else { "s" }));
                } else {
                    self.toast(&format!("Moved {} item{} to Recycle Bin", n, if n == 1 { "" } else { "s" }));
                }
            }
            Err(e) => self.toast(&e),
        }
    }

    pub fn copy_selection(&mut self, cut: bool) {
        let paths = self.selected_paths();
        if paths.is_empty() {
            return;
        }
        self.clipboard_files = paths.clone();
        self.clipboard_cut = cut;
        fs::clipboard_set_files(&paths);
        let n = paths.len();
        self.toast(&format!(
            "{} {} item{}",
            if cut { "Cut" } else { "Copied" },
            n,
            if n == 1 { "" } else { "s" }
        ));
    }

    pub fn paste(&mut self) {
        let Some(dest) = self.current_folder() else {
            self.toast("Open a folder to paste into.");
            return;
        };
        let (sources, cut) = if !self.clipboard_files.is_empty() {
            (self.clipboard_files.clone(), self.clipboard_cut)
        } else {
            (fs::clipboard_get_files(), false)
        };
        if sources.is_empty() {
            self.toast("There's nothing to paste.");
            return;
        }
        match fs::paste_paths(&sources, &dest, cut) {
            Ok(created) => {
                let n = created.len();
                if cut {
                    let items: Vec<(PathBuf, PathBuf)> = sources
                        .iter()
                        .cloned()
                        .zip(created.iter().cloned())
                        .collect();
                    self.push_undo(UndoOp::Move { items });
                    self.clipboard_files.clear();
                    self.clipboard_cut = false;
                } else {
                    self.push_undo(UndoOp::Copy { sources: sources.clone(), created: created.clone() });
                }
                self.reload_active();
                let tab = self.active_mut();
                tab.selected.clear();
                for p in &created {
                    tab.selected.insert(p.clone());
                }
                self.toast(&format!("Pasted {} item{}", n, if n == 1 { "" } else { "s" }));
            }
            Err(e) => {
                self.reload_active();
                self.toast(&format!("Paste finished with errors: {}", e.lines().next().unwrap_or("")));
            }
        }
    }

    pub fn push_undo(&mut self, op: UndoOp) {
        self.undo_stack.push(op);
        self.redo_stack.clear();
    }

    fn reload_after_undo(&mut self) {
        let active = self.active_tab;
        for idx in 0..self.tabs.len() {
            let Location::Folder(path) = self.tabs[idx].location.clone() else {
                continue;
            };
            if let Ok(entries) = fs::list_directory(&path, self.config.show_hidden) {
                self.tabs[idx].raw_entries = entries;
                self.tabs[idx].error = None;
                self.apply_filter_sort(idx);
            }
        }
        self.active_tab = active;
        self.start_folder_sizes(active);
    }

    fn apply_undo_op(&mut self, op: &UndoOp, undo: bool) -> Result<String, String> {
        match op {
            UndoOp::Rename { from, to } => {
                let (src, dst) = if undo { (to, from) } else { (from, to) };
                if dst.exists() {
                    return Err(format!("'{}' already exists.", fs::display_path(dst)));
                }
                std::fs::rename(src, dst).map_err(|e| format!("Could not rename: {}", e))?;
                Ok(if undo { "Undid rename".to_string() } else { "Redid rename".to_string() })
            }
            UndoOp::Move { items } => {
                for (orig, new) in items {
                    let (src, dst) = if undo { (new, orig) } else { (orig, new) };
                    fs::move_exact(src, dst)?;
                }
                Ok(if undo { "Undid move".to_string() } else { "Redid move".to_string() })
            }
            UndoOp::Copy { sources, created } => {
                if undo {
                    let hwnd = HWND(self.hwnd as *mut std::ffi::c_void);
                    fs::delete_to_recycle_bin(hwnd, created)?;
                    Ok("Undid copy".to_string())
                } else {
                    for (src, dst) in sources.iter().zip(created.iter()) {
                        if dst.exists() {
                            return Err(format!("'{}' already exists.", fs::display_path(dst)));
                        }
                        fs::copy_recursive(src, dst).map_err(|e| format!("Could not copy: {}", e))?;
                    }
                    Ok("Redid copy".to_string())
                }
            }
            UndoOp::Delete { paths } => {
                if undo {
                    fs::restore_from_recycle_bin(paths)?;
                    Ok("Restored from Recycle Bin".to_string())
                } else {
                    let hwnd = HWND(self.hwnd as *mut std::ffi::c_void);
                    fs::delete_to_recycle_bin(hwnd, paths)?;
                    Ok("Redid delete".to_string())
                }
            }
            UndoOp::Create { path, is_dir } => {
                if undo {
                    let hwnd = HWND(self.hwnd as *mut std::ffi::c_void);
                    fs::delete_to_recycle_bin(hwnd, std::slice::from_ref(path))?;
                    Ok("Undid create".to_string())
                } else if *is_dir {
                    std::fs::create_dir_all(path).map_err(|e| format!("Could not create folder: {}", e))?;
                    Ok("Redid create".to_string())
                } else {
                    if let Some(parent) = path.parent() {
                        let _ = std::fs::create_dir_all(parent);
                    }
                    std::fs::write(path, b"").map_err(|e| format!("Could not create file: {}", e))?;
                    Ok("Redid create".to_string())
                }
            }
        }
    }

    pub fn undo(&mut self) {
        let Some(op) = self.undo_stack.pop() else {
            self.toast("Nothing to undo");
            return;
        };
        match self.apply_undo_op(&op, true) {
            Ok(msg) => {
                self.redo_stack.push(op);
                self.reload_after_undo();
                self.toast(&msg);
            }
            Err(e) => {
                self.undo_stack.push(op);
                self.toast(&format!("Undo failed: {}", e.lines().next().unwrap_or("")));
            }
        }
    }

    pub fn redo(&mut self) {
        let Some(op) = self.redo_stack.pop() else {
            self.toast("Nothing to redo");
            return;
        };
        match self.apply_undo_op(&op, false) {
            Ok(msg) => {
                self.undo_stack.push(op);
                self.reload_after_undo();
                self.toast(&msg);
            }
            Err(e) => {
                self.redo_stack.push(op);
                self.toast(&format!("Redo failed: {}", e.lines().next().unwrap_or("")));
            }
        }
    }

    pub fn copy_paths_to_clipboard(&mut self, quoted: bool) {
        let paths = self.selected_paths();
        let paths = if paths.is_empty() {
            self.current_folder().into_iter().collect::<Vec<_>>()
        } else {
            paths
        };
        if paths.is_empty() {
            return;
        }
        let text = paths
            .iter()
            .map(|p| {
                let s = fs::display_path(p);
                if quoted {
                    format!("\"{}\"", s)
                } else {
                    s
                }
            })
            .collect::<Vec<_>>()
            .join("\r\n");
        fs::clipboard_set_text(&text);
        self.toast(if paths.len() == 1 { "Path copied" } else { "Paths copied" });
    }

    pub fn open_properties(&mut self) {
        let mut sel = self.selected_entries();
        if sel.is_empty() && matches!(self.active().location, Location::Gallery) {
            if let Some(p) = self.active().selected.iter().next().cloned() {
                if let Some(e) = fs::entry_for_path(&p) {
                    sel.push(e);
                }
            }
        }
        if sel.is_empty() {
            return;
        }
        let first = sel[0].clone();
        let count = sel.len();
        let total_size: u64 = sel.iter().map(|e| e.effective_size()).sum();
        let mut hash = None;
        let mut hash_pending = false;
        let mut hash_error = None;
        if count == 1 && !first.is_dir {
            if let Some(h) = self.preview_hash.get(&first.path) {
                hash = Some(h.clone());
            } else if first.size <= 512 * 1024 * 1024 {
                hash_pending = true;
                self.start_hash(first.path.clone(), false);
            } else {
                hash_error = Some("File is larger than 512 MB; hash was not computed automatically.".to_string());
            }
        }
        self.dialog = Some(Dialog::Properties {
            path: first.path.clone(),
            entry: Some(first),
            count,
            total_size,
            hash,
            hash_pending,
            hash_error,
            tab: 0,
        });
        self.focus = Focus::Dialog;
    }

    pub fn start_hash(&mut self, path: PathBuf, copy_to_clipboard: bool) {
        self.hash_generation += 1;
        let generation = self.hash_generation;
        let (tx, rx): (Sender<HashMsg>, Receiver<HashMsg>) = channel();
        self.hash_rx = Some(rx);
        self.hash_copy_path = if copy_to_clipboard { Some(path.clone()) } else { None };
        let cancel = Arc::new(AtomicBool::new(false));
        fs::spawn_hash(self.hwnd, generation, path, cancel, tx);
    }

    pub fn poll_hash(&mut self) {
        let mut msgs = Vec::new();
        if let Some(rx) = &self.hash_rx {
            while let Ok(m) = rx.try_recv() {
                msgs.push(m);
            }
        }
        if msgs.is_empty() {
            return;
        }
        for msg in msgs {
            match msg.result {
                Ok(hash) => {
                    self.preview_hash.insert(msg.path.clone(), hash.clone());
                    if let Some(Dialog::Properties { path, hash: h, hash_pending, .. }) = &mut self.dialog {
                        if *path == msg.path {
                            *h = Some(hash.clone());
                            *hash_pending = false;
                        }
                    }
                    if self.hash_copy_path.as_ref() == Some(&msg.path) {
                        fs::clipboard_set_text(&hash);
                        self.toast("SHA-256 copied to clipboard");
                        self.hash_copy_path = None;
                    }
                }
                Err(e) => {
                    if let Some(Dialog::Properties { path, hash_pending, hash_error, .. }) = &mut self.dialog {
                        if *path == msg.path {
                            *hash_pending = false;
                            *hash_error = Some(e);
                        }
                    }
                }
            }
        }
        self.ctx.request_repaint();
    }

    pub fn poll_preview_hash(&mut self) {
        let mut msgs = Vec::new();
        if let Some(rx) = &self.preview_hash_rx {
            while let Ok(m) = rx.try_recv() {
                msgs.push(m);
            }
        }
        if msgs.is_empty() {
            return;
        }
        for msg in msgs {
            if let Ok(hash) = msg.result {
                self.preview_hash.insert(msg.path.clone(), hash);
            }
            if self.preview_hash_pending.as_ref() == Some(&msg.path) {
                self.preview_hash_pending = None;
            }
        }
        self.ctx.request_repaint();
    }

    pub fn request_preview_hash(&mut self) {
        let sel = self.selected_entries();
        if sel.len() != 1 || sel[0].is_dir {
            return;
        }
        let path = sel[0].path.clone();
        if let Some(h) = self.preview_hash.get(&path) {
            fs::clipboard_set_text(h);
            self.toast("SHA-256 copied to clipboard");
            return;
        }
        self.preview_hash_gen += 1;
        let generation = self.preview_hash_gen;
        let (tx, rx): (Sender<HashMsg>, Receiver<HashMsg>) = channel();
        self.preview_hash_rx = Some(rx);
        self.preview_hash_pending = Some(path.clone());
        let cancel = Arc::new(AtomicBool::new(false));
        fs::spawn_hash(self.hwnd, generation, path, cancel, tx);
        self.toast("Computing SHA-256...");
    }

    pub fn open_batch_rename(&mut self) {
        let sel = self.selected_entries();
        if sel.is_empty() {
            self.toast("Select items to batch rename.");
            return;
        }
        let preview = Self::batch_preview(&sel, "{name}");
        self.dialog = Some(Dialog::BatchRename {
            pattern: "{name}".to_string(),
            preview,
            error: None,
            focus: true,
        });
        self.focus = Focus::Dialog;
    }

    pub fn batch_preview(entries: &[Entry], pattern: &str) -> Vec<(String, String)> {
        let mut out = Vec::new();
        for (i, e) in entries.iter().enumerate() {
            let (base, ext) = fs::split_name_ext(&e.name, e.is_dir);
            let n = i + 1;
            let new_base = pattern
                .replace("{name}", base)
                .replace("{ext}", ext.trim_start_matches('.'))
                .replace("{nn}", &format!("{:02}", n))
                .replace("{n}", &n.to_string());
            let new_name = if e.is_dir || ext.is_empty() {
                new_base
            } else {
                format!("{}{}", new_base, ext)
            };
            out.push((e.name.clone(), new_name));
        }
        out
    }

    pub fn update_batch_preview(&mut self) {
        let sel = self.selected_entries();
        if let Some(Dialog::BatchRename { pattern, preview, error, .. }) = &mut self.dialog {
            *preview = Self::batch_preview(&sel, pattern);
            *error = None;
        }
    }

    pub fn confirm_batch_rename(&mut self) {
        let sel = self.selected_entries();
        let Some(Dialog::BatchRename { pattern, preview, .. }) = &self.dialog else {
            return;
        };
        let pattern = pattern.clone();
        let preview = preview.clone();
        if pattern.trim().is_empty() {
            if let Some(Dialog::BatchRename { error, .. }) = &mut self.dialog {
                *error = Some("Enter a pattern first.".to_string());
            }
            return;
        }
        let mut errors = Vec::new();
        let mut renamed = 0usize;
        let mut new_paths = Vec::new();
        for (entry, (_, new_name)) in sel.iter().zip(preview.iter()) {
            if new_name == &entry.name {
                new_paths.push(entry.path.clone());
                continue;
            }
            if let Err(e) = fs::validate_filename(new_name) {
                errors.push(format!("{}: {}", entry.name, e));
                continue;
            }
            let parent = entry.path.parent().map(|p| p.to_path_buf()).unwrap_or_default();
            let target = parent.join(new_name);
            if target.exists() {
                errors.push(format!("{}: '{}' already exists", entry.name, new_name));
                continue;
            }
            match std::fs::rename(&entry.path, &target) {
                Ok(_) => {
                    renamed += 1;
                    new_paths.push(target);
                }
                Err(e) => errors.push(format!("{}: {}", entry.name, e)),
            }
        }
        if errors.is_empty() {
            self.dialog = None;
            self.focus = Focus::Content;
            self.reload_active();
            let tab = self.active_mut();
            tab.selected.clear();
            for p in new_paths {
                tab.selected.insert(p);
            }
            self.toast(&format!("Renamed {} item{}", renamed, if renamed == 1 { "" } else { "s" }));
        } else {
            if let Some(Dialog::BatchRename { error, .. }) = &mut self.dialog {
                *error = Some(errors.join("\n"));
            }
            self.reload_active();
        }
    }

    // -----------------------------------------------------------------------
    // Search
    // -----------------------------------------------------------------------

    pub fn schedule_search(&mut self) {
        self.search_debounce = Some(Instant::now());
    }

    pub fn start_search(&mut self) {
        let idx = self.active_tab;
        let loc = self.tabs[idx].location.clone();
        let mut roots: Vec<PathBuf> = Vec::new();
        let scope;
        match &loc {
            Location::Folder(p) => {
                roots.push(p.clone());
                scope = p
                    .file_name()
                    .map(|n| n.to_string_lossy().into_owned())
                    .unwrap_or_else(|| fs::location_title(&loc));
            }
            Location::Analysis(p) => {
                roots.push(p.clone());
                scope = fs::location_title(&Location::Folder(p.clone()));
            }
            Location::Gallery => {
                if let Some(k) = self.known.iter().find(|k| k.key == "pictures") {
                    roots.push(k.path.clone());
                } else {
                    roots.push(fs::user_profile());
                }
                scope = "Gallery".to_string();
            }
            Location::Home => {
                for d in &self.drives {
                    roots.push(d.path.clone());
                }
                scope = "Home".to_string();
            }
            Location::ThisPc => {
                for d in &self.drives {
                    roots.push(d.path.clone());
                }
                scope = "This PC".to_string();
            }
        }
        roots.sort();
        roots.dedup();
        let query_text = self.search_text.trim().to_string();
        if query_text.is_empty() {
            self.clear_search();
            return;
        }
        if roots.is_empty() {
            self.toast("There are no drives available to search.");
            return;
        }
        if let Some(cancel) = self.tabs[idx].search.cancel.take() {
            cancel.store(true, Ordering::Relaxed);
        }
        let generation = self.tabs[idx].search.generation + 1;
        let cancel = Arc::new(AtomicBool::new(false));
        let query = SearchQuery::parse(&query_text);
        self.tabs[idx].search = SearchState {
            query: query_text,
            scope,
            active: true,
            results: Vec::new(),
            searching: true,
            done: false,
            scanned: 0,
            generation,
            cancel: Some(cancel.clone()),
            error: None,
        };
        self.apply_filter_sort(idx);
        let (tx, rx): (Sender<SearchMsg>, Receiver<SearchMsg>) = channel();
        self.search_rx = Some(rx);
        fs::spawn_search(self.hwnd, generation, roots, query, self.config.show_hidden, cancel, tx);
    }

    pub fn clear_search(&mut self) {
        let idx = self.active_tab;
        if let Some(cancel) = self.tabs[idx].search.cancel.take() {
            cancel.store(true, Ordering::Relaxed);
        }
        self.tabs[idx].search = SearchState::default();
        self.search_text.clear();
        self.search_debounce = None;
        self.apply_filter_sort(idx);
    }

    pub fn poll_search(&mut self) {
        let mut msgs = Vec::new();
        if let Some(rx) = &self.search_rx {
            while let Ok(m) = rx.try_recv() {
                msgs.push(m);
            }
        }
        if msgs.is_empty() {
            return;
        }
        let idx = self.active_tab;
        let gen = self.tabs[idx].search.generation;
        let mut changed = false;
        for msg in msgs {
            if msg.generation != gen {
                continue;
            }
            let search = &mut self.tabs[idx].search;
            search.results.extend(msg.batch);
            search.scanned = msg.scanned;
            if msg.done {
                search.searching = false;
                search.done = true;
                if let Some(e) = msg.error {
                    search.error = Some(e);
                }
            }
            changed = true;
        }
        if changed {
            self.apply_filter_sort(idx);
            self.ctx.request_repaint();
        }
    }

    // -----------------------------------------------------------------------
    // Menus, dialogs, palette
    // -----------------------------------------------------------------------

    pub fn open_menu(&mut self, pos: Pos2, width: f32, items: Vec<MenuItem>, title: Option<String>) {
        self.menu = Some(MenuState { pos, width, items, title });
        self.focus = Focus::Menu;
    }

    pub fn close_menu(&mut self) {
        self.menu = None;
        if self.dialog.is_none() && self.palette.is_none() {
            self.focus = Focus::Content;
        }
    }

    pub fn open_new_menu(&mut self, anchor: egui::Rect) {
        let items = vec![
            MenuItem::new("Folder", Action::NewFolder).icon(glyph::FOLDER_NEW).shortcut("Ctrl+Shift+N"),
            MenuItem::new("Text document", Action::NewTextFile).icon(glyph::FILE),
            MenuItem::new("Markdown file", Action::NewMarkdownFile).icon(glyph::FILE),
            MenuItem::new("New tab", Action::NewTab).icon(glyph::ADD).shortcut("Ctrl+T").sep(),
        ];
        self.open_menu(Pos2::new(anchor.left(), anchor.bottom() + 4.0), 236.0, items, None);
    }

    pub fn open_sort_menu(&mut self, anchor: egui::Rect) {
        let tab = self.active();
        let sort = tab.sort;
        let asc = tab.sort_asc;
        let items = vec![
            MenuItem::new("Name", Action::SetSort(SortKey::Name, if sort == SortKey::Name { !asc } else { true })).checked(sort == SortKey::Name),
            MenuItem::new("Date modified", Action::SetSort(SortKey::Modified, if sort == SortKey::Modified { !asc } else { true })).checked(sort == SortKey::Modified),
            MenuItem::new("Type", Action::SetSort(SortKey::Type, if sort == SortKey::Type { !asc } else { true })).checked(sort == SortKey::Type),
            MenuItem::new("Size", Action::SetSort(SortKey::Size, if sort == SortKey::Size { !asc } else { true })).checked(sort == SortKey::Size),
            MenuItem::new("Date created", Action::SetSort(SortKey::Created, if sort == SortKey::Created { !asc } else { true })).checked(sort == SortKey::Created),
            MenuItem::new("Ascending", Action::SetSort(sort, true)).checked(asc).sep(),
            MenuItem::new("Descending", Action::SetSort(sort, false)).checked(!asc),
        ];
        self.open_menu(Pos2::new(anchor.left(), anchor.bottom() + 4.0), 220.0, items, None);
    }

    pub fn open_view_menu(&mut self, anchor: egui::Rect) {
        let tab = self.active();
        let view = tab.view;
        let items = vec![
            MenuItem::new("Details", Action::SetView(ViewMode::Details)).icon(glyph::DETAILS).checked(view == ViewMode::Details),
            MenuItem::new("List", Action::SetView(ViewMode::List)).icon(glyph::LIST).checked(view == ViewMode::List),
            MenuItem::new("Tiles", Action::SetView(ViewMode::Tiles)).icon(glyph::TILES).checked(view == ViewMode::Tiles),
            MenuItem::new("Medium icons", Action::SetView(ViewMode::MediumIcons)).icon(glyph::LARGE_ICONS).checked(view == ViewMode::MediumIcons),
            MenuItem::new("Large icons", Action::SetView(ViewMode::LargeIcons)).icon(glyph::PICTURE).checked(view == ViewMode::LargeIcons),
            MenuItem::new("Show hidden files", Action::ToggleHidden).checked(self.config.show_hidden).sep(),
            MenuItem::new("Show file extensions", Action::ToggleExtensions).checked(self.config.show_extensions),
            MenuItem::new("Show folder sizes", Action::ToggleFolderSizes).checked(self.config.show_folder_sizes),
            MenuItem::new("Preview pane", Action::TogglePreview).shortcut("Alt+P").checked(self.config.preview_pane),
            MenuItem::new("Choose columns...", Action::ShowColumns).icon(glyph::DETAILS).sep(),
            MenuItem::new("Single-click to open", Action::ToggleSingleClick).checked(self.config.open_single_click),
        ];
        self.open_menu(Pos2::new(anchor.left(), anchor.bottom() + 4.0), 250.0, items, None);
    }

    pub fn open_filter_menu(&mut self, anchor: egui::Rect) {
        let f = self.active().filter;
        let items = vec![
            MenuItem::new("All types", Action::SetFilterKind(None)).checked(f.kind.is_none()),
            MenuItem::new("Folders", Action::SetFilterKind(Some(FileKind::Folder))).icon(glyph::FOLDER).checked(f.kind == Some(FileKind::Folder)),
            MenuItem::new("Documents", Action::SetFilterKind(Some(FileKind::Document))).icon(glyph::DOCUMENT).checked(f.kind == Some(FileKind::Document)),
            MenuItem::new("Images", Action::SetFilterKind(Some(FileKind::Image))).icon(glyph::PICTURE).checked(f.kind == Some(FileKind::Image)),
            MenuItem::new("Videos", Action::SetFilterKind(Some(FileKind::Video))).icon(glyph::VIDEO).checked(f.kind == Some(FileKind::Video)),
            MenuItem::new("Audio", Action::SetFilterKind(Some(FileKind::Audio))).icon(glyph::MUSIC).checked(f.kind == Some(FileKind::Audio)),
            MenuItem::new("Archives", Action::SetFilterKind(Some(FileKind::Archive))).icon(glyph::ZIP).checked(f.kind == Some(FileKind::Archive)),
            MenuItem::new("Code", Action::SetFilterKind(Some(FileKind::Code))).icon(glyph::CODE).checked(f.kind == Some(FileKind::Code)),
            MenuItem::new("Apps", Action::SetFilterKind(Some(FileKind::Executable))).icon(glyph::THIS_PC).checked(f.kind == Some(FileKind::Executable)),
            MenuItem::new("Large files (> 100 MB)", Action::ToggleFilterLarge).checked(f.large_only).sep(),
            MenuItem::new("Modified this week", Action::ToggleFilterWeek).checked(f.recent_week),
            MenuItem::new("Clear filters", Action::ClearFilter).enabled(f.is_active()).sep(),
        ];
        self.open_menu(Pos2::new(anchor.left(), anchor.bottom() + 4.0), 250.0, items, None);
    }

    pub fn open_more_menu(&mut self, anchor: egui::Rect) {
        let folder = self.current_folder().unwrap_or_default();
        let items = vec![
            MenuItem::new("Command palette", Action::OpenPalette).icon(glyph::TERMINAL).shortcut("Ctrl+K"),
            MenuItem::new("Keyboard shortcuts", Action::ShowShortcuts).shortcut("F1"),
            MenuItem::new("Settings", Action::ShowSettings).icon(glyph::SETTINGS).shortcut("Ctrl+,"),
            MenuItem::new("Toggle theme", Action::ToggleTheme).icon(glyph::PALETTE),
            MenuItem::new("Disk analysis", Action::SidebarAnalysis).icon(glyph::LIGHTNING).sep(),
            MenuItem::new("Open terminal here", Action::OpenTerminal(folder.clone())).icon(glyph::TERMINAL).sep(),
            MenuItem::new("Open in VS Code", Action::OpenVSCode(folder.clone())).icon(glyph::CODE),
            MenuItem::new("Open in Windows Explorer", Action::OpenInExplorer(folder)).icon(glyph::OPEN),
            MenuItem::new("Batch rename...", Action::BatchRename).icon(glyph::RENAME).sep(),
            MenuItem::new("About Xplor", Action::ShowAbout).icon(glyph::INFO),
        ];
        self.open_menu(Pos2::new(anchor.left(), anchor.bottom() + 4.0), 284.0, items, None);
    }

    pub fn open_share_menu(&mut self, anchor: egui::Rect) {
        let items = vec![
            MenuItem::new("Copy path", Action::ShareCopyPath).icon(glyph::COPY_PATH),
            MenuItem::new("Copy as path", Action::ShareCopyAsPath).icon(glyph::COPY_PATH),
            MenuItem::new("Send via email", Action::ShareEmail).icon(glyph::SHARE),
        ];
        self.open_menu(Pos2::new(anchor.left(), anchor.bottom() + 4.0), 220.0, items, None);
    }

    fn screen_point(&self, pos: Pos2) -> (i32, i32) {
        let ppp = self.ctx.pixels_per_point();
        let mut pt = POINT {
            x: (pos.x * ppp) as i32,
            y: (pos.y * ppp) as i32,
        };
        let ok = unsafe { ClientToScreen(HWND(self.hwnd as *mut std::ffi::c_void), &mut pt) }.as_bool();
        if ok {
            (pt.x, pt.y)
        } else {
            (pos.x as i32, pos.y as i32)
        }
    }

    pub fn open_item_context_menu(&mut self, pos: Pos2) {
        self.last_context_pos = pos;
        self.open_custom_item_context_menu(pos);
    }

    fn show_native_item_menu(&mut self, pos: Pos2) {
        let sel = self.selected_entries();
        if sel.is_empty() {
            return;
        }
        let paths: Vec<PathBuf> = sel.iter().map(|e| e.path.clone()).collect();
        let (x, y) = self.screen_point(pos);
        match fs::show_windows_context_menu(self.hwnd, &paths, x, y) {
            Ok(action) => {
                let first = sel[0].clone();
                match action {
                    fs::NativeMenuAction::Invoked => {
                        self.reload_active();
                    }
                    fs::NativeMenuAction::Dismissed => {}
                    fs::NativeMenuAction::OpenInXplor => {
                        if first.is_dir {
                            self.navigate(Location::Folder(first.path), true, false);
                        } else {
                            self.open_entry(&first);
                        }
                    }
                    fs::NativeMenuAction::QuickLook => {
                        self.perform(Action::QuickLook);
                    }
                    fs::NativeMenuAction::OpenWith => {
                        if let Err(err) = fs::open_with_dialog(&first.path) {
                            self.toast(&err);
                        }
                    }
                    fs::NativeMenuAction::OpenInNewTab => {
                        self.perform(Action::OpenInNewTab(first.path));
                    }
                    fs::NativeMenuAction::CopyPath => {
                        fs::clipboard_set_text(&fs::display_path(&first.path));
                        self.toast("Path copied");
                    }
                    fs::NativeMenuAction::Analyze => {
                        self.perform(Action::AnalyzePath(first.path));
                    }
                    fs::NativeMenuAction::CustomMenu => {
                        self.open_custom_item_context_menu(pos);
                    }
                }
            }
            Err(_) => self.open_custom_item_context_menu(pos),
        }
    }

    pub fn open_custom_item_context_menu(&mut self, pos: Pos2) {
        let sel = self.selected_entries();
        if sel.is_empty() {
            self.open_background_menu(pos);
            return;
        }
        let multi = sel.len() > 1;
        let first = &sel[0];
        let mut items = Vec::new();
        if !multi {
            items.push(MenuItem::new("Open", Action::OpenSelected).icon(glyph::OPEN));
            if !first.is_dir {
                items.push(MenuItem::new("Open with", Action::OpenWithSelected).icon(glyph::OPEN));
            }
            if first.is_dir {
                items.push(MenuItem::new("Open in new tab", Action::OpenInNewTab(first.path.clone())).icon(glyph::ADD));
            }
            items.push(MenuItem::new("Open in Windows Explorer", Action::OpenInExplorer(first.path.clone())).icon(glyph::OPEN).sep());
        }
        items.push(MenuItem::new("Cut", Action::CmdCut).icon(glyph::CUT).shortcut("Ctrl+X").sep());
        items.push(MenuItem::new("Copy", Action::CmdCopy).icon(glyph::COPY).shortcut("Ctrl+C"));
        items.push(MenuItem::new("Copy path", Action::CopyPath).icon(glyph::COPY_PATH));
        items.push(MenuItem::new("Copy as path", Action::CopyAsPath).icon(glyph::COPY_PATH));
        items.push(MenuItem::new("Rename", Action::CmdRename).icon(glyph::RENAME).shortcut("F2").enabled(!multi).sep());
        items.push(MenuItem::new("Batch rename...", Action::BatchRename).icon(glyph::RENAME).enabled(multi));
        items.push(MenuItem::new("Delete", Action::CmdDelete).icon(glyph::DELETE).shortcut("Del").danger());
        if !multi {
            if first.is_dir {
                let pinned = self.config.pinned.iter().any(|p| p == &first.path);
                if pinned {
                    items.push(MenuItem::new("Unpin from Quick access", Action::UnpinFolder(first.path.clone())).icon(glyph::PIN).sep());
                } else {
                    items.push(MenuItem::new("Pin to Quick access", Action::PinFolder(first.path.clone())).icon(glyph::PIN).sep());
                }
                items.push(MenuItem::new("Open in Terminal", Action::OpenTerminal(first.path.clone())).icon(glyph::TERMINAL));
                items.push(MenuItem::new("Open in VS Code", Action::OpenVSCode(first.path.clone())).icon(glyph::CODE));
                items.push(MenuItem::new("Analyze disk usage", Action::AnalyzePath(first.path.clone())).icon(glyph::LIGHTNING));
            } else {
                items.push(MenuItem::new("Copy SHA-256", Action::CopySha256).icon(glyph::HASH).sep());
            }
        }
        items.push(MenuItem::new("Properties", Action::PropertiesSelected).icon(glyph::INFO).shortcut("Alt+Enter").sep());
        items.push(MenuItem::new("Windows context menu", Action::WindowsContextMenu).icon(glyph::MORE));
        self.open_menu(pos, 284.0, items, None);
    }

    pub fn open_background_menu(&mut self, pos: Pos2) {
        let has_clip = !self.clipboard_files.is_empty() || fs::clipboard_has_files();
        let folder = self.current_folder();
        let has_folder = folder.is_some();
        let mut items = vec![
            MenuItem::new("Undo", Action::Undo).icon(glyph::UNDO).shortcut("Ctrl+Z").enabled(!self.undo_stack.is_empty()),
            MenuItem::new("Redo", Action::Redo).icon(glyph::REDO).shortcut("Ctrl+Y").enabled(!self.redo_stack.is_empty()).sep(),
            MenuItem::new("New folder", Action::NewFolder).icon(glyph::FOLDER_NEW).shortcut("Ctrl+Shift+N").enabled(has_folder),
            MenuItem::new("New text document", Action::NewTextFile).icon(glyph::FILE).enabled(has_folder),
            MenuItem::new("Paste", Action::CmdPaste).icon(glyph::PASTE).shortcut("Ctrl+V").enabled(has_clip && has_folder).sep(),
            MenuItem::new("Refresh", Action::Refresh).icon(glyph::REFRESH).shortcut("F5"),
            MenuItem::new("Command palette", Action::OpenPalette).icon(glyph::TERMINAL).shortcut("Ctrl+K").sep(),
        ];
        if let Some(f) = folder {
            items.push(MenuItem::new("Open in Terminal", Action::OpenTerminal(f.clone())).icon(glyph::TERMINAL));
            items.push(MenuItem::new("Open in VS Code", Action::OpenVSCode(f.clone())).icon(glyph::CODE));
            items.push(MenuItem::new("Open in Windows Explorer", Action::OpenInExplorer(f.clone())).icon(glyph::OPEN));
            items.push(MenuItem::new("Analyze disk usage", Action::AnalyzePath(f)).icon(glyph::LIGHTNING));
        }
        items.push(MenuItem::new("Toggle hidden files", Action::ToggleHidden).icon(glyph::VIEW).sep());
        items.push(MenuItem::new("Toggle theme", Action::ToggleTheme).icon(glyph::PALETTE));
        items.push(MenuItem::new("Settings", Action::ShowSettings).icon(glyph::SETTINGS));
        self.open_menu(pos, 284.0, items, None);
    }

    pub fn open_sidebar_context_menu(&mut self, pos: Pos2, target: SidebarTarget) {
        let mut items = Vec::new();
        match &target {
            SidebarTarget::Home => {
                items.push(MenuItem::new("Open", Action::GoHome).icon(glyph::HOME));
                items.push(MenuItem::new("Open in new tab", Action::OpenInNewTab(PathBuf::new())).icon(glyph::ADD));
            }
            SidebarTarget::Gallery => {
                items.push(MenuItem::new("Open", Action::GoGallery).icon(glyph::GALLERY));
            }
            SidebarTarget::Analysis => {
                items.push(MenuItem::new("Open", Action::SidebarAnalysis).icon(glyph::LIGHTNING));
                items.push(MenuItem::new("Rescan", Action::RescanAnalysis).icon(glyph::REFRESH));
            }
            SidebarTarget::ThisPc => {
                items.push(MenuItem::new("Open", Action::GoThisPc).icon(glyph::THIS_PC));
            }
            SidebarTarget::Known(key) => {
                if let Some(kf) = self.known.iter().find(|k| k.key == *key).cloned() {
                    items.push(MenuItem::new("Open", Action::GoKnown(key.clone())).icon(kf.glyph));
                    items.push(MenuItem::new("Open in new tab", Action::OpenInNewTab(kf.path.clone())).icon(glyph::ADD));
                    items.push(MenuItem::new("Unpin from Quick access", Action::UnpinKnown(key.clone())).icon(glyph::PIN).sep());
                    items.push(MenuItem::new("Open in Terminal", Action::OpenTerminal(kf.path.clone())).icon(glyph::TERMINAL));
                    items.push(MenuItem::new("Copy path", Action::CopyPath).icon(glyph::COPY_PATH));
                }
            }
            SidebarTarget::Path(p) => {
                items.push(MenuItem::new("Open", Action::OpenPath(p.clone())).icon(glyph::FOLDER));
                items.push(MenuItem::new("Open in new tab", Action::OpenInNewTab(p.clone())).icon(glyph::ADD));
                items.push(MenuItem::new("Unpin from Quick access", Action::UnpinFolder(p.clone())).icon(glyph::PIN).sep());
                items.push(MenuItem::new("Open in Terminal", Action::OpenTerminal(p.clone())).icon(glyph::TERMINAL));
                items.push(MenuItem::new("Copy path", Action::CopyPath).icon(glyph::COPY_PATH));
            }
            SidebarTarget::Drive(p) => {
                items.push(MenuItem::new("Open", Action::OpenPath(p.clone())).icon(glyph::DRIVE));
                items.push(MenuItem::new("Open in new tab", Action::OpenInNewTab(p.clone())).icon(glyph::ADD));
                items.push(MenuItem::new("Analyze disk usage", Action::AnalyzePath(p.clone())).icon(glyph::LIGHTNING));
                items.push(MenuItem::new("Open in Terminal", Action::OpenTerminal(p.clone())).icon(glyph::TERMINAL).sep());
                items.push(MenuItem::new("Copy path", Action::CopyPath).icon(glyph::COPY_PATH));
            }
            SidebarTarget::Tree(p) => {
                items.push(MenuItem::new("Open", Action::OpenPath(p.clone())).icon(glyph::FOLDER));
                items.push(MenuItem::new("Open in new tab", Action::OpenInNewTab(p.clone())).icon(glyph::ADD));
                let pinned = self.config.pinned.iter().any(|x| x == p);
                if pinned {
                    items.push(MenuItem::new("Unpin from Quick access", Action::UnpinFolder(p.clone())).icon(glyph::PIN).sep());
                } else {
                    items.push(MenuItem::new("Pin to Quick access", Action::PinFolder(p.clone())).icon(glyph::PIN).sep());
                }
                items.push(MenuItem::new("Analyze disk usage", Action::AnalyzePath(p.clone())).icon(glyph::LIGHTNING));
                items.push(MenuItem::new("Open in Terminal", Action::OpenTerminal(p.clone())).icon(glyph::TERMINAL));
                items.push(MenuItem::new("Copy path", Action::CopyPath).icon(glyph::COPY_PATH));
            }
        }
        self.open_menu(pos, 250.0, items, None);
    }

    pub fn open_tab_context_menu(&mut self, pos: Pos2, idx: usize) {
        let loc = self.tabs.get(idx).map(|t| t.location.clone());
        let mut items = vec![
            MenuItem::new("Close tab", Action::TabClose(idx)).icon(glyph::CLOSE).shortcut("Ctrl+W"),
            MenuItem::new("Close other tabs", Action::CloseOtherTabs(idx)).enabled(self.tabs.len() > 1),
            MenuItem::new("Duplicate tab", Action::DuplicateTab(idx)).icon(glyph::COPY),
        ];
        if let Some(Location::Folder(p)) = loc {
            items.push(MenuItem::new("Open in Windows Explorer", Action::OpenInExplorer(p)).icon(glyph::OPEN).sep());
        }
        self.open_menu(pos, 240.0, items, None);
    }

    pub fn open_palette(&mut self) {
        if self.palette.is_some() {
            self.palette = None;
            self.focus = Focus::Content;
            return;
        }
        let mut items: Vec<PaletteItem> = Vec::new();
        let folder = self.current_folder();
        let add = |items: &mut Vec<PaletteItem>, title: &str, subtitle: &str, icon: char, shortcut: &str, action: Action| {
            items.push(PaletteItem {
                title: title.to_string(),
                subtitle: subtitle.to_string(),
                icon,
                shortcut: shortcut.to_string(),
                action,
                is_file: false,
            });
        };
        add(&mut items, "Undo", "Undo the last Xplor operation", glyph::UNDO, "Ctrl+Z", Action::Undo);
        add(&mut items, "Redo", "Redo the last undone operation", glyph::REDO, "Ctrl+Y", Action::Redo);
        add(&mut items, "New tab", "Open a fresh Home tab", glyph::ADD, "Ctrl+T", Action::NewTab);
        add(&mut items, "New folder", "Create a folder in the current directory", glyph::FOLDER_NEW, "Ctrl+Shift+N", Action::NewFolder);
        add(&mut items, "New text document", "Create a .txt file", glyph::FILE, "", Action::NewTextFile);
        add(&mut items, "Toggle theme", "Switch between light and dark", glyph::PALETTE, "", Action::ToggleTheme);
        add(&mut items, "Settings", "Theme, accent color, background tint and click behavior", glyph::SETTINGS, "Ctrl+,", Action::ShowSettings);
        add(&mut items, "Choose columns...", "Show, hide, reorder and resize columns", glyph::DETAILS, "", Action::ShowColumns);
        add(&mut items, "Single-click to open", "Toggle single-click vs double-click opening", glyph::OPEN, "", Action::ToggleSingleClick);
        add(&mut items, "Disk analysis", "Scan a drive or folder and explore a treemap", glyph::LIGHTNING, "", Action::SidebarAnalysis);
        add(&mut items, "Toggle hidden files", "Show or hide hidden and system items", glyph::VIEW, "Ctrl+H", Action::ToggleHidden);
        add(&mut items, "Toggle file extensions", "Show or hide file name extensions", glyph::RENAME, "", Action::ToggleExtensions);
        add(&mut items, "Toggle folder sizes", "Calculate folder sizes in the background", glyph::HASH, "", Action::ToggleFolderSizes);
        add(&mut items, "Toggle preview pane", "Preview images, text and metadata", glyph::PREVIEW, "Alt+P", Action::TogglePreview);
        add(&mut items, "Toggle sidebar", "Show or hide the navigation pane", glyph::HAMBURGER, "", Action::ToggleSidebar);
        add(&mut items, "View: Details", "Table with columns", glyph::DETAILS, "", Action::SetView(ViewMode::Details));
        add(&mut items, "View: List", "Compact multi-column list", glyph::LIST, "", Action::SetView(ViewMode::List));
        add(&mut items, "View: Tiles", "Medium tiles with details", glyph::TILES, "", Action::SetView(ViewMode::Tiles));
        add(&mut items, "View: Medium icons", "Grid of medium icons", glyph::LARGE_ICONS, "", Action::SetView(ViewMode::MediumIcons));
        add(&mut items, "View: Large icons", "Grid of large icons", glyph::PICTURE, "", Action::SetView(ViewMode::LargeIcons));
        add(&mut items, "Sort by name", "Natural name order", glyph::SORT, "", Action::SetSort(SortKey::Name, true));
        add(&mut items, "Sort by date modified", "Newest or oldest first", glyph::SORT, "", Action::SetSort(SortKey::Modified, false));
        add(&mut items, "Sort by type", "Group by file type", glyph::SORT, "", Action::SetSort(SortKey::Type, true));
        add(&mut items, "Sort by size", "Largest or smallest first", glyph::SORT, "", Action::SetSort(SortKey::Size, false));
        add(&mut items, "Filter: Images", "Show only images", glyph::PICTURE, "", Action::SetFilterKind(Some(FileKind::Image)));
        add(&mut items, "Filter: Documents", "Show only documents", glyph::DOCUMENT, "", Action::SetFilterKind(Some(FileKind::Document)));
        add(&mut items, "Filter: Videos", "Show only videos", glyph::VIDEO, "", Action::SetFilterKind(Some(FileKind::Video)));
        add(&mut items, "Filter: Large files (> 100 MB)", "Show only large items", glyph::FILTER, "", Action::ToggleFilterLarge);
        add(&mut items, "Clear filters", "Show every item again", glyph::CLEAR, "", Action::ClearFilter);
        add(&mut items, "Batch rename selected...", "Rename many items with a pattern", glyph::RENAME, "", Action::BatchRename);
        add(&mut items, "Properties", "General, details, security and SHA-256 for the selection", glyph::INFO, "Alt+Enter", Action::PropertiesSelected);
        add(&mut items, "Copy SHA-256", "Hash the selected file and copy it", glyph::HASH, "", Action::CopySha256);
        add(&mut items, "Copy current folder path", "Put the path on the clipboard", glyph::COPY_PATH, "", Action::CopyPath);
        add(&mut items, "Pin current folder to Quick access", "Add a shortcut to the sidebar", glyph::PIN, "", Action::PinCurrentFolder);
        add(&mut items, "Refresh", "Reload the current view", glyph::REFRESH, "F5", Action::Refresh);
        add(&mut items, "Go to Home", "Quick access, recent files and drives", glyph::HOME, "", Action::GoHome);
        add(&mut items, "Go to Gallery", "Photos from your Pictures folder", glyph::GALLERY, "", Action::GoGallery);
        add(&mut items, "Go to This PC", "Folders and drives", glyph::THIS_PC, "", Action::GoThisPc);
        for k in self.known.clone() {
            add(&mut items, &format!("Go to {}", k.name), &fs::display_path(&k.path), k.glyph, "", Action::GoKnown(k.key.to_string()));
        }
        if let Some(f) = &folder {
            add(&mut items, "Analyze this folder", &fs::display_path(f), glyph::LIGHTNING, "", Action::AnalyzePath(f.clone()));
            add(&mut items, "Open terminal here", &fs::display_path(f), glyph::TERMINAL, "", Action::OpenTerminal(f.clone()));
            add(&mut items, "Open in VS Code", &fs::display_path(f), glyph::CODE, "", Action::OpenVSCode(f.clone()));
            add(&mut items, "Open in Windows Explorer", &fs::display_path(f), glyph::OPEN, "", Action::OpenInExplorer(f.clone()));
        }
        add(&mut items, "Keyboard shortcuts", "See every shortcut at a glance", glyph::INFO, "F1", Action::ShowShortcuts);
        add(&mut items, "About Xplor", "Version and feature overview", glyph::INFO, "", Action::ShowAbout);

        let entries: Vec<Entry> = self.active().entries.iter().take(250).cloned().collect();
        for e in entries {
            items.push(PaletteItem {
                title: e.name.clone(),
                subtitle: format!("{}  ·  {}", e.type_name, if e.is_dir { "Folder".to_string() } else { fs::format_size(e.size) }),
                icon: if e.is_dir { glyph::FOLDER } else { glyph::FILE },
                shortcut: String::new(),
                action: Action::OpenPath(e.path.clone()),
                is_file: true,
            });
        }

        let filtered = Self::filter_palette(&items, "");
        self.palette = Some(PaletteState {
            query: String::new(),
            items,
            filtered,
            sel: 0,
            focus: true,
        });
        self.focus = Focus::Palette;
    }

    pub fn filter_palette(items: &[PaletteItem], query: &str) -> Vec<usize> {
        let q = query.trim().to_lowercase();
        if q.is_empty() {
            let mut out: Vec<usize> = Vec::new();
            for (i, it) in items.iter().enumerate() {
                if !it.is_file {
                    out.push(i);
                }
            }
            let mut files = 0;
            for (i, it) in items.iter().enumerate() {
                if it.is_file && files < 6 {
                    out.push(i);
                    files += 1;
                }
            }
            return out;
        }
        let mut scored: Vec<(i32, usize)> = Vec::new();
        for (i, it) in items.iter().enumerate() {
            let title = it.title.to_lowercase();
            let sub = it.subtitle.to_lowercase();
            let mut score = 0i32;
            if title == q {
                score += 1000;
            } else if title.starts_with(&q) {
                score += 500;
            } else if title.contains(&q) {
                score += 300;
            } else if let Some(s) = fuzzy_score(&title, &q) {
                score += s;
            } else if sub.contains(&q) {
                score += 40;
            } else {
                continue;
            }
            if !it.is_file {
                score += 30;
            }
            scored.push((score, i));
        }
        scored.sort_by(|a, b| b.0.cmp(&a.0).then_with(|| a.1.cmp(&b.1)));
        scored.into_iter().take(60).map(|(_, i)| i).collect()
    }

    pub fn update_palette_filter(&mut self) {
        if let Some(p) = &mut self.palette {
            p.filtered = Self::filter_palette(&p.items, &p.query);
            p.sel = 0;
        }
    }

    pub fn execute_palette_item(&mut self, idx: usize) {
        let Some(p) = &self.palette else {
            return;
        };
        let Some(&item_idx) = p.filtered.get(idx) else {
            return;
        };
        let action = p.items[item_idx].action.clone();
        self.palette = None;
        self.focus = Focus::Content;
        self.perform(action);
    }

    // -----------------------------------------------------------------------
    // Actions
    // -----------------------------------------------------------------------

    pub fn perform(&mut self, action: Action) {
        match action {
            Action::None => {}
            Action::WinMinimize => {
                self.ctx.send_viewport_cmd(ViewportCommand::Minimized(true));
            }
            Action::WinMaximize => {
                let max = self.ctx.input(|i| i.viewport().maximized.unwrap_or(false));
                self.ctx.send_viewport_cmd(ViewportCommand::Maximized(!max));
            }
            Action::WinClose => {
                self.save_config();
                self.ctx.send_viewport_cmd(ViewportCommand::Close);
            }
            Action::TabSelect(i) => {
                if i < self.tabs.len() {
                    self.active_tab = i;
                    self.address_edit = None;
                    self.search_text.clear();
                    self.focus = Focus::Content;
                }
            }
            Action::TabClose(i) => self.close_tab(i),
            Action::NewTab => self.new_tab(),
            Action::CloseOtherTabs(idx) => {
                let keep = self.tabs.get(idx).cloned();
                if let Some(tab) = keep {
                    let loc = tab.location.clone();
                    self.tabs.clear();
                    let mut new_tab = Tab::new(loc, &self.config);
                    new_tab.sort = tab.sort;
                    new_tab.sort_asc = tab.sort_asc;
                    new_tab.view = tab.view;
                    new_tab.columns = tab.columns;
                    new_tab.column_widths = tab.column_widths;
                    self.tabs.push(new_tab);
                    self.active_tab = 0;
                    self.load_tab(0, true);
                }
            }
            Action::DuplicateTab(idx) => {
                if let Some(tab) = self.tabs.get(idx) {
                    let loc = tab.location.clone();
                    self.navigate(loc, true, true);
                }
            }
            Action::Back => self.go_back(),
            Action::Forward => self.go_forward(),
            Action::Up => self.go_up(),
            Action::Refresh => self.refresh(),
            Action::AddressSegment(i) => {
                let crumbs = self.current_folder().map(|p| fs::breadcrumbs(&p)).unwrap_or_default();
                if let Some(c) = crumbs.get(i) {
                    let p = c.path.clone();
                    self.navigate(Location::Folder(p), true, false);
                }
            }
            Action::AddressEdit => {
                let current = self.current_folder().map(|p| fs::display_path(&p)).unwrap_or_default();
                self.address_edit = Some(current);
                self.address_focus = true;
                self.focus = Focus::Address;
            }
            Action::SearchFocus => {
                self.search_focus = true;
                self.focus = Focus::Search;
            }
            Action::SearchClear => {
                self.clear_search();
                self.search_focus = true;
                self.focus = Focus::Search;
            }
            Action::CmdCut => self.copy_selection(true),
            Action::CmdCopy => self.copy_selection(false),
            Action::CmdPaste => self.paste(),
            Action::Undo => self.undo(),
            Action::Redo => self.redo(),
            Action::WindowsContextMenu => self.show_native_item_menu(self.last_context_pos),
            Action::CmdRename => {
                let idx = self.active().entries.iter().position(|e| self.active().selected.contains(&e.path));
                if let Some(i) = idx {
                    self.start_rename(i);
                }
            }
            Action::CmdDelete => self.request_delete(false),
            Action::CmdPreview => self.perform(Action::TogglePreview),
            Action::CmdPalette => self.open_palette(),
            Action::SidebarToggle => self.perform(Action::ToggleSidebar),
            Action::SidebarHome | Action::GoHome => self.navigate(Location::Home, true, false),
            Action::SidebarGallery | Action::GoGallery => self.navigate(Location::Gallery, true, false),
            Action::SidebarThisPc | Action::GoThisPc => self.navigate(Location::ThisPc, true, false),
            Action::SidebarKnown(k) | Action::GoKnown(k) => {
                if let Some(kf) = self.known.iter().find(|x| x.key == k).cloned() {
                    self.navigate(Location::Folder(kf.path), true, false);
                }
            }
            Action::SidebarPath(p) | Action::SidebarDrive(p) | Action::GoFolder(p) => {
                self.navigate(Location::Folder(p), true, false);
            }
            Action::SidebarPin(p) => {
                self.config.pinned.retain(|x| x != &p);
                self.save_config();
                self.toast("Unpinned from Quick access");
            }
            Action::SidebarUnpinKnown(k) | Action::UnpinKnown(k) => {
                if !self.config.unpinned_known.iter().any(|x| x == &k) {
                    self.config.unpinned_known.push(k);
                }
                self.save_config();
                self.toast("Unpinned from Quick access");
            }
            Action::SidebarToggleThisPc => {
                self.config.this_pc_expanded = !self.config.this_pc_expanded;
                self.save_config();
            }
            Action::SidebarAnalysis => {
                let root = if let Some(f) = self.current_folder() {
                    drive_root_of(&f)
                } else if let Location::Analysis(r) = self.active().location.clone() {
                    r
                } else {
                    self.drives
                        .iter()
                        .find(|d| d.drive_type == 3)
                        .map(|d| d.path.clone())
                        .unwrap_or_else(|| PathBuf::from("C:\\"))
                };
                self.navigate(Location::Analysis(root), true, false);
            }
            Action::GoAnalysis(p) | Action::AnalyzePath(p) => {
                self.navigate(Location::Analysis(p), true, false);
            }
            Action::RescanAnalysis => {
                if let Location::Analysis(root) = self.active().location.clone() {
                    self.start_analysis(root);
                } else if let Some(a) = &self.analysis {
                    let root = a.root.clone();
                    self.start_analysis(root);
                }
            }
            Action::CancelAnalysis => self.cancel_analysis(),
            Action::ShowSettings => self.open_settings(),
            Action::ShowColumns => {
                self.dialog = Some(Dialog::Columns);
                self.focus = Focus::Dialog;
            }
            Action::ToggleColumn(col) => self.toggle_column(col),
            Action::ResetColumns => self.reset_columns(),
            Action::ToggleSingleClick => self.toggle_single_click(),
            Action::QuickLook => {
                let mut sel = self.selected_entries();
                if sel.is_empty() && matches!(self.active().location, Location::Gallery) {
                    if let Some(p) = self.active().selected.iter().next().cloned() {
                        if let Some(e) = fs::entry_for_path(&p) {
                            sel.push(e);
                        }
                    }
                }
                if sel.len() == 1 {
                    let e = sel[0].clone();
                    self.dialog = Some(Dialog::QuickLook { path: e.path.clone(), entry: Some(e) });
                    self.focus = Focus::Dialog;
                } else {
                    self.toast("Select one file to quick look.");
                }
            }
            Action::OpenPath(p) => self.open_path(&p),
            Action::OpenInNewTab(p) => {
                if p.as_os_str().is_empty() {
                    match self.active().location.clone() {
                        Location::Home => self.navigate(Location::Home, true, true),
                        Location::Gallery => self.navigate(Location::Gallery, true, true),
                        Location::ThisPc => self.navigate(Location::ThisPc, true, true),
                        Location::Folder(f) => self.navigate(Location::Folder(f), true, true),
                        Location::Analysis(r) => self.navigate(Location::Analysis(r), true, true),
                    }
                } else {
                    self.navigate(Location::Folder(p), true, true);
                }
            }
            Action::PinFolder(p) => {
                if !self.config.pinned.iter().any(|x| x == &p) {
                    self.config.pinned.push(p);
                    self.save_config();
                    self.toast("Pinned to Quick access");
                }
            }
            Action::UnpinFolder(p) => {
                self.config.pinned.retain(|x| x != &p);
                self.save_config();
                self.toast("Unpinned from Quick access");
            }
            Action::CopyPath => self.copy_paths_to_clipboard(false),
            Action::CopyAsPath => self.copy_paths_to_clipboard(true),
            Action::CopySha256 => {
                let sel = self.selected_entries();
                if let Some(e) = sel.first() {
                    if e.is_dir {
                        self.toast("SHA-256 is available for files.");
                    } else {
                        self.start_hash(e.path.clone(), true);
                        self.toast("Computing SHA-256...");
                    }
                }
            }
            Action::BatchRename => self.open_batch_rename(),
            Action::OpenTerminal(p) => {
                let p = if p.as_os_str().is_empty() { self.current_folder().unwrap_or_default() } else { p };
                if p.as_os_str().is_empty() {
                    self.toast("Open a folder first.");
                } else if let Err(e) = fs::open_terminal(&p) {
                    self.toast(&e);
                }
            }
            Action::OpenVSCode(p) => {
                let p = if p.as_os_str().is_empty() { self.current_folder().unwrap_or_default() } else { p };
                if p.as_os_str().is_empty() {
                    self.toast("Open a folder first.");
                } else if let Err(e) = fs::open_in_vscode(&p) {
                    self.toast(&e);
                }
            }
            Action::OpenInExplorer(p) => {
                let p = if p.as_os_str().is_empty() { self.current_folder().unwrap_or_default() } else { p };
                if !p.as_os_str().is_empty() {
                    if let Err(e) = fs::open_in_windows_explorer(&p) {
                        self.toast(&e);
                    }
                }
            }
            Action::ToggleTheme => {
                self.theme_mode = if self.theme_mode == ThemeMode::Dark { ThemeMode::Light } else { ThemeMode::Dark };
                self.apply_theme();
                self.save_config();
            }
            Action::ToggleHidden => {
                self.config.show_hidden = !self.config.show_hidden;
                self.save_config();
                let idx = self.active_tab;
                self.load_tab(idx, false);
                self.toast(if self.config.show_hidden { "Hidden items shown" } else { "Hidden items hidden" });
            }
            Action::ToggleExtensions => {
                self.config.show_extensions = !self.config.show_extensions;
                self.save_config();
                let idx = self.active_tab;
                self.apply_filter_sort(idx);
                self.toast(if self.config.show_extensions { "File extensions shown" } else { "File extensions hidden" });
            }
            Action::ToggleFolderSizes => {
                self.config.show_folder_sizes = !self.config.show_folder_sizes;
                self.save_config();
                let idx = self.active_tab;
                if self.config.show_folder_sizes {
                    self.start_folder_sizes(idx);
                } else {
                    if let Some(cancel) = self.tabs[idx].size_cancel.take() {
                        cancel.store(true, Ordering::Relaxed);
                    }
                    self.tabs[idx].folder_sizes.clear();
                    for e in &mut self.tabs[idx].raw_entries {
                        e.folder_size = None;
                    }
                    self.apply_filter_sort(idx);
                }
                self.toast(if self.config.show_folder_sizes { "Folder sizes on" } else { "Folder sizes off" });
            }
            Action::TogglePreview => {
                self.config.preview_pane = !self.config.preview_pane;
                self.save_config();
            }
            Action::ToggleSidebar => {
                self.config.sidebar_visible = !self.config.sidebar_visible;
                self.save_config();
            }
            Action::SetView(v) => self.set_view(v),
            Action::SetSort(k, asc) => self.set_sort(k, asc),
            Action::SetFilterKind(k) => {
                self.active_mut().filter.kind = k;
                let idx = self.active_tab;
                self.apply_filter_sort(idx);
            }
            Action::ToggleFilterLarge => {
                let v = !self.active().filter.large_only;
                self.active_mut().filter.large_only = v;
                let idx = self.active_tab;
                self.apply_filter_sort(idx);
            }
            Action::ToggleFilterWeek => {
                let v = !self.active().filter.recent_week;
                self.active_mut().filter.recent_week = v;
                let idx = self.active_tab;
                self.apply_filter_sort(idx);
            }
            Action::ClearFilter => {
                self.active_mut().filter = Filter::none();
                let idx = self.active_tab;
                self.apply_filter_sort(idx);
            }
            Action::ClearFilterKind => {
                self.active_mut().filter.kind = None;
                let idx = self.active_tab;
                self.apply_filter_sort(idx);
            }
            Action::ClearFilterLarge => {
                self.active_mut().filter.large_only = false;
                let idx = self.active_tab;
                self.apply_filter_sort(idx);
            }
            Action::ClearFilterWeek => {
                self.active_mut().filter.recent_week = false;
                let idx = self.active_tab;
                self.apply_filter_sort(idx);
            }
            Action::NewFolder => self.new_folder(),
            Action::NewTextFile => self.new_text_file(false),
            Action::NewMarkdownFile => self.new_text_file(true),
            Action::OpenSelected => self.open_selected(),
            Action::OpenWithSelected => {
                let sel = self.selected_entries();
                if let Some(e) = sel.first() {
                    if let Err(err) = fs::open_with_dialog(&e.path) {
                        self.toast(&err);
                    }
                }
            }
            Action::PropertiesSelected => self.open_properties(),
            Action::DeleteSelected => self.request_delete(false),
            Action::PermanentDeleteSelected => self.request_delete(true),
            Action::ShareCopyPath => self.copy_paths_to_clipboard(false),
            Action::ShareCopyAsPath => self.copy_paths_to_clipboard(true),
            Action::ShareEmail => {
                let paths = self.selected_paths();
                let body = paths.iter().map(|p| fs::display_path(p)).collect::<Vec<_>>().join("\r\n");
                let url = format!("mailto:?subject=Shared%20from%20Xplor&body={}", url_encode(&body));
                let wide: Vec<u16> = url.encode_utf16().chain(std::iter::once(0)).collect();
                let op: Vec<u16> = "open\0".encode_utf16().collect();
                unsafe {
                    let _ = windows::Win32::UI::Shell::ShellExecuteW(
                        HWND(self.hwnd as *mut std::ffi::c_void),
                        windows::core::PCWSTR(op.as_ptr()),
                        windows::core::PCWSTR(wide.as_ptr()),
                        windows::core::PCWSTR::null(),
                        windows::core::PCWSTR::null(),
                        windows::Win32::UI::WindowsAndMessaging::SW_SHOWNORMAL,
                    );
                }
            }
            Action::ShowShortcuts => {
                self.dialog = Some(Dialog::Shortcuts);
                self.focus = Focus::Dialog;
            }
            Action::ShowAbout => {
                self.dialog = Some(Dialog::About);
                self.focus = Focus::Dialog;
            }
            Action::OpenPalette => self.open_palette(),
            Action::PinCurrentFolder => {
                if let Some(p) = self.current_folder() {
                    self.perform(Action::PinFolder(p));
                }
            }
            Action::PreviewCopyHash => self.request_preview_hash(),
            Action::PreviewReveal => {
                let sel = self.selected_entries();
                if let Some(e) = sel.first() {
                    let _ = fs::open_in_windows_explorer(&e.path);
                } else if let Some(p) = self.selected_paths().first().cloned() {
                    let _ = fs::open_in_windows_explorer(&p);
                }
            }
            Action::PreviewClose => self.perform(Action::TogglePreview),
            Action::DialogButton(i) => self.perform_dialog_button(i),
            Action::DialogClose => self.close_dialog(),
            Action::DialogCopyHash => {
                if let Some(Dialog::Properties { hash: Some(h), .. }) = &self.dialog {
                    fs::clipboard_set_text(h);
                    self.toast("SHA-256 copied to clipboard");
                }
            }
            Action::DialogCopyPath => {
                if let Some(Dialog::Properties { path, .. }) = &self.dialog {
                    fs::clipboard_set_text(&fs::display_path(path));
                    self.toast("Path copied");
                }
            }
            Action::PalettePick(i) => self.execute_palette_item(i),
            Action::DismissToast => {
                self.toast = None;
            }
            Action::ClearRecent => {
                self.config.recent.clear();
                self.save_config();
            }
            Action::OpenTabLocation(idx) => {
                if let Some(tab) = self.tabs.get(idx) {
                    if let Location::Folder(p) = &tab.location {
                        let p = p.clone();
                        let _ = fs::open_in_windows_explorer(&p);
                    }
                }
            }
        }
    }

    pub fn close_dialog(&mut self) {
        self.dialog = None;
        self.focus = Focus::Content;
    }

    pub fn perform_dialog_button(&mut self, idx: usize) {
        let Some(dialog) = &self.dialog else {
            return;
        };
        match dialog {
            Dialog::ConfirmDelete { .. } => {
                if idx == 0 {
                    self.close_dialog();
                } else {
                    self.confirm_delete();
                }
            }
            Dialog::Properties { .. } => {
                if idx == 0 {
                    self.perform(Action::DialogCopyPath);
                } else {
                    self.close_dialog();
                }
            }
            Dialog::BatchRename { .. } => {
                if idx == 0 {
                    self.close_dialog();
                } else {
                    self.confirm_batch_rename();
                }
            }
            Dialog::Shortcuts | Dialog::About => {
                self.close_dialog();
            }
            Dialog::Settings => {
                if idx == 0 {
                    self.settings_accent_custom = false;
                    self.settings_tint_on = false;
                    self.apply_settings_live();
                } else {
                    self.close_dialog();
                }
            }
            Dialog::Columns => {
                if idx == 0 {
                    self.reset_columns();
                } else {
                    self.close_dialog();
                }
            }
            Dialog::QuickLook { path, .. } => {
                let path = path.clone();
                if idx == 0 {
                    self.close_dialog();
                    self.open_path(&path);
                } else if idx == 1 {
                    let _ = fs::open_in_windows_explorer(&path);
                } else {
                    self.close_dialog();
                }
            }
        }
    }

    // -----------------------------------------------------------------------
    // Keyboard, drops, background polling
    // -----------------------------------------------------------------------

    pub fn handle_shortcuts(&mut self, ctx: &egui::Context) {
        if self.palette.is_some() || self.menu.is_some() || self.dialog.is_some() {
            return;
        }
        let (ctrl, shift, alt) = ctx.input(|i| (i.modifiers.ctrl, i.modifiers.shift, i.modifiers.alt));
        let pressed = |key: Key| ctx.input(|i| i.key_pressed(key));
        let v_down = unsafe { (GetAsyncKeyState(VK_V.0 as i32) as u16 & 0x8000) != 0 };
        let paste_key_edge = ctrl && !alt && v_down && !self.prev_ctrl_v_down;
        self.prev_ctrl_v_down = v_down;
        let typing = self.address_edit.is_some()
            || self.search_focus
            || matches!(self.focus, Focus::Search | Focus::Rename | Focus::Dialog | Focus::Palette);
        if typing {
            if ctrl && !alt {
                if pressed(Key::L) {
                    self.perform(Action::AddressEdit);
                    return;
                }
                if pressed(Key::F) || pressed(Key::E) {
                    self.perform(Action::SearchFocus);
                    return;
                }
                if pressed(Key::K) || pressed(Key::P) {
                    self.open_palette();
                    return;
                }
                if pressed(Key::Comma) {
                    self.perform(Action::ShowSettings);
                    return;
                }
            }
            return;
        }
        let (ev_copy, ev_cut, ev_paste) = ctx.input(|i| {
            let mut copy = false;
            let mut cut = false;
            let mut paste = false;
            for e in &i.events {
                match e {
                    egui::Event::Copy => copy = true,
                    egui::Event::Cut => cut = true,
                    egui::Event::Paste(_) => paste = true,
                    _ => {}
                }
            }
            (copy, cut, paste)
        });
        if ev_copy {
            self.copy_selection(false);
            return;
        }
        if ev_cut {
            if shift && !ctrl {
                self.request_delete(true);
            } else {
                self.copy_selection(true);
            }
            return;
        }
        if ev_paste || paste_key_edge {
            self.paste();
            return;
        }
        if ctrl && !alt {
            if pressed(Key::Z) {
                if shift {
                    self.redo();
                } else {
                    self.undo();
                }
                return;
            }
            if pressed(Key::Y) {
                self.redo();
                return;
            }
            if pressed(Key::T) {
                if shift {
                    self.reopen_closed_tab();
                } else {
                    self.new_tab();
                }
                return;
            }
            if pressed(Key::W) {
                let idx = self.active_tab;
                self.close_tab(idx);
                return;
            }
            if pressed(Key::Tab) {
                if self.tabs.len() > 1 {
                    let n = self.tabs.len();
                    self.active_tab = if shift { (self.active_tab + n - 1) % n } else { (self.active_tab + 1) % n };
                    self.address_edit = None;
                    self.search_text.clear();
                    self.focus = Focus::Content;
                }
                return;
            }
            if pressed(Key::L) {
                self.perform(Action::AddressEdit);
                return;
            }
            if pressed(Key::F) || pressed(Key::E) {
                self.perform(Action::SearchFocus);
                return;
            }
            if pressed(Key::K) || pressed(Key::P) {
                self.open_palette();
                return;
            }
            if pressed(Key::Comma) {
                self.perform(Action::ShowSettings);
                return;
            }
            if pressed(Key::N) && shift {
                self.new_folder();
                return;
            }
            if pressed(Key::A) {
                self.select_all();
                return;
            }
            if pressed(Key::C) {
                self.copy_selection(false);
                return;
            }
            if pressed(Key::X) {
                self.copy_selection(true);
                return;
            }
            if pressed(Key::V) {
                self.paste();
                return;
            }
            if pressed(Key::H) {
                self.perform(Action::ToggleHidden);
                return;
            }
            if pressed(Key::R) && shift {
                self.refresh();
                return;
            }
        }
        if alt {
            if pressed(Key::ArrowLeft) {
                self.go_back();
                return;
            }
            if pressed(Key::ArrowRight) {
                self.go_forward();
                return;
            }
            if pressed(Key::ArrowUp) {
                self.go_up();
                return;
            }
            if pressed(Key::P) {
                self.perform(Action::TogglePreview);
                return;
            }
            if pressed(Key::Enter) {
                self.open_properties();
                return;
            }
        }
        if pressed(Key::F1) {
            self.perform(Action::ShowShortcuts);
            return;
        }
        if pressed(Key::F2) {
            let idx = self.active().entries.iter().position(|e| self.active().selected.contains(&e.path));
            if let Some(i) = idx {
                self.start_rename(i);
            }
            return;
        }
        if pressed(Key::F5) {
            self.refresh();
            return;
        }
        if pressed(Key::Delete) {
            self.request_delete(shift);
            return;
        }
        if pressed(Key::Enter) {
            self.open_selected();
            return;
        }
        if pressed(Key::Space) {
            self.perform(Action::QuickLook);
            return;
        }
        if pressed(Key::Backspace) {
            self.go_back();
            return;
        }
        if pressed(Key::Escape) {
            if self.active().search.active {
                self.clear_search();
            } else if !self.active().selected.is_empty() {
                self.clear_selection();
            }
            return;
        }
        if pressed(Key::ArrowLeft) {
            self.move_selection(-1, shift);
            return;
        }
        if pressed(Key::ArrowRight) {
            self.move_selection(1, shift);
            return;
        }
        if pressed(Key::ArrowUp) {
            let delta = if matches!(self.active().view, ViewMode::Details | ViewMode::List) { -1 } else { -4 };
            self.move_selection(delta, shift);
            return;
        }
        if pressed(Key::ArrowDown) {
            let delta = if matches!(self.active().view, ViewMode::Details | ViewMode::List) { 1 } else { 4 };
            self.move_selection(delta, shift);
            return;
        }
        if pressed(Key::Home) {
            self.move_selection(-100000, shift);
            return;
        }
        if pressed(Key::End) {
            self.move_selection(100000, shift);
            return;
        }
        if pressed(Key::PageUp) {
            self.move_selection(-10, shift);
            return;
        }
        if pressed(Key::PageDown) {
            self.move_selection(10, shift);
            return;
        }
        // Type-to-select.
        let text: String = ctx.input(|i| {
            i.events
                .iter()
                .filter_map(|e| match e {
                    egui::Event::Text(t) => Some(t.clone()),
                    _ => None,
                })
                .collect()
        });
        if !text.is_empty() && !text.chars().any(|c| c.is_control()) {
            let now = Instant::now();
            if self.type_buffer_time.map(|t| now.duration_since(t) > Duration::from_millis(900)).unwrap_or(true) {
                self.type_buffer.clear();
            }
            self.type_buffer.push_str(&text.to_lowercase());
            self.type_buffer_time = Some(now);
            let prefix = self.type_buffer.clone();
            let idx = self.active().entries.iter().position(|e| e.name.to_lowercase().starts_with(&prefix));
            if let Some(i) = idx {
                self.select_index(i, false, false);
                self.active_mut().scroll_to = Some(i);
            }
        }
    }

    pub fn move_selection(&mut self, delta: i32, extend: bool) {
        let tab_idx = self.active_tab;
        let n = self.tabs[tab_idx].entries.len();
        if n == 0 {
            return;
        }
        let current = self.tabs[tab_idx]
            .entries
            .iter()
            .position(|e| self.tabs[tab_idx].selected.contains(&e.path));
        let next = match current {
            Some(i) => (i as i32 + delta).clamp(0, n as i32 - 1) as usize,
            None => if delta >= 0 { 0 } else { n - 1 },
        };
        self.select_index(next, false, extend);
        self.tabs[tab_idx].scroll_to = Some(next);
    }

    pub fn begin_drag(&mut self) {
        let paths = self.selected_paths();
        if paths.is_empty() {
            return;
        }
        self.drag_paths = paths;
        self.drag_active = true;
        self.drop_target = None;
    }

    pub fn can_drop_into(&self, target: &Path) -> bool {
        if !(self.drag_active || self.drag_hover) {
            return false;
        }
        if !target.is_dir() {
            return false;
        }
        if self.drag_active {
            for src in &self.drag_paths {
                if target == src || target.starts_with(src) {
                    return false;
                }
            }
        }
        true
    }

    pub fn finish_drag(&mut self, ctx: &egui::Context) {
        if !self.drag_active {
            return;
        }
        if ctx.input(|i| i.pointer.primary_down()) {
            let mut cursor = POINT::default();
            let mut rect = RECT::default();
            let outside = unsafe {
                GetCursorPos(&mut cursor).is_ok()
                    && GetWindowRect(HWND(self.hwnd as *mut std::ffi::c_void), &mut rect).is_ok()
                    && (cursor.x < rect.left
                        || cursor.x >= rect.right
                        || cursor.y < rect.top
                        || cursor.y >= rect.bottom)
            };
            if outside {
                let paths = std::mem::take(&mut self.drag_paths);
                self.drag_active = false;
                self.drop_target = None;
                if let Err(err) = fs::start_outbound_drag(self.hwnd, &paths) {
                    self.toast(&err);
                }
                self.reload_active();
                return;
            }
        }
        if !ctx.input(|i| i.pointer.any_released()) {
            return;
        }
        let paths = std::mem::take(&mut self.drag_paths);
        let target = self.drop_target.take();
        self.drag_active = false;
        let Some(dest) = target else {
            return;
        };
        if paths.is_empty() {
            return;
        }
        if paths.iter().all(|p| p.parent() == Some(dest.as_path())) {
            return;
        }
        let mods = ctx.input(|i| i.modifiers);
        let same_drive = paths.iter().all(|p| same_drive_path(p, &dest));
        let cut = if mods.shift {
            true
        } else if mods.ctrl {
            false
        } else {
            same_drive
        };
        match fs::paste_paths(&paths, &dest, cut) {
            Ok(created) => {
                let n = created.len();
                if cut {
                    let items: Vec<(PathBuf, PathBuf)> = paths
                        .iter()
                        .cloned()
                        .zip(created.iter().cloned())
                        .collect();
                    self.push_undo(UndoOp::Move { items });
                } else {
                    self.push_undo(UndoOp::Copy { sources: paths.clone(), created: created.clone() });
                }
                self.reload_active();
                let tab = self.active_mut();
                tab.selected.clear();
                for p in created {
                    tab.selected.insert(p);
                }
                let name = dest
                    .file_name()
                    .map(|n| n.to_string_lossy().into_owned())
                    .unwrap_or_else(|| fs::display_path(&dest));
                self.toast(&format!(
                    "{} {} item{} to {}",
                    if cut { "Moved" } else { "Copied" },
                    n,
                    if n == 1 { "" } else { "s" },
                    name
                ));
            }
            Err(e) => self.toast(&format!("Drop failed: {}", e.lines().next().unwrap_or(""))),
        }
    }

    pub fn handle_drops(&mut self, ctx: &egui::Context) {
        let (hovered, dropped) = ctx.input(|i| (i.raw.hovered_files.clone(), i.raw.dropped_files.clone()));
        self.drag_hover = !hovered.is_empty();
        if dropped.is_empty() {
            return;
        }
        let paths: Vec<PathBuf> = dropped.into_iter().filter_map(|f| f.path).collect();
        if paths.is_empty() {
            return;
        }
        let target = self.drop_target.take().filter(|p| p.is_dir());
        let Some(dest) = target.or_else(|| self.current_folder()) else {
            self.toast("Open a folder to drop items into.");
            return;
        };
        let shift = ctx.input(|i| i.modifiers.shift);
        match fs::paste_paths(&paths, &dest, shift) {
            Ok(created) => {
                let n = created.len();
                self.reload_active();
                let tab = self.active_mut();
                tab.selected.clear();
                for p in created {
                    tab.selected.insert(p);
                }
                self.toast(&format!(
                    "{} {} dropped item{}",
                    if shift { "Moved" } else { "Copied" },
                    n,
                    if n == 1 { "" } else { "s" }
                ));
            }
            Err(e) => self.toast(&format!("Drop failed: {}", e.lines().next().unwrap_or(""))),
        }
    }

    pub fn tick(&mut self) {
        if let Some(t) = self.search_debounce {
            if t.elapsed() > Duration::from_millis(240) {
                self.search_debounce = None;
                self.start_search();
            } else {
                self.ctx.request_repaint_after(Duration::from_millis(120));
            }
        }
        if let Some(t) = &self.toast {
            if Instant::now() >= t.until {
                self.toast = None;
            } else {
                self.ctx.request_repaint_after(Duration::from_millis(250));
            }
        }
        self.save_config_if_due();
    }

    pub fn poll_background(&mut self) {
        self.poll_search();
        self.poll_sizes();
        self.poll_hash();
        self.poll_preview_hash();
        self.poll_gallery();
        self.poll_analysis();
    }

    pub fn quick_items(&self) -> Vec<KnownFolder> {
        let mut out: Vec<KnownFolder> = Vec::new();
        for k in &self.known {
            if !self.config.unpinned_known.iter().any(|u| u == k.key) {
                out.push(k.clone());
            }
        }
        for p in &self.config.pinned {
            if p.is_dir() {
                let name = p.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_else(|| fs::display_path(p));
                out.push(KnownFolder { key: "custom", name, path: p.clone(), glyph: glyph::FOLDER });
            }
        }
        out
    }
}

fn same_drive_path(a: &Path, b: &Path) -> bool {
    match (a.components().next(), b.components().next()) {
        (Some(std::path::Component::Prefix(x)), Some(std::path::Component::Prefix(y))) => x.kind() == y.kind(),
        _ => false,
    }
}

impl eframe::App for App {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        self.apply_dwm_once();
        self.tick();
        self.poll_background();
        self.thumbs.poll(ctx);
        let busy = self.tabs.iter().any(|t| t.search.searching)
            || self
                .analysis
                .as_ref()
                .map(|a| a.status == AnalysisStatus::Scanning)
                .unwrap_or(false)
            || self.gallery_loading;
        if busy {
            ctx.request_repaint_after(Duration::from_millis(80));
        }
        self.handle_drops(ctx);
        self.handle_shortcuts(ctx);
        crate::ui::draw(self, ctx);
    }

    fn on_exit(&mut self, _gl: Option<&eframe::glow::Context>) {
        self.save_config();
    }
}

#[derive(Clone, Debug, PartialEq)]
pub enum SidebarTarget {
    Home,
    Gallery,
    Analysis,
    ThisPc,
    Known(String),
    Path(PathBuf),
    Drive(PathBuf),
    Tree(PathBuf),
}

pub fn drive_root_of(path: &Path) -> PathBuf {
    let s = fs::display_path(path);
    let bytes = s.as_bytes();
    if bytes.len() >= 2 && bytes[1] == b':' {
        let letter = s.chars().next().unwrap_or('C');
        return PathBuf::from(format!("{}:\\", letter));
    }
    if s.starts_with("\\\\") {
        let parts: Vec<&str> = s.trim_start_matches('\\').split('\\').filter(|p| !p.is_empty()).collect();
        if parts.len() >= 2 {
            return PathBuf::from(format!("\\\\{}\\{}", parts[0], parts[1]));
        }
    }
    PathBuf::from("C:\\")
}

fn fuzzy_score(text: &str, query: &str) -> Option<i32> {
    let tchars: Vec<char> = text.chars().collect();
    let mut score = 0i32;
    let mut last = 0usize;
    for qc in query.chars() {
        let mut found = None;
        for i in last..tchars.len() {
            if tchars[i] == qc {
                found = Some(i);
                break;
            }
        }
        let i = found?;
        score += if i == last { 12 } else { 4 };
        if i == 0 || tchars[i - 1] == ' ' || tchars[i - 1] == '-' || tchars[i - 1] == '_' {
            score += 8;
        }
        last = i + 1;
    }
    Some(score)
}

fn url_encode(s: &str) -> String {
    let mut out = String::new();
    for b in s.bytes() {
        match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => out.push(b as char),
            b' ' => out.push_str("%20"),
            b'\r' => out.push_str("%0D"),
            b'\n' => out.push_str("%0A"),
            _ => out.push_str(&format!("%{:02X}", b)),
        }
    }
    out
}
