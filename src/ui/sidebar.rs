use eframe::egui::{self, CursorIcon, PointerButton, Pos2, Rect, Sense, Stroke, Ui, Vec2};

use crate::app::{Action, App, SidebarTarget};
use crate::fs::{self, Location};
use crate::icons::glyph;
use crate::ui::{body_font, draw_shell_icon, glyph as paint_glyph, paint_text_left, truncate_text};

pub fn draw_sidebar(app: &mut App, ui: &mut Ui, w: f32, h: f32) {
    let theme = app.theme.clone();
    let full = Rect::from_min_size(ui.max_rect().min, Vec2::new(w, h));
    ui.painter().rect_filled(full, 0.0, theme.sidebar);
    ui.painter().line_segment(
        [Pos2::new(full.right() - 0.5, full.top()), Pos2::new(full.right() - 0.5, full.bottom())],
        Stroke::new(1.0, theme.separator),
    );

    egui::ScrollArea::vertical()
        .id_salt("sidebar_scroll")
        .auto_shrink([false, false])
        .show(ui, |ui| {
            ui.spacing_mut().item_spacing = Vec2::ZERO;
            ui.set_width(w);
            ui.add_space(6.0);

            let current = app.active().location.clone();
            let home_active = matches!(current, Location::Home);
            if sidebar_row(app, ui, w, glyph::HOME, "Home", home_active, None, true, SidebarTarget::Home, Action::SidebarHome, None) {
                return;
            }
            let gallery_active = matches!(current, Location::Gallery);
            if sidebar_row(app, ui, w, glyph::GALLERY, "Gallery", gallery_active, None, true, SidebarTarget::Gallery, Action::SidebarGallery, None) {
                return;
            }
            let analysis_active = matches!(current, Location::Analysis(_));
            if sidebar_row(app, ui, w, glyph::LIGHTNING, "Disk Analysis", analysis_active, None, true, SidebarTarget::Analysis, Action::SidebarAnalysis, None) {
                return;
            }

            ui.add_space(6.0);
            separator(ui, w, &theme);
            ui.add_space(4.0);

            let quick = app.quick_items();
            for k in quick {
                let active = matches!(&current, Location::Folder(p) if p == &k.path);
                let target = if k.key == "custom" {
                    SidebarTarget::Path(k.path.clone())
                } else {
                    SidebarTarget::Known(k.key.to_string())
                };
                let pin_action = if k.key == "custom" {
                    Action::UnpinFolder(k.path.clone())
                } else {
                    Action::UnpinKnown(k.key.to_string())
                };
                let open_action = if k.key == "custom" {
                    Action::OpenPath(k.path.clone())
                } else {
                    Action::SidebarKnown(k.key.to_string())
                };
                let new_tab_action = Action::OpenInNewTab(k.path.clone());
                if sidebar_row(
                    app,
                    ui,
                    w,
                    k.glyph,
                    &k.name,
                    active,
                    Some(&k.path),
                    false,
                    target,
                    open_action,
                    Some((pin_action, new_tab_action)),
                ) {
                    return;
                }
            }

            ui.add_space(6.0);
            separator(ui, w, &theme);
            ui.add_space(4.0);

            // This PC
            let thispc_active = matches!(current, Location::ThisPc);
            let (rect, _) = ui.allocate_exact_size(Vec2::new(w, 34.0), Sense::hover());
            let row = Rect::from_min_size(Pos2::new(rect.left() + 4.0, rect.top()), Vec2::new(w - 8.0, 34.0));
            let id = ui.make_persistent_id("sidebar_thispc");
            let resp = ui.interact(row, id, Sense::click());
            let hovered = resp.hovered();
            if thispc_active {
                ui.painter().rect_filled(row, 4.0, theme.selected_inactive);
            } else if hovered {
                ui.painter().rect_filled(row, 4.0, theme.hover);
            }
            let chev_rect = Rect::from_min_size(Pos2::new(row.left() + 4.0, row.top() + 5.0), Vec2::new(24.0, 24.0));
            let cid = ui.make_persistent_id("sidebar_thispc_chev");
            let cresp = ui.interact(chev_rect, cid, Sense::click());
            if cresp.hovered() {
                ui.painter().rect_filled(chev_rect, 4.0, theme.hover_strong);
            }
            paint_glyph(ui, chev_rect, if app.config.this_pc_expanded { glyph::CHEVRON_DOWN } else { glyph::CHEVRON_RIGHT }, 9.0, theme.text_muted);
            let icon_rect = Rect::from_min_size(Pos2::new(row.left() + 30.0, row.top() + 9.0), Vec2::new(16.0, 16.0));
            paint_glyph(ui, icon_rect, glyph::THIS_PC, 15.0, theme.accent);
            let label_rect = Rect::from_min_max(Pos2::new(row.left() + 52.0, row.top()), Pos2::new(row.right() - 8.0, row.bottom()));
            paint_text_left(ui, label_rect, "This PC", body_font(12.0), theme.text);
            if cresp.clicked() {
                app.perform(Action::SidebarToggleThisPc);
                return;
            }
            if resp.clicked() {
                app.perform(Action::SidebarThisPc);
                return;
            }
            if resp.secondary_clicked() {
                if let Some(pt) = ui.input(|i| i.pointer.interact_pos()) {
                    app.open_sidebar_context_menu(pt, SidebarTarget::ThisPc);
                }
                return;
            }

            if app.config.this_pc_expanded {
                let drives = app.drives.clone();
                for d in drives {
                    let active = matches!(&current, Location::Folder(p) if p == &d.path);
                    let target = SidebarTarget::Drive(d.path.clone());
                    let open_action = Action::SidebarDrive(d.path.clone());
                    let new_tab_action = Action::OpenInNewTab(d.path.clone());
                    if sidebar_drive_row(app, ui, w, &d, active, target, open_action, new_tab_action) {
                        return;
                    }
                    if app.tree_expanded.contains(&d.path) {
                        app.load_tree_children(&d.path);
                        let children = app.tree_children.get(&d.path).cloned().unwrap_or_default();
                        for child in children {
                            if draw_tree_node(app, ui, w, &child, 0, &current, &theme) {
                                return;
                            }
                        }
                    }
                }
            }
            ui.add_space(12.0);
        });
}

