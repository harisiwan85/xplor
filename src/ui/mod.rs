pub mod analysis;
pub mod chrome;
pub mod content;
pub mod overlay;
pub mod preview;
pub mod sidebar;

use eframe::egui::{
    self, Align2, Color32, CursorIcon, FontFamily, FontId, Pos2, Rect, Response, Sense, Stroke,
    Ui, Vec2, ViewportCommand,
};

use crate::app::App;
use crate::icons::glyph;
use crate::theme::Theme;

pub fn body_font(size: f32) -> FontId {
    FontId::new(size, FontFamily::Proportional)
}

pub fn semibold(size: f32) -> FontId {
    FontId::new(size, FontFamily::Name("semibold".into()))
}

pub fn icon_font(size: f32) -> FontId {
    FontId::new(size, FontFamily::Name("icons".into()))
}

pub fn mono_font(size: f32) -> FontId {
    FontId::new(size, FontFamily::Monospace)
}

pub fn glyph(ui: &Ui, rect: Rect, ch: char, size: f32, color: Color32) {
    ui.painter().text(
        rect.center() + Vec2::new(0.0, 0.5),
        Align2::CENTER_CENTER,
        ch.to_string(),
        icon_font(size),
        color,
    );
}

pub fn draw_shell_icon(app: &mut App, ui: &Ui, rect: Rect, path: &std::path::Path, size: u32, is_dir: bool) {
    let ctx = ui.ctx().clone();
    if let Some(tex) = app.icons.get(&ctx, path, size, is_dir) {
        let id = tex.id();
        ui.painter().image(
            id,
            rect,
            Rect::from_min_max(Pos2::new(0.0, 0.0), Pos2::new(1.0, 1.0)),
            Color32::WHITE,
        );
    } else {
        let color = if is_dir { app.theme.accent } else { app.theme.text_muted };
        let ch = if is_dir { glyph::FOLDER } else { glyph::FILE };
        glyph(ui, rect, ch, (rect.width() * 0.85).min(28.0), color);
    }
}

pub fn draw_generic_icon(app: &mut App, ui: &Ui, rect: Rect, is_dir: bool, size: u32) {
    let ctx = ui.ctx().clone();
    if let Some(tex) = app.icons.get_generic(&ctx, is_dir, size) {
        let id = tex.id();
        ui.painter().image(
            id,
            rect,
            Rect::from_min_max(Pos2::new(0.0, 0.0), Pos2::new(1.0, 1.0)),
            Color32::WHITE,
        );
    } else {
        let color = if is_dir { app.theme.accent } else { app.theme.text_muted };
        let ch = if is_dir { glyph::FOLDER } else { glyph::FILE };
        glyph(ui, rect, ch, (rect.width() * 0.85).min(28.0), color);
    }
}

