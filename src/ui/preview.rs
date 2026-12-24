use eframe::egui::{
    self, Align, Color32, Layout, Pos2, Rect, RichText, ScrollArea, Sense, Stroke, Ui, Vec2,
};

use crate::app::{Action, App};
use crate::fs::{self, Entry};
use crate::icons::glyph;
use crate::theme::Theme;
use crate::ui::{
    body_font, draw_shell_icon, glyph as paint_glyph, icon_button, mono_font, paint_text_center,
    paint_text_left, pill_button, semibold, truncate_text,
};

pub fn draw_preview(app: &mut App, ui: &mut Ui, w: f32, h: f32) {
    let theme = app.theme.clone();
    let rect = Rect::from_min_size(ui.max_rect().min, Vec2::new(w, h));
    ui.painter().rect_filled(rect, 0.0, theme.content);
    ui.painter().line_segment(
        [Pos2::new(rect.left() + 0.5, rect.top()), Pos2::new(rect.left() + 0.5, rect.bottom())],
        Stroke::new(1.0, theme.separator),
    );

    // Header
    let (header, _) = ui.allocate_exact_size(Vec2::new(w, 40.0), Sense::hover());
    paint_text_left(
        ui,
        Rect::from_min_size(Pos2::new(header.left() + 14.0, header.top()), Vec2::new(header.width() - 60.0, 40.0)),
        "Preview",
        semibold(13.5),
        theme.text,
    );
    let close_rect = Rect::from_min_size(Pos2::new(header.right() - 36.0, header.top() + 6.0), Vec2::new(28.0, 28.0));
    if icon_button(ui, close_rect, glyph::CLOSE, true, false, &theme).clicked() {
        app.perform(Action::PreviewClose);
        return;
    }
    ui.painter().line_segment(
        [Pos2::new(header.left() + 1.0, header.bottom() - 0.5), Pos2::new(header.right(), header.bottom() - 0.5)],
        Stroke::new(1.0, theme.separator),
    );

    let sel = app.selected_entries();
    if sel.is_empty() {
        let area = Rect::from_min_size(Pos2::new(rect.left() + 1.0, header.bottom()), Vec2::new(w - 1.0, (h - 40.0).max(0.0)));
        let cx = area.center().x;
        let cy = area.center().y - 30.0;
        let icon_rect = Rect::from_center_size(Pos2::new(cx, cy - 26.0), Vec2::new(44.0, 44.0));
        ui.painter().circle_filled(icon_rect.center(), 26.0, theme.hover);
        paint_glyph(ui, icon_rect, glyph::PREVIEW, 22.0, theme.text_muted);
        paint_text_center(ui, Rect::from_min_size(Pos2::new(area.left() + 12.0, cy + 8.0), Vec2::new(area.width() - 24.0, 22.0)), "Select a file to preview", semibold(13.0), theme.text);
        let sub = ui.painter().layout("Images, text files and details appear here.".to_string(), body_font(12.0), theme.text_subtle, area.width() - 40.0);
        ui.painter().galley(Pos2::new(cx - sub.size().x / 2.0, cy + 34.0), sub, theme.text_subtle);
        return;
    }

    if sel.len() > 1 {
        draw_multi(app, ui, w, h, &sel, &theme);
        return;
    }

    let entry = sel[0].clone();
    ScrollArea::vertical()
        .id_salt(("xplor_preview", entry.path.clone()))
        .auto_shrink([false, false])
        .show(ui, |ui| {
            ui.set_width(w);
            ui.add_space(12.0);
            ui.horizontal(|ui| {
                ui.add_space(14.0);
                ui.vertical(|ui| {
                    ui.set_width((w - 28.0).max(80.0));
                    ui.spacing_mut().item_spacing = Vec2::new(6.0, 8.0);
                    draw_single(app, ui, &entry, (w - 28.0).max(80.0), &theme);
                });
            });
            ui.add_space(16.0);
        });
}

