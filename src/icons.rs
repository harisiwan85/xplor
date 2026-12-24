use std::collections::HashMap;
use std::path::{Path, PathBuf};

use eframe::egui::{self, ColorImage, TextureHandle, TextureOptions};
use windows::core::PCWSTR;
use windows::Win32::Storage::FileSystem::{
    FILE_ATTRIBUTE_DIRECTORY, FILE_ATTRIBUTE_NORMAL, FILE_FLAGS_AND_ATTRIBUTES,
};
use windows::Win32::UI::Controls::{IImageList, ILD_TRANSPARENT};
use windows::Win32::UI::Shell::{
    SHGetFileInfoW, SHGetImageList, SHGFI_ICON, SHGFI_LARGEICON, SHGFI_SMALLICON,
    SHGFI_SYSICONINDEX, SHGFI_USEFILEATTRIBUTES, SHFILEINFOW, SHIL_EXTRALARGE, SHIL_JUMBO,
};
use windows::Win32::UI::WindowsAndMessaging::{DestroyIcon, HICON};

use crate::win::hicon_to_rgba;

pub mod glyph {
    pub const HOME: char = '\u{E80F}';
    pub const GALLERY: char = '\u{E91B}';
    pub const PICTURE: char = '\u{E8B9}';
    pub const FOLDER: char = '\u{E8B7}';
    pub const FOLDER_NEW: char = '\u{E8F4}';
    pub const FILE: char = '\u{E8A5}';
    pub const THIS_PC: char = '\u{E7F4}';
    pub const DESKTOP: char = '\u{E7F4}';
    pub const DOWNLOAD: char = '\u{E896}';
    pub const MUSIC: char = '\u{E8D6}';
    pub const VIDEO: char = '\u{E714}';
    pub const DOCUMENT: char = '\u{E8A5}';
    pub const BACK: char = '\u{E72B}';
    pub const FORWARD: char = '\u{E72A}';
    pub const UP: char = '\u{E74A}';
    pub const REFRESH: char = '\u{E72C}';
    pub const SEARCH: char = '\u{E721}';
    pub const CHEVRON_RIGHT: char = '\u{E76C}';
    pub const CHEVRON_LEFT: char = '\u{E76B}';
    pub const CHEVRON_DOWN: char = '\u{E70D}';
    pub const CHEVRON_UP: char = '\u{E70E}';
    pub const ADD: char = '\u{E710}';
    pub const CANCEL: char = '\u{E711}';
    pub const MORE: char = '\u{E712}';
    pub const SETTINGS: char = '\u{E713}';
    pub const CUT: char = '\u{E8C6}';
    pub const COPY: char = '\u{E8C8}';
    pub const PASTE: char = '\u{E77F}';
    pub const RENAME: char = '\u{E8AC}';
    pub const SHARE: char = '\u{E72D}';
    pub const DELETE: char = '\u{E74D}';
    pub const SORT: char = '\u{E8CB}';
    pub const VIEW: char = '\u{E8FD}';
    pub const FILTER: char = '\u{E71C}';
    pub const PIN: char = '\u{E718}';
    pub const PIN_FILLED: char = '\u{E842}';
    pub const CLOSE: char = '\u{E8BB}';
    pub const MINIMIZE: char = '\u{E921}';
    pub const MAXIMIZE: char = '\u{E922}';
    pub const RESTORE: char = '\u{E923}';
    pub const CHECK: char = '\u{E73E}';
    pub const HAMBURGER: char = '\u{E700}';
    pub const TERMINAL: char = '\u{E756}';
    pub const PALETTE: char = '\u{E790}';
    pub const PREVIEW: char = '\u{E8FF}';
    pub const INFO: char = '\u{E946}';
    pub const WARNING: char = '\u{E7BA}';
    pub const LOCK: char = '\u{E72E}';
    pub const STAR: char = '\u{E734}';
    pub const OPEN: char = '\u{E8A7}';
    pub const HASH: char = '\u{E943}';
    pub const CODE: char = '\u{E943}';
    pub const LARGE_ICONS: char = '\u{E8A9}';
    pub const LIST: char = '\u{E8FD}';
    pub const DETAILS: char = '\u{E8FD}';
    pub const TILES: char = '\u{E8A9}';
    pub const LIGHTNING: char = '\u{E945}';
    pub const COPY_PATH: char = '\u{E8C8}';
    pub const DRIVE: char = '\u{E7F4}';
    pub const CLEAR: char = '\u{E894}';
    pub const SHIELD: char = '\u{E83D}';
    pub const IMAGE: char = '\u{E91B}';
    pub const ZIP: char = '\u{E8B7}';
    pub const UNDO: char = '\u{E7A7}';
    pub const REDO: char = '\u{E7A6}';
}