fn drop_hover(app: &mut App, ui: &Ui, row: Rect, path: &std::path::Path) -> bool {
    let over = ui.input(|i| i.pointer.hover_pos()).map(|p| row.contains(p)).unwrap_or(false);
    if over && app.can_drop_into(path) {
        app.drop_target = Some(path.to_path_buf());
        true
    } else {
        false
    }
}

fn separator(ui: &mut Ui, w: f32, theme: &crate::theme::Theme) {
    let (rect, _) = ui.allocate_exact_size(Vec2::new(w, 1.0), Sense::hover());
    ui.painter().line_segment(
        [Pos2::new(rect.left() + 12.0, rect.center().y), Pos2::new(rect.right() - 12.0, rect.center().y)],
        Stroke::new(1.0, theme.separator),
    );
}

#[allow(clippy::too_many_arguments)]
fn sidebar_row(
    app: &mut App,
    ui: &mut Ui,
    w: f32,
    icon: char,
    label: &str,
    active: bool,
    path: Option<&std::path::Path>,
    accent_icon: bool,
    target: SidebarTarget,
    open_action: Action,
    extra: Option<(Action, Action)>,
) -> bool {
    let theme = app.theme.clone();
    let (rect, _) = ui.allocate_exact_size(Vec2::new(w, 34.0), Sense::hover());
    let row = Rect::from_min_size(Pos2::new(rect.left() + 4.0, rect.top()), Vec2::new(w - 8.0, 34.0));
    let id = ui.make_persistent_id(("sidebar", label, rect.top() as i32));
    let resp = ui.interact(row, id, Sense::click());
    let hovered = resp.hovered();
    let drop = path.map(|p| drop_hover(app, ui, row, p)).unwrap_or(false);
    if drop {
        ui.painter().rect_filled(row, 4.0, theme.accent_soft);
        ui.painter().rect_stroke(row, 4.0, Stroke::new(1.0, theme.accent), egui::StrokeKind::Inside);
    } else if active {
        ui.painter().rect_filled(row, 4.0, theme.selected_inactive);
        ui.painter().rect_filled(Rect::from_min_size(Pos2::new(row.left(), row.top() + 8.0), Vec2::new(3.0, 18.0)), 1.5, theme.accent);
    } else if hovered {
        ui.painter().rect_filled(row, 4.0, theme.hover);
    }
    let icon_rect = Rect::from_min_size(Pos2::new(row.left() + 14.0, row.top() + 9.0), Vec2::new(16.0, 16.0));
    if let Some(p) = path {
        draw_shell_icon(app, ui, icon_rect, p, 16, true);
    } else {
        paint_glyph(ui, icon_rect, icon, 15.0, if accent_icon { theme.accent } else { theme.text_muted });
    }
    let pin_w = if extra.is_some() { 28.0 } else { 8.0 };
    let label_rect = Rect::from_min_max(Pos2::new(row.left() + 38.0, row.top()), Pos2::new(row.right() - pin_w, row.bottom()));
    let shown = truncate_text(ui, label, body_font(12.0), label_rect.width());
    paint_text_left(ui, label_rect, &shown, body_font(12.0), theme.text);

    if let Some((pin_action, new_tab_action)) = extra {
        let pin_rect = Rect::from_min_size(Pos2::new(row.right() - 28.0, row.top() + 5.0), Vec2::new(24.0, 24.0));
        let pid = ui.make_persistent_id(("sidebar_pin", label, rect.top() as i32));
        let presp = ui.interact(pin_rect, pid, Sense::click());
        if presp.hovered() {
            ui.painter().rect_filled(pin_rect, 4.0, theme.hover_strong);
        }
        let pin_color = if presp.hovered() { theme.accent } else if active || hovered { theme.text_muted } else { theme.text_subtle };
        paint_glyph(ui, pin_rect, glyph::PIN, 12.0, pin_color);
        if presp.on_hover_text("Unpin from Quick access").clicked() {
            app.perform(pin_action);
            return true;
        }
        if resp.clicked_by(PointerButton::Middle) {
            app.perform(new_tab_action);
            return true;
        }
    }
    if resp.clicked() {
        app.perform(open_action);
        return true;
    }
    if resp.secondary_clicked() {
        if let Some(pt) = ui.input(|i| i.pointer.interact_pos()) {
            app.open_sidebar_context_menu(pt, target);
        }
        return true;
    }
    let _ = resp.on_hover_cursor(CursorIcon::PointingHand);
    false
}