fn draw_multi(app: &mut App, ui: &mut Ui, w: f32, h: f32, sel: &[Entry], theme: &Theme) {
    let total: u64 = sel.iter().map(|e| e.effective_size()).sum();
    ScrollArea::vertical()
        .id_salt("xplor_preview_multi")
        .auto_shrink([false, false])
        .show(ui, |ui| {
            ui.set_width(w);
            ui.add_space(16.0);
            ui.horizontal(|ui| {
                ui.add_space(14.0);
                ui.vertical(|ui| {
                    ui.set_width((w - 28.0).max(80.0));
                    ui.spacing_mut().item_spacing = Vec2::new(6.0, 8.0);
                    let (ir, _) = ui.allocate_exact_size(Vec2::new(w - 28.0, 64.0), Sense::hover());
                    let icon_rect = Rect::from_center_size(ir.center(), Vec2::new(48.0, 48.0));
                    crate::ui::draw_generic_icon(app, ui, icon_rect, false, 48);
                    ui.add(egui::Label::new(RichText::new(format!("{} items selected", sel.len())).font(semibold(14.5)).color(theme.text)).wrap());
                    ui.label(RichText::new(format!("Total size: {}", fs::format_size(total))).font(body_font(12.0)).color(theme.text_muted));
                    ui.add_space(4.0);
                    for e in sel.iter().take(6) {
                        let (r, _) = ui.allocate_exact_size(Vec2::new(w - 28.0, 22.0), Sense::hover());
                        let shown = truncate_text(ui, &e.name, body_font(12.0), r.width());
                        paint_text_left(ui, r, &shown, body_font(12.0), theme.text_muted);
                    }
                    if sel.len() > 6 {
                        ui.label(RichText::new(format!("… and {} more", sel.len() - 6)).font(body_font(11.5)).color(theme.text_subtle));
                    }
                    ui.add_space(6.0);
                    if preview_button(ui, "Properties", Some(glyph::INFO), false, theme) {
                        app.perform(Action::PropertiesSelected);
                    }
                });
            });
            ui.add_space(16.0);
        });
    let _ = h;
}

