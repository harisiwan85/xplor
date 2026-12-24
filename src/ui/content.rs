use std::collections::HashMap;
use std::path::PathBuf;

use eframe::egui::{
    self, Align, Color32, CursorIcon, Key, Pos2, Rect, ScrollArea, Sense, Stroke, TextEdit, Ui,
    Vec2,
};

use crate::app::{Action, App, Focus, SidebarTarget};
use crate::fs::{self, Column, KnownFolder, Location, SortKey, ViewMode};
use crate::icons::glyph;
use crate::theme::{with_alpha, Theme};
use crate::ui::{
    body_font, draw_shell_icon, draw_usage_bar, glyph as paint_glyph, paint_text_center,
    paint_text_left, paint_text_right, semibold, truncate_text,
};

pub fn draw_content(app: &mut App, ui: &mut Ui, w: f32, h: f32) {
    let theme = app.theme.clone();
    ui.painter().rect_filled(ui.max_rect(), 0.0, theme.content);
    if app.active().search.active {
        draw_folder(app, ui, w, h);
        return;
    }
    let loc = app.active().location.clone();
    match loc {
        Location::Home => draw_home(app, ui, w, h),
        Location::Gallery => draw_gallery(app, ui, w, h),
        Location::ThisPc => draw_thispc(app, ui, w, h),
        Location::Folder(_) => draw_folder(app, ui, w, h),
        Location::Analysis(_) => crate::ui::analysis::draw_analysis(app, ui, w, h),
    }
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

fn sort_by(app: &mut App, key: SortKey) {
    let asc = if app.active().sort == key { !app.active().sort_asc } else { true };
    app.set_sort(key, asc);
}

fn draw_folder(app: &mut App, ui: &mut Ui, w: f32, h: f32) {
    let (error, empty, search_active, searching, query, scanned, filter_active, view) = {
        let tab = app.active();
        (
            tab.error.clone(),
            tab.entries.is_empty(),
            tab.search.active,
            tab.search.searching,
            tab.search.query.clone(),
            tab.search.scanned,
            tab.filter.is_active(),
            tab.view,
        )
    };
    if let Some(err) = &error {
        draw_empty_state(app, ui, w, h, glyph::LOCK, "You don't have permission to access this folder", err, None);
        return;
    }
    if empty {
        if search_active {
            if searching {
                draw_empty_state(
                    app,
                    ui,
                    w,
                    h,
                    glyph::SEARCH,
                    &format!("Searching for '{}'…", query),
                    &format!("{} items scanned so far", scanned),
                    None,
                );
            } else {
                draw_empty_state(
                    app,
                    ui,
                    w,
                    h,
                    glyph::SEARCH,
                    &format!("No results for '{}'", query),
                    "Try a different name, or use filters like ext:pdf, kind:image, size:>10mb",
                    None,
                );
            }
        } else if filter_active {
            draw_empty_state(
                app,
                ui,
                w,
                h,
                glyph::FILTER,
                "No items match the current filter",
                "Clear the filter to see everything in this folder again.",
                Some(("Clear filters", Action::ClearFilter)),
            );
        } else {
            draw_empty_state(
                app,
                ui,
                w,
                h,
                glyph::FOLDER,
                "This folder is empty",
                "Drag files here, or use New to create something.",
                None,
            );
        }
        return;
    }

    match view {
        ViewMode::Details => draw_details(app, ui, w, h),
        ViewMode::List => draw_list(app, ui, w, h),
        ViewMode::Tiles => draw_grid(app, ui, w, h, ViewMode::Tiles),
        ViewMode::MediumIcons => draw_grid(app, ui, w, h, ViewMode::MediumIcons),
        ViewMode::LargeIcons => draw_grid(app, ui, w, h, ViewMode::LargeIcons),
    }
}

#[derive(Clone, Copy)]
struct ColLayout {
    col: Column,
    x: f32,
    w: f32,
}

fn columns_for(
    w: f32,
    search: bool,
    columns: &[Column],
    widths: &HashMap<Column, f32>,
) -> (Vec<ColLayout>, f32) {
    let mut cols: Vec<Column> = columns
        .iter()
        .copied()
        .filter(|c| *c != Column::Folder || search)
        .collect();
    if !cols.contains(&Column::Name) {
        cols.insert(0, Column::Name);
    }
    let mut ws: Vec<(Column, f32)> = cols
        .iter()
        .map(|c| (*c, *widths.get(c).unwrap_or(&c.default_width())))
        .collect();
    let pad = 8.0;
    let avail = (w - pad).max(200.0);
    let total: f32 = ws.iter().map(|(_, x)| *x).sum();
    let name_is_default = widths
        .get(&Column::Name)
        .map(|w| (*w - Column::Name.default_width()).abs() < 0.5)
        .unwrap_or(true);
    if total < avail && name_is_default {
        if let Some((_, nw)) = ws.iter_mut().find(|(c, _)| *c == Column::Name) {
            *nw += avail - total;
        }
    }
    let total: f32 = ws.iter().map(|(_, x)| *x).sum();
    let content_w = total.max(w);
    let mut x = 0.0;
    let mut out = Vec::new();
    for (c, cw) in ws {
        out.push(ColLayout { col: c, x, w: cw });
        x += cw;
    }
    (out, content_w)
}

fn draw_details(app: &mut App, ui: &mut Ui, w: f32, h: f32) {
    let theme = app.theme.clone();
    let search = app.active().search.active;
    let columns = app.active().columns.clone();
    let widths = app.active().column_widths.clone();
    let (layouts, content_w) = columns_for(w, search, &columns, &widths);
    let sort = app.active().sort;
    let asc = app.active().sort_asc;
    let n = app.active().entries.len();
    const ROW_H: f32 = 26.0;
    let total_h = n as f32 * ROW_H + 8.0;
    let scroll_to = app.active().scroll_to;
    let epoch = app.active().scroll_epoch;
    let generation = app.active().search.generation;
    let tab_idx = app.active_tab;
    let body_h = (h - 32.0).max(0.0);
    let mut rename_rect: Option<(usize, Rect)> = None;
    let mut pending_sort: Option<SortKey> = None;
    let mut pending_resize: Option<(Column, f32)> = None;
    let mut resize_done = false;
    let mut resize_start = app.column_resize_start;
    let mut pending_reorder: Option<(Column, Column)> = None;
    let mut open_columns = false;

    ScrollArea::horizontal()
        .id_salt(("details_h", tab_idx, epoch, generation))
        .max_height(h)
        .auto_shrink([false, false])
        .show(ui, |ui| {
            ui.set_min_width(content_w);
            ui.set_max_width(content_w);
            let (header, _) = ui.allocate_exact_size(Vec2::new(content_w, 32.0), Sense::hover());
            let p = ui.painter_at(header);
            p.rect_filled(header, 0.0, theme.content);
            p.line_segment(
                [Pos2::new(header.left(), header.bottom() - 0.5), Pos2::new(header.right(), header.bottom() - 0.5)],
                Stroke::new(1.0, theme.separator),
            );
            let pointer = ui.input(|i| i.pointer.interact_pos());
            let mut cells: Vec<(usize, ColLayout, Rect, egui::Response)> = Vec::new();
            for (i, layout) in layouts.iter().enumerate() {
                let cell = Rect::from_min_size(
                    Pos2::new(header.left() + layout.x, header.top()),
                    Vec2::new(layout.w, 32.0),
                );
                let id = ui.make_persistent_id(("header", tab_idx, layout.col, i));
                let resp = ui.interact(cell, id, Sense::click_and_drag());
                cells.push((i, *layout, cell, resp));
            }
            for (idx, (i, layout, cell, resp)) in cells.iter().enumerate() {
                let prev = if idx > 0 { Some(layouts[idx - 1]) } else { None };
                let resizing_this = resize_start
                    .map(|(c, _, _)| c == layout.col || prev.map(|p| p.col == c).unwrap_or(false))
                    .unwrap_or(false);
                let near_right = resp.hovered()
                    && pointer.map(|p| p.x >= cell.right() - 8.0).unwrap_or(false);
                let near_left = resp.hovered()
                    && prev.is_some()
                    && pointer.map(|p| p.x <= cell.left() + 8.0).unwrap_or(false);
                let handle_active = near_right || near_left || resizing_this;
                if handle_active {
                    ui.ctx().set_cursor_icon(CursorIcon::ResizeHorizontal);
                }
                if resp.hovered() && !handle_active {
                    p.rect_filled(cell.shrink2(Vec2::new(0.0, 4.0)), 4.0, theme.hover);
                }
                if resp.dragged() && !handle_active {
                    ui.ctx().set_cursor_icon(CursorIcon::Grabbing);
                }
                if resp.drag_started() {
                    let po = ui.input(|i| i.pointer.press_origin());
                    if let Some(pt) = pointer {
                        let origin_x = po.map(|p| p.x).unwrap_or(pt.x - resp.drag_delta().x);
                        if origin_x >= cell.right() - 8.0 {
                            resize_start = Some((layout.col, layout.w, origin_x));
                        } else if let Some(prev) = prev {
                            if origin_x <= cell.left() + 8.0 {
                                resize_start = Some((prev.col, prev.w, origin_x));
                            }
                        }
                    }
                }
                if resp.dragged() {
                    if let Some((c, start_w, start_x)) = resize_start {
                        if c == layout.col || prev.map(|p| p.col == c).unwrap_or(false) {
                            if let Some(pt) = pointer {
                                let new_w = (start_w + (pt.x - start_x)).clamp(50.0, 900.0);
                                pending_resize = Some((c, new_w));
                            }
                        }
                    }
                }
                if resp.drag_stopped() {
                    if let Some((c, _, _)) = resize_start {
                        if c == layout.col || prev.map(|p| p.col == c).unwrap_or(false) {
                            resize_done = true;
                            resize_start = None;
                        }
                    } else if let Some(pt) = pointer {
                        if let Some(target) = layouts.iter().find(|l| {
                            pt.x >= header.left() + l.x && pt.x < header.left() + l.x + l.w
                        }) {
                            if target.col != layout.col {
                                pending_reorder = Some((layout.col, target.col));
                            }
                        }
                    }
                }
                let key = layout.col.sort_key();
                let active = sort == key;
                let color = if active { theme.text } else { theme.text_muted };
                let font = body_font(11.5);
                let label = layout.col.label();
                let right = layout.col == Column::Size;
                let tw = ui.painter().layout_no_wrap(label.to_string(), font.clone(), color).size().x;
                let text_rect = if right {
                    Rect::from_min_max(
                        Pos2::new(cell.left(), cell.top()),
                        Pos2::new(cell.right() - 14.0, cell.bottom()),
                    )
                } else {
                    Rect::from_min_max(
                        Pos2::new(cell.left() + 10.0, cell.top()),
                        Pos2::new(cell.right() - 10.0, cell.bottom()),
                    )
                };
                if right {
                    paint_text_right(ui, text_rect, label, font.clone(), color);
                    if active {
                        paint_glyph(
                            ui,
                            Rect::from_min_size(Pos2::new(cell.right() - 14.0, cell.top()), Vec2::new(12.0, 32.0)),
                            if asc { glyph::CHEVRON_UP } else { glyph::CHEVRON_DOWN },
                            8.0,
                            theme.text_muted,
                        );
                    }
                } else {
                    paint_text_left(ui, text_rect, label, font.clone(), color);
                    if active {
                        paint_glyph(
                            ui,
                            Rect::from_min_size(
                                Pos2::new(cell.left() + 10.0 + tw + 4.0, cell.top()),
                                Vec2::new(12.0, 32.0),
                            ),
                            if asc { glyph::CHEVRON_UP } else { glyph::CHEVRON_DOWN },
                            8.0,
                            theme.text_muted,
                        );
                    }
                }
                if *i > 0 {
                    p.line_segment(
                        [
                            Pos2::new(cell.left() + 0.5, cell.top() + 7.0),
                            Pos2::new(cell.left() + 0.5, cell.bottom() - 7.0),
                        ],
                        Stroke::new(1.0, theme.separator),
                    );
                }
                if handle_active {
                    let line_x = if near_left || (resizing_this && prev.map(|p| p.col == resize_start.map(|(c, _, _)| c).unwrap_or(layout.col)).unwrap_or(false)) {
                        cell.left() - 0.5
                    } else {
                        cell.right() - 0.5
                    };
                    p.line_segment(
                        [
                            Pos2::new(line_x, cell.top() + 6.0),
                            Pos2::new(line_x, cell.bottom() - 6.0),
                        ],
                        Stroke::new(2.0, theme.accent),
                    );
                }
                if !handle_active && resp.clicked() {
                    pending_sort = Some(key);
                }
                if !handle_active && resp.secondary_clicked() {
                    open_columns = true;
                }
            }

            ScrollArea::vertical()
                .id_salt(("details", tab_idx, epoch, generation))
                .max_height(body_h)
                .auto_shrink([false, false])
                .show_viewport(ui, |ui, viewport| {
                    ui.set_min_size(Vec2::new(content_w, total_h));
                    let origin = ui.min_rect().min;
                    if let Some(idx) = scroll_to {
                        if idx < n {
                            let target = Rect::from_min_size(
                                Pos2::new(origin.x, origin.y + idx as f32 * ROW_H),
                                Vec2::new(content_w, ROW_H),
                            );
                            ui.scroll_to_rect(target, Some(Align::Center));
                        }
                    }
                    let bg_rect = Rect::from_min_size(
                        origin,
                        Vec2::new(content_w, total_h.max(viewport.max.y - origin.y + 1.0)),
                    );
                    let bg_id = ui.make_persistent_id(("details_bg", tab_idx, epoch));
                    let bg = ui.interact(bg_rect, bg_id, Sense::click_and_drag());
                    if bg.clicked() {
                        app.clear_selection();
                    }
                    if bg.secondary_clicked() {
                        if let Some(pt) = ui.input(|i| i.pointer.interact_pos()) {
                            app.open_background_menu(pt);
                        }
                    }
                    let mut band_rect: Option<Rect> = None;
                    if bg.drag_started() {
                        app.band_start = ui.input(|i| i.pointer.press_origin()).or_else(|| ui.input(|i| i.pointer.interact_pos()));
                    }
                    if bg.dragged() {
                        if let Some(start) = app.band_start {
                            let cur = ui.input(|i| i.pointer.interact_pos()).unwrap_or(start);
                            let band = Rect::from_two_pos(start, cur);
                            let clipped = band.intersect(bg_rect);
                            if clipped.width() > 0.0 && clipped.height() > 0.0 {
                                band_rect = Some(clipped);
                            }
                            let i0 = ((band.min.y - origin.y) / ROW_H).floor().max(0.0) as usize;
                            let i1 = (((band.max.y - origin.y) / ROW_H).ceil() as usize).min(n);
                            let mut hits = Vec::new();
                            for i in i0..i1 {
                                let r = Rect::from_min_size(
                                    Pos2::new(origin.x, origin.y + i as f32 * ROW_H),
                                    Vec2::new(content_w, ROW_H),
                                );
                                if r.intersects(band) {
                                    hits.push(i);
                                }
                            }
                            let additive = ui.input(|i| i.modifiers.ctrl);
                            app.select_indices(&hits, additive);
                        }
                    }
                    if bg.drag_stopped() {
                        app.band_start = None;
                    }

                    let first = (viewport.min.y / ROW_H).floor().max(0.0) as usize;
                    let last = (((viewport.max.y / ROW_H).ceil() as usize) + 1).min(n);
                    let pointer = ui.input(|i| i.pointer.hover_pos());
                    for i in first..last {
                        let entry = app.active().entries[i].clone();
                        let selected = app.active().selected.contains(&entry.path);
                        let cut = app.clipboard_cut && app.clipboard_files.contains(&entry.path);
                        let row_rect = Rect::from_min_size(
                            Pos2::new(origin.x, origin.y + i as f32 * ROW_H),
                            Vec2::new(content_w, ROW_H),
                        );
                        let id = ui.make_persistent_id(("row", tab_idx, i, epoch));
                        let resp = ui.interact(row_rect, id, Sense::click_and_drag());
                        let drop_hover = entry.is_dir
                            && pointer.map(|p| row_rect.contains(p)).unwrap_or(false)
                            && app.can_drop_into(&entry.path);
                        if drop_hover {
                            app.drop_target = Some(entry.path.clone());
                            ui.painter().rect_filled(row_rect, 0.0, theme.accent_soft);
                            ui.painter().rect_stroke(row_rect.shrink(1.0), 0.0, Stroke::new(1.0, theme.accent), egui::StrokeKind::Inside);
                        } else if selected {
                            ui.painter().rect_filled(row_rect, 0.0, theme.selected);
                        } else if resp.hovered() {
                            ui.painter().rect_filled(row_rect, 0.0, theme.hover);
                        }
                        let fg = if cut {
                            with_alpha(theme.text, 110)
                        } else if selected {
                            theme.selected_text
                        } else {
                            theme.text
                        };
                        let muted = if selected {
                            with_alpha(theme.selected_text, 190)
                        } else {
                            theme.text_muted
                        };
                        let renaming = app.active().rename.as_ref().map(|r| r.index == i).unwrap_or(false);
                        for layout in &layouts {
                            let x = row_rect.left() + layout.x;
                            match layout.col {
                                Column::Name => {
                                    let icon_rect = Rect::from_min_size(
                                        Pos2::new(x + 10.0, row_rect.top() + 5.0),
                                        Vec2::new(16.0, 16.0),
                                    );
                                    draw_shell_icon(app, ui, icon_rect, &entry.path, 16, entry.is_dir);
                                    let name_rect = Rect::from_min_size(
                                        Pos2::new(x + 34.0, row_rect.top()),
                                        Vec2::new((layout.w - 40.0).max(20.0), ROW_H),
                                    );
                                    if renaming {
                                        rename_rect = Some((
                                            i,
                                            Rect::from_min_size(
                                                Pos2::new(x + 32.0, row_rect.top() + 1.0),
                                                Vec2::new((layout.w - 38.0).max(120.0), 24.0),
                                            ),
                                        ));
                                    } else {
                                        let shown = truncate_text(ui, &entry.name, body_font(12.0), name_rect.width());
                                        paint_text_left(ui, name_rect, &shown, body_font(12.0), fg);
                                    }
                                }
                                Column::Folder => {
                                    let folder = entry.parent.as_ref().map(|p| fs::display_path(p)).unwrap_or_default();
                                    let r = Rect::from_min_size(
                                        Pos2::new(x + 10.0, row_rect.top()),
                                        Vec2::new((layout.w - 16.0).max(10.0), ROW_H),
                                    );
                                    let shown = truncate_text(ui, &folder, body_font(11.5), r.width());
                                    paint_text_left(ui, r, &shown, body_font(11.5), muted);
                                }
                                Column::Modified => {
                                    let date = fs::format_datetime(entry.modified);
                                    let r = Rect::from_min_size(
                                        Pos2::new(x + 10.0, row_rect.top()),
                                        Vec2::new((layout.w - 16.0).max(10.0), ROW_H),
                                    );
                                    paint_text_left(ui, r, &date, body_font(11.5), muted);
                                }
                                Column::Type => {
                                    let r = Rect::from_min_size(
                                        Pos2::new(x + 10.0, row_rect.top()),
                                        Vec2::new((layout.w - 16.0).max(10.0), ROW_H),
                                    );
                                    let shown = truncate_text(ui, &entry.type_name, body_font(11.5), r.width());
                                    paint_text_left(ui, r, &shown, body_font(11.5), muted);
                                }
                                Column::Size => {
                                    let size_text = if entry.is_dir {
                                        if app.config.show_folder_sizes {
                                            match entry.folder_size {
                                                Some(s) => fs::format_size(s),
                                                None => "…".to_string(),
                                            }
                                        } else {
                                            String::new()
                                        }
                                    } else {
                                        fs::format_size(entry.size)
                                    };
                                    let r = Rect::from_min_size(
                                        Pos2::new(x, row_rect.top()),
                                        Vec2::new((layout.w - 12.0).max(10.0), ROW_H),
                                    );
                                    paint_text_right(ui, r, &size_text, body_font(11.5), muted);
                                }
                                Column::Created => {
                                    let date = fs::format_datetime(entry.created);
                                    let r = Rect::from_min_size(
                                        Pos2::new(x + 10.0, row_rect.top()),
                                        Vec2::new((layout.w - 16.0).max(10.0), ROW_H),
                                    );
                                    paint_text_left(ui, r, &date, body_font(11.5), muted);
                                }
                            }
                        }
                        if resp.drag_started() {
                            if !app.active().selected.contains(&entry.path) {
                                app.select_index(i, false, false);
                            }
                            app.begin_drag();
                        }
                        if resp.clicked() {
                            let mods = ui.input(|inp| inp.modifiers);
                            if app.item_clicked(i, &entry, mods.ctrl, mods.shift) {
                                return;
                            }
                            if app.config.open_single_click && !mods.ctrl && !mods.shift {
                                app.open_entry(&entry);
                                return;
                            }
                        }
                        if resp.double_clicked() {
                            app.open_entry(&entry);
                            return;
                        }
                        if resp.secondary_clicked() {
                            if !app.active().selected.contains(&entry.path) {
                                app.select_index(i, false, false);
                            }
                            if let Some(pt) = resp.interact_pointer_pos() {
                                app.open_item_context_menu(pt);
                            }
                        }
                    }
                    if let Some(band) = band_rect {
                        ui.painter().rect_filled(band, 0.0, with_alpha(theme.accent, 36));
                        ui.painter().rect_stroke(band, 0.0, Stroke::new(1.0, theme.accent), egui::StrokeKind::Inside);
                    }
                });
        });

    if let Some((col, w)) = pending_resize {
        app.set_column_width(col, w);
    }
    if resize_done {
        app.save_config();
    }
    if let Some((d, t)) = pending_reorder {
        app.reorder_column(d, t);
    }
    if let Some(key) = pending_sort {
        sort_by(app, key);
    }
    if open_columns {
        app.perform(Action::ShowColumns);
    }
    if scroll_to.is_some() {
        app.active_mut().scroll_to = None;
    }
    if let Some((idx, rect)) = rename_rect {
        draw_rename_overlay(app, ui, rect, idx, &theme);
    }
    app.column_resize_start = resize_start;
}

fn draw_list(app: &mut App, ui: &mut Ui, w: f32, h: f32) {
    let theme = app.theme.clone();
    let n = app.active().entries.len();
    let rows_per_col = ((h - 8.0) / 26.0).floor().max(1.0) as usize;
    let cols = ((w - 16.0) / 240.0).floor().max(1.0) as usize;
    let col_w = (w - 16.0) / cols as f32;
    let per_band = rows_per_col * cols;
    let bands = (n + per_band - 1) / per_band;
    let total_h = bands as f32 * rows_per_col as f32 * 26.0 + 8.0;
    let scroll_to = app.active().scroll_to;
    let epoch = app.active().scroll_epoch;
    let generation = app.active().search.generation;
    let tab_idx = app.active_tab;
    let mut rename_rect: Option<(usize, Rect)> = None;

    ScrollArea::vertical()
        .id_salt(("list", tab_idx, epoch, generation))
        .auto_shrink([false, false])
        .show_viewport(ui, |ui, viewport| {
            ui.set_min_size(Vec2::new(w, total_h));
            let origin = ui.min_rect().min;
            if let Some(idx) = scroll_to {
                if idx < n {
                    let band = idx / per_band;
                    let within = idx % per_band;
                    let col = within / rows_per_col;
                    let row = within % rows_per_col;
                    let target = Rect::from_min_size(Pos2::new(origin.x + 8.0 + col as f32 * col_w, origin.y + 4.0 + band as f32 * rows_per_col as f32 * 26.0 + row as f32 * 26.0), Vec2::new(col_w - 4.0, 26.0));
                    ui.scroll_to_rect(target, Some(Align::Center));
                }
            }
            let bg_rect = Rect::from_min_size(
                origin,
                Vec2::new(w, total_h.max(viewport.max.y - origin.y + 1.0)),
            );
            let bg_id = ui.make_persistent_id(("list_bg", tab_idx, epoch));
            let bg = ui.interact(bg_rect, bg_id, Sense::click_and_drag());
            if bg.clicked() {
                app.clear_selection();
            }
            if bg.secondary_clicked() {
                if let Some(pt) = ui.input(|i| i.pointer.interact_pos()) {
                    app.open_background_menu(pt);
                }
            }
            let mut band_rect: Option<Rect> = None;
            if bg.drag_started() {
                app.band_start = ui.input(|i| i.pointer.press_origin()).or_else(|| ui.input(|i| i.pointer.interact_pos()));
            }
            if bg.dragged() {
                if let Some(start) = app.band_start {
                    let cur = ui.input(|i| i.pointer.interact_pos()).unwrap_or(start);
                    let band = Rect::from_two_pos(start, cur);
                    let clipped = band.intersect(bg_rect);
                    if clipped.width() > 0.0 && clipped.height() > 0.0 {
                        band_rect = Some(clipped);
                    }
                    let mut hits = Vec::new();
                    for i in 0..n {
                        let b = i / per_band;
                        let within = i % per_band;
                        let c = within / rows_per_col;
                        let r = within % rows_per_col;
                        let cell = Rect::from_min_size(
                            Pos2::new(origin.x + 8.0 + c as f32 * col_w, origin.y + 4.0 + b as f32 * rows_per_col as f32 * 26.0 + r as f32 * 26.0),
                            Vec2::new(col_w - 4.0, 26.0),
                        );
                        if cell.intersects(band) {
                            hits.push(i);
                        }
                    }
                    let additive = ui.input(|i| i.modifiers.ctrl);
                    app.select_indices(&hits, additive);
                }
            }
            if bg.drag_stopped() {
                app.band_start = None;
            }
            let first_band = (viewport.min.y / (rows_per_col as f32 * 26.0)).floor().max(0.0) as usize;
            let last_band = (((viewport.max.y / (rows_per_col as f32 * 26.0)).ceil() as usize) + 1).min(bands);
            let pointer = ui.input(|i| i.pointer.hover_pos());
            for band in first_band..last_band {
                for col in 0..cols {
                    for row in 0..rows_per_col {
                        let i = band * per_band + col * rows_per_col + row;
                        if i >= n {
                            break;
                        }
                        let entry = app.active().entries[i].clone();
                        let selected = app.active().selected.contains(&entry.path);
                        let cut = app.clipboard_cut && app.clipboard_files.contains(&entry.path);
                        let row_rect = Rect::from_min_size(Pos2::new(origin.x + 8.0 + col as f32 * col_w, origin.y + 4.0 + band as f32 * rows_per_col as f32 * 26.0 + row as f32 * 26.0), Vec2::new(col_w - 4.0, 26.0));
                        let id = ui.make_persistent_id(("listrow", tab_idx, i, epoch));
                        let resp = ui.interact(row_rect, id, Sense::click_and_drag());
                        let drop_hover = entry.is_dir
                            && pointer.map(|p| row_rect.contains(p)).unwrap_or(false)
                            && app.can_drop_into(&entry.path);
                        if drop_hover {
                            app.drop_target = Some(entry.path.clone());
                            ui.painter().rect_filled(row_rect, 4.0, theme.accent_soft);
                            ui.painter().rect_stroke(row_rect, 4.0, Stroke::new(1.0, theme.accent), egui::StrokeKind::Inside);
                        } else if selected {
                            ui.painter().rect_filled(row_rect, 4.0, theme.selected);
                        } else if resp.hovered() {
                            ui.painter().rect_filled(row_rect, 4.0, theme.hover);
                        }
                        let icon_rect = Rect::from_min_size(Pos2::new(row_rect.left() + 6.0, row_rect.top() + 5.0), Vec2::new(16.0, 16.0));
                        draw_shell_icon(app, ui, icon_rect, &entry.path, 16, entry.is_dir);
                        let fg = if cut { with_alpha(theme.text, 110) } else if selected { theme.selected_text } else { theme.text };
                        let name_rect = Rect::from_min_size(Pos2::new(row_rect.left() + 28.0, row_rect.top()), Vec2::new(row_rect.width() - 32.0, 26.0));
                        let renaming = app.active().rename.as_ref().map(|r| r.index == i).unwrap_or(false);
                        if renaming {
                            rename_rect = Some((i, Rect::from_min_size(Pos2::new(row_rect.left() + 26.0, row_rect.top() + 1.0), Vec2::new((row_rect.width() - 30.0).max(100.0), 24.0))));
                        } else {
                            let shown = truncate_text(ui, &entry.name, body_font(12.0), name_rect.width());
                            paint_text_left(ui, name_rect, &shown, body_font(12.0), fg);
                        }
                        if resp.clicked() {
                            let mods = ui.input(|inp| inp.modifiers);
                            if app.item_clicked(i, &entry, mods.ctrl, mods.shift) {
                                return;
                            }
                            if app.config.open_single_click && !mods.ctrl && !mods.shift {
                                app.open_entry(&entry);
                                return;
                            }
                        }
                        if resp.double_clicked() {
                            app.open_entry(&entry);
                            return;
                        }
                        if resp.secondary_clicked() {
                            if !app.active().selected.contains(&entry.path) {
                                app.select_index(i, false, false);
                            }
                            if let Some(pt) = resp.interact_pointer_pos() {
                                app.open_item_context_menu(pt);
                            }
                        }
                    }
                }
            }
            if let Some(band) = band_rect {
                ui.painter().rect_filled(band, 0.0, with_alpha(theme.accent, 36));
                ui.painter().rect_stroke(band, 0.0, Stroke::new(1.0, theme.accent), egui::StrokeKind::Inside);
            }
        });
    if scroll_to.is_some() {
        app.active_mut().scroll_to = None;
    }
    if let Some((idx, rect)) = rename_rect {
        draw_rename_overlay(app, ui, rect, idx, &theme);
    }
}

fn draw_thumb_or_icon(
    app: &mut App,
    ui: &Ui,
    rect: Rect,
    entry: &fs::Entry,
    is_image: bool,
    icon_size: u32,
    theme: &Theme,
) {
    if is_image {
        let ctx = ui.ctx().clone();
        let px = (rect.width() * 2.0).max(64.0) as u32;
        let tex = app
            .thumbs
            .get_or_request(&ctx, &entry.path, px, px)
            .map(|t| (t.id(), t.size()));
        if let Some((id, size)) = tex {
            let tw = size[0] as f32;
            let th = size[1] as f32;
            let scale = (rect.width() / tw).min(rect.height() / th);
            let dst = Rect::from_center_size(rect.center(), Vec2::new((tw * scale).max(1.0), (th * scale).max(1.0)));
            ui.painter().image(
                id,
                dst,
                Rect::from_min_max(Pos2::new(0.0, 0.0), Pos2::new(1.0, 1.0)),
                Color32::WHITE,
            );
        } else {
            ui.painter().rect_filled(rect, 6.0, theme.card);
            paint_glyph(ui, rect, glyph::PICTURE, (rect.width() * 0.32).clamp(18.0, 34.0), theme.text_subtle);
        }
    } else {
        draw_shell_icon(app, ui, rect, &entry.path, icon_size, entry.is_dir);
    }
}

fn draw_grid(app: &mut App, ui: &mut Ui, w: f32, _h: f32, view: ViewMode) {
    let theme = app.theme.clone();
    let n = app.active().entries.len();
    let (cell_w, cell_h, thumb_px, icon_size) = match view {
        ViewMode::Tiles => (280.0, 84.0, 64.0, 64u32),
        ViewMode::MediumIcons => (124.0, 132.0, 80.0, 64u32),
        ViewMode::LargeIcons => (180.0, 190.0, 144.0, 96u32),
        _ => (124.0, 132.0, 80.0, 64u32),
    };
    let cols = ((w - 16.0) / cell_w).floor().max(1.0) as usize;
    let rows = (n + cols - 1) / cols;
    let total_h = rows as f32 * cell_h + 16.0;
    let scroll_to = app.active().scroll_to;
    let epoch = app.active().scroll_epoch;
    let generation = app.active().search.generation;
    let tab_idx = app.active_tab;
    let mut rename_rect: Option<(usize, Rect)> = None;

    ScrollArea::vertical()
        .id_salt(("grid", tab_idx, epoch, generation, view as u8))
        .auto_shrink([false, false])
        .show_viewport(ui, |ui, viewport| {
            ui.set_min_size(Vec2::new(w, total_h));
            let origin = ui.min_rect().min;
            if let Some(idx) = scroll_to {
                if idx < n {
                    let row = idx / cols;
                    let col = idx % cols;
                    let target = Rect::from_min_size(
                        Pos2::new(origin.x + 8.0 + col as f32 * cell_w, origin.y + 8.0 + row as f32 * cell_h),
                        Vec2::new(cell_w - 6.0, cell_h - 4.0),
                    );
                    ui.scroll_to_rect(target, Some(Align::Center));
                }
            }
            let bg_rect = Rect::from_min_size(
                origin,
                Vec2::new(w, total_h.max(viewport.max.y - origin.y + 1.0)),
            );
            let bg_id = ui.make_persistent_id(("grid_bg", tab_idx, epoch, view as u8));
            let bg = ui.interact(bg_rect, bg_id, Sense::click_and_drag());
            if bg.clicked() {
                app.clear_selection();
            }
            if bg.secondary_clicked() {
                if let Some(pt) = ui.input(|i| i.pointer.interact_pos()) {
                    app.open_background_menu(pt);
                }
            }
            let mut band_rect: Option<Rect> = None;
            if bg.drag_started() {
                app.band_start = ui.input(|i| i.pointer.press_origin()).or_else(|| ui.input(|i| i.pointer.interact_pos()));
            }
            if bg.dragged() {
                if let Some(start) = app.band_start {
                    let cur = ui.input(|i| i.pointer.interact_pos()).unwrap_or(start);
                    let band = Rect::from_two_pos(start, cur);
                    let clipped = band.intersect(bg_rect);
                    if clipped.width() > 0.0 && clipped.height() > 0.0 {
                        band_rect = Some(clipped);
                    }
                    let mut hits = Vec::new();
                    for i in 0..n {
                        let r = i / cols;
                        let c = i % cols;
                        let cell = Rect::from_min_size(
                            Pos2::new(origin.x + 8.0 + c as f32 * cell_w, origin.y + 8.0 + r as f32 * cell_h),
                            Vec2::new(cell_w - 6.0, cell_h - 4.0),
                        );
                        if cell.intersects(band) {
                            hits.push(i);
                        }
                    }
                    let additive = ui.input(|i| i.modifiers.ctrl);
                    app.select_indices(&hits, additive);
                }
            }
            if bg.drag_stopped() {
                app.band_start = None;
            }
            let first_row = (viewport.min.y / cell_h).floor().max(0.0) as usize;
            let last_row = (((viewport.max.y / cell_h).ceil() as usize) + 1).min(rows);
            let pointer = ui.input(|i| i.pointer.hover_pos());
            for row in first_row..last_row {
                for col in 0..cols {
                    let i = row * cols + col;
                    if i >= n {
                        break;
                    }
                    let entry = app.active().entries[i].clone();
                    let selected = app.active().selected.contains(&entry.path);
                    let cut = app.clipboard_cut && app.clipboard_files.contains(&entry.path);
                    let cell = Rect::from_min_size(
                        Pos2::new(origin.x + 8.0 + col as f32 * cell_w, origin.y + 8.0 + row as f32 * cell_h),
                        Vec2::new(cell_w - 6.0, cell_h - 4.0),
                    );
                    let id = ui.make_persistent_id(("gridcell", tab_idx, i, epoch, view as u8));
                    let resp = ui.interact(cell, id, Sense::click_and_drag());
                    let drop_hover = entry.is_dir
                        && pointer.map(|p| cell.contains(p)).unwrap_or(false)
                        && app.can_drop_into(&entry.path);
                    if drop_hover {
                        app.drop_target = Some(entry.path.clone());
                        ui.painter().rect_filled(cell, 6.0, theme.accent_soft);
                        ui.painter().rect_stroke(cell, 6.0, Stroke::new(1.5, theme.accent), egui::StrokeKind::Inside);
                    } else if selected {
                        ui.painter().rect_filled(cell, 6.0, theme.selected);
                        ui.painter().rect_stroke(cell, 6.0, Stroke::new(1.0, theme.selection_border), egui::StrokeKind::Inside);
                    } else if resp.hovered() {
                        ui.painter().rect_filled(cell, 6.0, theme.hover);
                    }
                    let fg = if cut {
                        with_alpha(theme.text, 110)
                    } else if selected {
                        theme.selected_text
                    } else {
                        theme.text
                    };
                    let muted = if selected {
                        with_alpha(theme.selected_text, 190)
                    } else {
                        theme.text_muted
                    };
                    let ext = fs::extension_of(&entry.name);
                    let is_image = !entry.is_dir
                        && fs::is_image_ext(&ext)
                        && !matches!(ext.as_str(), "ico" | "heic" | "heif");
                    let renaming = app.active().rename.as_ref().map(|r| r.index == i).unwrap_or(false);
                    match view {
                        ViewMode::Tiles => {
                            let thumb_rect = Rect::from_min_size(
                                Pos2::new(cell.left() + 10.0, cell.top() + 10.0),
                                Vec2::new(thumb_px, thumb_px),
                            );
                            draw_thumb_or_icon(app, ui, thumb_rect, &entry, is_image, icon_size, &theme);
                            let name_rect = Rect::from_min_size(
                                Pos2::new(cell.left() + 84.0, cell.top() + 12.0),
                                Vec2::new((cell.width() - 94.0).max(40.0), 34.0),
                            );
                            if renaming {
                                rename_rect = Some((
                                    i,
                                    Rect::from_min_size(
                                        Pos2::new(cell.left() + 82.0, cell.top() + 10.0),
                                        Vec2::new((cell.width() - 90.0).max(100.0), 26.0),
                                    ),
                                ));
                            } else {
                                paint_wrapped(ui, name_rect, &entry.name, body_font(12.0), fg, 2);
                            }
                            let sub = if entry.is_dir {
                                if app.config.show_folder_sizes {
                                    match entry.folder_size {
                                        Some(s) => format!("{}  ·  {}", entry.type_name, fs::format_size(s)),
                                        None => entry.type_name.clone(),
                                    }
                                } else {
                                    entry.type_name.clone()
                                }
                            } else {
                                format!("{}  ·  {}", entry.type_name, fs::format_size(entry.size))
                            };
                            let sub_rect = Rect::from_min_size(
                                Pos2::new(cell.left() + 84.0, cell.top() + 48.0),
                                Vec2::new((cell.width() - 94.0).max(40.0), 16.0),
                            );
                            let shown = truncate_text(ui, &sub, body_font(11.0), sub_rect.width());
                            paint_text_left(ui, sub_rect, &shown, body_font(11.0), muted);
                        }
                        ViewMode::MediumIcons | ViewMode::LargeIcons => {
                            let thumb_rect = Rect::from_min_size(
                                Pos2::new(cell.center().x - thumb_px / 2.0, cell.top() + 10.0),
                                Vec2::new(thumb_px, thumb_px),
                            );
                            draw_thumb_or_icon(app, ui, thumb_rect, &entry, is_image, icon_size, &theme);
                            let name_top = cell.top() + 10.0 + thumb_px + 6.0;
                            let name_rect = Rect::from_min_size(
                                Pos2::new(cell.left() + 6.0, name_top),
                                Vec2::new((cell.width() - 12.0).max(40.0), (cell.bottom() - name_top - 2.0).max(20.0)),
                            );
                            if renaming {
                                rename_rect = Some((
                                    i,
                                    Rect::from_min_size(
                                        Pos2::new(cell.left() + 6.0, cell.top() + 10.0 + thumb_px + 4.0),
                                        Vec2::new((cell.width() - 12.0).max(100.0), 26.0),
                                    ),
                                ));
                            } else {
                                paint_wrapped_centered(ui, name_rect, &entry.name, body_font(12.0), fg, 2);
                            }
                        }
                        _ => {}
                    }
                    if resp.drag_started() {
                        if !app.active().selected.contains(&entry.path) {
                            app.select_index(i, false, false);
                        }
                        app.begin_drag();
                    }
                    if resp.clicked() {
                        let mods = ui.input(|inp| inp.modifiers);
                        if app.item_clicked(i, &entry, mods.ctrl, mods.shift) {
                            return;
                        }
                        if app.config.open_single_click && !mods.ctrl && !mods.shift {
                            app.open_entry(&entry);
                            return;
                        }
                    }
                    if resp.double_clicked() {
                        app.open_entry(&entry);
                        return;
                    }
                    if resp.secondary_clicked() {
                        if !app.active().selected.contains(&entry.path) {
                            app.select_index(i, false, false);
                        }
                        if let Some(pt) = resp.interact_pointer_pos() {
                            app.open_item_context_menu(pt);
                        }
                    }
                }
            }
            if let Some(band) = band_rect {
                ui.painter().rect_filled(band, 0.0, with_alpha(theme.accent, 36));
                ui.painter().rect_stroke(band, 0.0, Stroke::new(1.0, theme.accent), egui::StrokeKind::Inside);
            }
        });
    if scroll_to.is_some() {
        app.active_mut().scroll_to = None;
    }
    if let Some((idx, rect)) = rename_rect {
        draw_rename_overlay(app, ui, rect, idx, &theme);
    }
}

fn paint_wrapped(ui: &Ui, rect: Rect, text: &str, font: egui::FontId, color: Color32, max_lines: usize) {
    let galley = ui.painter().layout(text.to_string(), font, color, rect.width());
    let line_h = galley.rows.first().map(|r| r.height()).unwrap_or(16.0);
    let clip = Rect::from_min_size(rect.min, Vec2::new(rect.width(), (line_h * max_lines as f32 + 2.0).min(rect.height())));
    let p = ui.painter().with_clip_rect(clip);
    p.galley(rect.min, galley, color);
}

fn paint_wrapped_centered(ui: &Ui, rect: Rect, text: &str, font: egui::FontId, color: Color32, max_lines: usize) {
    let galley = ui.painter().layout(text.to_string(), font, color, rect.width());
    let line_h = galley.rows.first().map(|r| r.height()).unwrap_or(16.0);
    let clip = Rect::from_min_size(rect.min, Vec2::new(rect.width(), (line_h * max_lines as f32 + 2.0).min(rect.height())));
    let p = ui.painter().with_clip_rect(clip);
    let x = rect.center().x - galley.size().x / 2.0;
    p.galley(Pos2::new(x, rect.top()), galley, color);
}

fn draw_rename_overlay(app: &mut App, ui: &mut Ui, rect: Rect, index: usize, theme: &Theme) {
    let Some(mut rename) = app.active_mut().rename.take() else {
        return;
    };
    if rename.index != index {
        app.active_mut().rename = Some(rename);
        return;
    }
    ui.painter().rect_filled(rect, 4.0, theme.field);
    ui.painter().rect_stroke(rect, 4.0, Stroke::new(1.0, theme.accent), egui::StrokeKind::Inside);
    let id = ui.make_persistent_id(("rename_edit", app.active_tab, index));
    let resp = ui.put(
        rect.shrink2(Vec2::new(4.0, 1.0)),
        TextEdit::singleline(&mut rename.text)
            .id(id)
            .frame(false)
            .font(body_font(12.5))
            .text_color(theme.text)
            .margin(egui::Margin::symmetric(2, 4)),
    );
    if rename.focus {
        resp.request_focus();
        select_all_text(ui.ctx(), id, &rename.text);
        rename.focus = false;
        app.rename_focus = false;
    }
    let enter = ui.input(|i| i.key_pressed(Key::Enter));
    let esc = ui.input(|i| i.key_pressed(Key::Escape));
    if esc {
        app.focus = Focus::Content;
        return;
    }
    if enter || resp.lost_focus() {
        app.active_mut().rename = Some(rename);
        app.commit_rename();
    } else {
        app.active_mut().rename = Some(rename);
    }
}

fn draw_empty_state(
    app: &mut App,
    ui: &mut Ui,
    w: f32,
    h: f32,
    icon: char,
    title: &str,
    subtitle: &str,
    action: Option<(&str, Action)>,
) {
    let theme = app.theme.clone();
    let rect = Rect::from_min_size(ui.max_rect().min, Vec2::new(w, h));
    let cx = rect.center().x;
    let cy = rect.center().y - 30.0;
    let icon_rect = Rect::from_center_size(Pos2::new(cx, cy - 46.0), Vec2::new(56.0, 56.0));
    ui.painter().circle_filled(icon_rect.center(), 30.0, theme.hover);
    paint_glyph(ui, icon_rect, icon, 28.0, theme.text_muted);
    let title_galley = ui.painter().layout_no_wrap(title.to_string(), semibold(17.0), theme.text);
    ui.painter().galley(Pos2::new(cx - title_galley.size().x / 2.0, cy + 2.0), title_galley, theme.text);
    let sub_galley = ui.painter().layout(subtitle.to_string(), body_font(13.0), theme.text_muted, (w - 80.0).min(520.0));
    ui.painter().galley(Pos2::new(cx - sub_galley.size().x / 2.0, cy + 32.0), sub_galley, theme.text_muted);
    if let Some((label, act)) = action {
        let bw = 120.0;
        let br = Rect::from_min_size(Pos2::new(cx - bw / 2.0, cy + 32.0 + 52.0), Vec2::new(bw, 32.0));
        let resp = crate::ui::pill_button(ui, br, label, None, true, false, false, &theme);
        if resp.clicked() {
            app.perform(act);
        }
    }
}

// ---------------------------------------------------------------------------
// Home / This PC / Gallery
// ---------------------------------------------------------------------------

fn section_header(ui: &mut Ui, text: &str, theme: &Theme) {
    ui.horizontal(|ui| {
        ui.add_space(24.0);
        ui.label(egui::RichText::new(text).font(semibold(15.0)).color(theme.text));
    });
}

fn padded_wrap(ui: &mut Ui, add: impl FnOnce(&mut Ui)) {
    egui::Frame::NONE
        .inner_margin(egui::Margin { left: 24, right: 24, top: 0, bottom: 0 })
        .show(ui, |ui| {
            ui.horizontal_wrapped(|ui| {
                ui.spacing_mut().item_spacing = Vec2::new(12.0, 12.0);
                add(ui);
            });
        });
}

fn quick_card(app: &mut App, ui: &mut Ui, k: &KnownFolder, theme: &Theme) -> bool {
    let (rect, resp) = ui.allocate_exact_size(Vec2::new(210.0, 64.0), Sense::click());
    let hovered = resp.hovered();
    ui.painter().rect_filled(rect, 6.0, if hovered { theme.card_hover } else { theme.card });
    ui.painter().rect_stroke(rect, 6.0, Stroke::new(1.0, if hovered { theme.border_strong } else { theme.card_border }), egui::StrokeKind::Inside);
    let icon_rect = Rect::from_min_size(Pos2::new(rect.left() + 12.0, rect.top() + 16.0), Vec2::new(32.0, 32.0));
    draw_shell_icon(app, ui, icon_rect, &k.path, 32, true);
    let name_rect = Rect::from_min_size(Pos2::new(rect.left() + 54.0, rect.top() + 11.0), Vec2::new(rect.width() - 64.0, 20.0));
    let shown = truncate_text(ui, &k.name, semibold(13.5), name_rect.width());
    paint_text_left(ui, name_rect, &shown, semibold(13.5), theme.text);
    let path = fs::display_path(&k.path);
    let path_rect = Rect::from_min_size(Pos2::new(rect.left() + 54.0, rect.top() + 32.0), Vec2::new(rect.width() - 64.0, 18.0));
    let shown = truncate_text(ui, &path, body_font(11.5), path_rect.width());
    paint_text_left(ui, path_rect, &shown, body_font(11.5), theme.text_subtle);
    let resp = resp.on_hover_cursor(CursorIcon::PointingHand);
    if resp.secondary_clicked() {
        if let Some(pt) = resp.interact_pointer_pos() {
            let target = if app.known.iter().any(|x| x.key == k.key) {
                SidebarTarget::Known(k.key.to_string())
            } else {
                SidebarTarget::Path(k.path.clone())
            };
            app.open_sidebar_context_menu(pt, target);
        }
    }
    let clicked = resp.clicked();
    if clicked {
        app.navigate(Location::Folder(k.path.clone()), true, false);
    }
    clicked
}

fn drive_card(app: &mut App, ui: &mut Ui, d: &fs::DriveInfo, theme: &Theme, width: f32, height: f32) -> bool {
    let (rect, resp) = ui.allocate_exact_size(Vec2::new(width, height), Sense::click());
    let hovered = resp.hovered();
    ui.painter().rect_filled(rect, 6.0, if hovered { theme.card_hover } else { theme.card });
    ui.painter().rect_stroke(rect, 6.0, Stroke::new(1.0, if hovered { theme.border_strong } else { theme.card_border }), egui::StrokeKind::Inside);
    let icon_rect = Rect::from_min_size(Pos2::new(rect.left() + 14.0, rect.top() + 16.0), Vec2::new(48.0, 48.0));
    draw_shell_icon(app, ui, icon_rect, &d.path, 48, true);
    let name = d.display_name();
    let name_rect = Rect::from_min_size(Pos2::new(rect.left() + 74.0, rect.top() + 12.0), Vec2::new(rect.width() - 86.0, 22.0));
    let shown = truncate_text(ui, &name, semibold(14.0), name_rect.width());
    paint_text_left(ui, name_rect, &shown, semibold(14.0), theme.text);
    let bar_rect = Rect::from_min_size(Pos2::new(rect.left() + 74.0, rect.top() + 40.0), Vec2::new(rect.width() - 90.0, 8.0));
    draw_usage_bar(ui, bar_rect, d.usage(), theme);
    let info = if d.total > 0 {
        format!("{} free of {}  ·  {}", fs::format_size(d.free), fs::format_size(d.total), if d.fs.is_empty() { d.type_name() } else { &d.fs })
    } else {
        format!("{}  ·  Insert media", d.type_name())
    };
    let info_rect = Rect::from_min_size(Pos2::new(rect.left() + 74.0, rect.top() + 54.0), Vec2::new(rect.width() - 86.0, 18.0));
    let shown = truncate_text(ui, &info, body_font(11.5), info_rect.width());
    paint_text_left(ui, info_rect, &shown, body_font(11.5), theme.text_muted);
    let resp = resp.on_hover_cursor(CursorIcon::PointingHand);
    if resp.secondary_clicked() {
        if let Some(pt) = resp.interact_pointer_pos() {
            app.open_sidebar_context_menu(pt, SidebarTarget::Drive(d.path.clone()));
        }
    }
    let clicked = resp.clicked();
    if clicked {
        app.navigate(Location::Folder(d.path.clone()), true, false);
    }
    clicked
}

fn draw_home(app: &mut App, ui: &mut Ui, w: f32, _h: f32) {
    let theme = app.theme.clone();
    let epoch = app.active().scroll_epoch;
    let tab_idx = app.active_tab;
    ScrollArea::vertical()
        .id_salt(("home", tab_idx, epoch))
        .auto_shrink([false, false])
        .show(ui, |ui| {
            ui.set_width(w);
            ui.add_space(18.0);
            ui.horizontal(|ui| {
                ui.add_space(24.0);
                ui.label(egui::RichText::new("Home").font(semibold(24.0)).color(theme.text));
            });
            ui.add_space(12.0);
            section_header(ui, "Quick access", &theme);
            ui.add_space(6.0);
            let quick = app.quick_items();
            padded_wrap(ui, |ui| {
                for k in &quick {
                    let _ = quick_card(app, ui, k, &theme);
                }
            });
            ui.add_space(16.0);
            ui.horizontal(|ui| {
                ui.add_space(24.0);
                ui.label(egui::RichText::new("Recent").font(semibold(15.0)).color(theme.text));
                ui.add_space(8.0);
                if !app.recent.is_empty() {
                    let resp = ui.add(egui::Label::new(egui::RichText::new("Clear").font(body_font(12.0)).color(theme.accent)).sense(Sense::click()));
                    if resp.on_hover_cursor(CursorIcon::PointingHand).clicked() {
                        app.perform(Action::ClearRecent);
                    }
                }
            });
            ui.add_space(4.0);
            let recent = app.recent.clone();
            if recent.is_empty() {
                ui.horizontal(|ui| {
                    ui.add_space(24.0);
                    ui.label(egui::RichText::new("Files you open will show up here.").font(body_font(13.0)).color(theme.text_subtle));
                });
            } else {
                ui.horizontal(|ui| {
                    ui.add_space(24.0);
                    ui.vertical(|ui| {
                        ui.spacing_mut().item_spacing = Vec2::new(0.0, 2.0);
                        let row_w = (w - 48.0).max(200.0);
                        for item in &recent {
                            let (rect, resp) = ui.allocate_exact_size(Vec2::new(row_w, 52.0), Sense::click());
                            if resp.hovered() {
                                ui.painter().rect_filled(rect, 6.0, theme.hover);
                            }
                            let icon_rect = Rect::from_min_size(Pos2::new(rect.left() + 10.0, rect.top() + 10.0), Vec2::new(32.0, 32.0));
                            draw_shell_icon(app, ui, icon_rect, &item.path, 32, false);
                            let name_rect = Rect::from_min_size(Pos2::new(rect.left() + 54.0, rect.top() + 8.0), Vec2::new(rect.width() - 220.0, 20.0));
                            let shown = truncate_text(ui, &item.name, semibold(13.5), name_rect.width());
                            paint_text_left(ui, name_rect, &shown, semibold(13.5), theme.text);
                            let parent = item.path.parent().map(|p| fs::display_path(p)).unwrap_or_default();
                            let path_rect = Rect::from_min_size(Pos2::new(rect.left() + 54.0, rect.top() + 28.0), Vec2::new(rect.width() - 220.0, 18.0));
                            let shown = truncate_text(ui, &parent, body_font(11.5), path_rect.width());
                            paint_text_left(ui, path_rect, &shown, body_font(11.5), theme.text_subtle);
                            let time_rect = Rect::from_min_size(Pos2::new(rect.right() - 160.0, rect.top()), Vec2::new(150.0, 52.0));
                            paint_text_right(ui, time_rect, &fs::format_relative(item.modified), body_font(11.5), theme.text_subtle);
                            if resp.on_hover_cursor(CursorIcon::PointingHand).clicked() {
                                app.open_path(&item.path);
                                return;
                            }
                        }
                    });
                });
            }
            ui.add_space(18.0);
            section_header(ui, "Drives", &theme);
            ui.add_space(6.0);
            let drives = app.drives.clone();
            padded_wrap(ui, |ui| {
                for d in &drives {
                    let _ = drive_card(app, ui, d, &theme, 300.0, 84.0);
                }
            });
            ui.add_space(24.0);
        });
}

fn draw_thispc(app: &mut App, ui: &mut Ui, w: f32, h: f32) {
    let theme = app.theme.clone();
    let epoch = app.active().scroll_epoch;
    let tab_idx = app.active_tab;
    let bg_rect = Rect::from_min_size(ui.max_rect().min, Vec2::new(w, h));
    let bg = ui.interact(bg_rect, ui.make_persistent_id(("thispc_bg", tab_idx, epoch)), Sense::click());
    if bg.secondary_clicked() {
        if let Some(pt) = ui.input(|i| i.pointer.interact_pos()) {
            app.open_background_menu(pt);
        }
    }
    ScrollArea::vertical()
        .id_salt(("thispc", tab_idx, epoch))
        .auto_shrink([false, false])
        .show(ui, |ui| {
            ui.set_width(w);
            ui.add_space(18.0);
            ui.horizontal(|ui| {
                ui.add_space(24.0);
                ui.label(egui::RichText::new("This PC").font(semibold(24.0)).color(theme.text));
            });
            ui.add_space(12.0);
            section_header(ui, "Folders", &theme);
            ui.add_space(6.0);
            let known = app.known.clone();
            padded_wrap(ui, |ui| {
                for k in &known {
                    let _ = quick_card(app, ui, k, &theme);
                }
            });
            ui.add_space(18.0);
            section_header(ui, "Devices and drives", &theme);
            ui.add_space(6.0);
            let drives = app.drives.clone();
            padded_wrap(ui, |ui| {
                for d in &drives {
                    let _ = drive_card(app, ui, d, &theme, 320.0, 96.0);
                }
            });
            ui.add_space(24.0);
        });
}

fn draw_gallery(app: &mut App, ui: &mut Ui, w: f32, h: f32) {
    let theme = app.theme.clone();
    if app.gallery.is_none() {
        if !app.gallery_loading {
            app.start_gallery();
        }
        let rect = Rect::from_min_size(ui.max_rect().min, Vec2::new(w, h));
        let cx = rect.center().x;
        let cy = rect.center().y - 20.0;
        let icon_rect = Rect::from_center_size(Pos2::new(cx, cy - 40.0), Vec2::new(56.0, 56.0));
        ui.painter().circle_filled(icon_rect.center(), 30.0, theme.hover);
        paint_glyph(ui, icon_rect, glyph::GALLERY, 28.0, theme.accent);
        let title = ui.painter().layout_no_wrap("Loading pictures…".to_string(), semibold(17.0), theme.text);
        ui.painter().galley(Pos2::new(cx - title.size().x / 2.0, cy), title, theme.text);
        let sub = ui.painter().layout(
            "Scanning your Pictures folder in the background.".to_string(),
            body_font(13.0),
            theme.text_muted,
            (w - 80.0).min(480.0),
        );
        ui.painter().galley(Pos2::new(cx - sub.size().x / 2.0, cy + 30.0), sub, theme.text_muted);
        let bar = Rect::from_center_size(Pos2::new(cx, cy + 78.0), Vec2::new(180.0, 4.0));
        ui.painter().rect_filled(bar, 2.0, theme.drive_bar_bg);
        let t = ui.input(|i| i.time) as f32;
        let phase = (t * 0.7).fract();
        let seg_w = 60.0;
        let x = bar.left() + (bar.width() - seg_w) * phase;
        ui.painter().rect_filled(
            Rect::from_min_size(Pos2::new(x, bar.top()), Vec2::new(seg_w, bar.height())),
            2.0,
            theme.accent,
        );
        ui.ctx().request_repaint_after(std::time::Duration::from_millis(40));
        return;
    }
    let items = app.gallery.clone().unwrap_or_default();
    if items.is_empty() {
        draw_empty_state(
            app,
            ui,
            w,
            h,
            glyph::GALLERY,
            "No pictures found",
            "Add photos to your Pictures folder and they'll show up here.",
            None,
        );
        return;
    }
    let single = app.config.open_single_click;
    let (header, _) = ui.allocate_exact_size(Vec2::new(w, 64.0), Sense::hover());
    let p = ui.painter_at(header);
    paint_text_left(
        ui,
        Rect::from_min_size(Pos2::new(header.left() + 24.0, header.top() + 14.0), Vec2::new(header.width() - 160.0, 30.0)),
        "Gallery",
        semibold(24.0),
        theme.text,
    );
    let sub = format!(
        "{} picture{}  ·  {}",
        items.len(),
        if items.len() == 1 { "" } else { "s" },
        if single { "Click to open" } else { "Double-click to open" }
    );
    paint_text_left(
        ui,
        Rect::from_min_size(Pos2::new(header.left() + 24.0, header.top() + 42.0), Vec2::new(header.width() - 160.0, 18.0)),
        &sub,
        body_font(12.0),
        theme.text_muted,
    );
    let refresh_rect = Rect::from_min_size(Pos2::new(header.right() - 112.0, header.top() + 18.0), Vec2::new(92.0, 30.0));
    if crate::ui::pill_button(ui, refresh_rect, "Refresh", Some(glyph::REFRESH), true, false, false, &theme).clicked() {
        app.perform(Action::Refresh);
        return;
    }
    let _ = p;

    let epoch = app.active().scroll_epoch;
    let tab_idx = app.active_tab;
    let selected = app.active().selected.clone();
    let cell_w = 190.0;
    let cell_h = 184.0;
    let cols = ((w - 48.0) / cell_w).floor().max(1.0) as usize;
    let rows = (items.len() + cols - 1) / cols;
    let total_h = rows as f32 * cell_h + 16.0;
    let mut open_path: Option<PathBuf> = None;
    let mut select_path: Option<PathBuf> = None;
    let mut context: Option<(Pos2, PathBuf)> = None;
    let body_h = (h - 64.0).max(0.0);

    ScrollArea::vertical()
        .id_salt(("gallery", tab_idx, epoch))
        .max_height(body_h)
        .auto_shrink([false, false])
        .show_viewport(ui, |ui, viewport| {
            ui.set_min_size(Vec2::new(w, total_h));
            let origin = ui.min_rect().min;
            let first_row = (viewport.min.y / cell_h).floor().max(0.0) as usize;
            let last_row = (((viewport.max.y / cell_h).ceil() as usize) + 1).min(rows);
            for row in first_row..last_row {
                for col in 0..cols {
                    let i = row * cols + col;
                    if i >= items.len() {
                        break;
                    }
                    let item = &items[i];
                    let is_selected = selected.contains(&item.path);
                    let cell = Rect::from_min_size(
                        Pos2::new(origin.x + 24.0 + col as f32 * cell_w, origin.y + 8.0 + row as f32 * cell_h),
                        Vec2::new(cell_w - 12.0, cell_h - 8.0),
                    );
                    let id = ui.make_persistent_id(("gallery_cell", tab_idx, i, epoch));
                    let resp = ui.interact(cell, id, Sense::click());
                    if is_selected {
                        ui.painter().rect_filled(cell, 8.0, theme.selected);
                        ui.painter().rect_stroke(cell, 8.0, Stroke::new(1.0, theme.selection_border), egui::StrokeKind::Inside);
                    } else if resp.hovered() {
                        ui.painter().rect_filled(cell, 8.0, theme.hover);
                    }
                    let thumb_area = Rect::from_min_size(
                        Pos2::new(cell.left() + 8.0, cell.top() + 8.0),
                        Vec2::new(cell.width() - 16.0, 126.0),
                    );
                    ui.painter().rect_filled(thumb_area, 6.0, theme.card);
                    let ctx = ui.ctx().clone();
                    let tex = app
                        .thumbs
                        .get_or_request(&ctx, &item.path, 360, 260)
                        .map(|t| (t.id(), t.size()));
                    if let Some((id, size)) = tex {
                        let tw = size[0] as f32;
                        let th = size[1] as f32;
                        let scale = (thumb_area.width() / tw).min(thumb_area.height() / th);
                        let dst = Rect::from_center_size(
                            thumb_area.center(),
                            Vec2::new((tw * scale).max(1.0), (th * scale).max(1.0)),
                        );
                        ui.painter().image(
                            id,
                            dst,
                            Rect::from_min_max(Pos2::new(0.0, 0.0), Pos2::new(1.0, 1.0)),
                            Color32::WHITE,
                        );
                    } else {
                        paint_glyph(ui, thumb_area, glyph::PICTURE, 32.0, theme.text_subtle);
                    }
                    let name_rect = Rect::from_min_size(
                        Pos2::new(cell.left() + 8.0, cell.top() + 140.0),
                        Vec2::new(cell.width() - 16.0, 20.0),
                    );
                    let shown = truncate_text(ui, &item.name, body_font(12.0), name_rect.width());
                    paint_text_center(ui, name_rect, &shown, body_font(12.0), theme.text);
                    let date_rect = Rect::from_min_size(
                        Pos2::new(cell.left() + 8.0, cell.top() + 160.0),
                        Vec2::new(cell.width() - 16.0, 14.0),
                    );
                    paint_text_center(
                        ui,
                        date_rect,
                        &fs::format_relative(item.modified),
                        body_font(10.5),
                        theme.text_subtle,
                    );
                    if resp.clicked() {
                        select_path = Some(item.path.clone());
                        if single {
                            open_path = Some(item.path.clone());
                        }
                    }
                    if resp.double_clicked() {
                        open_path = Some(item.path.clone());
                    }
                    if resp.secondary_clicked() {
                        select_path = Some(item.path.clone());
                        if let Some(pt) = resp.interact_pointer_pos() {
                            context = Some((pt, item.path.clone()));
                        }
                    }
                }
            }
        });

    if let Some(path) = select_path {
        app.select_only(path);
    }
    if let Some(path) = open_path {
        app.open_path(&path);
        return;
    }
    if let Some((pos, _path)) = context {
        app.open_menu(
            pos,
            220.0,
            vec![
                crate::app::MenuItem::new("Open", Action::OpenSelected).icon(glyph::OPEN),
                crate::app::MenuItem::new("Reveal in Explorer", Action::PreviewReveal).icon(glyph::THIS_PC),
                crate::app::MenuItem::new("Copy path", Action::CopyPath).icon(glyph::COPY_PATH).sep(),
            ],
            None,
        );
    }
}
