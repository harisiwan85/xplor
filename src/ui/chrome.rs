use eframe::egui::{
    self, Color32, CornerRadius, CursorIcon, FontId, Key, PointerButton, Pos2, Rect, Sense,
    Stroke, TextEdit, Ui, Vec2, ViewportCommand,
};

use crate::app::{Action, App, Focus};
use crate::fs::{self, Location};
use crate::icons::glyph;
use crate::ui::{
    body_font, draw_shell_icon, glyph as paint_glyph, icon_button, paint_text_left, toolbar_button,
};

fn text_w(ui: &Ui, text: &str, font: FontId) -> f32 {
    ui.painter().layout_no_wrap(text.to_string(), font, Color32::WHITE).size().x
}

fn select_all_text(ctx: &egui::Context, id: egui::Id, text: &str) {
    let chars = text.chars().count();
    let mut state = egui::text_edit::TextEditState::load(ctx, id).unwrap_or_default();
    state.cursor.set_char_range(Some(egui::text::CCursorRange::two(
        egui::text::CCursor::new(0),
        egui::text::CCursor::new(chars),
    )));
    state.store(ctx, id);
}

pub fn draw_title_bar(app: &mut App, ui: &mut Ui, w: f32) {
    let (rect, _) = ui.allocate_exact_size(Vec2::new(w, 40.0), Sense::hover());
    let theme = app.theme.clone();
    let p = ui.painter_at(rect);
    p.rect_filled(rect, 0.0, theme.chrome);

    let maximized = ui.input(|i| i.viewport().maximized.unwrap_or(false));
    app.window_maximized = maximized;

    // Window controls
    let btn_w = 46.0;
    let btn_h = 32.0;
    let controls_x = rect.right() - btn_w * 3.0;
    let controls = [
        (glyph::MINIMIZE, Action::WinMinimize, "Minimize"),
        (if maximized { glyph::RESTORE } else { glyph::MAXIMIZE }, Action::WinMaximize, if maximized { "Restore" } else { "Maximize" }),
        (glyph::CLOSE, Action::WinClose, "Close"),
    ];
    for (i, (ic, action, tip)) in controls.iter().enumerate() {
        let r = Rect::from_min_size(Pos2::new(controls_x + i as f32 * btn_w, rect.top()), Vec2::new(btn_w, btn_h));
        let id = ui.make_persistent_id(("winbtn", i));
        let resp = ui.interact(r, id, Sense::click());
        let is_close = i == 2;
        if resp.hovered() {
            let color = if is_close { theme.close_hover } else { theme.hover };
            p.rect_filled(r, 0.0, color);
        }
        let fg = if is_close && resp.hovered() { Color32::WHITE } else { theme.text };
        paint_glyph(ui, r, *ic, if i == 0 { 10.0 } else { 11.0 }, fg);
        let resp = resp.on_hover_text(*tip);
        if resp.clicked() {
            app.perform(action.clone());
        }
    }

    // Tabs
    let n = app.tabs.len().max(1);
    let tabs_start = 8.0;
    let plus_w = 34.0;
    let avail = (controls_x - tabs_start - plus_w - 10.0).max(100.0);
    let mut tab_w = (avail / n as f32).clamp(120.0, 220.0);
    if tab_w * n as f32 > avail {
        tab_w = (avail / n as f32).max(80.0);
    }
    let mut x = tabs_start;
    for i in 0..app.tabs.len() {
        let tab = app.tabs[i].clone();
        let active = i == app.active_tab;
        let tab_rect = Rect::from_min_size(Pos2::new(x, 6.0), Vec2::new(tab_w, 34.0));
        let id = ui.make_persistent_id(("tab", i));
        let resp = ui.interact(tab_rect, id, Sense::click_and_drag());
        let hovered = resp.hovered();
        if active {
            p.rect_filled(tab_rect, CornerRadius { nw: 8, ne: 8, sw: 0, se: 0 }, theme.tab_active);
        } else if hovered {
            p.rect_filled(tab_rect, CornerRadius { nw: 8, ne: 8, sw: 0, se: 0 }, theme.tab_hover);
        }
        // Icon
        let icon_rect = Rect::from_min_size(Pos2::new(tab_rect.left() + 10.0, tab_rect.top() + 9.0), Vec2::new(16.0, 16.0));
        match &tab.location {
            Location::Folder(path) => {
                draw_shell_icon(app, ui, icon_rect, path, 16, true);
            }
            Location::Home => paint_glyph(ui, icon_rect, glyph::HOME, 15.0, theme.accent),
            Location::Gallery => paint_glyph(ui, icon_rect, glyph::GALLERY, 15.0, theme.accent),
            Location::ThisPc => paint_glyph(ui, icon_rect, glyph::THIS_PC, 15.0, theme.accent),
            Location::Analysis(_) => paint_glyph(ui, icon_rect, glyph::LIGHTNING, 15.0, theme.accent),
        }
        let title = fs::location_title(&tab.location);
        let close_rect = Rect::from_min_size(Pos2::new(tab_rect.right() - 28.0, tab_rect.top() + 5.0), Vec2::new(24.0, 24.0));
        let title_rect = Rect::from_min_max(Pos2::new(tab_rect.left() + 32.0, tab_rect.top()), Pos2::new(close_rect.left() - 2.0, tab_rect.bottom()));
        let title_color = if active { theme.text } else { theme.text_muted };
        let title_text = crate::ui::truncate_text(ui, &title, body_font(12.0), title_rect.width());
        paint_text_left(ui, title_rect, &title_text, body_font(12.0), title_color);

        // Close button
        let show_close = active || hovered;
        let pointer = ui.input(|inp| inp.pointer.interact_pos());
        let over_close = pointer.map(|pt| close_rect.contains(pt)).unwrap_or(false);
        if show_close {
            let cid = ui.make_persistent_id(("tabclose", i));
            let cresp = ui.interact(close_rect, cid, Sense::click());
            if cresp.hovered() {
                p.rect_filled(close_rect, 4.0, theme.hover_strong);
            }
            paint_glyph(ui, close_rect, glyph::CLOSE, 9.0, theme.text_muted);
            if cresp.clicked() {
                app.perform(Action::TabClose(i));
                return;
            }
        }
        if resp.dragged() {
            ui.ctx().send_viewport_cmd(ViewportCommand::StartDrag);
        }
        if resp.clicked() && !over_close {
            app.perform(Action::TabSelect(i));
        }
        if resp.clicked_by(PointerButton::Middle) {
            app.perform(Action::TabClose(i));
            return;
        }
        if resp.secondary_clicked() {
            if let Some(pt) = ui.input(|inp| inp.pointer.interact_pos()) {
                app.open_tab_context_menu(pt, i);
            }
        }
        x += tab_w;
    }

    // Plus button
    let plus_rect = Rect::from_min_size(Pos2::new(x + 4.0, 7.0), Vec2::new(32.0, 32.0));
    let plus_resp = icon_button(ui, plus_rect, glyph::ADD, true, false, &theme);
    if plus_resp.clicked() {
        app.perform(Action::NewTab);
    }
    let _ = plus_resp.on_hover_text("New tab (Ctrl+T)");

    // Empty title bar drag region
    let drag_left = (x + 40.0).min(controls_x - 4.0);
    if controls_x - drag_left > 8.0 {
        let drag_rect = Rect::from_min_max(Pos2::new(drag_left, rect.top()), Pos2::new(controls_x, rect.top() + 40.0));
        let did = ui.make_persistent_id("title_drag");
        let dresp = ui.interact(drag_rect, did, Sense::click_and_drag());
        if dresp.dragged() {
            ui.ctx().send_viewport_cmd(ViewportCommand::StartDrag);
        }
        if dresp.double_clicked() {
            ui.ctx().send_viewport_cmd(ViewportCommand::Maximized(!maximized));
        }
    }
}

