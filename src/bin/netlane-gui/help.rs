//! The line at the bottom of every page, and the text for someone who helps the player.

use std::time::{Duration, Instant};

use eframe::egui;
use netlane::gpu::Snapshot;

use crate::{about::About, theme, update::Updater, widgets};

#[derive(Default)]
enum State {
    #[default]
    Closed,
    /// Waits for the graphics card.
    Collecting(Instant),
    Open(String),
}

#[derive(Default)]
pub struct Help {
    state: State,
}

impl Help {
    /// Whether the graphics card has to be read for the text.
    pub fn needs_card(&self) -> bool {
        matches!(self.state, State::Collecting(_))
    }

    pub fn show_line(&mut self, ui: &mut egui::Ui, updater: &mut Updater, about: &mut About) {
        ui.horizontal(|ui| {
            theme::small(
                ui,
                concat!("netlane ", env!("CARGO_PKG_VERSION"), " by Arif Febriana"),
            );
            about.show_button(ui);
            updater.show(ui);
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                let text = egui::RichText::new("Something not working?").small();
                if ui
                    .add(egui::Button::new(text).frame_when_inactive(false))
                    .clicked()
                {
                    self.state = State::Collecting(Instant::now());
                }
            });
        });
    }

    /// `write` makes the text as soon as `card` is there.
    pub fn show(
        &mut self,
        ctx: &egui::Context,
        card: Option<Snapshot>,
        write: impl FnOnce(Option<Snapshot>) -> String,
    ) {
        const PATIENCE: Duration = Duration::from_secs(5);
        if let State::Collecting(since) = self.state
            && (card.is_some() || since.elapsed() > PATIENCE)
        {
            self.state = State::Open(write(card));
        }
        if matches!(self.state, State::Closed) {
            return;
        }
        let mut close = false;
        let frame = egui::Frame::popup(&ctx.global_style()).inner_margin(20);
        let modal = egui::Modal::new(egui::Id::new("help"));
        let modal = modal.frame(frame).show(ctx, |ui| {
            ui.set_width(620.0_f32.min(ctx.content_rect().width() - 80.0));
            theme::heading(ui, "Something not working?", theme::HEADLINE);
            theme::muted(
                ui,
                "Copy this text and send it to the person who helps you. netlane sends nothing by itself. Network addresses and your user name are left out.",
            );
            ui.add_space(6.0);
            let height = (ctx.content_rect().height() - 260.0).clamp(120.0, 340.0);
            match &self.state {
                State::Open(text) => {
                    egui::ScrollArea::vertical()
                        .max_height(height)
                        .show(ui, |ui| {
                            ui.add(
                                egui::TextEdit::multiline(&mut text.as_str())
                                    .desired_width(f32::INFINITY)
                                    .margin(egui::Margin::same(12)),
                            );
                        });
                }
                _ => {
                    ui.allocate_ui(egui::vec2(ui.available_width(), height), |ui| {
                        ui.horizontal(|ui| {
                            ui.spinner();
                            ui.label("Looking at this PC");
                        });
                    });
                }
            }
            ui.add_space(6.0);
            ui.horizontal(|ui| {
                if let State::Open(text) = &self.state
                    && ui.add(theme::primary("Copy")).clicked()
                {
                    ctx.copy_text(text.clone());
                    widgets::toast(ctx, "Copied. Paste it into a message.");
                    close = true;
                }
                close |= ui.button("Close").clicked();
            });
        });
        if close || modal.should_close() {
            self.state = State::Closed;
        }
    }
}
