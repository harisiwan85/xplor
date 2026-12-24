use eframe::egui::{
    self, Align, Align2, Color32, CursorIcon, Key, Layout, Pos2, Rect, RichText, ScrollArea, Sense, Stroke,
    TextEdit, Ui, Vec2,
};

use crate::app::{Action, App, Dialog, Focus};
use crate::fs::{self, Column};
use crate::icons::glyph;
use crate::theme::Theme;
use crate::ui::{
    body_font, draw_shell_icon, glyph as paint_glyph, icon_button, mono_font, paint_text_center,
    paint_text_left, paint_text_right, pill_button, semibold, truncate_text,
};

fn select_all_text(ctx: &egui::Context, id: egui::Id, text: &str) {
    let chars = text.chars().count();
    let mut state = egui::text_edit::TextEditState::load(ctx, id).unwrap_or_default();
    state.cursor.set_char_range(Some(egui::text::CCursorRange::two(
        egui::text::CCursor::new(0),
        egui::text::CCursor::new(chars),
    )));
    state.store(ctx, id);
}

fn panel_shadow(theme: &Theme, y: i8, blur: u8) -> egui::Shadow {
    egui::Shadow {
        offset: [0, y],
        blur,
        spread: 0,
        color: theme.shadow,
    }
}

fn dim_screen(ctx: &egui::Context, theme: &Theme) {
    let screen = ctx.screen_rect();
    egui::Area::new(egui::Id::new("xplor_dim_block"))
        .order(egui::Order::Middle)
        .fixed_pos(screen.min)
        .show(ctx, |ui| {
            let (rect, _) = ui.allocate_exact_size(screen.size(), Sense::click_and_drag());
            ui.painter().rect_filled(rect, 0.0, theme.overlay_dim);
        });
}

// ---------------------------------------------------------------------------
// Menus
// ---------------------------------------------------------------------------

pub fn draw_menu(app: &mut App, ctx: &egui::Context) {
    if app.menu.is_none() {
        app.menu_rect = None;
        return;
    }
    if ctx.input(|i| i.key_pressed(Key::Escape)) {
        app.close_menu();
        return;
    }
    let Some(menu) = app.menu.clone() else {
        return;
    };
    let theme = app.theme.clone();
    let screen = ctx.screen_rect();
    egui::Area::new(egui::Id::new("xplor_menu_block"))
        .order(egui::Order::Middle)
        .fixed_pos(screen.min)
        .show(ctx, |ui| {
            let _ = ui.allocate_exact_size(screen.size(), Sense::click_and_drag());
        });
    let height = menu.height();
    let pos = Pos2::new(
        menu.pos.x.min(screen.right() - menu.width - 8.0).max(screen.left() + 8.0),
        menu.pos.y.min(screen.bottom() - height - 8.0).max(screen.top() + 8.0),
    );
    let mut clicked: Option<Action> = None;
    let inner = egui::Area::new(egui::Id::new("xplor_menu"))
        .order(egui::Order::Foreground)
        .fixed_pos(pos)
        .show(ctx, |ui| {
            egui::Frame::NONE
                .fill(theme.menu_bg)
                .stroke(Stroke::new(1.0, theme.menu_border))
                .corner_radius(8)
                .shadow(panel_shadow(&theme, 6, 24))
                .inner_margin(egui::Margin::same(4))
                .show(ui, |ui| {
                    ui.set_width(menu.width - 8.0);
                    ui.spacing_mut().item_spacing = Vec2::ZERO;
                    if let Some(title) = &menu.title {
                        let (r, _) = ui.allocate_exact_size(Vec2::new(menu.width - 8.0, 28.0), Sense::hover());
                        let shown = truncate_text(ui, title, semibold(11.5), r.width() - 16.0);
                        paint_text_left(
                            ui,
                            Rect::from_min_size(Pos2::new(r.left() + 10.0, r.top()), Vec2::new(r.width() - 16.0, 28.0)),
                            &shown,
                            semibold(11.5),
                            theme.text_subtle,
                        );
                    }
                    for item in &menu.items {
                        if item.sep_before {
                            let (r, _) = ui.allocate_exact_size(Vec2::new(menu.width - 8.0, 9.0), Sense::hover());
                            ui.painter().line_segment(
                                [Pos2::new(r.left() + 8.0, r.center().y), Pos2::new(r.right() - 8.0, r.center().y)],
                                Stroke::new(1.0, theme.separator),
                            );
                        }
                        let (r, resp) = ui.allocate_exact_size(Vec2::new(menu.width - 8.0, 32.0), Sense::click());
                        let hovered = item.enabled && resp.hovered();
                        if hovered {
                            ui.painter().rect_filled(r, 4.0, theme.menu_hover);
                        }
                        let fg = if !item.enabled {
                            theme.text_disabled
                        } else if item.danger {
                            theme.danger
                        } else {
                            theme.text
                        };
                        let icon_x = r.left() + 10.0;
                        if item.checked {
                            paint_glyph(
                                ui,
                                Rect::from_min_size(Pos2::new(icon_x, r.top()), Vec2::new(16.0, 32.0)),
                                glyph::CHECK,
                                12.0,
                                if item.enabled { theme.accent } else { theme.text_disabled },
                            );
                        } else if let Some(ic) = item.icon {
                            paint_glyph(
                                ui,
                                Rect::from_min_size(Pos2::new(icon_x, r.top()), Vec2::new(16.0, 32.0)),
                                ic,
                                14.0,
                                fg,
                            );
                        }
                        let label_rect = Rect::from_min_size(Pos2::new(r.left() + 36.0, r.top()), Vec2::new((r.width() - 36.0 - 70.0).max(40.0), 32.0));
                        let shown = truncate_text(ui, &item.label, body_font(12.5), label_rect.width());
                        paint_text_left(ui, label_rect, &shown, body_font(12.5), fg);
                        if let Some(sc) = &item.shortcut {
                            let sr = Rect::from_min_size(Pos2::new(r.right() - 78.0, r.top()), Vec2::new(68.0, 32.0));
                            paint_text_right(
                                ui,
                                sr,
                                sc,
                                body_font(11.5),
                                if item.enabled { theme.text_subtle } else { theme.text_disabled },
                            );
                        }
                        let resp = if item.enabled { resp.on_hover_cursor(CursorIcon::PointingHand) } else { resp };
                        if resp.clicked() && item.enabled {
                            clicked = Some(item.action.clone());
                        }
                    }
                });
        });
    app.menu_rect = Some(inner.response.rect.expand(2.0));
    if let Some(action) = clicked {
        app.close_menu();
        app.perform(action);
    }
}

// ---------------------------------------------------------------------------
// Command palette
// ---------------------------------------------------------------------------

