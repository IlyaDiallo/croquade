#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]
mod sketch;
mod ink;
mod solid;
mod paint;
mod motion;
mod transfer;
mod anatomy;

mod app;
mod export;
mod library;
mod model;
mod obj3d;
mod video;

use eframe::egui;
use std::path::PathBuf;

fn main() -> eframe::Result {
    let args: Vec<String> = std::env::args().collect();
    let screenshot: Option<PathBuf> = args
        .iter()
        .position(|a| a == "--screenshot")
        .and_then(|i| args.get(i + 1))
        .map(PathBuf::from);

    let start_animation = args.iter().any(|a| a == "--animation");
    let mut viewport = egui::ViewportBuilder::default()
        .with_title("Croquade — du storyboard à l'animation")
        .with_inner_size([1360.0, 840.0])
        .with_min_inner_size([980.0, 640.0]);

    #[allow(unused_mut)]
    let mut options = eframe::NativeOptions::default();

    if screenshot.is_some() {
        viewport = viewport.with_active(false);
        // On Wayland a window that isn't on screen gets no frames and never draws;
        // through X11 (XWayland) it keeps drawing in the background.
        #[cfg(all(unix, not(target_os = "macos")))]
        if std::env::var_os("DISPLAY").is_some() {
            std::env::remove_var("WAYLAND_DISPLAY");
        }
        #[cfg(target_os = "windows")]
        {
            viewport = viewport.with_window_level(egui::WindowLevel::AlwaysOnBottom);
        }
        #[cfg(target_os = "macos")]
        {
            options.event_loop_builder = Some(Box::new(|builder| {
                use winit::platform::macos::EventLoopBuilderExtMacOS;
                builder.with_activate_ignoring_other_apps(false);
            }));
        }
    }
    options.viewport = viewport;

    eframe::run_native(
        "Croquade",
        options,
        Box::new(move |cc| {
            let mut app = app::App::new(cc, screenshot, start_animation);
            // --atelier [model [view]]: opens the 2D → 3D workshop directly
            if let Some(i) = args.iter().position(|a| a == "--atelier") {
                let id = args.get(i + 1).filter(|a| !a.starts_with("--")).map(|s| s.as_str());
                let tab = args.get(i + 2).and_then(|a| a.parse().ok()).unwrap_or(0usize).min(2);
                app.open_workshop(id, tab, args.iter().any(|a| a == "--articulations"), args.iter().any(|a| a == "--peinture"));
            }
            if args.iter().any(|a| a == "--objets") {
                app.show_objects();
            }
            // --images [toutes]: a scene made image by image
            if let Some(i) = args.iter().position(|a| a == "--images") {
                app.show_images(args.get(i + 1).is_some_and(|a| a == "toutes"));
            }
            // --mouvement: a model walking from one case to the next
            if args.iter().any(|a| a == "--mouvement") {
                app.show_motion();
            }
            Ok(Box::new(app))
        }),
    )
}