pub fn draw_nav_row(app: &mut App, ui: &mut Ui, w: f32) {
    let (rect, _) = ui.allocate_exact_size(Vec2::new(w, 44.0), Sense::hover());
    let theme = app.theme.clone();
    let p = ui.painter_at(rect);
    p.rect_filled(rect, 0.0, theme.chrome);

    let tab = app.active().clone();
    let can_back = tab.history_idx > 0;
    let can_fwd = tab.history_idx + 1 < tab.history.len();
    let can_up = tab.location.path().and_then(|p| fs::parent_location(p)).map(|p| p != tab.location.path().unwrap_or(std::path::Path::new(""))).unwrap_or(false);

    let nav = [
        (glyph::BACK, Action::Back, can_back, "Back (Alt+Left)"),
        (glyph::FORWARD, Action::Forward, can_fwd, "Forward (Alt+Right)"),
        (glyph::UP, Action::Up, can_up, "Up (Alt+Up)"),
        (glyph::REFRESH, Action::Refresh, true, "Refresh (F5)"),
    ];
    for (i, (ic, action, enabled, tip)) in nav.iter().enumerate() {
        let r = Rect::from_min_size(Pos2::new(8.0 + i as f32 * 36.0, rect.top() + 6.0), Vec2::new(36.0, 32.0));
        let resp = icon_button(ui, r, *ic, *enabled, false, &theme);
        let resp = resp.on_hover_text(*tip);
        if resp.clicked() {
            app.perform(action.clone());
        }
    }

    let search_w = (w * 0.22).clamp(190.0, 300.0);
    let addr_x = 156.0;
    let addr_right = w - 8.0 - search_w - 8.0;
    let addr_rect = Rect::from_min_size(Pos2::new(addr_x, rect.top() + 6.0), Vec2::new((addr_right - addr_x).max(80.0), 32.0));

    // Address bar
    if app.address_edit.is_some() {
        let mut text = app.address_edit.take().unwrap_or_default();
        p.rect_filled(addr_rect, 4.0, theme.field);
        let focused = app.address_focus;
        let just_focused = focused;
        let border = if focused { theme.accent } else { theme.border };
        p.rect_stroke(addr_rect, 4.0, Stroke::new(1.0, border), egui::StrokeKind::Inside);
        let icon_rect = Rect::from_min_size(Pos2::new(addr_rect.left() + 10.0, addr_rect.top() + 8.0), Vec2::new(16.0, 16.0));
        if let Some(path) = tab.location.path() {
            draw_shell_icon(app, ui, icon_rect, path, 16, true);
        } else {
            paint_glyph(ui, icon_rect, glyph::FOLDER, 15.0, theme.accent);
        }
        let edit_rect = Rect::from_min_max(Pos2::new(addr_rect.left() + 32.0, addr_rect.top() + 2.0), Pos2::new(addr_rect.right() - 8.0, addr_rect.bottom() - 2.0));
        let id = ui.make_persistent_id("address_edit");
        let resp = ui.put(
            edit_rect,
            TextEdit::singleline(&mut text)
                .id(id)
                .frame(false)
                .font(body_font(13.0))
                .text_color(theme.text)
                .margin(egui::Margin::symmetric(0, 6)),
        );
        if focused {
            resp.request_focus();
            select_all_text(ui.ctx(), id, &text);
            app.address_focus = false;
        }
        if resp.has_focus() {
            p.line_segment([Pos2::new(addr_rect.left() + 8.0, addr_rect.bottom() - 1.5), Pos2::new(addr_rect.right() - 8.0, addr_rect.bottom() - 1.5)], Stroke::new(2.0, theme.accent));
        }
        let enter = ui.input(|i| i.key_pressed(Key::Enter));
        let escape = ui.input(|i| i.key_pressed(Key::Escape));
        let mut keep = true;
        if escape && (resp.has_focus() || resp.lost_focus()) {
            app.address_edit = None;
            app.focus = Focus::Content;
            keep = false;
        } else if enter && (resp.has_focus() || resp.lost_focus()) {
            let current = app.current_folder().unwrap_or_else(fs::user_profile);
            if let Some(path) = fs::resolve_path(&text, &current) {
                app.address_edit = None;
                app.focus = Focus::Content;
                keep = false;
                if path.is_file() {
                    if let Some(parent) = path.parent() {
                        app.navigate(Location::Folder(parent.to_path_buf()), true, false);
                        if let Some(idx) = app.active().entries.iter().position(|e| e.path == path) {
                            app.select_only(path.clone());
                            app.active_mut().scroll_to = Some(idx);
                        }
                    } else {
                        app.open_path(&path);
                    }
                } else {
                    app.navigate(Location::Folder(path), true, false);
                }
            } else {
                app.toast("Windows can't find that path. Check the spelling and try again.");
                resp.request_focus();
            }
        } else if resp.lost_focus() && !enter && !escape && !just_focused {
            let current = app.current_folder().unwrap_or_else(fs::user_profile);
            if let Some(path) = fs::resolve_path(&text, &current) {
                app.address_edit = None;
                app.focus = Focus::Content;
                keep = false;
                if path.is_dir() {
                    app.navigate(Location::Folder(path), true, false);
                } else {
                    app.open_path(&path);
                }
            } else {
                app.address_edit = None;
                app.focus = Focus::Content;
                keep = false;
            }
        }
        if keep {
            app.address_edit = Some(text);
        }
    } else {
        let hovered = ui.rect_contains_pointer(addr_rect);
        p.rect_filled(addr_rect, 4.0, if hovered { theme.field_hover } else { theme.field });
        p.rect_stroke(addr_rect, 4.0, Stroke::new(1.0, theme.border), egui::StrokeKind::Inside);
        let icon_rect = Rect::from_min_size(Pos2::new(addr_rect.left() + 10.0, addr_rect.top() + 8.0), Vec2::new(16.0, 16.0));
        let mut seg_rects: Vec<(usize, Rect)> = Vec::new();
        if let Some(path) = tab.location.path() {
            draw_shell_icon(app, ui, icon_rect, path, 16, true);
            let crumbs = fs::breadcrumbs(path);
            let avail = addr_rect.width() - 34.0 - 10.0;
            let font = body_font(12.0);
            let mut display: Vec<(Option<usize>, String)> = Vec::new();
            if crumbs.len() <= 4 {
                for (i, c) in crumbs.iter().enumerate() {
                    display.push((Some(i), c.name.clone()));
                }
            } else {
                display.push((Some(0), crumbs[0].name.clone()));
                display.push((None, "…".to_string()));
                display.push((Some(crumbs.len() - 2), crumbs[crumbs.len() - 2].name.clone()));
                display.push((Some(crumbs.len() - 1), crumbs[crumbs.len() - 1].name.clone()));
            }
            let width_of = |ui: &Ui, d: &[(Option<usize>, String)]| -> f32 {
                let mut total = 0.0;
                for (i, (_, name)) in d.iter().enumerate() {
                    if i > 0 {
                        total += 16.0;
                    }
                    total += text_w(ui, name, font.clone()) + 16.0;
                }
                total
            };
            while width_of(ui, &display) > avail && display.len() > 2 {
                if display.len() >= 3 && display[1].0.is_none() {
                    display.remove(0);
                } else {
                    display.remove(0);
                }
            }
            let mut x = addr_rect.left() + 34.0;
            let pointer = ui.input(|i| i.pointer.interact_pos());
            for (i, (orig, name)) in display.iter().enumerate() {
                if i > 0 {
                    paint_glyph(ui, Rect::from_min_size(Pos2::new(x, addr_rect.top()), Vec2::new(16.0, addr_rect.height())), glyph::CHEVRON_RIGHT, 9.0, theme.text_subtle);
                    x += 16.0;
                }
                let tw = text_w(ui, name, font.clone());
                let seg_w = (tw + 16.0).min(addr_rect.right() - 8.0 - x);
                let seg_rect = Rect::from_min_size(Pos2::new(x, addr_rect.top() + 3.0), Vec2::new(seg_w, addr_rect.height() - 6.0));
                if let Some(idx) = orig {
                    if pointer.map(|pt| seg_rect.contains(pt)).unwrap_or(false) {
                        p.rect_filled(seg_rect, 4.0, theme.hover);
                    }
                    let shown = crate::ui::truncate_text(ui, name, font.clone(), seg_w - 12.0);
                    paint_text_left(ui, Rect::from_min_size(Pos2::new(seg_rect.left() + 8.0, seg_rect.top()), Vec2::new(seg_rect.width() - 12.0, seg_rect.height())), &shown, font.clone(), theme.text);
                    seg_rects.push((*idx, seg_rect));
                } else {
                    paint_text_left(ui, seg_rect, "…", font.clone(), theme.text_muted);
                }
                x += seg_w;
            }
        } else {
            let (ic, title) = match &tab.location {
                Location::Home => (glyph::HOME, "Home"),
                Location::Gallery => (glyph::GALLERY, "Gallery"),
                Location::ThisPc => (glyph::THIS_PC, "This PC"),
                Location::Analysis(_) => (glyph::LIGHTNING, "Disk Analysis"),
                Location::Folder(_) => (glyph::FOLDER, ""),
            };
            paint_glyph(ui, icon_rect, ic, 15.0, theme.accent);
            paint_text_left(ui, Rect::from_min_size(Pos2::new(addr_rect.left() + 34.0, addr_rect.top()), Vec2::new(addr_rect.width() - 40.0, addr_rect.height())), title, body_font(12.0), theme.text);
        }
        let id = ui.make_persistent_id("address_bar");
        let resp = ui.interact(addr_rect, id, Sense::click());
        if resp.clicked() {
            if let Some(pt) = ui.input(|i| i.pointer.interact_pos()) {
                if let Some((idx, _)) = seg_rects.iter().find(|(_, r)| r.contains(pt)) {
                    app.perform(Action::AddressSegment(*idx));
                } else if tab.location.is_folder() {
                    app.perform(Action::AddressEdit);
                }
            }
        }
        if resp.hovered() && tab.location.is_folder() {
            let _ = resp.on_hover_cursor(CursorIcon::PointingHand);
        }
    }

    // Search box
    if search_w > 0.0 {
        let search_rect = Rect::from_min_size(Pos2::new(w - 8.0 - search_w, rect.top() + 6.0), Vec2::new(search_w, 32.0));
        let mut text = std::mem::take(&mut app.search_text);
        let focused = app.search_focus;
        p.rect_filled(search_rect, 4.0, theme.field);
        let border = if focused { theme.accent } else { theme.border };
        p.rect_stroke(search_rect, 4.0, Stroke::new(1.0, border), egui::StrokeKind::Inside);
        let icon_rect = Rect::from_min_size(Pos2::new(search_rect.left() + 10.0, search_rect.top() + 8.0), Vec2::new(16.0, 16.0));
        paint_glyph(ui, icon_rect, glyph::SEARCH, 14.0, theme.text_muted);
        let clear_w = if text.is_empty() { 0.0 } else { 26.0 };
        let edit_rect = Rect::from_min_max(Pos2::new(search_rect.left() + 32.0, search_rect.top() + 2.0), Pos2::new(search_rect.right() - 6.0 - clear_w, search_rect.bottom() - 2.0));
        let id = ui.make_persistent_id("search_edit");
        let hint = match &tab.location {
            Location::Folder(p) => {
                let folder_name = p
                    .file_name()
                    .map(|n| n.to_string_lossy().into_owned())
                    .unwrap_or_else(|| fs::location_title(&tab.location));
                format!("Search {}", folder_name)
            }
            Location::Home => "Search Home".to_string(),
            Location::Gallery => "Search Gallery".to_string(),
            Location::ThisPc => "Search This PC".to_string(),
            Location::Analysis(p) => format!("Search {}", fs::location_title(&Location::Folder(p.clone()))),
        };
        let resp = ui.put(
            edit_rect,
            TextEdit::singleline(&mut text)
                .id(id)
                .frame(false)
                .hint_text(egui::RichText::new(hint).color(theme.text_subtle))
                .font(body_font(12.0))
                .text_color(theme.text)
                .margin(egui::Margin::symmetric(0, 6)),
        );
        if focused {
            resp.request_focus();
            if !text.is_empty() {
                select_all_text(ui.ctx(), id, &text);
            }
            app.search_focus = false;
        }
        if resp.has_focus() {
            app.focus = Focus::Search;
            p.line_segment([Pos2::new(search_rect.left() + 8.0, search_rect.bottom() - 1.5), Pos2::new(search_rect.right() - 8.0, search_rect.bottom() - 1.5)], Stroke::new(2.0, theme.accent));
        }
        if resp.changed() {
            app.schedule_search();
        }
        let enter = ui.input(|i| i.key_pressed(Key::Enter));
        let escape = ui.input(|i| i.key_pressed(Key::Escape));
        if resp.has_focus() && enter {
            app.search_text = text.clone();
            app.start_search();
        } else if resp.has_focus() && escape {
            if text.is_empty() {
                app.focus = Focus::Content;
                resp.surrender_focus();
            } else {
                app.search_text.clear();
                app.clear_search();
                app.focus = Focus::Content;
                resp.surrender_focus();
            }
        } else if resp.lost_focus() && text.trim().is_empty() && app.active().search.active {
            app.search_text.clear();
            app.clear_search();
        }
        app.search_text = text;
        if !app.search_text.is_empty() {
            let clear_rect = Rect::from_min_size(Pos2::new(search_rect.right() - 28.0, search_rect.top() + 4.0), Vec2::new(24.0, 24.0));
            let cid = ui.make_persistent_id("search_clear");
            let cresp = ui.interact(clear_rect, cid, Sense::click());
            if cresp.hovered() {
                p.rect_filled(clear_rect, 4.0, theme.hover);
            }
            paint_glyph(ui, clear_rect, glyph::CANCEL, 9.0, theme.text_muted);
            if cresp.clicked() {
                app.clear_search();
                app.search_focus = true;
            }
        }
        if app.active().search.searching {
            p.rect_filled(Rect::from_min_size(Pos2::new(search_rect.left() + 4.0, search_rect.bottom() - 2.0), Vec2::new(search_rect.width() - 8.0, 2.0)), 1.0, theme.accent);
        }
    }
}