pub fn draw(app: &mut App, ctx: &egui::Context) {
    if app.last_theme_mode != app.theme_mode {
        app.apply_theme();
    }
    handle_resize(ctx);
    handle_menu_outside_click(app, ctx);

    let theme = app.theme.clone();
    egui::CentralPanel::default()
        .frame(egui::Frame::NONE.fill(theme.chrome))
        .show(ctx, |ui| {
            let w = ui.available_width();
            let h = ui.available_height();
            ui.set_min_size(Vec2::new(w, h));
            ui.spacing_mut().item_spacing = Vec2::ZERO;

            chrome::draw_title_bar(app, ui, w);
            chrome::draw_nav_row(app, ui, w);
            chrome::draw_command_bar(app, ui, w);
            chrome::draw_filter_bar(app, ui, w);

            let filter_h = if app.active().filter.is_active() { 34.0 } else { 0.0 };
            let body_h = (h - 40.0 - 44.0 - 44.0 - filter_h - 28.0).max(0.0);
            let max_sidebar = (w - 360.0).max(160.0);
            let sidebar_w = if app.config.sidebar_visible && w >= 760.0 {
                app.config.sidebar_width.clamp(160.0, 420.0).min(max_sidebar)
            } else {
                0.0
            };
            let preview_w = if app.config.preview_pane && w >= 980.0 {
                if w < 1180.0 { 280.0 } else { 320.0 }
            } else {
                0.0
            };
            let content_w = (w - sidebar_w - preview_w).max(0.0);
            let body_top = ui.cursor().top();
            let body_left = ui.cursor().left();
            app.drop_target = None;

            ui.allocate_ui_with_layout(
                Vec2::new(w, body_h),
                egui::Layout::left_to_right(egui::Align::Min),
                |ui| {
                    ui.spacing_mut().item_spacing = Vec2::ZERO;
                    if sidebar_w > 0.0 {
                        ui.allocate_ui_with_layout(
                            Vec2::new(sidebar_w, body_h),
                            egui::Layout::top_down(egui::Align::Min),
                            |ui| {
                                ui.set_min_size(Vec2::new(sidebar_w, body_h));
                                ui.set_max_size(Vec2::new(sidebar_w, body_h));
                                sidebar::draw_sidebar(app, ui, sidebar_w, body_h);
                            },
                        );
                    }
                    ui.allocate_ui_with_layout(
                        Vec2::new(content_w, body_h),
                        egui::Layout::top_down(egui::Align::Min),
                        |ui| {
                            ui.set_min_size(Vec2::new(content_w, body_h));
                            ui.set_max_size(Vec2::new(content_w, body_h));
                            content::draw_content(app, ui, content_w, body_h);
                        },
                    );
                    if preview_w > 0.0 {
                        ui.allocate_ui_with_layout(
                            Vec2::new(preview_w, body_h),
                            egui::Layout::top_down(egui::Align::Min),
                            |ui| {
                                ui.set_min_size(Vec2::new(preview_w, body_h));
                                ui.set_max_size(Vec2::new(preview_w, body_h));
                                preview::draw_preview(app, ui, preview_w, body_h);
                            },
                        );
                    }
                },
            );

            if sidebar_w > 0.0 {
                let handle_rect = Rect::from_min_size(
                    Pos2::new(body_left + sidebar_w - 3.0, body_top),
                    Vec2::new(6.0, body_h),
                );
                let hid = ui.make_persistent_id("sidebar_resize_handle");
                let hresp = ui.interact(handle_rect, hid, Sense::drag());
                let active = hresp.hovered() || hresp.dragged();
                if active {
                    ctx.set_cursor_icon(CursorIcon::ResizeHorizontal);
                }
                if hresp.drag_started() {
                    let px = ctx.input(|i| i.pointer.interact_pos()).map(|p| p.x).unwrap_or(0.0);
                    app.sidebar_resize_start = Some((app.config.sidebar_width, px));
                }
                if hresp.dragged() {
                    if let Some((start_w, start_x)) = app.sidebar_resize_start {
                        if let Some(pt) = ctx.input(|i| i.pointer.interact_pos()) {
                            let new_w = (start_w + (pt.x - start_x)).clamp(160.0, 420.0);
                            app.config.sidebar_width = new_w;
                        }
                    }
                }
                if hresp.drag_stopped() {
                    app.sidebar_resize_start = None;
                    app.save_config();
                }
                let x = body_left + sidebar_w - 0.5;
                ui.painter().line_segment(
                    [Pos2::new(x, body_top), Pos2::new(x, body_top + body_h)],
                    Stroke::new(if active { 2.0 } else { 1.0 }, if active { theme.accent } else { theme.separator }),
                );
            }

            app.finish_drag(ctx);
            chrome::draw_status_bar(app, ui, w);
        });

    overlay::draw_menu(app, ctx);
    overlay::draw_palette(app, ctx);
    overlay::draw_dialog(app, ctx);
    overlay::draw_toast(app, ctx);
    draw_drag_overlay(app, ctx);
}