pub fn draw_palette(app: &mut App, ctx: &egui::Context) {
    if app.palette.is_none() {
        app.palette_rect = None;
        return;
    }
    let Some(mut palette) = app.palette.take() else {
        return;
    };
    let theme = app.theme.clone();
    let screen = ctx.screen_rect();
    let width = 640.0_f32.min(screen.width() - 40.0);
    let max_h = 480.0_f32.min(screen.height() - 120.0);
    let pos = Pos2::new(
        screen.center().x - width / 2.0,
        (screen.top() + 88.0).min(screen.bottom() - max_h - 20.0),
    );
    dim_screen(ctx, &theme);

    let mut pick: Option<usize> = None;
    let mut close = false;
    let mut scroll_to_sel = false;
    let mut query_changed = false;

    let inner = egui::Area::new(egui::Id::new("xplor_palette"))
        .order(egui::Order::Foreground)
        .fixed_pos(pos)
        .show(ctx, |ui| {
            egui::Frame::NONE
                .fill(theme.menu_bg)
                .stroke(Stroke::new(1.0, theme.menu_border))
                .corner_radius(10)
                .shadow(panel_shadow(&theme, 10, 32))
                .inner_margin(egui::Margin::same(0))
                .show(ui, |ui| {
                    ui.set_width(width);
                    ui.spacing_mut().item_spacing = Vec2::ZERO;

                    let (search_rect, _) = ui.allocate_exact_size(Vec2::new(width, 54.0), Sense::hover());
                    paint_glyph(
                        ui,
                        Rect::from_min_size(Pos2::new(search_rect.left() + 16.0, search_rect.top()), Vec2::new(20.0, 54.0)),
                        glyph::SEARCH,
                        18.0,
                        theme.text_muted,
                    );
                    let input_rect = Rect::from_min_max(
                        Pos2::new(search_rect.left() + 46.0, search_rect.top() + 10.0),
                        Pos2::new(search_rect.right() - 16.0, search_rect.bottom() - 10.0),
                    );
                    let id = egui::Id::new("xplor_palette_input");
                    let resp = ui.put(
                        input_rect,
                        TextEdit::singleline(&mut palette.query)
                            .id(id)
                            .frame(false)
                            .font(body_font(16.0))
                            .text_color(theme.text)
                            .hint_text(RichText::new("Type a command or search files…").color(theme.text_subtle))
                            .margin(egui::Margin::symmetric(0, 6)),
                    );
                    if palette.focus {
                        resp.request_focus();
                        palette.focus = false;
                    }
                    if resp.changed() {
                        query_changed = true;
                    }
                    ui.painter().line_segment(
                        [
                            Pos2::new(search_rect.left(), search_rect.bottom() - 0.5),
                            Pos2::new(search_rect.right(), search_rect.bottom() - 0.5),
                        ],
                        Stroke::new(1.0, theme.separator),
                    );

                    if ui.input(|i| i.key_pressed(Key::ArrowDown)) && !palette.filtered.is_empty() {
                        palette.sel = (palette.sel + 1) % palette.filtered.len();
                        scroll_to_sel = true;
                    }
                    if ui.input(|i| i.key_pressed(Key::ArrowUp)) && !palette.filtered.is_empty() {
                        palette.sel = if palette.sel == 0 { palette.filtered.len() - 1 } else { palette.sel - 1 };
                        scroll_to_sel = true;
                    }
                    if ui.input(|i| i.key_pressed(Key::Escape)) {
                        close = true;
                    }
                    if ui.input(|i| i.key_pressed(Key::Enter)) && !palette.filtered.is_empty() {
                        pick = Some(palette.sel);
                    }

                    let list_h = (max_h - 54.0 - 32.0).max(120.0);
                    ScrollArea::vertical()
                        .id_salt("xplor_palette_list")
                        .max_height(list_h)
                        .auto_shrink([false, false])
                        .show(ui, |ui| {
                            ui.set_width(width);
                            if palette.filtered.is_empty() {
                                let (r, _) = ui.allocate_exact_size(Vec2::new(width, 84.0), Sense::hover());
                                paint_text_center(ui, r, "No matching commands or files", body_font(13.0), theme.text_subtle);
                            }
                            for (row, &item_idx) in palette.filtered.iter().enumerate() {
                                let item = &palette.items[item_idx];
                                let (r, resp) = ui.allocate_exact_size(Vec2::new(width, 46.0), Sense::click());
                                let selected = row == palette.sel;
                                if selected {
                                    ui.painter().rect_filled(r.shrink2(Vec2::new(6.0, 2.0)), 6.0, theme.accent_soft);
                                } else if resp.hovered() {
                                    ui.painter().rect_filled(r.shrink2(Vec2::new(6.0, 2.0)), 6.0, theme.menu_hover);
                                }
                                if resp.hovered() && palette.sel != row {
                                    palette.sel = row;
                                }
                                let icon_rect = Rect::from_min_size(Pos2::new(r.left() + 16.0, r.top() + 13.0), Vec2::new(20.0, 20.0));
                                paint_glyph(
                                    ui,
                                    icon_rect,
                                    item.icon,
                                    16.0,
                                    if selected { theme.accent } else { theme.text_muted },
                                );
                                let title_rect = Rect::from_min_size(Pos2::new(r.left() + 48.0, r.top() + 5.0), Vec2::new((r.width() - 48.0 - 110.0).max(80.0), 20.0));
                                let shown = truncate_text(ui, &item.title, semibold(13.5), title_rect.width());
                                paint_text_left(ui, title_rect, &shown, semibold(13.5), theme.text);
                                let sub_rect = Rect::from_min_size(Pos2::new(r.left() + 48.0, r.top() + 23.0), Vec2::new((r.width() - 48.0 - 110.0).max(80.0), 18.0));
                                let shown = truncate_text(ui, &item.subtitle, body_font(11.5), sub_rect.width());
                                paint_text_left(ui, sub_rect, &shown, body_font(11.5), theme.text_subtle);
                                if !item.shortcut.is_empty() {
                                    let sr = Rect::from_min_size(Pos2::new(r.right() - 100.0, r.top()), Vec2::new(86.0, 46.0));
                                    paint_text_right(ui, sr, &item.shortcut, body_font(11.5), theme.text_subtle);
                                }
                                if scroll_to_sel && selected {
                                    ui.scroll_to_rect(r, Some(Align::Center));
                                }
                                if resp.on_hover_cursor(CursorIcon::PointingHand).clicked() {
                                    pick = Some(row);
                                }
                            }
                        });

                    let (footer, _) = ui.allocate_exact_size(Vec2::new(width, 32.0), Sense::hover());
                    ui.painter().line_segment(
                        [Pos2::new(footer.left(), footer.top() + 0.5), Pos2::new(footer.right(), footer.top() + 0.5)],
                        Stroke::new(1.0, theme.separator),
                    );
                    paint_text_left(
                        ui,
                        Rect::from_min_size(Pos2::new(footer.left() + 16.0, footer.top()), Vec2::new(footer.width() - 130.0, 32.0)),
                        "↑↓ Navigate    Enter Open    Esc Close",
                        body_font(11.0),
                        theme.text_subtle,
                    );
                    let count = format!("{} result{}", palette.filtered.len(), if palette.filtered.len() == 1 { "" } else { "s" });
                    paint_text_right(
                        ui,
                        Rect::from_min_size(Pos2::new(footer.right() - 120.0, footer.top()), Vec2::new(104.0, 32.0)),
                        &count,
                        body_font(11.0),
                        theme.text_subtle,
                    );
                });
        });
    app.palette_rect = Some(inner.response.rect);

    if query_changed {
        palette.filtered = App::filter_palette(&palette.items, &palette.query);
        palette.sel = 0;
    }
    if let Some(row) = pick {
        let action = palette
            .filtered
            .get(row)
            .and_then(|&i| palette.items.get(i))
            .map(|it| it.action.clone());
        app.palette = None;
        app.focus = Focus::Content;
        if let Some(a) = action {
            app.perform(a);
        }
    } else if close {
        app.palette = None;
        app.focus = Focus::Content;
    } else {
        app.palette = Some(palette);
    }
}

// ---------------------------------------------------------------------------
// Dialogs
// ---------------------------------------------------------------------------