pub fn draw_command_bar(app: &mut App, ui: &mut Ui, w: f32) {
    let (rect, _) = ui.allocate_exact_size(Vec2::new(w, 44.0), Sense::hover());
    let theme = app.theme.clone();
    let p = ui.painter_at(rect);
    p.rect_filled(rect, 0.0, theme.chrome);
    p.line_segment([Pos2::new(rect.left(), rect.bottom() - 0.5), Pos2::new(rect.right(), rect.bottom() - 0.5)], Stroke::new(1.0, theme.separator));

    let compact = w < 1060.0;
    let y = rect.top() + 6.0;
    let h = 32.0;
    let has_sel = !app.active().selected.is_empty();
    let has_clip = !app.clipboard_files.is_empty() || fs::clipboard_has_files();

    // Sidebar toggle
    let sb_rect = Rect::from_min_size(Pos2::new(8.0, y), Vec2::new(36.0, h));
    let sb = icon_button(ui, sb_rect, glyph::HAMBURGER, true, app.config.sidebar_visible, &theme);
    if sb.on_hover_text("Navigation pane").clicked() {
        app.perform(Action::SidebarToggle);
    }

    // New
    let new_rect = Rect::from_min_size(Pos2::new(48.0, y), Vec2::new(84.0, h));
    let new_resp = toolbar_button(ui, new_rect, glyph::ADD, "New", true, false, true, true, &theme);
    if new_resp.clicked() {
        app.open_new_menu(new_rect);
    }

    let mut x = 136.0;
    let gap = 2.0;
    let add_btn = |ui: &mut Ui, app: &mut App, x: &mut f32, icon: char, label: &str, action: Action, enabled: bool, tip: &str| {
        let tw = if compact { 0.0 } else { text_w(ui, label, body_font(12.0)) };
        let bw = if compact { 32.0 } else { 8.0 + 16.0 + 4.0 + tw + 10.0 };
        let r = Rect::from_min_size(Pos2::new(*x, y), Vec2::new(bw, h));
        let resp = toolbar_button(ui, r, icon, if compact { "" } else { label }, enabled, false, false, false, &theme);
        let resp = resp.on_hover_text(tip);
        if resp.clicked() {
            app.perform(action);
        }
        *x += bw + gap;
    };

    add_btn(ui, app, &mut x, glyph::CUT, "Cut", Action::CmdCut, has_sel, "Cut (Ctrl+X)");
    add_btn(ui, app, &mut x, glyph::COPY, "Copy", Action::CmdCopy, has_sel, "Copy (Ctrl+C)");
    add_btn(ui, app, &mut x, glyph::PASTE, "Paste", Action::CmdPaste, has_clip, "Paste (Ctrl+V)");
    let can_undo = !app.undo_stack.is_empty();
    let can_redo = !app.redo_stack.is_empty();
    add_btn(ui, app, &mut x, glyph::UNDO, "Undo", Action::Undo, can_undo, "Undo (Ctrl+Z)");
    add_btn(ui, app, &mut x, glyph::REDO, "Redo", Action::Redo, can_redo, "Redo (Ctrl+Y)");
    add_btn(ui, app, &mut x, glyph::RENAME, "Rename", Action::CmdRename, has_sel, "Rename (F2)");
    {
        let label = "Share";
        let tw = if compact { 0.0 } else { text_w(ui, label, body_font(12.0)) };
        let bw = if compact { 32.0 } else { 8.0 + 16.0 + 4.0 + tw + 10.0 };
        let r = Rect::from_min_size(Pos2::new(x, y), Vec2::new(bw, h));
        let resp = toolbar_button(ui, r, glyph::SHARE, if compact { "" } else { label }, has_sel, false, false, false, &theme);
        if resp.on_hover_text("Share").clicked() {
            app.open_share_menu(r);
        }
        x += bw + gap;
    }
    add_btn(ui, app, &mut x, glyph::DELETE, "Delete", Action::CmdDelete, has_sel, "Delete (Del)");

    // Separator
    x += 4.0;
    p.line_segment([Pos2::new(x, y + 6.0), Pos2::new(x, y + h - 6.0)], Stroke::new(1.0, theme.separator));
    x += 8.0;

    let menu_btn = |ui: &mut Ui, app: &mut App, x: &mut f32, icon: char, label: &str, active: bool, tip: &str, open: fn(&mut App, Rect)| {
        let tw = if compact { 0.0 } else { text_w(ui, label, body_font(12.0)) };
        let bw = if compact { 32.0 } else { 8.0 + 16.0 + 4.0 + tw + 4.0 + 12.0 + 6.0 };
        let r = Rect::from_min_size(Pos2::new(*x, y), Vec2::new(bw, h));
        let resp = toolbar_button(ui, r, icon, if compact { "" } else { label }, true, active, false, true, &theme);
        let resp = resp.on_hover_text(tip);
        if resp.clicked() {
            open(app, r);
        }
        *x += bw + gap;
    };
    menu_btn(ui, app, &mut x, glyph::SORT, "Sort", false, "Sort", |app, r| app.open_sort_menu(r));
    menu_btn(ui, app, &mut x, glyph::VIEW, "View", false, "View", |app, r| app.open_view_menu(r));
    menu_btn(ui, app, &mut x, glyph::FILTER, "Filter", app.active().filter.is_active(), "Filter items", |app, r| app.open_filter_menu(r));

    // More
    let more_rect = Rect::from_min_size(Pos2::new(x, y), Vec2::new(32.0, h));
    let more = icon_button(ui, more_rect, glyph::MORE, true, false, &theme);
    if more.on_hover_text("More options").clicked() {
        app.open_more_menu(more_rect);
    }

    // Right side: Palette + Preview
    let preview_label = if compact { "" } else { "Preview" };
    let palette_label = if compact { "" } else { "Palette" };
    let preview_w = if compact { 32.0 } else { 8.0 + 16.0 + 4.0 + text_w(ui, preview_label, body_font(12.0)) + 10.0 };
    let palette_w = if compact { 32.0 } else { 8.0 + 16.0 + 4.0 + text_w(ui, palette_label, body_font(12.0)) + 10.0 };
    let preview_rect = Rect::from_min_size(Pos2::new(rect.right() - 8.0 - preview_w, y), Vec2::new(preview_w, h));
    let palette_rect = Rect::from_min_size(Pos2::new(preview_rect.left() - 4.0 - palette_w, y), Vec2::new(palette_w, h));
    let settings_rect = Rect::from_min_size(Pos2::new(palette_rect.left() - 4.0 - 32.0, y), Vec2::new(32.0, h));
    let set = icon_button(ui, settings_rect, glyph::SETTINGS, true, false, &theme);
    if set.on_hover_text("Settings (Ctrl+,)").clicked() {
        app.perform(Action::ShowSettings);
    }
    let pal = toolbar_button(ui, palette_rect, glyph::TERMINAL, palette_label, true, false, false, false, &theme);
    if pal.on_hover_text("Command palette (Ctrl+K)").clicked() {
        app.perform(Action::OpenPalette);
    }
    let prev = toolbar_button(ui, preview_rect, glyph::PREVIEW, preview_label, true, app.config.preview_pane, false, false, &theme);
    if prev.on_hover_text("Preview pane (Alt+P)").clicked() {
        app.perform(Action::TogglePreview);
    }
}