fn handle_resize(ctx: &egui::Context) {
    let maximized = ctx.input(|i| i.viewport().maximized.unwrap_or(false));
    if maximized {
        return;
    }
    let screen = ctx.screen_rect();
    let Some(p) = ctx.input(|i| i.pointer.hover_pos()) else {
        return;
    };
    let edge = 5.0;
    let left = p.x <= screen.left() + edge;
    let right = p.x >= screen.right() - edge;
    let top = p.y <= screen.top() + edge;
    let bottom = p.y >= screen.bottom() - edge;
    if !(left || right || top || bottom) {
        return;
    }
    let dir = match (left, right, top, bottom) {
        (true, _, true, _) => egui::ResizeDirection::NorthWest,
        (_, true, true, _) => egui::ResizeDirection::NorthEast,
        (true, _, _, true) => egui::ResizeDirection::SouthWest,
        (_, true, _, true) => egui::ResizeDirection::SouthEast,
        (true, _, _, _) => egui::ResizeDirection::West,
        (_, true, _, _) => egui::ResizeDirection::East,
        (_, _, true, _) => egui::ResizeDirection::North,
        (_, _, _, true) => egui::ResizeDirection::South,
        _ => return,
    };
    let cursor = match dir {
        egui::ResizeDirection::North | egui::ResizeDirection::South => CursorIcon::ResizeVertical,
        egui::ResizeDirection::East | egui::ResizeDirection::West => CursorIcon::ResizeHorizontal,
        egui::ResizeDirection::NorthWest | egui::ResizeDirection::SouthEast => CursorIcon::ResizeNwSe,
        egui::ResizeDirection::NorthEast | egui::ResizeDirection::SouthWest => CursorIcon::ResizeNeSw,
    };
    ctx.set_cursor_icon(cursor);
    if ctx.input(|i| i.pointer.primary_pressed()) {
        ctx.send_viewport_cmd(ViewportCommand::BeginResize(dir));
    }
}

fn handle_menu_outside_click(app: &mut App, ctx: &egui::Context) {
    if app.menu.is_none() {
        return;
    }
    let clicked = ctx.input(|i| i.pointer.any_click());
    if !clicked {
        return;
    }
    let Some(pos) = ctx.input(|i| i.pointer.interact_pos()) else {
        return;
    };
    if let Some(rect) = app.menu_rect {
        if !rect.contains(pos) {
            app.close_menu();
        }
    }
}

fn draw_drag_overlay(app: &App, ctx: &egui::Context) {
    let painter = ctx.layer_painter(egui::LayerId::new(egui::Order::Foreground, egui::Id::new("drag_overlay")));
    if app.drag_hover {
        let screen = ctx.screen_rect();
        painter.rect_filled(screen, 0.0, crate::theme::with_alpha(app.theme.accent, 28));
        painter.rect_stroke(screen.shrink(6.0), 10.0, Stroke::new(2.0, app.theme.accent), egui::StrokeKind::Inside);
        let text = if app.drop_target.is_some() || app.current_folder().is_some() {
            "Drop to copy into this folder  ·  Hold Shift to move"
        } else {
            "Open a folder to drop items into"
        };
        let galley = painter.layout_no_wrap(text.to_string(), semibold(18.0), app.theme.accent);
        let rect = Rect::from_center_size(screen.center(), galley.size() + Vec2::new(36.0, 22.0));
        painter.rect_filled(rect, 10.0, app.theme.menu_bg);
        painter.rect_stroke(rect, 10.0, Stroke::new(1.0, app.theme.border), egui::StrokeKind::Inside);
        painter.galley(rect.center() - galley.size() / 2.0, galley, app.theme.accent);
        return;
    }
    if !app.drag_active {
        return;
    }
    let Some(pos) = ctx.input(|i| i.pointer.hover_pos()) else {
        return;
    };
    let n = app.drag_paths.len();
    let mods = ctx.input(|i| i.modifiers);
    let verb = if mods.shift {
        "Move"
    } else if mods.ctrl {
        "Copy"
    } else {
        "Drag"
    };
    let mut text = format!("{} {} item{}", verb, n, if n == 1 { "" } else { "s" });
    if let Some(target) = &app.drop_target {
        let name = target
            .file_name()
            .map(|x| x.to_string_lossy().into_owned())
            .unwrap_or_else(|| crate::fs::display_path(target));
        text.push_str(&format!("  →  {}", name));
    }
    let galley = painter.layout_no_wrap(text, semibold(13.0), app.theme.text);
    let rect = Rect::from_min_size(pos + Vec2::new(14.0, 16.0), galley.size() + Vec2::new(20.0, 12.0));
    painter.rect_filled(rect, 6.0, app.theme.menu_bg);
    painter.rect_stroke(rect, 6.0, Stroke::new(1.0, app.theme.border), egui::StrokeKind::Inside);
    painter.galley(rect.min + Vec2::new(10.0, 6.0), galley, app.theme.text);
}

