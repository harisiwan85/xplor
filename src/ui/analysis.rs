use std::path::PathBuf;

use eframe::egui::{self, Color32, Pos2, Rect, ScrollArea, Sense, Stroke, Ui, Vec2};

use crate::analysis::{find_node, AnalysisNode};
use crate::app::{AnalysisStatus, App};
use crate::fs::{self, Location};
use crate::icons::glyph;
use crate::theme::{mix, with_alpha, Theme};
use crate::ui::{
    body_font, draw_shell_icon, glyph as paint_glyph, paint_text_center, paint_text_left,
    paint_text_right, pill_button, semibold, truncate_text,
};

struct TreemapItem<'a> {
    node: Option<&'a AnalysisNode>,
    name: String,
    path: PathBuf,
    size: u64,
    is_dir: bool,
}

struct HoverInfo {
    name: String,
    path: PathBuf,
    size: u64,
    is_dir: bool,
}

pub fn draw_analysis(app: &mut App, ui: &mut Ui, w: f32, h: f32) {
    let root = match app.active().location.clone() {
        Location::Analysis(p) => p,
        _ => return,
    };
    let need = match &app.analysis {
        Some(a) => a.root != root || a.status == AnalysisStatus::Idle,
        None => true,
    };
    if need {
        app.ensure_analysis(&root);
    }
    let Some(mut analysis) = app.analysis.take() else {
        return;
    };
    let theme = app.theme.clone();
    let origin = ui.max_rect().min;
    let mut rescan = false;
    let mut cancel = false;
    let mut open_folder = false;
    let mut toggle_graphical = false;
    let graphical = app.config.analysis_graphical;
    let mut drive_chip: Option<PathBuf> = None;
    let mut new_focus: Option<PathBuf> = None;
    let mut open_file: Option<PathBuf> = None;
    let mut reveal_file: Option<PathBuf> = None;
    let mut copy_path: Option<PathBuf> = None;

    // Header
    paint_text_left(
        ui,
        Rect::from_min_size(Pos2::new(origin.x + 24.0, origin.y + 8.0), Vec2::new(w - 320.0, 28.0)),
        "Disk Analysis",
        semibold(22.0),
        theme.text,
    );
    let root_label = fs::display_path(&root);
    let shown_root = truncate_text(ui, &root_label, body_font(12.0), (w - 360.0).max(120.0));
    paint_text_left(
        ui,
        Rect::from_min_size(Pos2::new(origin.x + 24.0, origin.y + 34.0), Vec2::new(w - 320.0, 18.0)),
        &shown_root,
        body_font(12.0),
        theme.text_muted,
    );

    // Header buttons
    let mut bx = origin.x + w - 24.0;
    let open_rect = Rect::from_min_size(Pos2::new(bx - 112.0, origin.y + 12.0), Vec2::new(112.0, 30.0));
    if pill_button(ui, open_rect, "Browse folder", Some(glyph::OPEN), true, false, false, &theme).clicked() {
        open_folder = true;
    }
    bx -= 120.0;
    let graph_rect = Rect::from_min_size(Pos2::new(bx - 132.0, origin.y + 12.0), Vec2::new(132.0, 30.0));
    if pill_button(ui, graph_rect, "Graphical view", Some(glyph::VIEW), true, graphical, false, &theme).clicked() {
        toggle_graphical = true;
    }
    bx -= 140.0;
    if analysis.status == AnalysisStatus::Scanning {
        let cancel_rect = Rect::from_min_size(Pos2::new(bx - 84.0, origin.y + 12.0), Vec2::new(84.0, 30.0));
        if pill_button(ui, cancel_rect, "Cancel", Some(glyph::CANCEL), true, false, false, &theme).clicked() {
            cancel = true;
        }
        bx -= 92.0;
    }
    let rescan_rect = Rect::from_min_size(Pos2::new(bx - 92.0, origin.y + 12.0), Vec2::new(92.0, 30.0));
    if pill_button(ui, rescan_rect, "Rescan", Some(glyph::REFRESH), true, true, false, &theme).clicked() {
        rescan = true;
    }

    // Drive chips
    let mut cx = origin.x + 24.0;
    let drives = app.drives.clone();
    for d in &drives {
        let label = format!("{}:", d.letter);
        let tw = ui.painter().layout_no_wrap(label.clone(), body_font(12.5), theme.text).size().x;
        let chip = Rect::from_min_size(Pos2::new(cx, origin.y + 62.0), Vec2::new(tw + 34.0, 28.0));
        let active = root == d.path;
        let id = ui.make_persistent_id(("analysis_drive", d.letter));
        let resp = ui.interact(chip, id, Sense::click());
        if active {
            ui.painter().rect_filled(chip, 6.0, theme.accent_soft);
            ui.painter().rect_stroke(chip, 6.0, Stroke::new(1.0, theme.accent), egui::StrokeKind::Inside);
        } else if resp.hovered() {
            ui.painter().rect_filled(chip, 6.0, theme.hover);
            ui.painter().rect_stroke(chip, 6.0, Stroke::new(1.0, theme.border), egui::StrokeKind::Inside);
        } else {
            ui.painter().rect_filled(chip, 6.0, theme.card);
            ui.painter().rect_stroke(chip, 6.0, Stroke::new(1.0, theme.card_border), egui::StrokeKind::Inside);
        }
        let dot = Rect::from_min_size(Pos2::new(chip.left() + 10.0, chip.top() + 9.0), Vec2::new(10.0, 10.0));
        ui.painter().circle_filled(dot.center(), 4.0, if active { theme.accent } else { theme.text_subtle });
        paint_text_left(
            ui,
            Rect::from_min_size(Pos2::new(chip.left() + 24.0, chip.top()), Vec2::new(tw + 4.0, 28.0)),
            &label,
            body_font(12.5),
            if active { theme.accent } else { theme.text },
        );
        if resp.on_hover_text(d.display_name()).clicked() {
            drive_chip = Some(d.path.clone());
        }
        cx += chip.width() + 8.0;
    }

    // Stats cards
    let stats = [
        ("Total size", fs::format_size(analysis.bytes)),
        ("Files", fs::format_count(analysis.files as usize)),
        ("Folders", fs::format_count(analysis.dirs as usize)),
        (
            "Elapsed",
            if analysis.status == AnalysisStatus::Scanning {
                "…".to_string()
            } else {
                format!("{:.1}s", analysis.elapsed_ms as f32 / 1000.0)
            },
        ),
    ];
    let gap = 12.0;
    let card_w = ((w - 48.0 - gap * 3.0) / 4.0).max(120.0);
    for (i, (label, value)) in stats.iter().enumerate() {
        let card = Rect::from_min_size(
            Pos2::new(origin.x + 24.0 + i as f32 * (card_w + gap), origin.y + 104.0),
            Vec2::new(card_w, 64.0),
        );
        ui.painter().rect_filled(card, 8.0, theme.card);
        ui.painter().rect_stroke(card, 8.0, Stroke::new(1.0, theme.card_border), egui::StrokeKind::Inside);
        paint_text_left(
            ui,
            Rect::from_min_size(Pos2::new(card.left() + 14.0, card.top() + 9.0), Vec2::new(card.width() - 28.0, 16.0)),
            label,
            body_font(11.5),
            theme.text_muted,
        );
        paint_text_left(
            ui,
            Rect::from_min_size(Pos2::new(card.left() + 14.0, card.top() + 29.0), Vec2::new(card.width() - 28.0, 26.0)),
            value,
            semibold(17.0),
            theme.text,
        );
    }

    let body_top = origin.y + 180.0;
    let body_h = (h - 180.0 - 12.0).max(120.0);
    let body_rect = Rect::from_min_size(Pos2::new(origin.x, body_top), Vec2::new(w, body_h));

    if analysis.status == AnalysisStatus::Scanning {
        draw_scanning(ui, body_rect, &analysis, &theme, &mut cancel);
    } else if analysis.status == AnalysisStatus::Error && analysis.node.is_none() {
        draw_error(ui, body_rect, analysis.error.as_deref().unwrap_or("The scan failed."), &theme, &mut rescan);
    } else if let Some(root_node) = analysis.node.as_ref() {
        let focus_path = analysis.focus_path.clone().unwrap_or_else(|| root.clone());
        let focus_node = find_node(root_node, &focus_path).unwrap_or(root_node);
        let left_w = if graphical { ((w - 48.0 - 12.0) * 0.60).max(280.0) } else { 0.0 };
        let right_w = if graphical {
            (w - 48.0 - 12.0 - left_w).max(240.0)
        } else {
            (w - 48.0).max(240.0)
        };
        let left_rect = Rect::from_min_size(Pos2::new(origin.x + 24.0, body_top), Vec2::new(left_w, body_h));
        let right_rect = if graphical {
            Rect::from_min_size(Pos2::new(left_rect.right() + 12.0, body_top), Vec2::new(right_w, body_h))
        } else {
            Rect::from_min_size(Pos2::new(origin.x + 24.0, body_top), Vec2::new(right_w, body_h))
        };

        if graphical {
            // Left treemap card
            ui.painter().rect_filled(left_rect, 8.0, theme.card);
            ui.painter().rect_stroke(left_rect, 8.0, Stroke::new(1.0, theme.card_border), egui::StrokeKind::Inside);
            let rel = focus_path
                .strip_prefix(&root)
                .map(|p| fs::display_path(p))
                .unwrap_or_else(|_| fs::display_path(&focus_path));
            let crumb = if rel.is_empty() || rel == "\\" {
                "Root".to_string()
            } else {
                format!("Root  ›  {}", rel.replace('\\', "  ›  "))
            };
            let crumb_shown = truncate_text(ui, &crumb, semibold(12.5), (left_rect.width() - 160.0).max(80.0));
            paint_text_left(
                ui,
                Rect::from_min_size(Pos2::new(left_rect.left() + 12.0, left_rect.top() + 8.0), Vec2::new(left_rect.width() - 150.0, 28.0)),
                &crumb_shown,
                semibold(12.5),
                theme.text,
            );
            if focus_path != root {
                let up_rect = Rect::from_min_size(Pos2::new(left_rect.right() - 122.0, left_rect.top() + 8.0), Vec2::new(52.0, 26.0));
                if pill_button(ui, up_rect, "Up", None, true, false, false, &theme).clicked() {
                    let parent = focus_path
                        .parent()
                        .map(|p| p.to_path_buf())
                        .filter(|p| p.starts_with(&root))
                        .unwrap_or_else(|| root.clone());
                    new_focus = Some(parent);
                }
                let root_rect = Rect::from_min_size(Pos2::new(left_rect.right() - 64.0, left_rect.top() + 8.0), Vec2::new(56.0, 26.0));
                if pill_button(ui, root_rect, "Root", None, true, false, false, &theme).clicked() {
                    new_focus = Some(root.clone());
                }
            }
            let treemap_rect = Rect::from_min_max(
                Pos2::new(left_rect.left() + 8.0, left_rect.top() + 42.0),
                Pos2::new(left_rect.right() - 8.0, left_rect.bottom() - 8.0),
            );
            let mut hover: Option<HoverInfo> = None;
            if focus_node.children.is_empty() {
                let msg = if focus_node.is_dir { "This folder is empty" } else { "File" };
                paint_text_center(ui, treemap_rect, msg, body_font(13.0), theme.text_subtle);
            } else {
                let mut items: Vec<TreemapItem> = Vec::new();
                let mut children: Vec<&AnalysisNode> = focus_node.children.iter().filter(|c| c.size > 0).collect();
                children.sort_by(|a, b| b.size.cmp(&a.size));
                let max_items = 80usize;
                let mut other_size = 0u64;
                let mut other_count = 0usize;
                for (i, c) in children.iter().enumerate() {
                    if i < max_items {
                        items.push(TreemapItem {
                            node: Some(c),
                            name: c.name.clone(),
                            path: c.path.clone(),
                            size: c.size,
                            is_dir: c.is_dir,
                        });
                    } else {
                        other_size = other_size.saturating_add(c.size);
                        other_count += 1;
                    }
                }
                if other_count > 0 {
                    items.push(TreemapItem {
                        node: None,
                        name: format!("Other ({})", other_count),
                        path: PathBuf::new(),
                        size: other_size,
                        is_dir: false,
                    });
                }
                let rects = squarify(&items, treemap_rect);
                let pointer = ui.input(|i| i.pointer.hover_pos());
                for (idx, rect) in rects {
                    let item = &items[idx];
                    let id = ui.make_persistent_id(("treemap", focus_path.clone(), idx));
                    let resp = ui.interact(rect, id, Sense::click());
                    draw_treemap_rect(ui, rect, item, 0, idx, &theme, &mut hover, pointer);
                    if resp.hovered() {
                        ui.painter().rect_stroke(rect.shrink(1.0), 0.0, Stroke::new(1.5, theme.accent), egui::StrokeKind::Inside);
                    }
                    if resp.clicked() {
                        if let Some(node) = item.node {
                            if node.is_dir {
                                new_focus = Some(node.path.clone());
                            } else {
                                analysis.selected = Some(node.path.clone());
                            }
                        }
                    }
                    if resp.double_clicked() {
                        if let Some(node) = item.node {
                            if !node.is_dir {
                                open_file = Some(node.path.clone());
                            }
                        }
                    }
                }
            }
            if let Some(h) = &hover {
                if let Some(pt) = ui.input(|i| i.pointer.hover_pos()) {
                    draw_tooltip(ui, pt, h, root_node.size, &theme);
                }
            }
        }

        // Right panel
        ui.painter().rect_filled(right_rect, 8.0, theme.card);
        ui.painter().rect_stroke(right_rect, 8.0, Stroke::new(1.0, theme.card_border), egui::StrokeKind::Inside);
        let top_folders = analysis.top_folders.clone();
        let top_files = analysis.top_files.clone();
        let selected = analysis.selected.clone();
        let scroll_h = (right_rect.height() - 54.0).max(80.0);
        let inner_rect = Rect::from_min_max(
            Pos2::new(right_rect.left() + 10.0, right_rect.top() + 8.0),
            Pos2::new(right_rect.right() - 10.0, right_rect.top() + 8.0 + scroll_h),
        );
        ui.scope_builder(egui::UiBuilder::new().max_rect(inner_rect), |ui| {
            ScrollArea::vertical()
                .id_salt(("analysis_right_scroll", focus_path.clone()))
                .max_height(scroll_h)
                .auto_shrink([false, false])
                .show(ui, |ui| {
                    let row_w = inner_rect.width();
                    ui.set_width(row_w);
                    ui.spacing_mut().item_spacing = Vec2::new(0.0, 2.0);
                    ui.label(
                        egui::RichText::new(format!("Contents of {}", focus_node.name))
                            .font(semibold(13.0))
                            .color(theme.text),
                    );
                    ui.label(
                        egui::RichText::new("Double-click a folder to open it here")
                            .font(body_font(10.5))
                            .color(theme.text_subtle),
                    );
                    ui.add_space(2.0);
                    if focus_node.children.is_empty() {
                        ui.label(
                            egui::RichText::new("This folder is empty")
                                .font(body_font(12.0))
                                .color(theme.text_subtle),
                        );
                    } else {
                        for f in &focus_node.children {
                            let clickable = !f.path.as_os_str().is_empty();
                            let (row, resp) = ui.allocate_exact_size(Vec2::new(row_w, 36.0), Sense::click());
                            let is_sel = clickable && selected.as_ref() == Some(&f.path);
                            if is_sel {
                                ui.painter().rect_filled(row, 5.0, theme.selected);
                            } else if resp.hovered() && clickable {
                                ui.painter().rect_filled(row, 5.0, theme.hover);
                            }
                            let icon_rect = Rect::from_min_size(Pos2::new(row.left() + 8.0, row.top() + 10.0), Vec2::new(16.0, 16.0));
                            if clickable {
                                draw_shell_icon(app, ui, icon_rect, &f.path, 16, f.is_dir);
                            } else {
                                paint_glyph(
                                    ui,
                                    icon_rect,
                                    if f.is_dir { glyph::FOLDER } else { glyph::FILE },
                                    15.0,
                                    if f.is_dir { theme.accent } else { theme.text_muted },
                                );
                            }
                            let name_rect = Rect::from_min_size(
                                Pos2::new(row.left() + 32.0, row.top()),
                                Vec2::new((row.width() - 196.0).max(60.0), 36.0),
                            );
                            let shown = truncate_text(ui, &f.name, semibold(12.5), name_rect.width());
                            paint_text_left(ui, name_rect, &shown, semibold(12.5), theme.text);
                            paint_text_right(
                                ui,
                                Rect::from_min_size(Pos2::new(row.right() - 156.0, row.top()), Vec2::new(84.0, 36.0)),
                                &fs::format_size(f.size),
                                body_font(11.5),
                                theme.text_muted,
                            );
                            let pct = if focus_node.size > 0 {
                                f.size as f32 / focus_node.size as f32 * 100.0
                            } else {
                                0.0
                            };
                            paint_text_right(
                                ui,
                                Rect::from_min_size(Pos2::new(row.right() - 66.0, row.top()), Vec2::new(58.0, 36.0)),
                                &format!("{:.1}%", pct),
                                body_font(11.0),
                                theme.text_subtle,
                            );
                            if clickable {
                                if resp.clicked() {
                                    analysis.selected = Some(f.path.clone());
                                }
                                if resp.double_clicked() {
                                    if f.is_dir {
                                        new_focus = Some(f.path.clone());
                                    } else {
                                        open_file = Some(f.path.clone());
                                    }
                                }
                            }
                        }
                    }
                    ui.add_space(10.0);
                    ui.label(egui::RichText::new("Largest folders").font(semibold(13.0)).color(theme.text));
                    ui.add_space(2.0);
                    for f in top_folders.iter().take(30) {
                        let (row, resp) = ui.allocate_exact_size(Vec2::new(row_w, 42.0), Sense::click());
                        if resp.hovered() {
                            ui.painter().rect_filled(row, 5.0, theme.hover);
                        }
                        let dot = Rect::from_min_size(Pos2::new(row.left() + 8.0, row.top() + 14.0), Vec2::new(10.0, 10.0));
                        ui.painter().circle_filled(dot.center(), 4.0, theme.accent);
                        let name_rect = Rect::from_min_size(Pos2::new(row.left() + 24.0, row.top() + 3.0), Vec2::new(row.width() - 110.0, 18.0));
                        let shown = truncate_text(ui, &f.name, semibold(12.5), name_rect.width());
                        paint_text_left(ui, name_rect, &shown, semibold(12.5), theme.text);
                        let path = fs::display_path(&f.path);
                        let path_rect = Rect::from_min_size(Pos2::new(row.left() + 24.0, row.top() + 21.0), Vec2::new(row.width() - 110.0, 15.0));
                        let shown = truncate_text(ui, &path, body_font(10.5), path_rect.width());
                        paint_text_left(ui, path_rect, &shown, body_font(10.5), theme.text_subtle);
                        paint_text_right(
                            ui,
                            Rect::from_min_size(Pos2::new(row.right() - 86.0, row.top() + 3.0), Vec2::new(80.0, 18.0)),
                            &fs::format_size(f.size),
                            body_font(11.5),
                            theme.text_muted,
                        );
                        let frac = if root_node.size > 0 { f.size as f32 / root_node.size as f32 } else { 0.0 };
                        let bar = Rect::from_min_size(Pos2::new(row.left() + 24.0, row.bottom() - 4.0), Vec2::new(row.width() - 32.0, 2.0));
                        ui.painter().rect_filled(bar, 1.0, theme.drive_bar_bg);
                        ui.painter().rect_filled(
                            Rect::from_min_size(bar.min, Vec2::new((bar.width() * frac.clamp(0.0, 1.0)).max(1.0), 2.0)),
                            1.0,
                            theme.accent,
                        );
                        if resp.clicked() {
                            if find_node(root_node, &f.path).is_some() {
                                new_focus = Some(f.path.clone());
                            }
                        }
                        if resp.double_clicked() {
                            if find_node(root_node, &f.path).is_some() {
                                new_focus = Some(f.path.clone());
                            }
                        }
                    }
                    ui.add_space(10.0);
                    ui.label(egui::RichText::new("Largest files").font(semibold(13.0)).color(theme.text));
                    ui.add_space(2.0);
                    for f in top_files.iter().take(30) {
                        let (row, resp) = ui.allocate_exact_size(Vec2::new(row_w, 42.0), Sense::click());
                        let is_sel = selected.as_ref() == Some(&f.path);
                        if is_sel {
                            ui.painter().rect_filled(row, 5.0, theme.selected);
                        } else if resp.hovered() {
                            ui.painter().rect_filled(row, 5.0, theme.hover);
                        }
                        let icon_rect = Rect::from_min_size(Pos2::new(row.left() + 8.0, row.top() + 12.0), Vec2::new(16.0, 16.0));
                        draw_shell_icon(app, ui, icon_rect, &f.path, 16, false);
                        let name_rect = Rect::from_min_size(Pos2::new(row.left() + 32.0, row.top() + 3.0), Vec2::new(row.width() - 118.0, 18.0));
                        let shown = truncate_text(ui, &f.name, semibold(12.5), name_rect.width());
                        paint_text_left(ui, name_rect, &shown, semibold(12.5), theme.text);
                        let parent = f.path.parent().map(fs::display_path).unwrap_or_default();
                        let path_rect = Rect::from_min_size(Pos2::new(row.left() + 32.0, row.top() + 21.0), Vec2::new(row.width() - 118.0, 15.0));
                        let shown = truncate_text(ui, &parent, body_font(10.5), path_rect.width());
                        paint_text_left(ui, path_rect, &shown, body_font(10.5), theme.text_subtle);
                        paint_text_right(
                            ui,
                            Rect::from_min_size(Pos2::new(row.right() - 86.0, row.top() + 3.0), Vec2::new(80.0, 18.0)),
                            &fs::format_size(f.size),
                            body_font(11.5),
                            theme.text_muted,
                        );
                        if resp.clicked() {
                            analysis.selected = Some(f.path.clone());
                        }
                        if resp.double_clicked() {
                            open_file = Some(f.path.clone());
                        }
                    }
                    ui.add_space(8.0);
                });
        });

        // Bottom bar of right panel
        let bar = Rect::from_min_size(
            Pos2::new(right_rect.left() + 10.0, right_rect.bottom() - 44.0),
            Vec2::new(right_rect.width() - 20.0, 36.0),
        );
        ui.painter().line_segment(
            [Pos2::new(bar.left(), bar.top() - 4.0), Pos2::new(bar.right(), bar.top() - 4.0)],
            Stroke::new(1.0, theme.separator),
        );
        if let Some(sel) = &selected {
            let name = sel.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_else(|| fs::display_path(sel));
            let shown = truncate_text(ui, &name, body_font(11.5), (bar.width() - 240.0).max(60.0));
            paint_text_left(
                ui,
                Rect::from_min_size(Pos2::new(bar.left(), bar.top()), Vec2::new(bar.width() - 240.0, 36.0)),
                &shown,
                body_font(11.5),
                theme.text_muted,
            );
            let copy_rect = Rect::from_min_size(Pos2::new(bar.right() - 70.0, bar.top() + 4.0), Vec2::new(70.0, 28.0));
            if pill_button(ui, copy_rect, "Copy", None, true, false, false, &theme).clicked() {
                copy_path = Some(sel.clone());
            }
            let reveal_rect = Rect::from_min_size(Pos2::new(copy_rect.left() - 78.0, bar.top() + 4.0), Vec2::new(74.0, 28.0));
            if pill_button(ui, reveal_rect, "Reveal", None, true, false, false, &theme).clicked() {
                reveal_file = Some(sel.clone());
            }
            let open_rect = Rect::from_min_size(Pos2::new(reveal_rect.left() - 68.0, bar.top() + 4.0), Vec2::new(64.0, 28.0));
            if pill_button(ui, open_rect, "Open", None, true, true, false, &theme).clicked() {
                if sel.is_dir() && find_node(root_node, sel).is_some() {
                    new_focus = Some(sel.clone());
                } else {
                    open_file = Some(sel.clone());
                }
            }
        } else {
            paint_text_left(
                ui,
                Rect::from_min_size(Pos2::new(bar.left(), bar.top()), Vec2::new(bar.width(), 36.0)),
                "Click a folder to drill in  ·  Double-click a folder to open it here  ·  Double-click a file to open",
                body_font(11.5),
                theme.text_subtle,
            );
        }
    } else {
        let msg = analysis.error.as_deref().unwrap_or("No scan data yet.");
        draw_error(ui, body_rect, msg, &theme, &mut rescan);
    }

    app.analysis = Some(analysis);
    if toggle_graphical {
        app.config.analysis_graphical = !app.config.analysis_graphical;
        app.save_config();
    }
    if let Some(p) = new_focus {
        if let Some(a) = &mut app.analysis {
            a.focus_path = Some(p);
        }
    }
    if let Some(p) = drive_chip {
        app.navigate(Location::Analysis(p), true, false);
        return;
    }
    if open_folder {
        app.navigate(Location::Folder(root), true, false);
        return;
    }
    if rescan {
        app.start_analysis(root);
        return;
    }
    if cancel {
        app.cancel_analysis();
        return;
    }
    if let Some(p) = open_file {
        app.open_path(&p);
        return;
    }
    if let Some(p) = reveal_file {
        let _ = fs::open_in_windows_explorer(&p);
    }
    if let Some(p) = copy_path {
        fs::clipboard_set_text(&fs::display_path(&p));
        app.toast("Path copied");
    }
}