fn dialog_button(ui: &mut Ui, label: &str, primary: bool, danger: bool, theme: &Theme) -> bool {
    let galley = ui.painter().layout_no_wrap(label.to_string(), body_font(13.0), Color32::WHITE);
    let w = (galley.size().x + 30.0).max(86.0);
    let (rect, _) = ui.allocate_exact_size(Vec2::new(w, 32.0), Sense::hover());
    pill_button(ui, rect, label, None, true, primary, danger, theme).clicked()
}

fn key_badge(ui: &mut Ui, keys: &str, theme: &Theme) {
    let galley = ui.painter().layout_no_wrap(keys.to_string(), mono_font(11.0), theme.text);
    let w = galley.size().x + 16.0;
    let (rect, _) = ui.allocate_exact_size(Vec2::new(w, 22.0), Sense::hover());
    ui.painter().rect_filled(rect, 4.0, theme.field);
    ui.painter().rect_stroke(rect, 4.0, Stroke::new(1.0, theme.border), egui::StrokeKind::Inside);
    paint_text_center(ui, rect, keys, mono_font(11.0), theme.text);
}

fn info_row(ui: &mut Ui, label: &str, value: &str, theme: &Theme) {
    ui.horizontal(|ui| {
        ui.allocate_ui_with_layout(Vec2::new(96.0, 20.0), Layout::left_to_right(Align::Center), |ui| {
            ui.label(RichText::new(label).font(body_font(12.5)).color(theme.text_muted));
        });
        ui.add(egui::Label::new(RichText::new(value).font(body_font(12.5)).color(theme.text)).wrap());
    });
}

fn parse_hex(s: &str) -> Option<[u8; 3]> {
    let s = s.trim().trim_start_matches('#');
    if s.len() != 6 {
        return None;
    }
    let r = u8::from_str_radix(&s[0..2], 16).ok()?;
    let g = u8::from_str_radix(&s[2..4], 16).ok()?;
    let b = u8::from_str_radix(&s[4..6], 16).ok()?;
    Some([r, g, b])
}

fn checkbox_row(ui: &mut Ui, label: &str, checked: bool, enabled: bool, theme: &Theme) -> bool {
    let (rect, resp) = ui.allocate_exact_size(Vec2::new(ui.available_width(), 32.0), Sense::click());
    let hovered = enabled && resp.hovered();
    if hovered {
        ui.painter().rect_filled(rect, 4.0, theme.hover);
    }
    let box_rect = Rect::from_min_size(Pos2::new(rect.left() + 4.0, rect.top() + 7.0), Vec2::new(18.0, 18.0));
    if checked {
        ui.painter().rect_filled(box_rect, 4.0, if enabled { theme.accent } else { theme.text_disabled });
        paint_glyph(ui, box_rect, glyph::CHECK, 11.0, theme.accent_text);
    } else {
        ui.painter().rect_filled(box_rect, 4.0, theme.field);
        ui.painter().rect_stroke(box_rect, 4.0, Stroke::new(1.0, if enabled { theme.border_strong } else { theme.border }), egui::StrokeKind::Inside);
    }
    let label_rect = Rect::from_min_size(Pos2::new(rect.left() + 32.0, rect.top()), Vec2::new(rect.width() - 36.0, 32.0));
    paint_text_left(
        ui,
        label_rect,
        label,
        body_font(13.0),
        if enabled { theme.text } else { theme.text_disabled },
    );
    enabled && resp.on_hover_cursor(CursorIcon::PointingHand).clicked()
}

fn color_swatch(ui: &mut Ui, rgb: [u8; 3], selected: bool, theme: &Theme) -> bool {
    let (rect, resp) = ui.allocate_exact_size(Vec2::new(30.0, 30.0), Sense::click());
    let c = Color32::from_rgb(rgb[0], rgb[1], rgb[2]);
    ui.painter().rect_filled(rect.shrink(2.0), 6.0, c);
    if selected {
        ui.painter().rect_stroke(rect.shrink(0.5), 7.0, Stroke::new(2.0, theme.text), egui::StrokeKind::Inside);
    } else if resp.hovered() {
        ui.painter().rect_stroke(rect.shrink(0.5), 7.0, Stroke::new(1.0, theme.border_strong), egui::StrokeKind::Inside);
    }
    resp.on_hover_cursor(CursorIcon::PointingHand).clicked()
}

fn rgb_sliders(ui: &mut Ui, rgb: &mut [u8; 3], theme: &Theme) -> bool {
    let mut changed = false;
    for (label, idx) in [("R", 0usize), ("G", 1usize), ("B", 2usize)] {
        ui.horizontal(|ui| {
            ui.allocate_ui_with_layout(Vec2::new(18.0, 22.0), Layout::left_to_right(Align::Center), |ui| {
                ui.label(RichText::new(label).font(body_font(11.5)).color(theme.text_muted));
            });
            let mut v = rgb[idx];
            let resp = ui.add(
                egui::Slider::new(&mut v, 0..=255)
                    .show_value(true)
                    .trailing_fill(true),
            );
            if resp.changed() {
                rgb[idx] = v;
                changed = true;
            }
        });
    }
    changed
}

