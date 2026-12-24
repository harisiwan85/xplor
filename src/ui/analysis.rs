use std::collections::HashSet;
use std::path::{Path, PathBuf};

use eframe::egui::{self, Color32, Pos2, Rect, ScrollArea, Sense, Shape, Stroke, Ui, Vec2};

use crate::analysis::{find_node, AnalysisNode, ExtStat};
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

struct TreeAction {
    toggle: Option<PathBuf>,
    select: Option<PathBuf>,
    focus: Option<PathBuf>,
}

const EXT_PALETTE: [[u8; 3]; 12] = [
    [224, 82, 82],
    [232, 140, 64],
    [224, 184, 72],
    [106, 178, 96],
    [72, 176, 160],
    [72, 132, 210],
    [116, 108, 206],
    [160, 96, 196],
    [206, 92, 156],
    [214, 110, 128],
    [150, 184, 82],
    [88, 164, 196],
];

const CATEGORY_COLORS: [[u8; 3]; 7] = [
    [79, 195, 247],
    [171, 71, 188],
    [255, 167, 38],
    [236, 64, 122],
    [102, 187, 106],
    [38, 198, 218],
    [120, 144, 156],
];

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
    let mut select_path: Option<PathBuf> = None;
    let mut toggle_expand: Option<PathBuf> = None;
    let mut show_large_files: Option<bool> = None;

    // ------------------------------------------------------------------
    // Header
    // ------------------------------------------------------------------
    paint_text_left(
        ui,
        Rect::from_min_size(Pos2::new(origin.x + 16.0, origin.y + 8.0), Vec2::new(190.0, 24.0)),
        "Disk Analysis",
        semibold(18.0),
        theme.text,
    );
    let root_label = fs::display_path(&root);
    let shown_root = truncate_text(ui, &root_label, body_font(11.5), (w - 520.0).max(120.0));
    paint_text_left(
        ui,
        Rect::from_min_size(Pos2::new(origin.x + 164.0, origin.y + 11.0), Vec2::new((w - 520.0).max(120.0), 20.0)),
        &shown_root,
        body_font(11.5),
        theme.text_muted,
    );

    let mut bx = origin.x + w - 16.0;
    let browse_rect = Rect::from_min_size(Pos2::new(bx - 112.0, origin.y + 8.0), Vec2::new(112.0, 28.0));
    if pill_button(ui, browse_rect, "Browse folder", Some(glyph::OPEN), true, false, false, &theme).clicked() {
        open_folder = true;
    }
    bx -= 120.0;
    let rescan_rect = Rect::from_min_size(Pos2::new(bx - 88.0, origin.y + 8.0), Vec2::new(88.0, 28.0));
    if pill_button(ui, rescan_rect, "Rescan", Some(glyph::REFRESH), true, true, false, &theme).clicked() {
        rescan = true;
    }
    bx -= 96.0;
    let view_label = if graphical { "List view" } else { "Treemap" };
    let view_rect = Rect::from_min_size(Pos2::new(bx - 100.0, origin.y + 8.0), Vec2::new(100.0, 28.0));
    if pill_button(ui, view_rect, view_label, Some(glyph::VIEW), true, false, false, &theme).clicked() {
        toggle_graphical = true;
    }

    // Drive chips
    let mut cx = origin.x + 16.0;
    let drives = app.drives.clone();
    for d in &drives {
        let label = format!("{}:", d.letter);
        let tw = ui.painter().layout_no_wrap(label.clone(), body_font(11.5), theme.text).size().x;
        let chip = Rect::from_min_size(Pos2::new(cx, origin.y + 36.0), Vec2::new(tw + 32.0, 24.0));
        let active = root == d.path;
        let id = ui.make_persistent_id(("analysis_drive", d.letter));
        let resp = ui.interact(chip, id, Sense::click());
        if active {
            ui.painter().rect_filled(chip, 5.0, theme.accent_soft);
            ui.painter().rect_stroke(chip, 5.0, Stroke::new(1.0, theme.accent), egui::StrokeKind::Inside);
        } else if resp.hovered() {
            ui.painter().rect_filled(chip, 5.0, theme.hover);
            ui.painter().rect_stroke(chip, 5.0, Stroke::new(1.0, theme.border), egui::StrokeKind::Inside);
        } else {
            ui.painter().rect_filled(chip, 5.0, theme.card);
            ui.painter().rect_stroke(chip, 5.0, Stroke::new(1.0, theme.card_border), egui::StrokeKind::Inside);
        }
        let dot = Rect::from_min_size(Pos2::new(chip.left() + 9.0, chip.top() + 8.0), Vec2::new(8.0, 8.0));
        ui.painter().circle_filled(dot.center(), 3.5, if active { theme.accent } else { theme.text_subtle });
        paint_text_left(
            ui,
            Rect::from_min_size(Pos2::new(chip.left() + 22.0, chip.top()), Vec2::new(tw + 4.0, 24.0)),
            &label,
            body_font(11.5),
            if active { theme.accent } else { theme.text },
        );
        if resp.on_hover_text(d.display_name()).clicked() {
            drive_chip = Some(d.path.clone());
        }
        cx += chip.width() + 6.0;
    }

    // ------------------------------------------------------------------
    // Layout
    // ------------------------------------------------------------------
    let body_top = origin.y + 68.0;
    let status_h = 38.0;
    let body_bottom = origin.y + h - status_h - 8.0;
    let body_h = (body_bottom - body_top).max(120.0);
    let gap = 10.0;
    let usable_w = (w - 32.0).max(300.0);
    let left_w = (usable_w * 0.24).clamp(200.0, 310.0);
    let right_w = (usable_w * 0.24).clamp(210.0, 310.0);
    let center_w = (usable_w - left_w - right_w - gap * 2.0).max(180.0);
    let left_rect = Rect::from_min_size(Pos2::new(origin.x + 16.0, body_top), Vec2::new(left_w, body_h));
    let center_rect = Rect::from_min_size(Pos2::new(left_rect.right() + gap, body_top), Vec2::new(center_w, body_h));
    let right_rect = Rect::from_min_size(Pos2::new(center_rect.right() + gap, body_top), Vec2::new(right_w, body_h));

    if analysis.status == AnalysisStatus::Scanning && analysis.node.is_none() {
        draw_scanning(ui, Rect::from_min_size(Pos2::new(origin.x + 16.0, body_top), Vec2::new(usable_w, body_h)), &analysis, &theme, &mut cancel);
    } else if analysis.status == AnalysisStatus::Error && analysis.node.is_none() {
        draw_error(ui, Rect::from_min_size(Pos2::new(origin.x + 16.0, body_top), Vec2::new(usable_w, body_h)), analysis.error.as_deref().unwrap_or("The scan failed."), &theme, &mut rescan);
    } else if let Some(root_node) = analysis.node.as_ref() {
        let focus_path = analysis.focus_path.clone().unwrap_or_else(|| root.clone());
        let focus_node = find_node(root_node, &focus_path).unwrap_or(root_node);
        let denom = app
            .drives
            .iter()
            .find(|d| d.path == root)
            .map(|d| d.total)
            .filter(|t| *t > 0)
            .unwrap_or(root_node.size)
            .max(1);

        // --------------------------------------------------------------
        // Left: folder tree
        // --------------------------------------------------------------
        draw_card(ui, left_rect, &theme);
        let tree_header = Rect::from_min_size(Pos2::new(left_rect.left() + 10.0, left_rect.top() + 6.0), Vec2::new(left_rect.width() - 20.0, 22.0));
        paint_text_left(ui, Rect::from_min_size(tree_header.min, Vec2::new(tree_header.width() - 112.0, 22.0)), "Name", body_font(11.0), theme.text_muted);
        paint_text_right(ui, Rect::from_min_size(Pos2::new(tree_header.right() - 108.0, tree_header.top()), Vec2::new(56.0, 22.0)), "Size", body_font(11.0), theme.text_muted);
        paint_text_right(ui, Rect::from_min_size(Pos2::new(tree_header.right() - 46.0, tree_header.top()), Vec2::new(46.0, 22.0)), "Percent", body_font(11.0), theme.text_muted);
        ui.painter().line_segment([Pos2::new(left_rect.left() + 8.0, left_rect.top() + 30.0), Pos2::new(left_rect.right() - 8.0, left_rect.top() + 30.0)], Stroke::new(1.0, theme.separator));
        let tree_rect = Rect::from_min_max(Pos2::new(left_rect.left() + 4.0, left_rect.top() + 32.0), Pos2::new(left_rect.right() - 4.0, left_rect.bottom() - 4.0));
        let mut tree_action = TreeAction { toggle: None, select: None, focus: None };
        ui.scope_builder(egui::UiBuilder::new().max_rect(tree_rect), |ui| {
            ScrollArea::vertical()
                .id_salt(("analysis_tree_scroll", root.clone()))
                .auto_shrink([false, false])
                .show(ui, |ui| {
                    ui.set_width(tree_rect.width());
                    ui.spacing_mut().item_spacing = Vec2::new(0.0, 0.0);
                    draw_tree_rows(app, ui, root_node, 0, denom, &analysis.expanded, analysis.selected.as_deref(), &theme, &mut tree_action);
                });
        });
        if let Some(p) = tree_action.toggle {
            toggle_expand = Some(p);
        }
        if let Some(p) = tree_action.select {
            select_path = Some(p.clone());
            if p.is_dir() {
                new_focus = Some(p);
            }
        }
        if let Some(p) = tree_action.focus {
            new_focus = Some(p);
        }

        // --------------------------------------------------------------
        // Center: treemap or contents list
        // --------------------------------------------------------------
        draw_card(ui, center_rect, &theme);
        let crumb_h = 30.0;
        let rel = focus_path
            .strip_prefix(&root)
            .map(|p| fs::display_path(p))
            .unwrap_or_else(|_| fs::display_path(&focus_path));
        let crumb = if rel.is_empty() || rel == "\\" {
            fs::display_path(&root)
        } else {
            format!("{}  ›  {}", fs::display_path(&root), rel.replace('\\', "  ›  "))
        };
        let crumb_shown = truncate_text(ui, &crumb, semibold(11.5), (center_rect.width() - 130.0).max(80.0));
        paint_text_left(
            ui,
            Rect::from_min_size(Pos2::new(center_rect.left() + 10.0, center_rect.top() + 4.0), Vec2::new(center_rect.width() - 120.0, 24.0)),
            &crumb_shown,
            semibold(11.5),
            theme.text,
        );
        if focus_path != root {
            let up_rect = Rect::from_min_size(Pos2::new(center_rect.right() - 104.0, center_rect.top() + 4.0), Vec2::new(46.0, 24.0));
            if pill_button(ui, up_rect, "Up", None, true, false, false, &theme).clicked() {
                let parent = focus_path
                    .parent()
                    .map(|p| p.to_path_buf())
                    .filter(|p| p.starts_with(&root))
                    .unwrap_or_else(|| root.clone());
                new_focus = Some(parent);
            }
            let root_rect = Rect::from_min_size(Pos2::new(center_rect.right() - 54.0, center_rect.top() + 4.0), Vec2::new(46.0, 24.0));
            if pill_button(ui, root_rect, "Root", None, true, false, false, &theme).clicked() {
                new_focus = Some(root.clone());
            }
        }
        let content_rect = Rect::from_min_max(
            Pos2::new(center_rect.left() + 6.0, center_rect.top() + crumb_h + 2.0),
            Pos2::new(center_rect.right() - 6.0, center_rect.bottom() - 6.0),
        );
        if graphical {
            let mut hover: Option<HoverInfo> = None;
            if focus_node.children.is_empty() {
                let msg = if focus_node.is_dir { "This folder is empty" } else { "File" };
                paint_text_center(ui, content_rect, msg, body_font(12.5), theme.text_subtle);
            } else {
                let mut items: Vec<TreemapItem> = Vec::new();
                let mut children: Vec<&AnalysisNode> = focus_node.children.iter().filter(|c| c.size > 0).collect();
                children.sort_by(|a, b| b.size.cmp(&a.size));
                let max_items = 300usize;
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
                let rects = squarify(&items, content_rect);
                let pointer = ui.input(|i| i.pointer.hover_pos());
                for (idx, rect) in rects {
                    let item = &items[idx];
                    let id = ui.make_persistent_id(("treemap", focus_path.clone(), idx));
                    let resp = ui.interact(rect, id, Sense::click());
                    draw_treemap_rect(app, ui, rect, item, 0, idx, idx, &theme, &mut hover, pointer);
                    if resp.hovered() {
                        ui.painter().rect_stroke(rect.shrink(1.0), 0.0, Stroke::new(1.5, theme.accent), egui::StrokeKind::Inside);
                    }
                    if resp.clicked() {
                        if let Some(node) = item.node {
                            select_path = Some(node.path.clone());
                            if node.is_dir {
                                new_focus = Some(node.path.clone());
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
        } else {
            draw_contents_list(app, ui, content_rect, focus_node, analysis.selected.as_deref(), &theme, &mut select_path, &mut new_focus, &mut open_file);
        }

        if let Some(p) = select_path.clone() {
            analysis.selected = Some(p);
        }

        // --------------------------------------------------------------
        // Right: extensions, file types, hints
        // --------------------------------------------------------------
        draw_card(ui, right_rect, &theme);
        let inner_rect = Rect::from_min_max(
            Pos2::new(right_rect.left() + 10.0, right_rect.top() + 8.0),
            Pos2::new(right_rect.right() - 10.0, right_rect.bottom() - 8.0),
        );
        ui.scope_builder(egui::UiBuilder::new().max_rect(inner_rect), |ui| {
            ScrollArea::vertical()
                .id_salt(("analysis_right_scroll", root.clone()))
                .auto_shrink([false, false])
                .show(ui, |ui| {
                    ui.set_width(inner_rect.width());
                    ui.spacing_mut().item_spacing = Vec2::new(0.0, 2.0);
                    if analysis.show_large_files {
                        ui.horizontal(|ui| {
                            ui.label(egui::RichText::new("Large Files").font(semibold(12.5)).color(theme.text));
                            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                if pill_button(ui, Rect::from_min_size(ui.cursor().min, Vec2::new(54.0, 22.0)), "Back", None, true, false, false, &theme).clicked() {
                                    show_large_files = Some(false);
                                }
                            });
                        });
                        ui.add_space(4.0);
                        let files = analysis.top_files.clone();
                        if files.is_empty() {
                            ui.label(egui::RichText::new("No large files found.").font(body_font(11.5)).color(theme.text_subtle));
                        } else {
                            for f in files.iter().take(60) {
                                let (row, resp) = ui.allocate_exact_size(Vec2::new(inner_rect.width(), 38.0), Sense::click());
                                let is_sel = analysis.selected.as_ref() == Some(&f.path);
                                if is_sel {
                                    ui.painter().rect_filled(row, 5.0, theme.selected);
                                } else if resp.hovered() {
                                    ui.painter().rect_filled(row, 5.0, theme.hover);
                                }
                                let icon_rect = Rect::from_min_size(Pos2::new(row.left() + 4.0, row.top() + 10.0), Vec2::new(16.0, 16.0));
                                draw_shell_icon(app, ui, icon_rect, &f.path, 16, false);
                                let name_rect = Rect::from_min_size(Pos2::new(row.left() + 26.0, row.top() + 2.0), Vec2::new((row.width() - 90.0).max(40.0), 18.0));
                                let shown = truncate_text(ui, &f.name, semibold(11.5), name_rect.width());
                                paint_text_left(ui, name_rect, &shown, semibold(11.5), theme.text);
                                let parent = f.path.parent().map(fs::display_path).unwrap_or_default();
                                let path_rect = Rect::from_min_size(Pos2::new(row.left() + 26.0, row.top() + 19.0), Vec2::new((row.width() - 90.0).max(40.0), 15.0));
                                let shown = truncate_text(ui, &parent, body_font(10.0), path_rect.width());
                                paint_text_left(ui, path_rect, &shown, body_font(10.0), theme.text_subtle);
                                paint_text_right(ui, Rect::from_min_size(Pos2::new(row.right() - 76.0, row.top()), Vec2::new(72.0, 38.0)), &fs::format_size(f.size), body_font(11.0), theme.text_muted);
                                if resp.clicked() {
                                    select_path = Some(f.path.clone());
                                }
                                if resp.double_clicked() {
                                    open_file = Some(f.path.clone());
                                }
                            }
                        }
                    } else {
                        // By Extension
                        ui.label(egui::RichText::new("By Extension").font(semibold(12.5)).color(theme.text));
                        ui.add_space(4.0);
                        let total = analysis.bytes.max(1);
                        let mut ext_rows: Vec<(String, u64, u64)> = analysis
                            .ext_stats
                            .iter()
                            .map(|e| (e.ext.clone(), e.size, e.count))
                            .collect();
                        let mut other_size = 0u64;
                        let mut other_count = 0u64;
                        if ext_rows.len() > 8 {
                            for (_, size, count) in ext_rows.drain(8..) {
                                other_size = other_size.saturating_add(size);
                                other_count = other_count.saturating_add(count);
                            }
                        }
                        if other_size > 0 {
                            ext_rows.push(("Others".to_string(), other_size, other_count));
                        }
                        if ext_rows.is_empty() {
                            ui.label(egui::RichText::new("No files scanned yet.").font(body_font(11.0)).color(theme.text_subtle));
                        }
                        for (i, (ext, size, _count)) in ext_rows.iter().enumerate() {
                            let (row, resp) = ui.allocate_exact_size(Vec2::new(inner_rect.width(), 24.0), Sense::click());
                            if resp.hovered() {
                                ui.painter().rect_filled(row, 4.0, theme.hover);
                            }
                            let dot = Rect::from_min_size(Pos2::new(row.left() + 4.0, row.top() + 8.0), Vec2::new(8.0, 8.0));
                            ui.painter().circle_filled(dot.center(), 3.5, ext_color(i));
                            let label = if ext == "(none)" { "(no extension)".to_string() } else if ext == "Others" { "Others".to_string() } else { format!(".{}", ext) };
                            let name_rect = Rect::from_min_size(Pos2::new(row.left() + 18.0, row.top()), Vec2::new((row.width() - 112.0).max(30.0), 24.0));
                            let shown = truncate_text(ui, &label, body_font(11.0), name_rect.width());
                            paint_text_left(ui, name_rect, &shown, body_font(11.0), theme.text);
                            paint_text_right(ui, Rect::from_min_size(Pos2::new(row.right() - 94.0, row.top()), Vec2::new(54.0, 24.0)), &fs::format_size(*size), body_font(10.5), theme.text_muted);
                            let pct = *size as f32 / total as f32 * 100.0;
                            paint_text_right(ui, Rect::from_min_size(Pos2::new(row.right() - 38.0, row.top()), Vec2::new(38.0, 24.0)), &format!("{:.1}%", pct), body_font(10.0), theme.text_subtle);
                        }
                        ui.add_space(10.0);

                        // File Types donut
                        ui.label(egui::RichText::new("File Types").font(semibold(12.5)).color(theme.text));
                        ui.add_space(4.0);
                        let mut cats = [0u64; 7];
                        for e in &analysis.ext_stats {
                            cats[file_category(&e.ext)] = cats[file_category(&e.ext)].saturating_add(e.size);
                        }
                        let cat_total: u64 = cats.iter().sum();
                        let donut_rect = Rect::from_min_size(Pos2::new(inner_rect.left(), ui.cursor().top()), Vec2::new(inner_rect.width(), 84.0));
                        let center = Pos2::new(donut_rect.left() + 48.0, donut_rect.center().y);
                        let mut segments: Vec<(f32, Color32)> = Vec::new();
                        for (i, size) in cats.iter().enumerate() {
                            if *size > 0 {
                                segments.push((*size as f32, Color32::from_rgb(CATEGORY_COLORS[i][0], CATEGORY_COLORS[i][1], CATEGORY_COLORS[i][2])));
                            }
                        }
                        draw_donut(ui, center, 34.0, 21.0, &segments, &theme);
                        let selected_size = analysis
                            .selected
                            .as_ref()
                            .and_then(|p| find_node(root_node, p))
                            .map(|n| n.size)
                            .unwrap_or(0);
                        let legend_x = donut_rect.left() + 98.0;
                        let legend_w = (donut_rect.width() - 100.0).max(60.0);
                        let mut ly = donut_rect.top() + 4.0;
                        let legend = [
                            ("Total Files", fs::format_count(analysis.files as usize)),
                            ("Total Size", fs::format_size(analysis.bytes)),
                            ("Selected", if selected_size > 0 { fs::format_size(selected_size) } else { "0 Bytes".to_string() }),
                        ];
                        for (label, value) in legend {
                            paint_text_left(ui, Rect::from_min_size(Pos2::new(legend_x, ly), Vec2::new(legend_w, 16.0)), label, body_font(10.0), theme.text_subtle);
                            paint_text_left(ui, Rect::from_min_size(Pos2::new(legend_x, ly + 14.0), Vec2::new(legend_w, 16.0)), &value, semibold(11.0), theme.text);
                            ly += 26.0;
                        }
                        let _ = cat_total;
                        ui.add_space(84.0);
                        ui.add_space(6.0);

                        // Hints
                        ui.label(egui::RichText::new("Hints").font(semibold(12.5)).color(theme.text));
                        ui.add_space(4.0);
                        let hint_rect = Rect::from_min_size(Pos2::new(inner_rect.left(), ui.cursor().top()), Vec2::new(inner_rect.width(), 84.0));
                        ui.painter().rect_filled(hint_rect, 6.0, theme.field);
                        ui.painter().rect_stroke(hint_rect, 6.0, Stroke::new(1.0, theme.card_border), egui::StrokeKind::Inside);
                        let warn_rect = Rect::from_min_size(Pos2::new(hint_rect.left() + 10.0, hint_rect.top() + 12.0), Vec2::new(20.0, 20.0));
                        paint_glyph(ui, warn_rect, glyph::WARNING, 16.0, Color32::from_rgb(232, 168, 64));
                        paint_text_left(ui, Rect::from_min_size(Pos2::new(hint_rect.left() + 36.0, hint_rect.top() + 10.0), Vec2::new(hint_rect.width() - 46.0, 18.0)), "Large files detected", semibold(11.5), theme.text);
                        let hint_text = "Review before deleting. These items take up significant space.";
                        let shown = truncate_text(ui, hint_text, body_font(10.0), hint_rect.width() - 46.0);
                        paint_text_left(ui, Rect::from_min_size(Pos2::new(hint_rect.left() + 36.0, hint_rect.top() + 28.0), Vec2::new(hint_rect.width() - 46.0, 16.0)), &shown, body_font(10.0), theme.text_muted);
                        let btn_rect = Rect::from_min_size(Pos2::new(hint_rect.left() + 10.0, hint_rect.bottom() - 28.0), Vec2::new((hint_rect.width() - 20.0).min(140.0), 22.0));
                        if pill_button(ui, btn_rect, "Show Large Files", None, true, false, false, &theme).clicked() {
                            show_large_files = Some(true);
                        }
                        ui.add_space(84.0);
                        ui.add_space(6.0);

                        // Selected actions
                        if let Some(sel) = analysis.selected.clone() {
                            let name = sel.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_else(|| fs::display_path(&sel));
                            ui.label(egui::RichText::new("Selected").font(semibold(12.5)).color(theme.text));
                            ui.add_space(2.0);
                            let shown = truncate_text(ui, &name, body_font(11.0), inner_rect.width());
                            ui.label(egui::RichText::new(shown).font(body_font(11.0)).color(theme.text_muted));
                            ui.add_space(4.0);
                            ui.horizontal(|ui| {
                                if pill_button(ui, Rect::from_min_size(ui.cursor().min, Vec2::new(54.0, 24.0)), "Open", None, true, true, false, &theme).clicked() {
                                    if sel.is_dir() && find_node(root_node, &sel).is_some() {
                                        new_focus = Some(sel.clone());
                                    } else {
                                        open_file = Some(sel.clone());
                                    }
                                }
                                if pill_button(ui, Rect::from_min_size(ui.cursor().min, Vec2::new(58.0, 24.0)), "Reveal", None, true, false, false, &theme).clicked() {
                                    reveal_file = Some(sel.clone());
                                }
                                if pill_button(ui, Rect::from_min_size(ui.cursor().min, Vec2::new(50.0, 24.0)), "Copy", None, true, false, false, &theme).clicked() {
                                    copy_path = Some(sel.clone());
                                }
                            });
                        }
                    }
                });
        });
    } else {
        let msg = analysis.error.as_deref().unwrap_or("No scan data yet.");
        draw_error(ui, Rect::from_min_size(Pos2::new(origin.x + 16.0, body_top), Vec2::new(usable_w, body_h)), msg, &theme, &mut rescan);
    }

    // ------------------------------------------------------------------
    // Bottom status bar
    // ------------------------------------------------------------------
    let status_rect = Rect::from_min_size(Pos2::new(origin.x + 16.0, origin.y + h - status_h), Vec2::new(usable_w, status_h - 4.0));
    draw_status_bar(ui, status_rect, &analysis, &theme, &mut cancel, &mut rescan);

    // Apply actions
    if let Some(p) = toggle_expand {
        if analysis.expanded.contains(&p) {
            analysis.expanded.remove(&p);
        } else {
            analysis.expanded.insert(p);
        }
    }
    if let Some(p) = select_path {
        analysis.selected = Some(p);
    }
    if let Some(v) = show_large_files {
        analysis.show_large_files = v;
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

fn draw_card(ui: &Ui, rect: Rect, theme: &Theme) {
    ui.painter().rect_filled(rect, 8.0, theme.card);
    ui.painter().rect_stroke(rect, 8.0, Stroke::new(1.0, theme.card_border), egui::StrokeKind::Inside);
}

fn draw_tree_rows(
    app: &mut App,
    ui: &mut Ui,
    node: &AnalysisNode,
    depth: usize,
    denom: u64,
    expanded: &HashSet<PathBuf>,
    selected: Option<&Path>,
    theme: &Theme,
    action: &mut TreeAction,
) {
    let row_w = ui.available_width();
    let (row, resp) = ui.allocate_exact_size(Vec2::new(row_w, 24.0), Sense::click());
    let is_sel = selected == Some(node.path.as_path());
    if is_sel {
        ui.painter().rect_filled(row, 4.0, theme.selected);
    } else if resp.hovered() {
        ui.painter().rect_filled(row, 4.0, theme.hover);
    }
    let indent = 4.0 + depth as f32 * 13.0;
    let has_children = node.is_dir && node.children.iter().any(|c| c.is_dir && !c.path.as_os_str().is_empty());
    let is_expanded = expanded.contains(&node.path);
    if node.is_dir && has_children {
        let chev_rect = Rect::from_min_size(Pos2::new(row.left() + indent, row.top()), Vec2::new(14.0, 24.0));
        paint_glyph(ui, chev_rect, if is_expanded { glyph::CHEVRON_DOWN } else { glyph::CHEVRON_RIGHT }, 8.0, theme.text_muted);
    }
    let icon_rect = Rect::from_min_size(Pos2::new(row.left() + indent + 15.0, row.top() + 4.0), Vec2::new(16.0, 16.0));
    if !node.path.as_os_str().is_empty() {
        draw_shell_icon(app, ui, icon_rect, &node.path, 16, node.is_dir);
    } else {
        paint_glyph(ui, icon_rect, if node.is_dir { glyph::FOLDER } else { glyph::FILE }, 14.0, theme.text_muted);
    }
    let name_left = indent + 35.0;
    let name_w = (row_w - name_left - 112.0).max(30.0);
    let name_rect = Rect::from_min_size(Pos2::new(row.left() + name_left, row.top()), Vec2::new(name_w, 24.0));
    let shown = truncate_text(ui, &node.name, body_font(11.0), name_rect.width());
    paint_text_left(ui, name_rect, &shown, body_font(11.0), theme.text);
    paint_text_right(ui, Rect::from_min_size(Pos2::new(row.right() - 108.0, row.top()), Vec2::new(56.0, 24.0)), &fs::format_size(node.size), body_font(10.5), theme.text_muted);
    let pct = if denom > 0 { node.size as f32 / denom as f32 * 100.0 } else { 0.0 };
    paint_text_right(ui, Rect::from_min_size(Pos2::new(row.right() - 46.0, row.top()), Vec2::new(42.0, 24.0)), &format!("{:.1}%", pct), body_font(10.0), theme.text_subtle);
    let bar = Rect::from_min_size(Pos2::new(row.right() - 46.0, row.top() + 18.0), Vec2::new(42.0, 3.0));
    ui.painter().rect_filled(bar, 1.5, theme.drive_bar_bg);
    ui.painter().rect_filled(Rect::from_min_size(bar.min, Vec2::new((bar.width() * (pct / 100.0).clamp(0.0, 1.0)).max(1.0), 3.0)), 1.5, Color32::from_rgb(232, 140, 64));

    if resp.clicked() {
        let on_chevron = resp
            .interact_pointer_pos()
            .map(|p| p.x <= row.left() + indent + 16.0)
            .unwrap_or(false);
        if node.is_dir && has_children && on_chevron {
            action.toggle = Some(node.path.clone());
        } else {
            action.select = Some(node.path.clone());
            if node.is_dir {
                action.focus = Some(node.path.clone());
            }
        }
    }
    if resp.double_clicked() && node.is_dir && has_children {
        action.toggle = Some(node.path.clone());
    }

    if node.is_dir && is_expanded {
        for child in node.children.iter().filter(|c| c.is_dir && !c.path.as_os_str().is_empty()) {
            draw_tree_rows(app, ui, child, depth + 1, denom, expanded, selected, theme, action);
        }
    }
}

fn draw_contents_list(
    app: &mut App,
    ui: &mut Ui,
    rect: Rect,
    node: &AnalysisNode,
    selected: Option<&Path>,
    theme: &Theme,
    select_path: &mut Option<PathBuf>,
    new_focus: &mut Option<PathBuf>,
    open_file: &mut Option<PathBuf>,
) {
    ui.scope_builder(egui::UiBuilder::new().max_rect(rect), |ui| {
        ScrollArea::vertical()
            .id_salt(("analysis_contents", node.path.clone()))
            .auto_shrink([false, false])
            .show(ui, |ui| {
                ui.set_width(rect.width());
                ui.spacing_mut().item_spacing = Vec2::new(0.0, 1.0);
                if node.children.is_empty() {
                    ui.label(egui::RichText::new("This folder is empty").font(body_font(11.5)).color(theme.text_subtle));
                    return;
                }
                for f in &node.children {
                    let clickable = !f.path.as_os_str().is_empty();
                    let (row, resp) = ui.allocate_exact_size(Vec2::new(rect.width(), 30.0), Sense::click());
                    let is_sel = clickable && selected == Some(f.path.as_path());
                    if is_sel {
                        ui.painter().rect_filled(row, 4.0, theme.selected);
                    } else if resp.hovered() && clickable {
                        ui.painter().rect_filled(row, 4.0, theme.hover);
                    }
                    let icon_rect = Rect::from_min_size(Pos2::new(row.left() + 6.0, row.top() + 7.0), Vec2::new(16.0, 16.0));
                    if clickable {
                        draw_shell_icon(app, ui, icon_rect, &f.path, 16, f.is_dir);
                    } else {
                        paint_glyph(ui, icon_rect, if f.is_dir { glyph::FOLDER } else { glyph::FILE }, 14.0, theme.text_muted);
                    }
                    let name_rect = Rect::from_min_size(Pos2::new(row.left() + 28.0, row.top()), Vec2::new((row.width() - 170.0).max(40.0), 30.0));
                    let shown = truncate_text(ui, &f.name, body_font(11.5), name_rect.width());
                    paint_text_left(ui, name_rect, &shown, body_font(11.5), theme.text);
                    paint_text_right(ui, Rect::from_min_size(Pos2::new(row.right() - 132.0, row.top()), Vec2::new(72.0, 30.0)), &fs::format_size(f.size), body_font(10.5), theme.text_muted);
                    let pct = if node.size > 0 { f.size as f32 / node.size as f32 * 100.0 } else { 0.0 };
                    paint_text_right(ui, Rect::from_min_size(Pos2::new(row.right() - 54.0, row.top()), Vec2::new(50.0, 30.0)), &format!("{:.1}%", pct), body_font(10.0), theme.text_subtle);
                    if clickable {
                        if resp.clicked() {
                            *select_path = Some(f.path.clone());
                        }
                        if resp.double_clicked() {
                            if f.is_dir {
                                *new_focus = Some(f.path.clone());
                            } else {
                                *open_file = Some(f.path.clone());
                            }
                        }
                    }
                }
            });
    });
}

fn draw_scanning(ui: &mut Ui, rect: Rect, analysis: &crate::app::AnalysisState, theme: &Theme, cancel: &mut bool) {
    let card = rect;
    draw_card(ui, card, theme);
    let cx = card.center().x;
    let cy = card.center().y - 30.0;
    let icon_rect = Rect::from_center_size(Pos2::new(cx, cy - 42.0), Vec2::new(52.0, 52.0));
    ui.painter().circle_filled(icon_rect.center(), 28.0, theme.accent_soft);
    paint_glyph(ui, icon_rect, glyph::LIGHTNING, 26.0, theme.accent);
    paint_text_center(
        ui,
        Rect::from_min_size(Pos2::new(card.left(), cy), Vec2::new(card.width(), 28.0)),
        &format!("Scanning {}…", fs::display_path(&analysis.root)),
        semibold(16.0),
        theme.text,
    );
    let current = truncate_text(ui, &analysis.current, body_font(11.5), (card.width() - 80.0).min(620.0));
    paint_text_center(
        ui,
        Rect::from_min_size(Pos2::new(card.left(), cy + 32.0), Vec2::new(card.width(), 20.0)),
        &current,
        body_font(11.5),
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
        body_font(12.0),
        theme.text,
    );
    let bar = Rect::from_center_size(Pos2::new(cx, cy + 98.0), Vec2::new(320.0, 5.0));
    ui.painter().rect_filled(bar, 2.5, theme.drive_bar_bg);
    let t = ui.input(|i| i.time) as f32;
    let phase = (t * 0.55).fract();
    let seg_w = 96.0;
    let x = bar.left() + (bar.width() - seg_w) * phase;
    ui.painter().rect_filled(Rect::from_min_size(Pos2::new(x, bar.top()), Vec2::new(seg_w, bar.height())), 2.5, theme.accent);
    let btn = Rect::from_center_size(Pos2::new(cx, cy + 140.0), Vec2::new(96.0, 30.0));
    if pill_button(ui, btn, "Cancel", Some(glyph::CANCEL), true, false, false, theme).clicked() {
        *cancel = true;
    }
    ui.ctx().request_repaint_after(std::time::Duration::from_millis(40));
}

fn draw_error(ui: &mut Ui, rect: Rect, message: &str, theme: &Theme, rescan: &mut bool) {
    draw_card(ui, rect, theme);
    let cx = rect.center().x;
    let cy = rect.center().y - 30.0;
    let icon_rect = Rect::from_center_size(Pos2::new(cx, cy - 42.0), Vec2::new(52.0, 52.0));
    ui.painter().circle_filled(icon_rect.center(), 28.0, theme.hover);
    paint_glyph(ui, icon_rect, glyph::WARNING, 26.0, theme.danger);
    paint_text_center(ui, Rect::from_min_size(Pos2::new(rect.left(), cy), Vec2::new(rect.width(), 28.0)), "Couldn't scan this location", semibold(16.0), theme.text);
    let msg = truncate_text(ui, message, body_font(11.5), (rect.width() - 80.0).min(560.0));
    paint_text_center(ui, Rect::from_min_size(Pos2::new(rect.left(), cy + 32.0), Vec2::new(rect.width(), 20.0)), &msg, body_font(11.5), theme.text_muted);
    let btn = Rect::from_center_size(Pos2::new(cx, cy + 86.0), Vec2::new(110.0, 30.0));
    if pill_button(ui, btn, "Try again", Some(glyph::REFRESH), true, true, false, theme).clicked() {
        *rescan = true;
    }
}

fn draw_status_bar(ui: &mut Ui, rect: Rect, analysis: &crate::app::AnalysisState, theme: &Theme, cancel: &mut bool, rescan: &mut bool) {
    draw_card(ui, rect, theme);
    let scanning = analysis.status == AnalysisStatus::Scanning;
    let icon_rect = Rect::from_min_size(Pos2::new(rect.left() + 10.0, rect.top() + 8.0), Vec2::new(18.0, 18.0));
    paint_glyph(ui, icon_rect, if scanning { glyph::LIGHTNING } else { glyph::CHECK }, 14.0, if scanning { theme.accent } else { Color32::from_rgb(96, 180, 110) });
    let status_text = if scanning {
        format!("Scanning {}", fs::display_path(&analysis.root))
    } else if analysis.cancelled {
        "Scan cancelled".to_string()
    } else {
        "Scan complete".to_string()
    };
    let status_w = 190.0;
    paint_text_left(ui, Rect::from_min_size(Pos2::new(rect.left() + 32.0, rect.top()), Vec2::new(status_w, rect.height())), &status_text, body_font(11.0), theme.text);
    let bar_x = rect.left() + 32.0 + status_w + 6.0;
    let bar_w = (rect.width() - status_w - 430.0).max(80.0);
    let bar = Rect::from_min_size(Pos2::new(bar_x, rect.center().y - 2.5), Vec2::new(bar_w, 5.0));
    ui.painter().rect_filled(bar, 2.5, theme.drive_bar_bg);
    if scanning {
        let t = ui.input(|i| i.time) as f32;
        let phase = (t * 0.55).fract();
        let seg_w = (bar.width() * 0.28).max(40.0);
        let x = bar.left() + (bar.width() - seg_w) * phase;
        ui.painter().rect_filled(Rect::from_min_size(Pos2::new(x, bar.top()), Vec2::new(seg_w, bar.height())), 2.5, theme.accent);
        ui.ctx().request_repaint_after(std::time::Duration::from_millis(40));
    } else {
        ui.painter().rect_filled(bar, 2.5, Color32::from_rgb(96, 180, 110));
    }
    let elapsed_ms = if scanning {
        analysis.started.elapsed().as_millis() as u64
    } else {
        analysis.elapsed_ms
    };
    let secs = elapsed_ms / 1000;
    let elapsed = format!("{:02}:{:02}", secs / 60, secs % 60);
    let stats = [
        ("Elapsed", elapsed),
        ("Files", fs::format_count(analysis.files as usize)),
        ("Folders", fs::format_count(analysis.dirs as usize)),
        ("Size", fs::format_size(analysis.bytes)),
    ];
    let mut sx = rect.right() - 86.0;
    for (label, value) in stats.iter().rev() {
        let text = format!("{}: {}", label, value);
        let tw = ui.painter().layout_no_wrap(text.clone(), body_font(10.5), theme.text_muted).size().x;
        let x = sx - tw;
        paint_text_left(ui, Rect::from_min_size(Pos2::new(x, rect.top()), Vec2::new(tw + 2.0, rect.height())), &text, body_font(10.5), theme.text_muted);
        sx = x - 14.0;
    }
    let btn_rect = Rect::from_min_size(Pos2::new(rect.right() - 78.0, rect.top() + 5.0), Vec2::new(70.0, 24.0));
    if scanning {
        if pill_button(ui, btn_rect, "Cancel", None, true, false, false, theme).clicked() {
            *cancel = true;
        }
    } else if pill_button(ui, btn_rect, "Rescan", None, true, false, false, theme).clicked() {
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
    let g1 = ui.painter().layout_no_wrap(line1, semibold(11.5), theme.text);
    let g2 = ui.painter().layout_no_wrap(line2, body_font(10.5), theme.text_muted);
    let g3 = ui.painter().layout(line3, body_font(10.0), theme.text_subtle, max_w - 20.0);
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
    app: &mut App,
    ui: &Ui,
    rect: Rect,
    item: &TreemapItem,
    depth: usize,
    index: usize,
    base_index: usize,
    theme: &Theme,
    hover: &mut Option<HoverInfo>,
    pointer: Option<Pos2>,
) {
    if rect.width() < 1.0 || rect.height() < 1.0 {
        return;
    }
    let color = treemap_color(theme, base_index, depth, index);
    ui.painter().rect_filled(rect, 0.0, color);
    ui.painter().rect_stroke(rect.shrink(0.5), 0.0, Stroke::new(1.0, with_alpha(theme.content, 150)), egui::StrokeKind::Inside);
    let text_color = contrast_text(color);
    let show_label = rect.width() > 42.0 && rect.height() > 18.0;
    let big = depth == 0 && rect.width() > 96.0 && rect.height() > 64.0;
    let mut header_h = 0.0;
    if show_label {
        if big {
            header_h = 42.0;
            let name_rect = Rect::from_min_size(Pos2::new(rect.left() + 8.0, rect.top() + 5.0), Vec2::new((rect.width() - 16.0).max(10.0), 18.0));
            let shown = truncate_text(ui, &item.name, semibold(12.5), name_rect.width());
            paint_text_left(ui, name_rect, &shown, semibold(12.5), text_color);
            let size_rect = Rect::from_min_size(Pos2::new(rect.left() + 8.0, rect.top() + 22.0), Vec2::new((rect.width() - 16.0).max(10.0), 16.0));
            paint_text_left(ui, size_rect, &fs::format_size(item.size), body_font(11.0), with_alpha(text_color, 220));
        } else {
            header_h = if depth == 0 { 18.0 } else { 15.0 };
            let name_rect = Rect::from_min_size(Pos2::new(rect.left() + 5.0, rect.top() + 1.0), Vec2::new((rect.width() - 10.0).max(10.0), header_h));
            let font = if depth == 0 { semibold(11.0) } else { semibold(9.5) };
            let label = if rect.width() > 120.0 {
                format!("{}  ·  {}", item.name, fs::format_size(item.size))
            } else {
                item.name.clone()
            };
            let shown = truncate_text(ui, &label, font.clone(), name_rect.width());
            paint_text_left(ui, name_rect, &shown, font, text_color);
        }
    }
    if let Some(node) = item.node {
        if node.is_dir && depth < 4 && rect.area() > 1200.0 {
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
                    draw_treemap_rect(app, ui, crect, &items[ci], depth + 1, ci, base_index, theme, hover, pointer);
                }
            }
        }
    }
    if big {
        let icon_size = if rect.height() > 150.0 { 40.0 } else if rect.height() > 100.0 { 30.0 } else { 22.0 };
        let icon_rect = Rect::from_min_size(Pos2::new(rect.left() + 10.0, rect.bottom() - icon_size - 10.0), Vec2::new(icon_size, icon_size));
        if icon_rect.top() > rect.top() + header_h {
            if !item.path.as_os_str().is_empty() {
                draw_shell_icon(app, ui, icon_rect, &item.path, icon_size as u32, item.is_dir);
            } else {
                paint_glyph(ui, icon_rect, if item.is_dir { glyph::FOLDER } else { glyph::FILE }, icon_size * 0.7, with_alpha(text_color, 200));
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
        let old_w = remaining.width();
        remaining.min.x += col_w;
        remaining.set_width((old_w - col_w).max(0.0));
    } else {
        let row_h = (sum / w) as f32;
        let mut x = remaining.left();
        for (i, a) in row {
            let rw = (*a / sum * w) as f32;
            out.push((*i, Rect::from_min_size(Pos2::new(x, remaining.top()), Vec2::new(rw, row_h))));
            x += rw;
        }
        let old_h = remaining.height();
        remaining.min.y += row_h;
        remaining.set_height((old_h - row_h).max(0.0));
    }
}

fn treemap_color(theme: &Theme, base_index: usize, depth: usize, child_index: usize) -> Color32 {
    const PALETTE: [[u8; 3]; 12] = [
        [196, 58, 52],
        [214, 112, 38],
        [208, 158, 48],
        [72, 148, 78],
        [48, 148, 136],
        [52, 108, 186],
        [92, 88, 176],
        [132, 68, 158],
        [168, 68, 128],
        [196, 88, 112],
        [118, 158, 58],
        [58, 146, 176],
    ];
    let p = PALETTE[base_index % PALETTE.len()];
    let base = Color32::from_rgb(p[0], p[1], p[2]);
    let variation = (child_index % 4) as f32 * 0.018;
    if theme.dark {
        mix(base, theme.content, depth as f32 * 0.055 + variation)
    } else {
        mix(base, theme.content, 0.04 + depth as f32 * 0.045 + variation)
    }
}

fn contrast_text(c: Color32) -> Color32 {
    let lum = (0.2126 * c.r() as f32 + 0.7152 * c.g() as f32 + 0.0722 * c.b() as f32) / 255.0;
    if lum > 0.62 {
        Color32::from_rgb(20, 20, 20)
    } else {
        Color32::from_rgb(255, 255, 255)
    }
}

fn ext_color(i: usize) -> Color32 {
    let p = EXT_PALETTE[i % EXT_PALETTE.len()];
    Color32::from_rgb(p[0], p[1], p[2])
}

fn file_category(ext: &str) -> usize {
    let e = ext.trim_start_matches('.').to_lowercase();
    if fs::is_image_ext(&e) {
        0
    } else if fs::is_video_ext(&e) {
        1
    } else if fs::is_text_ext(&e)
        || matches!(
            e.as_str(),
            "pdf" | "doc" | "docx" | "xls" | "xlsx" | "ppt" | "pptx" | "epub" | "mobi" | "rtf" | "odt" | "ods" | "odp"
        )
    {
        2
    } else if fs::is_audio_ext(&e) {
        3
    } else if fs::is_archive_ext(&e) {
        4
    } else if fs::is_code_ext(&e) {
        5
    } else {
        6
    }
}

fn draw_donut(ui: &Ui, center: Pos2, outer: f32, inner: f32, segments: &[(f32, Color32)], theme: &Theme) {
    let total: f32 = segments.iter().map(|(v, _)| *v).sum();
    if total <= 0.0 {
        draw_ring(ui, center, outer, inner, theme.drive_bar_bg);
        return;
    }
    let mut start = -std::f32::consts::FRAC_PI_2;
    let steps = 72usize;
    for (frac, color) in segments {
        let sweep = (*frac / total) * std::f32::consts::TAU;
        let seg_steps = ((sweep / std::f32::consts::TAU * steps as f32).ceil() as usize).max(1);
        for s in 0..seg_steps {
            let a0 = start + sweep * s as f32 / seg_steps as f32;
            let a1 = start + sweep * (s + 1) as f32 / seg_steps as f32;
            let p0 = center + Vec2::new(a0.cos(), a0.sin()) * outer;
            let p1 = center + Vec2::new(a1.cos(), a1.sin()) * outer;
            let p2 = center + Vec2::new(a1.cos(), a1.sin()) * inner;
            let p3 = center + Vec2::new(a0.cos(), a0.sin()) * inner;
            ui.painter().add(Shape::convex_polygon(vec![p0, p1, p2, p3], *color, Stroke::NONE));
        }
        start += sweep;
    }
    ui.painter().circle_filled(center, inner, theme.card);
}

fn draw_ring(ui: &Ui, center: Pos2, outer: f32, inner: f32, color: Color32) {
    let mut start = -std::f32::consts::FRAC_PI_2;
    let steps = 72usize;
    for s in 0..steps {
        let a0 = start + std::f32::consts::TAU * s as f32 / steps as f32;
        let a1 = start + std::f32::consts::TAU * (s + 1) as f32 / steps as f32;
        let p0 = center + Vec2::new(a0.cos(), a0.sin()) * outer;
        let p1 = center + Vec2::new(a1.cos(), a1.sin()) * outer;
        let p2 = center + Vec2::new(a1.cos(), a1.sin()) * inner;
        let p3 = center + Vec2::new(a0.cos(), a0.sin()) * inner;
        ui.painter().add(Shape::convex_polygon(vec![p0, p1, p2, p3], color, Stroke::NONE));
    }
}