fn draw_scanning(ui: &mut Ui, rect: Rect, analysis: &crate::app::AnalysisState, theme: &Theme, cancel: &mut bool) {
    let card = rect.shrink2(Vec2::new(24.0, 0.0));
    ui.painter().rect_filled(card, 8.0, theme.card);
    ui.painter().rect_stroke(card, 8.0, Stroke::new(1.0, theme.card_border), egui::StrokeKind::Inside);
    let cx = card.center().x;
    let cy = card.center().y - 30.0;
    let icon_rect = Rect::from_center_size(Pos2::new(cx, cy - 42.0), Vec2::new(52.0, 52.0));
    ui.painter().circle_filled(icon_rect.center(), 28.0, theme.accent_soft);
    paint_glyph(ui, icon_rect, glyph::LIGHTNING, 26.0, theme.accent);
    paint_text_center(
        ui,
        Rect::from_min_size(Pos2::new(card.left(), cy), Vec2::new(card.width(), 28.0)),
        &format!("Scanning {}…", fs::display_path(&analysis.root)),
        semibold(17.0),
        theme.text,
    );
    let current = truncate_text(ui, &analysis.current, body_font(12.0), (card.width() - 80.0).min(620.0));
    paint_text_center(
        ui,
        Rect::from_min_size(Pos2::new(card.left(), cy + 32.0), Vec2::new(card.width(), 20.0)),
        &current,
        body_font(12.0),
        theme.text_muted,
    );
    let counts = format!(
        "{} files  ·  {} folders  ·  {}",
        fs::format_count(analysis.files as usize),
        fs::format_count(analysis.dirs as usize),
        fs::format_size(analysis.bytes)
    );
    paint_text_center(
        ui,
        Rect::from_min_size(Pos2::new(card.left(), cy + 58.0), Vec2::new(card.width(), 20.0)),
        &counts,
        body_font(13.0),
        theme.text,
    );
    let bar = Rect::from_center_size(Pos2::new(cx, cy + 98.0), Vec2::new(320.0, 5.0));
    ui.painter().rect_filled(bar, 2.5, theme.drive_bar_bg);
    let t = ui.input(|i| i.time) as f32;
    let phase = (t * 0.55).fract();
    let seg_w = 96.0;
    let x = bar.left() + (bar.width() - seg_w) * phase;
    ui.painter().rect_filled(
        Rect::from_min_size(Pos2::new(x, bar.top()), Vec2::new(seg_w, bar.height())),
        2.5,
        theme.accent,
    );
    let btn = Rect::from_center_size(Pos2::new(cx, cy + 140.0), Vec2::new(96.0, 32.0));
    if pill_button(ui, btn, "Cancel", Some(glyph::CANCEL), true, false, false, theme).clicked() {
        *cancel = true;
    }
    ui.ctx().request_repaint_after(std::time::Duration::from_millis(40));
}