pub fn draw_dialog(app: &mut App, ctx: &egui::Context) {
    if app.dialog.is_none() {
        app.dialog_rect = None;
        return;
    }
    let Some(mut dialog) = app.dialog.take() else {
        return;
    };
    let theme = app.theme.clone();
    let screen = ctx.screen_rect();
    dim_screen(ctx, &theme);
    let first_frame = app.dialog_rect.is_none();

    let (width, height): (f32, f32) = match &dialog {
        Dialog::ConfirmDelete { .. } => (480.0, 250.0),
        Dialog::Properties { .. } => (560.0, 600.0),
        Dialog::BatchRename { .. } => (660.0, 560.0),
        Dialog::Shortcuts => (680.0, 660.0),
        Dialog::About => (520.0, 470.0),
        Dialog::Settings => (640.0, 680.0),
        Dialog::Columns => (520.0, 540.0),
        Dialog::QuickLook { .. } => (900.0, 680.0),
    };
    let width = width.min(screen.width() - 32.0);
    let height = height.min(screen.height() - 32.0);
    let pos = Pos2::new(screen.center().x - width / 2.0, screen.center().y - height / 2.0);

    let mut button: Option<usize> = None;
    let mut close = false;
    let mut copy_hash = false;
    let mut new_pattern: Option<String> = None;
    let esc = ctx.input(|i| i.key_pressed(Key::Escape));
    let enter = ctx.input(|i| i.key_pressed(Key::Enter));

    let inner = egui::Area::new(egui::Id::new("xplor_dialog"))
        .order(egui::Order::Foreground)
        .fixed_pos(pos)
        .show(ctx, |ui| {
            egui::Frame::NONE
                .fill(theme.menu_bg)
                .stroke(Stroke::new(1.0, theme.menu_border))
                .corner_radius(10)
                .shadow(panel_shadow(&theme, 12, 36))
                .inner_margin(egui::Margin::same(20))
                .show(ui, |ui| {
                    ui.set_width(width - 40.0);
                    ui.set_min_height(height - 40.0);
                    ui.set_max_height(height - 40.0);
                    ui.spacing_mut().item_spacing = Vec2::new(8.0, 8.0);

                    let close_rect = Rect::from_min_size(
                        Pos2::new(ui.max_rect().right() - 28.0, ui.max_rect().top() - 6.0),
                        Vec2::new(28.0, 28.0),
                    );
                    if icon_button(ui, close_rect, glyph::CLOSE, true, false, &theme).clicked() {
                        close = true;
                    }

                    match &mut dialog {
                        Dialog::ConfirmDelete { paths, permanent } => {
                            let n = paths.len();
                            let name = paths
                                .first()
                                .and_then(|p| p.file_name())
                                .map(|x| x.to_string_lossy().into_owned())
                                .unwrap_or_default();
                            ui.horizontal(|ui| {
                                let (ir, _) = ui.allocate_exact_size(Vec2::new(40.0, 40.0), Sense::hover());
                                paint_glyph(ui, ir, glyph::WARNING, 28.0, theme.danger);
                                ui.add_space(4.0);
                                ui.vertical(|ui| {
                                    let title = if n == 1 {
                                        format!("Delete '{}'?", name)
                                    } else {
                                        format!("Delete {} items?", n)
                                    };
                                    ui.label(RichText::new(title).font(semibold(18.0)).color(theme.text));
                                    ui.label(
                                        RichText::new(if *permanent {
                                            "This permanently deletes the selected items. This can't be undone."
                                        } else {
                                            "The selected items will be moved to the Recycle Bin."
                                        })
                                        .font(body_font(13.0))
                                        .color(theme.text_muted),
                                    );
                                });
                            });
                            ui.add_space(6.0);
                            if n > 1 {
                                let names: Vec<String> = paths
                                    .iter()
                                    .take(4)
                                    .map(|p| p.file_name().map(|x| x.to_string_lossy().into_owned()).unwrap_or_default())
                                    .collect();
                                let mut text = names.join("\n");
                                if n > 4 {
                                    text.push_str(&format!("\n… and {} more", n - 4));
                                }
                                ui.label(RichText::new(text).font(body_font(12.5)).color(theme.text_subtle));
                            }
                            ui.with_layout(Layout::bottom_up(Align::Max), |ui| {
                                ui.horizontal(|ui| {
                                    if dialog_button(ui, "Cancel", false, false, &theme) {
                                        button = Some(0);
                                    }
                                    if dialog_button(ui, if *permanent { "Delete permanently" } else { "Delete" }, true, true, &theme) {
                                        button = Some(1);
                                    }
                                });
                            });
                        }
                        Dialog::Properties {
                            path,
                            entry,
                            count,
                            total_size,
                            hash,
                            hash_pending,
                            hash_error,
                            tab,
                        } => {
                            let name = path
                                .file_name()
                                .map(|x| x.to_string_lossy().into_owned())
                                .unwrap_or_else(|| fs::display_path(path));
                            let is_dir = entry.as_ref().map(|e| e.is_dir).unwrap_or(false);
                            ui.horizontal(|ui| {
                                let (ir, _) = ui.allocate_exact_size(Vec2::new(44.0, 44.0), Sense::hover());
                                draw_shell_icon(app, ui, ir, path, 40, is_dir);
                                ui.add_space(4.0);
                                ui.vertical(|ui| {
                                    ui.label(RichText::new(&name).font(semibold(17.0)).color(theme.text));
                                    let sub = if *count > 1 {
                                        format!("{} items selected", count)
                                    } else {
                                        entry.as_ref().map(|e| e.type_name.clone()).unwrap_or_default()
                                    };
                                    ui.label(RichText::new(sub).font(body_font(12.5)).color(theme.text_muted));
                                });
                            });
                            ui.add_space(2.0);
                            let tabs = ["General", "Details", "Security", "Hash"];
                            ui.horizontal(|ui| {
                                ui.spacing_mut().item_spacing = Vec2::new(2.0, 0.0);
                                for (i, label) in tabs.iter().enumerate() {
                                    let selected = *tab == i;
                                    let (rect, resp) = ui.allocate_exact_size(Vec2::new(92.0, 32.0), Sense::click());
                                    let resp = resp.on_hover_cursor(CursorIcon::PointingHand);
                                    if selected {
                                        ui.painter().rect_filled(rect, egui::CornerRadius::same(6), theme.accent_soft);
                                    } else if resp.hovered() {
                                        ui.painter().rect_filled(rect, egui::CornerRadius::same(6), theme.hover);
                                    }
                                    let color = if selected { theme.accent } else { theme.text_muted };
                                    ui.painter().text(
                                        rect.center(),
                                        Align2::CENTER_CENTER,
                                        *label,
                                        semibold(12.5),
                                        color,
                                    );
                                    if selected {
                                        let bar = Rect::from_min_size(
                                            Pos2::new(rect.left() + 14.0, rect.bottom() - 2.5),
                                            Vec2::new(rect.width() - 28.0, 2.5),
                                        );
                                        ui.painter().rect_filled(bar, 2.0, theme.accent);
                                    }
                                    if resp.clicked() {
                                        *tab = i;
                                    }
                                }
                            });
                            ui.separator();
                            let scroll_h = (height - 40.0 - 54.0 - 40.0 - 48.0).max(120.0);
                            ScrollArea::vertical()
                                .id_salt("xplor_props_scroll")
                                .max_height(scroll_h)
                                .auto_shrink([false, false])
                                .show(ui, |ui| {
                                    ui.set_width(width - 40.0);
                                    let type_name = entry.as_ref().map(|e| e.type_name.clone()).unwrap_or_default();
                                    let location = path.parent().map(fs::display_path).unwrap_or_default();
                                    let meta = std::fs::metadata(path.as_path()).ok();
                                    let readonly = meta.as_ref().map(|m| m.permissions().readonly()).unwrap_or(false);
                                    let accessed = meta.as_ref().and_then(|m| m.accessed().ok());
                                    let mut attrs: Vec<&str> = Vec::new();
                                    if readonly {
                                        attrs.push("Read-only");
                                    }
                                    if entry.as_ref().map(|e| e.is_hidden).unwrap_or(false) {
                                        attrs.push("Hidden");
                                    }
                                    if entry.as_ref().map(|e| e.is_system).unwrap_or(false) {
                                        attrs.push("System");
                                    }
                                    if entry.as_ref().map(|e| e.is_symlink).unwrap_or(false) {
                                        attrs.push("Symbolic link");
                                    }
                                    if attrs.is_empty() {
                                        attrs.push("Normal");
                                    }
                                    let attrs_text = attrs.join(", ");
                                    match *tab {
                                        0 => {
                                            if *count > 1 {
                                                info_row(ui, "Type", &format!("{} items", count), &theme);
                                                info_row(ui, "Location", &location, &theme);
                                                info_row(ui, "Total size", &fs::format_size(*total_size), &theme);
                                                info_row(ui, "Attributes", &attrs_text, &theme);
                                            } else {
                                                info_row(ui, "Type", &type_name, &theme);
                                                info_row(ui, "Location", &location, &theme);
                                                if let Some(e) = entry {
                                                    if e.is_dir {
                                                        info_row(ui, "Size", &format!("{} ({} items)", fs::format_size(*total_size), count), &theme);
                                                    } else {
                                                        info_row(ui, "Size", &format!("{} ({} bytes)", fs::format_size(e.size), e.size), &theme);
                                                    }
                                                    info_row(ui, "Created", &fs::format_datetime(e.created), &theme);
                                                    info_row(ui, "Modified", &fs::format_datetime(e.modified), &theme);
                                                }
                                                info_row(ui, "Attributes", &attrs_text, &theme);
                                            }
                                        }
                                        1 => {
                                            info_row(ui, "Name", &name, &theme);
                                            info_row(ui, "Full path", &fs::display_path(path), &theme);
                                            let ext = path
                                                .extension()
                                                .map(|x| x.to_string_lossy().into_owned())
                                                .unwrap_or_else(|| "—".to_string());
                                            info_row(ui, "Extension", &ext, &theme);
                                            if let Some(e) = entry {
                                                info_row(ui, "Size", &format!("{} bytes", e.size), &theme);
                                                info_row(ui, "Created", &fs::format_datetime(e.created), &theme);
                                                info_row(ui, "Modified", &fs::format_datetime(e.modified), &theme);
                                            }
                                            info_row(ui, "Accessed", &fs::format_datetime(accessed), &theme);
                                            info_row(ui, "Attributes", &attrs_text, &theme);
                                            if *count > 1 {
                                                info_row(ui, "Selected items", &format!("{} items", count), &theme);
                                                info_row(ui, "Total size", &fs::format_size(*total_size), &theme);
                                            }
                                        }
                                        2 => {
                                            let user = std::env::var("USERNAME").unwrap_or_else(|_| "Current user".to_string());
                                            info_row(ui, "Owner", &user, &theme);
                                            info_row(ui, "Access", "Inherited from parent folder", &theme);
                                            ui.add_space(8.0);
                                            ui.label(RichText::new("Permissions").font(semibold(12.5)).color(theme.text_muted));
                                            ui.add_space(2.0);
                                            let rows = [
                                                ("SYSTEM", "Full control"),
                                                ("Administrators", "Full control"),
                                                (user.as_str(), if readonly { "Read & execute, Read" } else { "Read & execute, Read, Write, Modify" }),
                                                ("Users", "Read & execute, Read"),
                                            ];
                                            let table_w = width - 40.0;
                                            let (head, _) = ui.allocate_exact_size(Vec2::new(table_w, 26.0), Sense::hover());
                                            ui.painter().rect_filled(head, 4.0, theme.field);
                                            ui.painter().text(Pos2::new(head.left() + 10.0, head.center().y), Align2::LEFT_CENTER, "Principal", semibold(11.5), theme.text_muted);
                                            ui.painter().text(Pos2::new(head.left() + table_w * 0.42, head.center().y), Align2::LEFT_CENTER, "Permissions", semibold(11.5), theme.text_muted);
                                            for (principal, perms) in rows {
                                                let (row, _) = ui.allocate_exact_size(Vec2::new(table_w, 30.0), Sense::hover());
                                                ui.painter().rect_filled(row, 0.0, theme.menu_bg);
                                                ui.painter().line_segment([row.left_bottom(), row.right_bottom()], Stroke::new(1.0, theme.separator));
                                                ui.painter().text(Pos2::new(row.left() + 10.0, row.center().y), Align2::LEFT_CENTER, principal, body_font(12.0), theme.text);
                                                ui.painter().text(Pos2::new(row.left() + table_w * 0.42, row.center().y), Align2::LEFT_CENTER, perms, body_font(12.0), theme.text_muted);
                                            }
                                            ui.add_space(8.0);
                                            ui.label(
                                                RichText::new("Permissions shown reflect the standard inherited access for this item.")
                                                    .font(body_font(11.5))
                                                    .color(theme.text_subtle),
                                            );
                                        }
                                        _ => {
                                            if *count == 1 && !is_dir {
                                                ui.label(RichText::new("SHA-256").font(semibold(12.5)).color(theme.text_muted));
                                                ui.add_space(2.0);
                                                if let Some(h) = hash {
                                                    ui.label(RichText::new(h.clone()).font(mono_font(11.5)).color(theme.text));
                                                    let resp = ui.add(
                                                        egui::Label::new(RichText::new("Copy hash").font(body_font(12.0)).color(theme.accent))
                                                            .sense(Sense::click()),
                                                    );
                                                    if resp.on_hover_cursor(CursorIcon::PointingHand).clicked() {
                                                        copy_hash = true;
                                                    }
                                                } else if *hash_pending {
                                                    ui.label(RichText::new("Computing SHA-256…").font(body_font(12.5)).color(theme.text_subtle));
                                                } else if let Some(err) = hash_error {
                                                    ui.label(RichText::new(err.clone()).font(body_font(12.0)).color(theme.danger));
                                                }
                                            } else {
                                                ui.label(
                                                    RichText::new("SHA-256 is available for a single file.")
                                                        .font(body_font(12.5))
                                                        .color(theme.text_subtle),
                                                );
                                            }
                                        }
                                    }
                                });
                            ui.with_layout(Layout::bottom_up(Align::Max), |ui| {
                                ui.horizontal(|ui| {
                                    if dialog_button(ui, "Copy path", false, false, &theme) {
                                        button = Some(0);
                                    }
                                    if dialog_button(ui, "Close", true, false, &theme) {
                                        button = Some(1);
                                    }
                                });
                            });
                        }
                        Dialog::BatchRename { pattern, preview, error, focus } => {
                            ui.label(RichText::new("Batch rename").font(semibold(18.0)).color(theme.text));
                            ui.label(
                                RichText::new("Rename the selected items with a pattern. Use {name}, {ext}, {n} and {nn} as placeholders.")
                                    .font(body_font(12.5))
                                    .color(theme.text_muted),
                            );
                            ui.add_space(2.0);
                            let (field_rect, _) = ui.allocate_exact_size(Vec2::new(width - 40.0, 36.0), Sense::hover());
                            ui.painter().rect_filled(field_rect, 6.0, theme.field);
                            ui.painter().rect_stroke(field_rect, 6.0, Stroke::new(1.0, theme.border_strong), egui::StrokeKind::Inside);
                            let id = egui::Id::new("xplor_batch_pattern");
                            let resp = ui.put(
                                field_rect.shrink2(Vec2::new(8.0, 4.0)),
                                TextEdit::singleline(pattern)
                                    .id(id)
                                    .frame(false)
                                    .font(body_font(14.0))
                                    .text_color(theme.text)
                                    .margin(egui::Margin::symmetric(2, 4)),
                            );
                            if *focus {
                                resp.request_focus();
                                select_all_text(ui.ctx(), id, pattern.as_str());
                                *focus = false;
                            }
                            if resp.changed() {
                                new_pattern = Some(pattern.clone());
                            }
                            ui.horizontal(|ui| {
                                for token in ["{name}", "{ext}", "{n}", "{nn}"] {
                                    let (r, _) = ui.allocate_exact_size(Vec2::new(58.0, 24.0), Sense::hover());
                                    ui.painter().rect_filled(r, 4.0, theme.hover);
                                    paint_text_center(ui, r, token, mono_font(11.5), theme.text_muted);
                                }
                            });
                            if let Some(err) = error {
                                ui.label(RichText::new(err.clone()).font(body_font(12.0)).color(theme.danger));
                            }
                            ui.add_space(2.0);
                            ui.label(RichText::new("Preview").font(semibold(12.5)).color(theme.text_muted));
                            let list_h = (height - 40.0 - 200.0).max(100.0);
                            ScrollArea::vertical()
                                .id_salt("xplor_batch_scroll")
                                .max_height(list_h)
                                .auto_shrink([false, false])
                                .show(ui, |ui| {
                                    ui.set_width(width - 40.0);
                                    for (old, new) in preview.iter() {
                                        let (r, _) = ui.allocate_exact_size(Vec2::new(width - 40.0, 28.0), Sense::hover());
                                        let old_w = ((r.width() - 28.0) * 0.42).max(60.0);
                                        let old_rect = Rect::from_min_size(Pos2::new(r.left(), r.top()), Vec2::new(old_w, 28.0));
                                        let arrow_rect = Rect::from_min_size(Pos2::new(old_rect.right(), r.top()), Vec2::new(28.0, 28.0));
                                        let new_rect = Rect::from_min_size(Pos2::new(arrow_rect.right(), r.top()), Vec2::new((r.right() - arrow_rect.right()).max(60.0), 28.0));
                                        let shown = truncate_text(ui, old, body_font(12.5), old_rect.width());
                                        paint_text_left(ui, old_rect, &shown, body_font(12.5), theme.text_muted);
                                        paint_glyph(ui, arrow_rect, glyph::CHEVRON_RIGHT, 10.0, theme.text_subtle);
                                        let shown = truncate_text(ui, new, body_font(12.5), new_rect.width());
                                        paint_text_left(
                                            ui,
                                            new_rect,
                                            &shown,
                                            body_font(12.5),
                                            if old == new { theme.text_muted } else { theme.text },
                                        );
                                    }
                                });
                            ui.with_layout(Layout::bottom_up(Align::Max), |ui| {
                                ui.horizontal(|ui| {
                                    if dialog_button(ui, "Cancel", false, false, &theme) {
                                        button = Some(0);
                                    }
                                    if dialog_button(ui, "Rename", true, false, &theme) {
                                        button = Some(1);
                                    }
                                });
                            });
                        }
                        Dialog::Shortcuts => {
                            ui.label(RichText::new("Keyboard shortcuts").font(semibold(18.0)).color(theme.text));
                            ui.add_space(2.0);
                            let shortcuts: &[(&str, &str)] = &[
                                ("Ctrl+T", "New tab"),
                                ("Ctrl+W", "Close tab"),
                                ("Ctrl+Shift+T", "Reopen closed tab"),
                                ("Ctrl+Tab", "Next tab"),
                                ("Ctrl+L", "Focus the address bar"),
                                ("Ctrl+F", "Search the current folder or drive"),
                                ("Ctrl+K", "Open the command palette"),
                                ("Ctrl+,", "Open settings"),
                                ("Space", "Quick Look at the selected file"),
                                ("Ctrl+Shift+N", "New folder"),
                                ("Ctrl+A", "Select all items"),
                                ("Ctrl+C", "Copy selection"),
                                ("Ctrl+X", "Cut selection"),
                                ("Ctrl+V", "Paste into this folder"),
                                ("Ctrl+Z", "Undo the last Xplor operation"),
                                ("Ctrl+Y / Ctrl+Shift+Z", "Redo the last undone operation"),
                                ("Ctrl+H", "Toggle hidden files"),
                                ("Ctrl+Shift+R", "Refresh"),
                                ("Alt+Left", "Back"),
                                ("Alt+Right", "Forward"),
                                ("Alt+Up", "Up one folder"),
                                ("Alt+P", "Toggle preview pane"),
                                ("Alt+Enter", "Properties"),
                                ("F1", "This shortcut list"),
                                ("F2", "Rename selection"),
                                ("F5", "Refresh"),
                                ("Delete", "Move to Recycle Bin"),
                                ("Shift+Delete", "Delete permanently"),
                                ("Enter", "Open selection"),
                                ("Backspace", "Back"),
                                ("Esc", "Clear selection or search"),
                                ("Arrows", "Move selection"),
                                ("Home / End", "First / last item"),
                                ("Type a name", "Jump to matching item"),
                            ];
                            let scroll_h = (height - 40.0 - 40.0 - 48.0).max(120.0);
                            ScrollArea::vertical()
                                .id_salt("xplor_shortcuts_scroll")
                                .max_height(scroll_h)
                                .auto_shrink([false, false])
                                .show(ui, |ui| {
                                    ui.set_width(width - 40.0);
                                    for (keys, desc) in shortcuts {
                                        ui.horizontal(|ui| {
                                            ui.allocate_ui_with_layout(Vec2::new(150.0, 24.0), Layout::left_to_right(Align::Center), |ui| {
                                                key_badge(ui, keys, &theme);
                                            });
                                            ui.label(RichText::new(*desc).font(body_font(13.0)).color(theme.text));
                                        });
                                        ui.add_space(2.0);
                                    }
                                });
                            ui.with_layout(Layout::bottom_up(Align::Max), |ui| {
                                ui.horizontal(|ui| {
                                    if dialog_button(ui, "Close", true, false, &theme) {
                                        button = Some(0);
                                    }
                                });
                            });
                        }
                        Dialog::About => {
                            ui.vertical_centered(|ui| {
                                let (ir, _) = ui.allocate_exact_size(Vec2::new(64.0, 64.0), Sense::hover());
                                ui.painter().circle_filled(ir.center(), 32.0, theme.accent_soft);
                                paint_glyph(ui, ir, glyph::FOLDER, 34.0, theme.accent);
                                ui.add_space(2.0);
                                ui.label(RichText::new("Xplor").font(semibold(24.0)).color(theme.text));
                                ui.label(RichText::new("Version 0.1.0  ·  Built with Rust and egui").font(body_font(12.5)).color(theme.text_muted));
                                ui.add_space(6.0);
                                ui.label(
                                    RichText::new("A fast, native Windows 11 style file explorer with the extras Explorer leaves out.")
                                        .font(body_font(13.0))
                                        .color(theme.text),
                                );
                            });
                            ui.add_space(8.0);
                            for line in [
                                "Command palette (Ctrl+K) and Quick Look (Space)",
                                "Recursive search across folders and whole drives",
                                "Per-folder views, columns, sorting and folder tree",
                                "Disk analysis with treemap and largest files/folders",
                                "Themes, accent colors, background tints and custom fonts",
                            ] {
                                ui.horizontal(|ui| {
                                    let pos = ui.cursor().min;
                                    paint_glyph(ui, Rect::from_min_size(pos, Vec2::new(18.0, 20.0)), glyph::CHECK, 12.0, theme.accent);
                                    ui.add_space(20.0);
                                    ui.label(RichText::new(line).font(body_font(12.5)).color(theme.text_muted));
                                });
                            }
                            ui.with_layout(Layout::bottom_up(Align::Max), |ui| {
                                ui.horizontal(|ui| {
                                    if dialog_button(ui, "Close", true, false, &theme) {
                                        button = Some(0);
                                    }
                                });
                            });
                        }
                        Dialog::Settings => {
                            ui.label(RichText::new("Settings").font(semibold(18.0)).color(theme.text));
                            ui.label(
                                RichText::new("Personalize colors, surfaces and how items open.")
                                    .font(body_font(12.5))
                                    .color(theme.text_muted),
                            );
                            let scroll_h = (height - 40.0 - 70.0 - 48.0).max(120.0);
                            ScrollArea::vertical()
                                .id_salt("xplor_settings_scroll")
                                .max_height(scroll_h)
                                .auto_shrink([false, false])
                                .show(ui, |ui| {
                                    ui.set_width(width - 40.0);
                                    ui.add_space(4.0);
                                    ui.label(RichText::new("Appearance").font(semibold(13.5)).color(theme.text));
                                    ui.horizontal(|ui| {
                                        let light_active = app.theme_mode == crate::theme::ThemeMode::Light;
                                        let (r1, _) = ui.allocate_exact_size(Vec2::new(110.0, 32.0), Sense::hover());
                                        if pill_button(ui, r1, "Light", Some(glyph::STAR), true, light_active, false, &theme).clicked() {
                                            app.theme_mode = crate::theme::ThemeMode::Light;
                                            app.apply_theme();
                                            app.save_config();
                                        }
                                        let dark_active = app.theme_mode == crate::theme::ThemeMode::Dark;
                                        let (r2, _) = ui.allocate_exact_size(Vec2::new(110.0, 32.0), Sense::hover());
                                        if pill_button(ui, r2, "Dark", Some(glyph::PREVIEW), true, dark_active, false, &theme).clicked() {
                                            app.theme_mode = crate::theme::ThemeMode::Dark;
                                            app.apply_theme();
                                            app.save_config();
                                        }
                                    });
                                    ui.add_space(6.0);
                                    ui.label(RichText::new("Accent color").font(semibold(12.5)).color(theme.text_muted));
                                    let presets: [[u8; 3]; 9] = [
                                        [0, 103, 192],
                                        [0, 153, 153],
                                        [16, 137, 62],
                                        [124, 77, 255],
                                        [216, 59, 120],
                                        [230, 126, 34],
                                        [196, 43, 28],
                                        [63, 81, 181],
                                        [96, 125, 139],
                                    ];
                                    ui.horizontal_wrapped(|ui| {
                                        ui.spacing_mut().item_spacing = Vec2::new(6.0, 6.0);
                                        for p in presets {
                                            let selected = app.settings_accent_custom && app.settings_accent == p;
                                            if color_swatch(ui, p, selected, &theme) {
                                                app.set_accent(p, true);
                                            }
                                        }
                                    });
                                    ui.horizontal(|ui| {
                                        let default_rgb = if app.theme_mode == crate::theme::ThemeMode::Dark {
                                            [96, 205, 255]
                                        } else {
                                            [0, 103, 192]
                                        };
                                        let (r, _) = ui.allocate_exact_size(Vec2::new(120.0, 28.0), Sense::hover());
                                        if pill_button(ui, r, "Default accent", None, true, !app.settings_accent_custom, false, &theme).clicked() {
                                            app.set_accent(default_rgb, false);
                                        }
                                        let (sw, _) = ui.allocate_exact_size(Vec2::new(64.0, 28.0), Sense::hover());
                                        let ac = Color32::from_rgb(app.settings_accent[0], app.settings_accent[1], app.settings_accent[2]);
                                        ui.painter().rect_filled(sw, 6.0, ac);
                                        let lum = (0.2126 * ac.r() as f32 + 0.7152 * ac.g() as f32 + 0.0722 * ac.b() as f32) / 255.0;
                                        paint_text_center(ui, sw, "Aa", semibold(13.0), if lum > 0.62 { Color32::BLACK } else { Color32::WHITE });
                                    });
                                    let mut rgb = app.settings_accent;
                                    if rgb_sliders(ui, &mut rgb, &theme) {
                                        app.set_accent(rgb, true);
                                    }
                                    ui.horizontal(|ui| {
                                        ui.label(RichText::new("Hex").font(body_font(12.0)).color(theme.text_muted));
                                        let mut hex = app.settings_accent_hex.clone();
                                        let resp = ui.add(
                                            TextEdit::singleline(&mut hex)
                                                .font(mono_font(12.0))
                                                .desired_width(90.0)
                                                .text_color(theme.text),
                                        );
                                        if resp.changed() {
                                            app.settings_accent_hex = hex.clone();
                                            if let Some(c) = parse_hex(&hex) {
                                                app.set_accent(c, true);
                                            }
                                        }
                                    });
                                    ui.add_space(8.0);
                                    ui.label(RichText::new("Background tint").font(semibold(12.5)).color(theme.text_muted));
                                    let tints: [[u8; 3]; 6] = [
                                        [245, 235, 220],
                                        [225, 238, 250],
                                        [225, 245, 235],
                                        [238, 230, 250],
                                        [250, 232, 238],
                                        [60, 60, 66],
                                    ];
                                    ui.horizontal_wrapped(|ui| {
                                        ui.spacing_mut().item_spacing = Vec2::new(6.0, 6.0);
                                        for p in tints {
                                            let selected = app.settings_tint_on && app.settings_tint == p;
                                            if color_swatch(ui, p, selected, &theme) {
                                                app.set_tint(p, true);
                                            }
                                        }
                                    });
                                    ui.horizontal(|ui| {
                                        let (r, _) = ui.allocate_exact_size(Vec2::new(110.0, 28.0), Sense::hover());
                                        if pill_button(ui, r, "No tint", None, true, !app.settings_tint_on, false, &theme).clicked() {
                                            app.set_tint(app.settings_tint, false);
                                        }
                                        let mut trgb = app.settings_tint;
                                        if rgb_sliders(ui, &mut trgb, &theme) {
                                            app.set_tint(trgb, true);
                                        }
                                    });
                                    ui.add_space(8.0);
                                    ui.label(RichText::new("Behavior").font(semibold(13.5)).color(theme.text));
                                    if checkbox_row(ui, "Open items with a single click", app.config.open_single_click, true, &theme) {
                                        app.toggle_single_click();
                                    }
                                    if checkbox_row(ui, "Show hidden files", app.config.show_hidden, true, &theme) {
                                        app.perform(Action::ToggleHidden);
                                    }
                                    if checkbox_row(ui, "Show file extensions", app.config.show_extensions, true, &theme) {
                                        app.perform(Action::ToggleExtensions);
                                    }
                                    if checkbox_row(ui, "Show folder sizes", app.config.show_folder_sizes, true, &theme) {
                                        app.perform(Action::ToggleFolderSizes);
                                    }
                                    if checkbox_row(ui, "Preview pane", app.config.preview_pane, true, &theme) {
                                        app.perform(Action::TogglePreview);
                                    }
                                });
                            ui.with_layout(Layout::bottom_up(Align::Max), |ui| {
                                ui.horizontal(|ui| {
                                    if dialog_button(ui, "Reset colors", false, false, &theme) {
                                        button = Some(0);
                                    }
                                    if dialog_button(ui, "Done", true, false, &theme) {
                                        button = Some(1);
                                    }
                                });
                            });
                        }
                        Dialog::Columns => {
                            ui.label(RichText::new("Columns").font(semibold(18.0)).color(theme.text));
                            ui.label(
                                RichText::new("Choose which columns appear in Details view. Drag headers to reorder or resize them.")
                                    .font(body_font(12.5))
                                    .color(theme.text_muted),
                            );
                            ui.add_space(4.0);
                            let current = app.active().columns.clone();
                            let scroll_h = (height - 40.0 - 100.0 - 48.0).max(120.0);
                            ScrollArea::vertical()
                                .id_salt("xplor_columns_scroll")
                                .max_height(scroll_h)
                                .auto_shrink([false, false])
                                .show(ui, |ui| {
                                    ui.set_width(width - 40.0);
                                    for col in Column::ALL {
                                        let checked = current.contains(&col);
                                        let enabled = col != Column::Name;
                                        let label = match col {
                                            Column::Folder => "Folder (search results)",
                                            _ => col.label(),
                                        };
                                        if checkbox_row(ui, label, checked, enabled, &theme) {
                                            app.toggle_column(col);
                                        }
                                    }
                                });
                            ui.with_layout(Layout::bottom_up(Align::Max), |ui| {
                                ui.horizontal(|ui| {
                                    if dialog_button(ui, "Reset columns", false, false, &theme) {
                                        button = Some(0);
                                    }
                                    if dialog_button(ui, "Done", true, false, &theme) {
                                        button = Some(1);
                                    }
                                });
                            });
                        }
                        Dialog::QuickLook { path, entry } => {
                            let name = path
                                .file_name()
                                .map(|n| n.to_string_lossy().into_owned())
                                .unwrap_or_else(|| fs::display_path(path));
                            let ext = fs::extension_of(&name);
                            let is_dir = entry.as_ref().map(|e| e.is_dir).unwrap_or(false);
                            let size = entry.as_ref().map(|e| e.size).unwrap_or(0);
                            ui.horizontal(|ui| {
                                let (ir, _) = ui.allocate_exact_size(Vec2::new(32.0, 32.0), Sense::hover());
                                draw_shell_icon(app, ui, ir, path, 32, is_dir);
                                ui.vertical(|ui| {
                                    ui.label(RichText::new(&name).font(semibold(16.0)).color(theme.text));
                                    let sub = if is_dir {
                                        "Folder".to_string()
                                    } else {
                                        format!(
                                            "{}  ·  {}",
                                            entry.as_ref().map(|e| e.type_name.clone()).unwrap_or_default(),
                                            fs::format_size(size)
                                        )
                                    };
                                    ui.label(RichText::new(sub).font(body_font(12.0)).color(theme.text_muted));
                                });
                            });
                            ui.add_space(4.0);
                            let content_h = (height - 40.0 - 110.0).max(160.0);
                            let (content_rect, _) = ui.allocate_exact_size(Vec2::new(width - 40.0, content_h), Sense::hover());
                            ui.painter().rect_filled(content_rect, 8.0, theme.card);
                            ui.painter().rect_stroke(content_rect, 8.0, Stroke::new(1.0, theme.card_border), egui::StrokeKind::Inside);
                            if !is_dir && fs::is_image_ext(&ext) && size <= 128 * 1024 * 1024 {
                                let ctx = ui.ctx().clone();
                                let tex = app.thumbs.get_or_request(&ctx, path, 1400, 1000).map(|t| (t.id(), t.size()));
                                if let Some((id, sz)) = tex {
                                    let tw = sz[0] as f32;
                                    let th = sz[1] as f32;
                                    let avail = content_rect.shrink(12.0);
                                    let scale = (avail.width() / tw).min(avail.height() / th).min(1.0);
                                    let dst = Rect::from_center_size(
                                        content_rect.center(),
                                        Vec2::new((tw * scale).max(1.0), (th * scale).max(1.0)),
                                    );
                                    ui.painter().image(
                                        id,
                                        dst,
                                        Rect::from_min_max(Pos2::new(0.0, 0.0), Pos2::new(1.0, 1.0)),
                                        Color32::WHITE,
                                    );
                                } else {
                                    paint_glyph(ui, content_rect, glyph::PICTURE, 48.0, theme.text_subtle);
                                    paint_text_center(
                                        ui,
                                        Rect::from_min_size(
                                            Pos2::new(content_rect.left(), content_rect.center().y + 40.0),
                                            Vec2::new(content_rect.width(), 24.0),
                                        ),
                                        "Loading preview…",
                                        body_font(12.5),
                                        theme.text_muted,
                                    );
                                }
                            } else if !is_dir && (fs::is_text_ext(&ext) || crate::ui::preview::is_previewable_text(&ext)) {
                                let text = fs::read_text_preview(path, 32768).unwrap_or_default();
                                ui.scope_builder(egui::UiBuilder::new().max_rect(content_rect.shrink(12.0)), |ui| {
                                    ScrollArea::vertical()
                                        .id_salt(("quicklook_text", path.clone()))
                                        .auto_shrink([false, false])
                                        .show(ui, |ui| {
                                            ui.set_width(content_rect.width() - 24.0);
                                            ui.add(egui::Label::new(RichText::new(text).font(mono_font(12.0)).color(theme.text)).wrap());
                                        });
                                });
                            } else {
                                let ir = Rect::from_center_size(content_rect.center(), Vec2::new(96.0, 96.0));
                                draw_shell_icon(app, ui, ir, path, 96, is_dir);
                            }
                            ui.add_space(4.0);
                            let parent = path.parent().map(fs::display_path).unwrap_or_default();
                            let shown = truncate_text(ui, &parent, body_font(11.5), width - 40.0);
                            ui.label(RichText::new(shown).font(body_font(11.5)).color(theme.text_subtle));
                            ui.with_layout(Layout::bottom_up(Align::Max), |ui| {
                                ui.horizontal(|ui| {
                                    if dialog_button(ui, "Open", true, false, &theme) {
                                        button = Some(0);
                                    }
                                    if dialog_button(ui, "Reveal", false, false, &theme) {
                                        button = Some(1);
                                    }
                                    if dialog_button(ui, "Close", false, false, &theme) {
                                        button = Some(2);
                                    }
                                });
                            });
                        }
                    }
                });
        });
    app.dialog_rect = Some(inner.response.rect);

    if let Some(pattern) = new_pattern {
        if let Dialog::BatchRename { preview, .. } = &mut dialog {
            let sel = app.selected_entries();
            *preview = App::batch_preview(&sel, &pattern);
        }
    }
    app.dialog = Some(dialog);

    if close || (esc && !first_frame) {
        app.close_dialog();
        app.dialog_rect = None;
        return;
    }
    if let Some(idx) = button {
        app.perform_dialog_button(idx);
        if app.dialog.is_none() {
            app.dialog_rect = None;
        }
        return;
    }
    if copy_hash {
        app.perform(Action::DialogCopyHash);
        return;
    }
    if enter && !first_frame {
        let default_idx = match &app.dialog {
            Some(Dialog::ConfirmDelete { .. }) => 1,
            Some(Dialog::Properties { .. }) => 1,
            Some(Dialog::BatchRename { .. }) => 1,
            Some(Dialog::Settings) => 1,
            Some(Dialog::Columns) => 1,
            Some(Dialog::QuickLook { .. }) => 0,
            _ => 0,
        };
        app.perform_dialog_button(default_idx);
        if app.dialog.is_none() {
            app.dialog_rect = None;
        }
    }
}

