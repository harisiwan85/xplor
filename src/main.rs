#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod analysis;
mod app;
mod fs;
mod icons;
mod theme;
mod ui;
mod win;

use std::path::PathBuf;
use std::sync::Arc;

use eframe::egui::{self, FontData, FontDefinitions, FontFamily};

fn load_font(file: &str) -> Option<Arc<FontData>> {
    let path = format!("C:\\Windows\\Fonts\\{}", file);
    std::fs::read(path).ok().map(|bytes| Arc::new(FontData::from_owned(bytes)))
}

fn setup_fonts(ctx: &egui::Context) {
    let mut fonts = FontDefinitions::default();
    let mut add = |name: &str, file: &str| -> bool {
        if let Some(data) = load_font(file) {
            fonts.font_data.insert(name.to_string(), data);
            true
        } else {
            false
        }
    };
    let has_var = add("segoe_var", "SegUIVar.ttf");
    let has_regular = add("segoe", "segoeui.ttf");
    let has_semilight = add("segoe_sl", "segoeuisl.ttf");
    let has_semibold = add("segoe_sb", "seguisb.ttf");
    let has_icons = add("icons", "SegoeIcons.ttf");
    let has_mono = add("consola", "consola.ttf");
    let has_sym = add("segoe_sym", "seguisym.ttf");

    if has_var || has_regular || has_semilight {
        let prop = fonts.families.entry(FontFamily::Proportional).or_default();
        let mut idx = 0usize;
        if has_semilight {
            prop.insert(idx, "segoe_sl".to_string());
            idx += 1;
        }
        if has_regular {
            prop.insert(idx, "segoe".to_string());
            idx += 1;
        }
        if has_var {
            prop.insert(idx, "segoe_var".to_string());
        }
        if has_sym {
            prop.push("segoe_sym".to_string());
        }
    }
    if has_mono {
        let mono = fonts.families.entry(FontFamily::Monospace).or_default();
        mono.insert(0, "consola".to_string());
    }
    if has_semibold {
        let mut fam = vec!["segoe_sb".to_string()];
        if has_semilight {
            fam.push("segoe_sl".to_string());
        }
        if has_regular {
            fam.push("segoe".to_string());
        }
        if has_var {
            fam.push("segoe_var".to_string());
        }
        fonts.families.insert(FontFamily::Name("semibold".into()), fam);
    } else if has_var || has_regular || has_semilight {
        let mut fam = Vec::new();
        if has_semilight {
            fam.push("segoe_sl".to_string());
        }
        if has_regular {
            fam.push("segoe".to_string());
        }
        if has_var {
            fam.push("segoe_var".to_string());
        }
        fonts.families.insert(FontFamily::Name("semibold".into()), fam);
    }
    if has_icons {
        fonts.families.insert(FontFamily::Name("icons".into()), vec!["icons".to_string()]);
    }
    ctx.set_fonts(fonts);
}

fn main() -> eframe::Result<()> {
    let _gdiplus = win::GdiplusGuard::new();
    let com = fs::com_init();
    let initial: Option<PathBuf> = std::env::args().nth(1).map(PathBuf::from).filter(|p| p.exists());
    let icon = icons::app_icon();

    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_title("Xplor")
            .with_inner_size([1280.0, 800.0])
            .with_min_inner_size([940.0, 600.0])
            .with_decorations(false)
            .with_resizable(true)
            .with_icon(icon),
        renderer: eframe::Renderer::Glow,
        centered: true,
        ..Default::default()
    };

    let result = eframe::run_native(
        "Xplor",
        options,
        Box::new(move |cc| {
            setup_fonts(&cc.egui_ctx);
            Ok(Box::new(app::App::new(cc, initial)))
        }),
    );

    if com {
        fs::com_uninit();
    }
    result
}