fn draw_error(ui: &mut Ui, rect: Rect, message: &str, theme: &Theme, rescan: &mut bool) {
    let card = rect.shrink2(Vec2::new(24.0, 0.0));
    ui.painter().rect_filled(card, 8.0, theme.card);
    ui.painter().rect_stroke(card, 8.0, Stroke::new(1.0, theme.card_border), egui::StrokeKind::Inside);
    let cx = card.center().x;
    let cy = card.center().y - 30.0;
    let icon_rect = Rect::from_center_size(Pos2::new(cx, cy - 42.0), Vec2::new(52.0, 52.0));
    ui.painter().circle_filled(icon_rect.center(), 28.0, theme.hover);
    paint_glyph(ui, icon_rect, glyph::WARNING, 26.0, theme.danger);
    paint_text_center(
        ui,
        Rect::from_min_size(Pos2::new(card.left(), cy), Vec2::new(card.width(), 28.0)),
        "Couldn't scan this location",
        semibold(17.0),
        theme.text,
    );
    let msg = truncate_text(ui, message, body_font(12.5), (card.width() - 80.0).min(560.0));
    paint_text_center(
        ui,
        Rect::from_min_size(Pos2::new(card.left(), cy + 32.0), Vec2::new(card.width(), 20.0)),
        &msg,
        body_font(12.5),
        theme.text_muted,
    );
    let btn = Rect::from_center_size(Pos2::new(cx, cy + 86.0), Vec2::new(110.0, 32.0));
    if pill_button(ui, btn, "Try again", Some(glyph::REFRESH), true, true, false, theme).clicked() {
        *rescan = true;
    }
}