fn sidebar_drive_row(
    app: &mut App,
    ui: &mut Ui,
    w: f32,
    drive: &fs::DriveInfo,
    active: bool,
    target: SidebarTarget,
    open_action: Action,
    new_tab_action: Action,
) -> bool {
    let theme = app.theme.clone();
    let (rect, _) = ui.allocate_exact_size(Vec2::new(w, 34.0), Sense::hover());
    let row = Rect::from_min_size(Pos2::new(rect.left() + 4.0, rect.top()), Vec2::new(w - 8.0, 34.0));
    let id = ui.make_persistent_id(("sidebar_drive", drive.letter, rect.top() as i32));
    let resp = ui.interact(row, id, Sense::click());
    let hovered = resp.hovered();
    let drop = drop_hover(app, ui, row, &drive.path);
    if drop {
        ui.painter().rect_filled(row, 4.0, theme.accent_soft);
        ui.painter().rect_stroke(row, 4.0, Stroke::new(1.0, theme.accent), egui::StrokeKind::Inside);
    } else if active {
        ui.painter().rect_filled(row, 4.0, theme.selected_inactive);
        ui.painter().rect_filled(Rect::from_min_size(Pos2::new(row.left(), row.top() + 8.0), Vec2::new(3.0, 18.0)), 1.5, theme.accent);
    } else if hovered {
        ui.painter().rect_filled(row, 4.0, theme.hover);
    }
    let expanded = app.tree_expanded.contains(&drive.path);
    let chev_rect = Rect::from_min_size(Pos2::new(row.left() + 4.0, row.top() + 5.0), Vec2::new(24.0, 24.0));
    let cid = ui.make_persistent_id(("sidebar_drive_chev", drive.letter, rect.top() as i32));
    let cresp = ui.interact(chev_rect, cid, Sense::click());
    if cresp.hovered() {
        ui.painter().rect_filled(chev_rect, 4.0, theme.hover_strong);
    }
    paint_glyph(ui, chev_rect, if expanded { glyph::CHEVRON_DOWN } else { glyph::CHEVRON_RIGHT }, 9.0, theme.text_muted);
    let icon_rect = Rect::from_min_size(Pos2::new(row.left() + 30.0, row.top() + 9.0), Vec2::new(16.0, 16.0));
    draw_shell_icon(app, ui, icon_rect, &drive.path, 16, true);
    let label_rect = Rect::from_min_max(Pos2::new(row.left() + 54.0, row.top()), Pos2::new(row.right() - 8.0, row.bottom()));
    let name = drive.display_name();
    let shown = truncate_text(ui, &name, body_font(12.0), label_rect.width());
    paint_text_left(ui, label_rect, &shown, body_font(12.0), theme.text);
    if cresp.clicked() {
        app.toggle_tree_node(&drive.path);
        return true;
    }
    if resp.clicked_by(PointerButton::Middle) {
        app.perform(new_tab_action);
        return true;
    }
    if resp.clicked() {
        app.perform(open_action);
        return true;
    }
    if resp.secondary_clicked() {
        if let Some(pt) = ui.input(|i| i.pointer.interact_pos()) {
            app.open_sidebar_context_menu(pt, target);
        }
        return true;
    }
    let _ = resp.on_hover_cursor(CursorIcon::PointingHand);
    false
}