fn draw_single(app: &mut App, ui: &mut Ui, entry: &Entry, avail_w: f32, theme: &Theme) {
    let ext = fs::extension_of(&entry.name);
    let mut shown_image = false;

    if entry.is_dir {
        let (ir, _) = ui.allocate_exact_size(Vec2::new(avail_w, 76.0), Sense::hover());
        let icon_rect = Rect::from_center_size(ir.center(), Vec2::new(64.0, 64.0));
        draw_shell_icon(app, ui, icon_rect, &entry.path, 64, true);
    } else if fs::is_image_ext(&ext) && entry.size <= 64 * 1024 * 1024 {
        let ctx = ui.ctx().clone();
        let tex_info = app.thumbs.get_or_request(&ctx, &entry.path, 640, 480).map(|t| (t.id(), t.size()));
        if let Some((id, size)) = tex_info {
            let tw = size[0] as f32;
            let th = size[1] as f32;
            let max_h = 240.0_f32.min((avail_w * 0.85).max(120.0));
            let scale = (avail_w / tw).min(max_h / th).min(1.0);
            let dw = (tw * scale).max(1.0);
            let dh = (th * scale).max(1.0);
            let card_h = dh + 16.0;
            let (card, _) = ui.allocate_exact_size(Vec2::new(avail_w, card_h), Sense::hover());
            ui.painter().rect_filled(card, 8.0, theme.card);
            ui.painter().rect_stroke(card, 8.0, Stroke::new(1.0, theme.card_border), egui::StrokeKind::Inside);
            let dst = Rect::from_center_size(card.center(), Vec2::new(dw, dh));
            ui.painter().image(id, dst, Rect::from_min_max(Pos2::new(0.0, 0.0), Pos2::new(1.0, 1.0)), Color32::WHITE);
            shown_image = true;
        } else {
            let (ir, _) = ui.allocate_exact_size(Vec2::new(avail_w, 76.0), Sense::hover());
            let icon_rect = Rect::from_center_size(ir.center(), Vec2::new(64.0, 64.0));
            draw_shell_icon(app, ui, icon_rect, &entry.path, 64, false);
        }
    } else if fs::is_video_ext(&ext) || fs::is_audio_ext(&ext) {
        let (ir, _) = ui.allocate_exact_size(Vec2::new(avail_w, 76.0), Sense::hover());
        let icon_rect = Rect::from_center_size(ir.center(), Vec2::new(64.0, 64.0));
        ui.painter().circle_filled(icon_rect.center(), 32.0, theme.accent_soft);
        paint_glyph(ui, icon_rect, if fs::is_video_ext(&ext) { glyph::VIDEO } else { glyph::MUSIC }, 28.0, theme.accent);
    } else if fs::is_text_ext(&ext) || is_previewable_text(&ext) {
        let id = egui::Id::new(("xplor_preview_text", entry.path.clone(), entry.size));
        let cached = ui.ctx().data_mut(|d| d.get_temp::<String>(id));
        let text = match cached {
            Some(t) => Some(t),
            None => {
                let t = fs::read_text_preview(&entry.path, 8192);
                if let Some(t) = &t {
                    ui.ctx().data_mut(|d| d.insert_temp(id, t.clone()));
                }
                t
            }
        };
        if let Some(text) = text {
            let inner_w = (avail_w - 20.0).max(60.0);
            let galley = ui.painter().layout(text.clone(), mono_font(11.0), theme.text, inner_w);
            let max_h = 280.0_f32;
            let text_h = galley.size().y.min(max_h);
            let card_h = text_h + 20.0;
            let (card, _) = ui.allocate_exact_size(Vec2::new(avail_w, card_h), Sense::hover());
            ui.painter().rect_filled(card, 8.0, theme.card);
            ui.painter().rect_stroke(card, 8.0, Stroke::new(1.0, theme.card_border), egui::StrokeKind::Inside);
            let clip = Rect::from_min_size(Pos2::new(card.left() + 10.0, card.top() + 10.0), Vec2::new(inner_w, text_h));
            let truncated = galley.size().y > max_h || text.len() >= 8192;
            let p = ui.painter().with_clip_rect(clip);
            p.galley(Pos2::new(card.left() + 10.0, card.top() + 10.0), galley, theme.text);
            if truncated {
                ui.label(RichText::new("Preview truncated — open the file to see everything").font(body_font(11.0)).color(theme.text_subtle));
            }
        } else {
            let (ir, _) = ui.allocate_exact_size(Vec2::new(avail_w, 76.0), Sense::hover());
            let icon_rect = Rect::from_center_size(ir.center(), Vec2::new(64.0, 64.0));
            draw_shell_icon(app, ui, icon_rect, &entry.path, 64, false);
        }
    } else {
        let (ir, _) = ui.allocate_exact_size(Vec2::new(avail_w, 76.0), Sense::hover());
        let icon_rect = Rect::from_center_size(ir.center(), Vec2::new(64.0, 64.0));
        draw_shell_icon(app, ui, icon_rect, &entry.path, 64, false);
    }

    let _ = shown_image;
    ui.add_space(2.0);
    ui.add(egui::Label::new(RichText::new(&entry.name).font(semibold(14.5)).color(theme.text)).wrap());
    ui.label(RichText::new(&entry.type_name).font(body_font(12.0)).color(theme.text_muted));

    ui.add_space(4.0);
    if entry.is_dir {
        let size_text = match entry.folder_size {
            Some(s) => fs::format_size(s),
            None => {
                if app.config.show_folder_sizes {
                    "Calculating…".to_string()
                } else {
                    "—".to_string()
                }
            }
        };
        meta_row(ui, "Size", &size_text, theme);
    } else {
        meta_row(ui, "Size", &format!("{} ({} bytes)", fs::format_size(entry.size), entry.size), theme);
    }
    meta_row(ui, "Modified", &fs::format_datetime(entry.modified), theme);
    meta_row(ui, "Created", &fs::format_datetime(entry.created), theme);
    let parent = entry.path.parent().map(fs::display_path).unwrap_or_default();
    meta_row(ui, "Location", &parent, theme);

    if !entry.is_dir && entry.size <= 512 * 1024 * 1024 {
        ui.add_space(4.0);
        ui.label(RichText::new("SHA-256").font(semibold(12.0)).color(theme.text_muted));
        if let Some(hash) = app.preview_hash.get(&entry.path).cloned() {
            let wrapped = wrap_hash(&hash);
            ui.add(egui::Label::new(RichText::new(wrapped).font(mono_font(11.0)).color(theme.text)).wrap());
            if preview_button(ui, "Copy SHA-256", Some(glyph::COPY), false, theme) {
                app.perform(Action::PreviewCopyHash);
            }
        } else if app.preview_hash_pending.as_ref() == Some(&entry.path) {
            ui.label(RichText::new("Computing SHA-256…").font(body_font(12.0)).color(theme.text_subtle));
        } else if preview_button(ui, "Compute SHA-256", Some(glyph::HASH), false, theme) {
            app.perform(Action::PreviewCopyHash);
        }
    }

    ui.add_space(8.0);
    ui.horizontal_wrapped(|ui| {
        if preview_button(ui, if entry.is_dir { "Open folder" } else { "Open" }, Some(glyph::OPEN), true, theme) {
            app.perform(Action::OpenSelected);
        }
        if preview_button(ui, "Reveal", Some(glyph::THIS_PC), false, theme) {
            app.perform(Action::PreviewReveal);
        }
    });
}