pub fn draw_filter_bar(app: &mut App, ui: &mut Ui, w: f32) {
    if !app.active().filter.is_active() {
        return;
    }
    let (rect, _) = ui.allocate_exact_size(Vec2::new(w, 34.0), Sense::hover());
    let theme = app.theme.clone();
    let p = ui.painter_at(rect);
    p.rect_filled(rect, 0.0, theme.chrome);
    p.line_segment([Pos2::new(rect.left(), rect.bottom() - 0.5), Pos2::new(rect.right(), rect.bottom() - 0.5)], Stroke::new(1.0, theme.separator));

    let mut x = 16.0;
    paint_text_left(ui, Rect::from_min_size(Pos2::new(x, rect.top()), Vec2::new(60.0, rect.height())), "Filters:", body_font(12.0), theme.text_muted);
    x += 54.0;
    let f = app.active().filter;
    let mut chips: Vec<(String, Action)> = Vec::new();
    if let Some(k) = f.kind {
        chips.push((k.label().to_string(), Action::ClearFilterKind));
    }
    if f.large_only {
        chips.push(("Large files (> 100 MB)".to_string(), Action::ClearFilterLarge));
    }
    if f.recent_week {
        chips.push(("Modified this week".to_string(), Action::ClearFilterWeek));
    }
    for (label, action) in chips {
        let tw = text_w(ui, &label, body_font(12.0));
        let cw = tw + 34.0;
        let chip = Rect::from_min_size(Pos2::new(x, rect.top() + 5.0), Vec2::new(cw, 24.0));
        let id = ui.make_persistent_id(("chip", &label));
        let resp = ui.interact(chip, id, Sense::click());
        p.rect_filled(chip, 12.0, if resp.hovered() { theme.hover_strong } else { theme.accent_soft });
        paint_text_left(ui, Rect::from_min_size(Pos2::new(chip.left() + 10.0, chip.top()), Vec2::new(tw + 2.0, chip.height())), &label, body_font(12.0), theme.accent);
        paint_glyph(ui, Rect::from_min_size(Pos2::new(chip.right() - 22.0, chip.top()), Vec2::new(16.0, chip.height())), glyph::CANCEL, 8.0, theme.accent);
        if resp.on_hover_cursor(CursorIcon::PointingHand).clicked() {
            app.perform(action);
        }
        x += cw + 6.0;
    }
    let clear_rect = Rect::from_min_size(Pos2::new(x + 4.0, rect.top()), Vec2::new(70.0, rect.height()));
    let cid = ui.make_persistent_id("clear_filters");
    let cresp = ui.interact(clear_rect, cid, Sense::click());
    paint_text_left(ui, clear_rect, "Clear all", body_font(12.0), if cresp.hovered() { theme.accent_hover } else { theme.accent });
    if cresp.on_hover_cursor(CursorIcon::PointingHand).clicked() {
        app.perform(Action::ClearFilter);
    }
}