fn draw_tree_node(
    app: &mut App,
    ui: &mut Ui,
    w: f32,
    path: &std::path::Path,
    depth: usize,
    current: &Location,
    theme: &crate::theme::Theme,
) -> bool {
    let has_children = *app
        .tree_has_children
        .entry(path.to_path_buf())
        .or_insert_with(|| fs::has_subdirs(path));
    let expanded = app.tree_expanded.contains(path);
    if expanded {
        app.load_tree_children(path);
    }
    let active = matches!(current, Location::Folder(p) if p == path);
    let (rect, _) = ui.allocate_exact_size(Vec2::new(w, 28.0), Sense::hover());
    let row = Rect::from_min_size(Pos2::new(rect.left() + 4.0, rect.top()), Vec2::new(w - 8.0, 28.0));
    let id = ui.make_persistent_id(("tree_row", path.to_path_buf(), rect.top() as i32));
    let resp = ui.interact(row, id, Sense::click());
    let hovered = resp.hovered();
    let drop = drop_hover(app, ui, row, path);
    if drop {
        ui.painter().rect_filled(row, 4.0, theme.accent_soft);
        ui.painter().rect_stroke(row, 4.0, Stroke::new(1.0, theme.accent), egui::StrokeKind::Inside);
    } else if active {
        ui.painter().rect_filled(row, 4.0, theme.selected_inactive);
        ui.painter().rect_filled(Rect::from_min_size(Pos2::new(row.left(), row.top() + 6.0), Vec2::new(3.0, 16.0)), 1.5, theme.accent);
    } else if hovered {
        ui.painter().rect_filled(row, 4.0, theme.hover);
    }
    let base = 30.0 + depth as f32 * 16.0;
    let chev_rect = Rect::from_min_size(Pos2::new(row.left() + base, row.top() + 2.0), Vec2::new(20.0, 24.0));
    let mut chev_clicked = false;
    if has_children {
        let cid = ui.make_persistent_id(("tree_chev", path.to_path_buf(), rect.top() as i32));
        let cresp = ui.interact(chev_rect, cid, Sense::click());
        if cresp.hovered() {
            ui.painter().rect_filled(chev_rect, 4.0, theme.hover_strong);
        }
        paint_glyph(ui, chev_rect, if expanded { glyph::CHEVRON_DOWN } else { glyph::CHEVRON_RIGHT }, 8.5, theme.text_muted);
        chev_clicked = cresp.clicked();
    }
    let icon_rect = Rect::from_min_size(Pos2::new(row.left() + base + 22.0, row.top() + 6.0), Vec2::new(16.0, 16.0));
    draw_shell_icon(app, ui, icon_rect, path, 16, true);
    let label_rect = Rect::from_min_max(
        Pos2::new(row.left() + base + 44.0, row.top()),
        Pos2::new(row.right() - 6.0, row.bottom()),
    );
    let name = path
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_else(|| fs::display_path(path));
    let shown = truncate_text(ui, &name, body_font(12.0), label_rect.width().max(10.0));
    paint_text_left(ui, label_rect, &shown, body_font(12.0), theme.text);

    if chev_clicked {
        app.toggle_tree_node(path);
        return true;
    }
    if resp.clicked_by(PointerButton::Middle) {
        app.perform(Action::OpenInNewTab(path.to_path_buf()));
        return true;
    }
    if resp.clicked() {
        app.perform(Action::OpenPath(path.to_path_buf()));
        return true;
    }
    if resp.secondary_clicked() {
        if let Some(pt) = ui.input(|i| i.pointer.interact_pos()) {
            app.open_sidebar_context_menu(pt, SidebarTarget::Tree(path.to_path_buf()));
        }
        return true;
    }
    let _ = resp.on_hover_cursor(CursorIcon::PointingHand);
    if expanded {
        let children = app.tree_children.get(path).cloned().unwrap_or_default();
        for child in children {
            if draw_tree_node(app, ui, w, &child, depth + 1, current, theme) {
                return true;
            }
        }
    }
    false
}