pub fn toolbar_button(
    ui: &mut Ui,
    rect: Rect,
    icon: char,
    label: &str,
    enabled: bool,
    active: bool,
    accent_icon: bool,
    show_chevron: bool,
    theme: &Theme,
) -> Response {
    let id = ui.make_persistent_id(("toolbar", label, rect.left() as i32, rect.top() as i32));
    let resp = ui.interact(rect, id, Sense::click());
    let hovered = enabled && resp.hovered();
    if active {
        ui.painter().rect_filled(rect, 4.0, theme.accent_soft);
    } else if hovered {
        ui.painter().rect_filled(rect, 4.0, theme.hover);
    }
    let fg = if !enabled {
        theme.text_disabled
    } else if active {
        theme.accent
    } else {
        theme.text
    };
    let icon_color = if !enabled {
        theme.text_disabled
    } else if accent_icon {
        theme.accent
    } else {
        fg
    };
    let mut x = rect.left() + 8.0;
    glyph(ui, Rect::from_min_size(Pos2::new(x, rect.top()), Vec2::new(16.0, rect.height())), icon, 16.0, icon_color);
    x += 20.0;
    if !label.is_empty() {
        let galley = ui.painter().layout_no_wrap(label.to_string(), body_font(12.5), fg);
        let text_pos = Pos2::new(x, rect.center().y - galley.size().y / 2.0);
        ui.painter().galley(text_pos, galley.clone(), fg);
        x += galley.size().x + 4.0;
    }
    if show_chevron {
        glyph(ui, Rect::from_min_size(Pos2::new(x, rect.top()), Vec2::new(12.0, rect.height())), glyph::CHEVRON_DOWN, 10.0, if enabled { theme.text_muted } else { theme.text_disabled });
    }
    if enabled {
        resp.on_hover_cursor(CursorIcon::PointingHand)
    } else {
        resp
    }
}

pub fn icon_button(
    ui: &mut Ui,
    rect: Rect,
    icon: char,
    enabled: bool,
    active: bool,
    theme: &Theme,
) -> Response {
    let id = ui.make_persistent_id(("iconbtn", icon, rect.left() as i32, rect.top() as i32));
    let resp = ui.interact(rect, id, Sense::click());
    let hovered = enabled && resp.hovered();
    if active {
        ui.painter().rect_filled(rect, 4.0, theme.accent_soft);
    } else if hovered {
        ui.painter().rect_filled(rect, 4.0, theme.hover);
    }
    let fg = if !enabled {
        theme.text_disabled
    } else if active {
        theme.accent
    } else {
        theme.text
    };
    glyph(ui, rect, icon, 16.0, fg);
    if enabled {
        resp.on_hover_cursor(CursorIcon::PointingHand)
    } else {
        resp
    }
}