pub struct IconCache {
    map: HashMap<(PathBuf, u32), Option<TextureHandle>>,
}

impl IconCache {
    pub fn new() -> Self {
        Self { map: HashMap::new() }
    }

    pub fn get(&mut self, ctx: &egui::Context, path: &Path, size: u32, is_dir: bool) -> Option<&TextureHandle> {
        let key = (path.to_path_buf(), size);
        if !self.map.contains_key(&key) {
            let img = load_shell_icon(path, size, is_dir).map(|(rgba, w, h)| {
                let image = ColorImage::from_rgba_unmultiplied([w as usize, h as usize], &rgba);
                ctx.load_texture(
                    format!("icon:{}:{}", path.display(), size),
                    image,
                    TextureOptions::LINEAR,
                )
            });
            if self.map.len() > 700 {
                self.map.clear();
            }
            self.map.insert(key.clone(), img);
        }
        self.map.get(&key).and_then(|v| v.as_ref())
    }

    pub fn get_generic(&mut self, ctx: &egui::Context, is_dir: bool, size: u32) -> Option<&TextureHandle> {
        let key = (PathBuf::from(if is_dir { "__folder__" } else { "__file__" }), size);
        if !self.map.contains_key(&key) {
            let name: Vec<u16> = if is_dir {
                "folder\0".encode_utf16().collect()
            } else {
                "file\0".encode_utf16().collect()
            };
            let attrs = if is_dir { FILE_ATTRIBUTE_DIRECTORY } else { FILE_ATTRIBUTE_NORMAL };
            let img = load_icon_inner(PCWSTR(name.as_ptr()), attrs, size, true).map(|(rgba, w, h)| {
                let image = ColorImage::from_rgba_unmultiplied([w as usize, h as usize], &rgba);
                ctx.load_texture(format!("generic:{}:{}", is_dir, size), image, TextureOptions::LINEAR)
            });
            self.map.insert(key.clone(), img);
        }
        self.map.get(&key).and_then(|v| v.as_ref())
    }
}

fn load_shell_icon(path: &Path, size: u32, is_dir: bool) -> Option<(Vec<u8>, u32, u32)> {
    use std::os::windows::ffi::OsStrExt;
    if !is_dir && path.extension().is_none() {
        let name: Vec<u16> = "file\0".encode_utf16().collect();
        return load_icon_inner(PCWSTR(name.as_ptr()), FILE_ATTRIBUTE_NORMAL, size, true);
    }
    let wide: Vec<u16> = path.as_os_str().encode_wide().chain(std::iter::once(0)).collect();
    let attrs = if is_dir { FILE_ATTRIBUTE_DIRECTORY } else { FILE_ATTRIBUTE_NORMAL };
    load_icon_inner(PCWSTR(wide.as_ptr()), attrs, size, false)
}

fn load_icon_inner(
    path: PCWSTR,
    attrs: FILE_FLAGS_AND_ATTRIBUTES,
    size: u32,
    use_attrs: bool,
) -> Option<(Vec<u8>, u32, u32)> {
    unsafe {
        if size <= 32 {
            let mut info = SHFILEINFOW::default();
            let mut flags = SHGFI_ICON | if size <= 16 { SHGFI_SMALLICON } else { SHGFI_LARGEICON };
            if use_attrs {
                flags |= SHGFI_USEFILEATTRIBUTES;
            }
            let r = SHGetFileInfoW(
                path,
                attrs,
                Some(&mut info),
                std::mem::size_of::<SHFILEINFOW>() as u32,
                flags,
            );
            if r == 0 || info.hIcon.is_invalid() {
                return None;
            }
            let out = hicon_to_rgba(info.hIcon);
            let _ = DestroyIcon(info.hIcon);
            return out;
        }
        let mut info = SHFILEINFOW::default();
        let mut flags = SHGFI_SYSICONINDEX;
        if use_attrs {
            flags |= SHGFI_USEFILEATTRIBUTES;
        }
        let r = SHGetFileInfoW(
            path,
            attrs,
            Some(&mut info),
            std::mem::size_of::<SHFILEINFOW>() as u32,
            flags,
        );
        if r == 0 {
            return None;
        }
        let shil = if size >= 64 { SHIL_JUMBO } else { SHIL_EXTRALARGE };
        let list: IImageList = SHGetImageList(shil as i32).ok()?;
        let hicon: HICON = list.GetIcon(info.iIcon, ILD_TRANSPARENT.0).ok()?;
        let out = hicon_to_rgba(hicon);
        let _ = DestroyIcon(hicon);
        out
    }
}