pub fn draw_status_bar(app: &mut App, ui: &mut Ui, w: f32) {
    let (rect, _) = ui.allocate_exact_size(Vec2::new(w, 28.0), Sense::hover());
    let theme = app.theme.clone();
    let p = ui.painter_at(rect);
    p.rect_filled(rect, 0.0, theme.chrome);
    p.line_segment([Pos2::new(rect.left(), rect.top() + 0.5), Pos2::new(rect.right(), rect.top() + 0.5)], Stroke::new(1.0, theme.separator));

    let loc = app.active().location.clone();
    let search_active = app.active().search.active;
    let search_searching = app.active().search.searching;
    let search_query = app.active().search.query.clone();
    let search_scope = app.active().search.scope.clone();
    let entry_count = app.active().entries.len();
    let view = app.active().view;
    let mut status: String;
    if search_active {
        if search_searching {
            status = format!("Searching {} for '{}'…  {} found", search_scope, search_query, entry_count);
        } else {
            status = format!(
                "{} result{} for '{}' in {}",
                entry_count,
                if entry_count == 1 { "" } else { "s" },
                search_query,
                search_scope
            );
        }
    } else {
        match &loc {
            Location::Home => {
                status = format!("{} recent item{}", app.recent.len(), if app.recent.len() == 1 { "" } else { "s" });
            }
            Location::Gallery => {
                if app.gallery_loading && app.gallery.is_none() {
                    status = "Loading pictures…".to_string();
                } else {
                    let n = app.gallery.as_ref().map(|g| g.len()).unwrap_or(0);
                    status = format!("{} picture{}", n, if n == 1 { "" } else { "s" });
                }
            }
            Location::ThisPc => {
                status = format!("{} drive{}", app.drives.len(), if app.drives.len() == 1 { "" } else { "s" });
            }
            Location::Analysis(_) => {
                if let Some(a) = &app.analysis {
                    if a.status == crate::app::AnalysisStatus::Scanning {
                        status = format!(
                            "Scanning…  {} files  ·  {} folders  ·  {}",
                            fs::format_count(a.files as usize),
                            fs::format_count(a.dirs as usize),
                            fs::format_size(a.bytes)
                        );
                    } else {
                        status = format!(
                            "{}  ·  {} files  ·  {} folders",
                            fs::format_size(a.bytes),
                            fs::format_count(a.files as usize),
                            fs::format_count(a.dirs as usize)
                        );
                    }
                } else {
                    status = "Disk analysis".to_string();
                }
            }
            Location::Folder(_) => {
                let n = entry_count;
                status = format!("{} item{}", n, if n == 1 { "" } else { "s" });
                let sel = app.selected_entries();
                if !sel.is_empty() {
                    let total: u64 = sel.iter().map(|e| e.effective_size()).sum();
                    if sel.len() == 1 {
                        status.push_str(&format!("  |  1 item selected  {}", fs::format_size(total)));
                    } else {
                        status.push_str(&format!("  |  {} items selected  {}", sel.len(), fs::format_size(total)));
                    }
                }
                if app.config.show_folder_sizes
                    && app.active().entries.iter().any(|e| e.is_dir && !e.is_symlink && e.folder_size.is_none())
                {
                    status.push_str("  ·  calculating folder sizes…");
                }
            }
        }
    }
    paint_text_left(ui, Rect::from_min_size(Pos2::new(rect.left() + 14.0, rect.top()), Vec2::new(rect.width() - 140.0, rect.height())), &status, body_font(12.0), theme.text_muted);

    // View toggles
    let views = [
        (glyph::DETAILS, crate::fs::ViewMode::Details, "Details"),
        (glyph::TILES, crate::fs::ViewMode::Tiles, "Tiles"),
        (glyph::PICTURE, crate::fs::ViewMode::LargeIcons, "Large icons"),
    ];
    let mut x = rect.right() - 8.0 - views.len() as f32 * 30.0;
    for (ic, v, tip) in views {
        let r = Rect::from_min_size(Pos2::new(x, rect.top() + 2.0), Vec2::new(28.0, 24.0));
        let active = view == v;
        let resp = icon_button(ui, r, ic, true, active, &theme);
        if resp.on_hover_text(tip).clicked() {
            app.perform(Action::SetView(v));
        }
        x += 30.0;
    }
}