pub fn is_previewable_text(ext: &str) -> bool {
    matches!(
        ext,
        "txt" | "md" | "markdown" | "rs" | "toml" | "json" | "yml" | "yaml" | "xml" | "csv" | "log"
            | "ini" | "cfg" | "conf" | "py" | "js" | "mjs" | "cjs" | "ts" | "tsx" | "jsx" | "html"
            | "htm" | "css" | "scss" | "c" | "cpp" | "cc" | "h" | "hpp" | "java" | "go" | "sh"
            | "bat" | "cmd" | "ps1" | "sql" | "env" | "gitignore" | "lock" | "srt" | "vtt"
    )
}

fn wrap_hash(hash: &str) -> String {
    let mut out = String::new();
    for (i, chunk) in hash.as_bytes().chunks(16).enumerate() {
        if i > 0 {
            out.push('\n');
        }
        out.push_str(std::str::from_utf8(chunk).unwrap_or(""));
    }
    out
}

fn meta_row(ui: &mut Ui, label: &str, value: &str, theme: &Theme) {
    ui.horizontal(|ui| {
        ui.allocate_ui_with_layout(Vec2::new(72.0, 18.0), Layout::left_to_right(Align::Min), |ui| {
            ui.label(RichText::new(label).font(body_font(11.5)).color(theme.text_subtle));
        });
        ui.add(egui::Label::new(RichText::new(value).font(body_font(12.0)).color(theme.text)).wrap());
    });
}

fn preview_button(ui: &mut Ui, label: &str, icon: Option<char>, primary: bool, theme: &Theme) -> bool {
    let galley = ui.painter().layout_no_wrap(label.to_string(), body_font(12.5), Color32::WHITE);
    let w = galley.size().x + 28.0 + if icon.is_some() { 22.0 } else { 0.0 };
    let (rect, _) = ui.allocate_exact_size(Vec2::new(w.max(78.0), 30.0), Sense::hover());
    pill_button(ui, rect, label, icon, true, primary, false, theme).clicked()
}