type ThumbKey = (PathBuf, u32, u32);

struct ThumbRequest {
    key: ThumbKey,
    path: PathBuf,
    w: u32,
    h: u32,
}

struct ThumbMsg {
    key: ThumbKey,
    result: Option<(Vec<u8>, u32, u32)>,
}

pub struct ThumbCache {
    map: HashMap<ThumbKey, Option<TextureHandle>>,
    pending: std::collections::HashSet<ThumbKey>,
    failed: std::collections::HashSet<ThumbKey>,
    tx: std::sync::mpsc::Sender<ThumbRequest>,
    rx: std::sync::mpsc::Receiver<ThumbMsg>,
}

impl ThumbCache {
    pub fn new(ctx: egui::Context) -> Self {
        let (req_tx, req_rx) = std::sync::mpsc::channel::<ThumbRequest>();
        let (res_tx, res_rx) = std::sync::mpsc::channel::<ThumbMsg>();
        let shared_rx = std::sync::Arc::new(std::sync::Mutex::new(req_rx));
        for _ in 0..4 {
            let rx = shared_rx.clone();
            let tx = res_tx.clone();
            let ctx = ctx.clone();
            std::thread::spawn(move || loop {
                let req = {
                    let guard = match rx.lock() {
                        Ok(g) => g,
                        Err(_) => break,
                    };
                    guard.recv()
                };
                let Ok(req) = req else {
                    break;
                };
                let result = image::open(&req.path).ok().and_then(|img| {
                    let rgba = if req.w == 0 || req.h == 0 {
                        img.to_rgba8()
                    } else {
                        img.thumbnail(req.w, req.h).to_rgba8()
                    };
                    let (tw, th) = (rgba.width(), rgba.height());
                    Some((rgba.into_raw(), tw, th))
                });
                let _ = tx.send(ThumbMsg { key: req.key, result });
                ctx.request_repaint();
            });
        }
        Self {
            map: HashMap::new(),
            pending: std::collections::HashSet::new(),
            failed: std::collections::HashSet::new(),
            tx: req_tx,
            rx: res_rx,
        }
    }

    pub fn get_or_request(&mut self, _ctx: &egui::Context, path: &Path, w: u32, h: u32) -> Option<&TextureHandle> {
        let key = (path.to_path_buf(), w, h);
        if !self.map.contains_key(&key) {
            if self.failed.contains(&key) {
                return None;
            }
            if self.pending.insert(key.clone()) {
                let _ = self.tx.send(ThumbRequest {
                    key: key.clone(),
                    path: path.to_path_buf(),
                    w,
                    h,
                });
            }
            return None;
        }
        self.map.get(&key).and_then(|v| v.as_ref())
    }

    pub fn poll(&mut self, ctx: &egui::Context) {
        let mut changed = false;
        while let Ok(msg) = self.rx.try_recv() {
            self.pending.remove(&msg.key);
            match msg.result {
                Some((rgba, w, h)) => {
                    let image = ColorImage::from_rgba_unmultiplied([w as usize, h as usize], &rgba);
                    let tex = ctx.load_texture(
                        format!("thumb:{}:{}x{}", msg.key.0.display(), msg.key.1, msg.key.2),
                        image,
                        TextureOptions::LINEAR,
                    );
                    self.map.insert(msg.key, Some(tex));
                }
                None => {
                    self.failed.insert(msg.key.clone());
                    self.map.insert(msg.key, None);
                }
            }
            changed = true;
        }
        if self.map.len() > 900 {
            self.map.clear();
        }
        if changed {
            ctx.request_repaint();
        }
    }
}

pub fn app_icon() -> egui::IconData {
    let bytes = include_bytes!("../assets/icon.png");
    if let Ok(img) = image::load_from_memory(bytes) {
        let rgba = img.to_rgba8();
        let (w, h) = (rgba.width(), rgba.height());
        egui::IconData {
            rgba: rgba.into_raw(),
            width: w,
            height: h,
        }
    } else {
        egui::IconData { rgba: vec![0; 4], width: 1, height: 1 }
    }
}
