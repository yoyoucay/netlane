//! What all windows of netlane share: colours, building blocks, and how a small program starts.

pub mod motion;
pub mod theme;
pub mod widgets;

use std::process::ExitCode;

use eframe::{
    CreationContext,
    egui::{self, IconData, Margin, Vec2, ViewportBuilder},
};

use crate::{about, error::Error, extras::Extra, i18n::tr, look::Look, report, sys};

/// Raw 64x64 RGBA pixels, so no image decoder is needed.
pub fn icon() -> IconData {
    IconData {
        rgba: include_bytes!("../../assets/icon.rgba").to_vec(),
        width: 64,
        height: 64,
    }
}

/// A windowed program has no console, so a failed start would otherwise be silent.
pub fn show_fatal(title: &str, message: &str) {
    sys::message_box(title, message);
}

/// The text of an error that is shown on a page, kept for whoever helps the player.
pub fn remembered(error: Error) -> String {
    report::remember(&error);
    error.for_player()
}

/// Runs the window of an extra. It looks like netlane, and works without it.
pub fn run<A: eframe::App + 'static>(
    extra: Extra,
    size: Vec2,
    make: fn(&CreationContext<'_>) -> A,
) -> ExitCode {
    const SMALLEST: Vec2 = Vec2::new(420.0, 360.0);
    let title = extra.title();
    if sys::show_window(title) {
        return ExitCode::SUCCESS;
    }
    let look = Look::load();
    if let Some(language) = look.language {
        language.select();
    }
    let options = eframe::NativeOptions {
        viewport: ViewportBuilder::default()
            .with_title(title)
            .with_icon(icon())
            .with_inner_size(size)
            .with_min_inner_size(SMALLEST),
        ..Default::default()
    };
    let started = eframe::run_native(
        extra.file(),
        options,
        Box::new(move |context| {
            theme::install(&context.egui_ctx);
            theme::set_face(&context.egui_ctx, look.face);
            Ok(Box::new(make(context)))
        }),
    );
    match started {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            show_fatal(
                title,
                &tr!(
                    "We couldn't open Netlane. Install the newest driver of your graphics card, then try again. If it happens again, contact support: {email}\n\nDetails: {error}",
                    email = about::SUPPORT,
                    error = error
                ),
            );
            ExitCode::FAILURE
        }
    }
}

/// The one page of a small program.
pub fn page(ui: &mut egui::Ui, add: impl FnOnce(&mut egui::Ui)) {
    let frame = egui::Frame::new()
        .fill(theme::BACKGROUND)
        .inner_margin(Margin::symmetric(20, 18));
    egui::CentralPanel::no_frame().frame(frame).show(ui, |ui| {
        egui::ScrollArea::vertical()
            .auto_shrink(false)
            .show(ui, add);
    });
    motion::clicks(ui.ctx());
}