// ---------------------------------------------------------------------------
// Toast
// ---------------------------------------------------------------------------

pub fn draw_toast(app: &mut App, ctx: &egui::Context) {
    let Some(toast) = app.toast.clone() else {
        return;
    };
    let theme = app.theme.clone();
    let screen = ctx.screen_rect();
    let galley = ctx.fonts(|f| f.layout_no_wrap(toast.text.clone(), body_font(13.0), theme.text));
    let w = galley.size().x + 58.0;
    let h = 40.0;
    let pos = Pos2::new(screen.center().x - w / 2.0, screen.bottom() - h - 48.0);
    let mut dismiss = false;
    egui::Area::new(egui::Id::new("xplor_toast"))
        .order(egui::Order::Tooltip)
        .fixed_pos(pos)
        .show(ctx, |ui| {
            egui::Frame::NONE
                .fill(theme.menu_bg)
                .stroke(Stroke::new(1.0, theme.menu_border))
                .corner_radius(8)
                .shadow(panel_shadow(&theme, 6, 20))
                .inner_margin(egui::Margin::symmetric(16, 10))
                .show(ui, |ui| {
                    ui.horizontal(|ui| {
                        let (ir, _) = ui.allocate_exact_size(Vec2::new(18.0, 20.0), Sense::hover());
                        paint_glyph(ui, ir, glyph::CHECK, 13.0, theme.accent);
                        ui.label(RichText::new(&toast.text).font(body_font(13.0)).color(theme.text));
                    });
                    let r = ui.interact(ui.min_rect(), ui.make_persistent_id("xplor_toast_click"), Sense::click());
                    if r.on_hover_cursor(CursorIcon::PointingHand).clicked() {
                        dismiss = true;
                    }
                });
        });
    if dismiss {
        app.toast = None;
    }
}
