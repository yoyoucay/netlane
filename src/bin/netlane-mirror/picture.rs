//! What both kinds of phones share while they are shown.

use std::time::{Duration, Instant};

use eframe::egui::{self, Align2, Sense, Stroke, vec2};
use netlane::{
    i18n::tr,
    sys::{self, PictureWindow},
    ui::{
        theme,
        widgets::{self, Step},
    },
};

/// The window with the picture of the phone. It belongs to the program by others, and it is there
/// exactly as long as a phone is connected.
#[derive(Default)]
pub struct Picture {
    window: Option<PictureWindow>,
    since: Option<Instant>,
    on_top: bool,
}

impl Picture {
    /// `title` is the new name of the window, because some programs call it "renderer".
    pub fn look(&mut self, process: u32, title: &str) {
        let window = PictureWindow::find(process);
        if window == self.window {
            return;
        }
        self.since = window.is_some().then(Instant::now);
        if let Some(window) = &window {
            window.prepare(title);
            window.keep_on_top(self.on_top);
        }
        self.window = window;
    }

    pub fn is_there(&self) -> bool {
        self.window.is_some()
    }

    /// Returns true when the player wants to stop.
    pub fn show(&mut self, ui: &mut egui::Ui, connected: &str) -> bool {
        let mut stop = false;
        widgets::card(ui, |ui| {
            widgets::step(ui, "", &Step::Done(connected, true));
            let minutes = self
                .since
                .map_or(Duration::ZERO, |since| since.elapsed())
                .as_secs()
                / 60;
            if minutes > 0 {
                theme::muted(ui, netlane::tr!("For {minutes} min", minutes = minutes));
            }
            ui.add_space(6.0);
            ui.horizontal_wrapped(|ui| {
                if let Some(window) = &self.window
                    && ui.add(theme::primary(tr("Show picture"))).clicked()
                {
                    window.bring_to_front();
                }
                stop = ui.button(tr("Disconnect")).clicked();
            });
            ui.add_space(6.0);
            if let Some(window) = &self.window
                && widgets::switch(
                    ui,
                    &mut self.on_top,
                    tr("Keep the picture on top of other windows"),
                )
                .changed()
            {
                window.keep_on_top(self.on_top);
            }
        });
        stop
    }
}

/// Whether `Picture` can tell if a phone is connected.
pub const CAN_TELL: bool = sys::CAN_SEE_WINDOWS;

/// Waits for the phone, with what the player has to do meanwhile. Returns true to stop.
pub fn show_waiting(ui: &mut egui::Ui, text: &str, steps: &[&str]) -> bool {
    let mut stop = false;
    widgets::card(ui, |ui| {
        widgets::step(ui, text, &Step::Running);
        ui.add_space(4.0);
        show_steps(ui, steps);
        ui.add_space(6.0);
        stop = ui.button(tr("Cancel")).clicked();
    });
    stop
}

/// Steps with their numbers in circles.
pub fn show_steps(ui: &mut egui::Ui, steps: &[&str]) {
    for (number, step) in (1..).zip(steps) {
        ui.horizontal(|ui| {
            let (area, _) = ui.allocate_exact_size(vec2(24.0, 24.0), Sense::hover());
            let painter = ui.painter();
            painter.circle_stroke(area.center(), 10.0, Stroke::new(1.5, theme::MUTED));
            painter.text(
                area.center(),
                Align2::CENTER_CENTER,
                number,
                theme::strong(theme::SMALL),
                theme::TEXT,
            );
            ui.add(egui::Label::new(*step).wrap());
        });
    }
}