fn draw_tooltip(ui: &Ui, pointer: Pos2, hover: &HoverInfo, root_size: u64, theme: &Theme) {
    let screen = ui.ctx().screen_rect();
    let pct = if root_size > 0 { hover.size as f32 / root_size as f32 * 100.0 } else { 0.0 };
    let line1 = format!("{}  ·  {}", hover.name, fs::format_size(hover.size));
    let line2 = format!("{:.1}% of scan  ·  {}", pct, if hover.is_dir { "Folder" } else { "File" });
    let line3 = fs::display_path(&hover.path);
    let max_w = 360.0;
    let g1 = ui.painter().layout_no_wrap(line1, semibold(12.5), theme.text);
    let g2 = ui.painter().layout_no_wrap(line2, body_font(11.0), theme.text_muted);
    let g3 = ui.painter().layout(line3, body_font(10.5), theme.text_subtle, max_w - 20.0);
    let w = g1.size().x.max(g2.size().x).max(g3.size().x).min(max_w) + 20.0;
    let h = g1.size().y + g2.size().y + g3.size().y + 22.0;
    let mut pos = Pos2::new(pointer.x + 16.0, pointer.y + 18.0);
    if pos.x + w > screen.right() - 8.0 {
        pos.x = pointer.x - w - 12.0;
    }
    if pos.y + h > screen.bottom() - 8.0 {
        pos.y = pointer.y - h - 12.0;
    }
    let rect = Rect::from_min_size(pos, Vec2::new(w, h));
    let painter = ui.ctx().layer_painter(egui::LayerId::new(egui::Order::Tooltip, egui::Id::new("analysis_tooltip")));
    painter.rect_filled(rect, 6.0, theme.menu_bg);
    painter.rect_stroke(rect, 6.0, Stroke::new(1.0, theme.menu_border), egui::StrokeKind::Inside);
    let mut y = rect.top() + 8.0;
    painter.galley(Pos2::new(rect.left() + 10.0, y), g1, theme.text);
    y += 18.0;
    painter.galley(Pos2::new(rect.left() + 10.0, y), g2, theme.text_muted);
    y += 16.0;
    painter.galley(Pos2::new(rect.left() + 10.0, y), g3, theme.text_subtle);
}

