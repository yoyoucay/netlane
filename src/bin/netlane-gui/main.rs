#![cfg_attr(windows, windows_subsystem = "windows")]

mod about;
mod again;
mod app;
mod apps;
mod background;
mod chart;
mod elevated;
mod fix;
mod fps;
mod gpu;
mod help;
mod history;
mod icons;
mod live;
mod notice;
mod overlay;
mod ready;
mod route;
mod servers;
mod setup;
mod size;
mod test;
mod tour;
mod update;
mod welcome;

use std::process::ExitCode;

use eframe::egui::{self, ViewportBuilder};
use netlane::{
    i18n::tr,
    sys,
    ui::{motion, theme, widgets},
};

const TITLE: &str = "Netlane";
/// Names the folder with the settings, so it must not change.
const APP_ID: &str = "netlane";

fn main() -> ExitCode {
    let in_background = std::env::args_os().skip(1).eq([sys::BACKGROUND_ARG]);
    // The window restarts this program elevated with command line arguments.
    if !in_background && std::env::args_os().len() > 1 {
        return netlane::cli::main();
    }
    // A second start only brings up the window that may be closed to an icon.
    let runs_already = if in_background {
        sys::is_running()
    } else {
        sys::open_running_window()
    };
    if runs_already {
        return ExitCode::SUCCESS;
    }
    netlane::crash::watch(|| {
        show_fatal(tr(
            "Netlane closed because of an error. Your game isn't affected. Open Netlane again. If this keeps happening, choose Feedback at the bottom right and tell us what you did.",
        ));
    });
    let options = eframe::NativeOptions {
        viewport: ViewportBuilder::default()
            .with_title(TITLE)
            .with_icon(icon())
            .with_inner_size(size::NORMAL)
            .with_min_inner_size(size::SMALLEST),
        window_builder: Some(Box::new(size::repair)),
        ..Default::default()
    };
    let started = eframe::run_native(
        APP_ID,
        options,
        Box::new(|context| {
            theme::install(&context.egui_ctx);
            Ok(Box::new(app::App::new(context, in_background)))
        }),
    );
    match started {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            show_fatal(&tr!(
                "We couldn't open Netlane. Install the newest driver of your graphics card, then try again. If it happens again, contact support: {email}\n\nDetails: {error}",
                email = netlane::about::SUPPORT,
                error = error
            ));
            ExitCode::FAILURE
        }
    }
}

/// Raw 64x64 RGBA pixels, so no image decoder is needed.
fn icon() -> egui::IconData {
    egui::IconData {
        rgba: include_bytes!("../../../assets/icon.rgba").to_vec(),
        width: 64,
        height: 64,
    }
}

/// A windowed program has no console, so a failed start would otherwise be silent.
#[cfg(windows)]
fn show_fatal(message: &str) {
    netlane::sys::message_box(TITLE, message);
}

#[cfg(not(windows))]
fn show_fatal(message: &str) {
    eprintln!("error: {message}");
}

/// The text of an error that is shown on a page, kept for whoever helps the player.
fn remembered(error: netlane::error::Error) -> String {
    netlane::report::remember(&error);
    error.for_player()
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Side {
    Left,
    Right,
}

/// Two columns on a wide window. On a narrow one, the right side follows below the left.
fn sides(ui: &mut egui::Ui, mut add: impl FnMut(&mut egui::Ui, Side)) {
    /// Less than this is too narrow for the list of programs.
    const NARROWEST: f32 = 560.0;
    const WIDEST: f32 = 860.0;
    const BETWEEN: f32 = 32.0;
    let width = ((ui.available_width() - BETWEEN) / 2.0).min(WIDEST);
    if width < NARROWEST {
        column(ui, |ui| {
            add(ui, Side::Left);
            ui.add_space(26.0);
            add(ui, Side::Right);
        });
        return;
    }
    egui::ScrollArea::vertical()
        .auto_shrink([false, false])
        .show(ui, |ui| {
            ui.horizontal_top(|ui| {
                for side in [Side::Left, Side::Right] {
                    ui.allocate_ui_with_layout(
                        egui::vec2(width, 0.0),
                        egui::Layout::top_down(egui::Align::Min),
                        |ui| {
                            ui.set_width(width);
                            add(ui, side);
                        },
                    );
                    if side == Side::Left {
                        ui.add_space(BETWEEN - ui.spacing().item_spacing.x);
                    }
                }
            });
        });
}

/// Keeps text lines readable on wide windows.
fn column(ui: &mut egui::Ui, add: impl FnOnce(&mut egui::Ui)) {
    egui::ScrollArea::vertical()
        .auto_shrink([false, false])
        .show(ui, |ui| {
            ui.set_max_width(ui.available_width().min(720.0));
            add(ui);
        });
}