pub fn pill_button(
    ui: &mut Ui,
    rect: Rect,
    label: &str,
    icon: Option<char>,
    enabled: bool,
    primary: bool,
    danger: bool,
    theme: &Theme,
) -> Response {
    let id = ui.make_persistent_id(("pill", label, rect.left() as i32, rect.top() as i32));
    let resp = ui.interact(rect, id, Sense::click());
    let hovered = enabled && resp.hovered();
    let (bg, fg) = if primary {
        let bg = if !enabled {
            crate::theme::with_alpha(theme.accent, 90)
        } else if hovered {
            theme.accent_hover
        } else {
            theme.accent
        };
        (bg, theme.accent_text)
    } else if danger {
        (if hovered { theme.danger_hover } else { theme.danger }, theme.danger_text)
    } else {
        (if hovered { theme.hover_strong } else { theme.hover }, if enabled { theme.text } else { theme.text_disabled })
    };
    ui.painter().rect_filled(rect, 4.0, bg);
    if !primary && !danger {
        ui.painter().rect_stroke(rect, 4.0, Stroke::new(1.0, theme.border), egui::StrokeKind::Inside);
    }
    let mut x = rect.left() + 14.0;
    if let Some(ic) = icon {
        glyph(ui, Rect::from_min_size(Pos2::new(x, rect.top()), Vec2::new(16.0, rect.height())), ic, 12.0, fg);
        x += 22.0;
    }
    let galley = ui.painter().layout_no_wrap(label.to_string(), body_font(13.0), fg);
    ui.painter().galley(Pos2::new(x, rect.center().y - galley.size().y / 2.0), galley, fg);
    if enabled {
        resp.on_hover_cursor(CursorIcon::PointingHand)
    } else {
        resp
    }
}

pub fn draw_usage_bar(ui: &Ui, rect: Rect, fraction: f32, theme: &Theme) {
    let r = rect.height() / 2.0;
    ui.painter().rect_filled(rect, r, theme.drive_bar_bg);
    let f = fraction.clamp(0.0, 1.0);
    if f > 0.0 {
        let fill = if f > 0.9 { theme.drive_bar_low } else { theme.drive_bar_fill };
        let w = (rect.width() * f).max(rect.height());
        ui.painter().rect_filled(Rect::from_min_size(rect.min, Vec2::new(w, rect.height())), r, fill);
    }
}

pub fn truncate_text(ui: &Ui, text: &str, font: FontId, max_width: f32) -> String {
    if ui.painter().layout_no_wrap(text.to_string(), font.clone(), Color32::WHITE).size().x <= max_width {
        return text.to_string();
    }
    let mut lo = 0usize;
    let mut hi = text.chars().count();
    while lo < hi {
        let mid = (lo + hi + 1) / 2;
        let candidate: String = text.chars().take(mid).collect::<String>() + "…";
        let w = ui.painter().layout_no_wrap(candidate, font.clone(), Color32::WHITE).size().x;
        if w <= max_width {
            lo = mid;
        } else {
            hi = mid - 1;
        }
    }
    text.chars().take(lo).collect::<String>() + "…"
}

pub fn paint_text_center(ui: &Ui, rect: Rect, text: &str, font: FontId, color: Color32) {
    let galley = ui.painter().layout_no_wrap(text.to_string(), font, color);
    let pos = Pos2::new(rect.center().x - galley.size().x / 2.0, rect.center().y - galley.size().y / 2.0);
    ui.painter().galley(pos, galley, color);
}

pub fn paint_text_right(ui: &Ui, rect: Rect, text: &str, font: FontId, color: Color32) {
    let galley = ui.painter().layout_no_wrap(text.to_string(), font, color);
    let pos = Pos2::new(rect.right() - galley.size().x, rect.center().y - galley.size().y / 2.0);
    ui.painter().galley(pos, galley, color);
}

pub fn paint_text_left(ui: &Ui, rect: Rect, text: &str, font: FontId, color: Color32) {
    let galley = ui.painter().layout_no_wrap(text.to_string(), font, color);
    let pos = Pos2::new(rect.left(), rect.center().y - galley.size().y / 2.0);
    ui.painter().galley(pos, galley, color);
}