fn draw_treemap_rect(
    ui: &Ui,
    rect: Rect,
    item: &TreemapItem,
    depth: usize,
    index: usize,
    theme: &Theme,
    hover: &mut Option<HoverInfo>,
    pointer: Option<Pos2>,
) {
    if rect.width() < 1.0 || rect.height() < 1.0 {
        return;
    }
    let color = treemap_color(theme, index, depth);
    ui.painter().rect_filled(rect, 0.0, color);
    ui.painter().rect_stroke(rect.shrink(0.5), 0.0, Stroke::new(1.0, with_alpha(theme.content, 180)), egui::StrokeKind::Inside);
    let text_color = contrast_text(color);
    let show_label = rect.width() > 42.0 && rect.height() > 18.0;
    let mut header_h = 0.0;
    if show_label {
        header_h = if depth == 0 { 18.0 } else { 15.0 };
        let name_rect = Rect::from_min_size(Pos2::new(rect.left() + 5.0, rect.top() + 1.0), Vec2::new((rect.width() - 10.0).max(10.0), header_h));
        let font = if depth == 0 { semibold(11.5) } else { semibold(10.0) };
        let label = if rect.width() > 120.0 {
            format!("{}  ·  {}", item.name, fs::format_size(item.size))
        } else {
            item.name.clone()
        };
        let shown = truncate_text(ui, &label, font.clone(), name_rect.width());
        paint_text_left(ui, name_rect, &shown, font, text_color);
    }
    if let Some(node) = item.node {
        if node.is_dir && depth < 3 && rect.area() > 1400.0 {
            let inner = Rect::from_min_max(
                Pos2::new(rect.left() + 2.0, rect.top() + header_h + 2.0),
                Pos2::new(rect.right() - 2.0, rect.bottom() - 2.0),
            );
            if inner.width() > 8.0 && inner.height() > 8.0 {
                let mut children: Vec<&AnalysisNode> = node.children.iter().filter(|c| c.size > 0).collect();
                children.sort_by(|a, b| b.size.cmp(&a.size));
                let max_items = 40usize;
                let mut other_size = 0u64;
                let mut other_count = 0usize;
                let mut items: Vec<TreemapItem> = Vec::new();
                for (i, c) in children.iter().enumerate() {
                    if i < max_items {
                        items.push(TreemapItem {
                            node: Some(c),
                            name: c.name.clone(),
                            path: c.path.clone(),
                            size: c.size,
                            is_dir: c.is_dir,
                        });
                    } else {
                        other_size = other_size.saturating_add(c.size);
                        other_count += 1;
                    }
                }
                if other_count > 0 {
                    items.push(TreemapItem {
                        node: None,
                        name: format!("Other ({})", other_count),
                        path: PathBuf::new(),
                        size: other_size,
                        is_dir: false,
                    });
                }
                let rects = squarify(&items, inner);
                for (ci, crect) in rects {
                    draw_treemap_rect(ui, crect, &items[ci], depth + 1, ci, theme, hover, pointer);
                }
            }
        }
    }
    if let Some(pt) = pointer {
        if rect.contains(pt) {
            *hover = Some(HoverInfo {
                name: item.name.clone(),
                path: item.path.clone(),
                size: item.size,
                is_dir: item.is_dir,
            });
        }
    }
}

fn squarify(items: &[TreemapItem], rect: Rect) -> Vec<(usize, Rect)> {
    let mut out = Vec::new();
    let total: f64 = items.iter().map(|i| i.size as f64).sum();
    if total <= 0.0 || rect.width() <= 0.0 || rect.height() <= 0.0 {
        return out;
    }
    let scale = (rect.width() as f64 * rect.height() as f64) / total;
    let areas: Vec<(usize, f64)> = items
        .iter()
        .enumerate()
        .map(|(i, it)| (i, it.size as f64 * scale))
        .filter(|(_, a)| *a > 0.0)
        .collect();
    let mut remaining = rect;
    let mut row: Vec<(usize, f64)> = Vec::new();
    let mut idx = 0usize;
    while idx < areas.len() {
        let (i, area) = areas[idx];
        if row.is_empty() {
            row.push((i, area));
            idx += 1;
            continue;
        }
        let side = remaining.width().min(remaining.height()) as f64;
        let row_sum: f64 = row.iter().map(|(_, a)| *a).sum();
        let new_sum = row_sum + area;
        let worst_old = worst_aspect(&row, row_sum, side);
        let mut trial = row.clone();
        trial.push((i, area));
        let worst_new = worst_aspect(&trial, new_sum, side);
        if worst_new <= worst_old {
            row.push((i, area));
            idx += 1;
        } else {
            layout_row(&mut out, &row, &mut remaining);
            row.clear();
        }
    }
    if !row.is_empty() {
        layout_row(&mut out, &row, &mut remaining);
    }
    out
}

fn worst_aspect(row: &[(usize, f64)], sum: f64, side: f64) -> f64 {
    if sum <= 0.0 || side <= 0.0 {
        return f64::INFINITY;
    }
    let mut max = 0.0f64;
    let mut min = f64::INFINITY;
    for (_, a) in row {
        max = max.max(*a);
        min = min.min(*a);
    }
    let s2 = sum * sum;
    let side2 = side * side;
    (side2 * max / s2).max(s2 / (side2 * min))
}

fn layout_row(out: &mut Vec<(usize, Rect)>, row: &[(usize, f64)], remaining: &mut Rect) {
    let sum: f64 = row.iter().map(|(_, a)| *a).sum();
    if sum <= 0.0 {
        return;
    }
    let w = remaining.width() as f64;
    let h = remaining.height() as f64;
    if w >= h {
        let col_w = (sum / h) as f32;
        let mut y = remaining.top();
        for (i, a) in row {
            let rh = (*a / sum * h) as f32;
            out.push((*i, Rect::from_min_size(Pos2::new(remaining.left(), y), Vec2::new(col_w, rh))));
            y += rh;
        }
        remaining.min.x += col_w;
        remaining.set_width((remaining.width() - col_w).max(0.0));
    } else {
        let row_h = (sum / w) as f32;
        let mut x = remaining.left();
        for (i, a) in row {
            let rw = (*a / sum * w) as f32;
            out.push((*i, Rect::from_min_size(Pos2::new(x, remaining.top()), Vec2::new(rw, row_h))));
            x += rw;
        }
        remaining.min.y += row_h;
        remaining.set_height((remaining.height() - row_h).max(0.0));
    }
}

fn treemap_color(theme: &Theme, index: usize, depth: usize) -> Color32 {
    const PALETTE: [[u8; 3]; 10] = [
        [86, 156, 214],
        [106, 190, 140],
        [224, 168, 92],
        [198, 120, 190],
        [104, 184, 200],
        [220, 128, 128],
        [150, 170, 220],
        [190, 190, 110],
        [130, 200, 170],
        [210, 150, 180],
    ];
    let p = PALETTE[index % PALETTE.len()];
    let base = Color32::from_rgb(p[0], p[1], p[2]);
    if theme.dark {
        mix(base, theme.content, 0.24 + depth as f32 * 0.08)
    } else {
        mix(base, theme.content, 0.08 + depth as f32 * 0.06)
    }
}

fn contrast_text(c: Color32) -> Color32 {
    let lum = (0.2126 * c.r() as f32 + 0.7152 * c.g() as f32 + 0.0722 * c.b() as f32) / 255.0;
    if lum > 0.58 {
        Color32::from_rgb(20, 20, 20)
    } else {
        Color32::from_rgb(255, 255, 255)
    }
}
