//! Who made netlane, and under which terms.

use eframe::egui::{self, RichText, ScrollArea};
use netlane::about;

use crate::{theme, widgets};

#[derive(Clone, Copy, PartialEq, Eq)]
enum Part {
    People,
    Terms,
}

#[derive(Default)]
pub struct About {
    open: Option<Part>,
}

impl About {
    /// Part of the line at the bottom of every page.
    pub fn show_button(&mut self, ui: &mut egui::Ui) {
        let text = RichText::new("About").small();
        if ui
            .add(egui::Button::new(text).frame_when_inactive(false))
            .on_hover_text("Who made netlane, and the terms of use")
            .clicked()
        {
            self.open = Some(Part::People);
        }
    }

    pub fn show(&mut self, ctx: &egui::Context) {
        let Some(part) = self.open else { return };
        let mut close = false;
        let frame = egui::Frame::popup(&ctx.global_style()).inner_margin(20);
        let modal = egui::Modal::new(egui::Id::new("about"));
        let modal = modal.frame(frame).show(ctx, |ui| {
            ui.set_width(560.0_f32.min(ctx.content_rect().width() - 80.0));
            let title = concat!("netlane ", env!("CARGO_PKG_VERSION"));
            theme::heading(ui, title, theme::HEADLINE);
            theme::muted(
                ui,
                "Less lag, a lower ping, and more of your PC for your game.",
            );
            ui.add_space(6.0);
            ui.horizontal(|ui| {
                let parts = [
                    (Part::People, "People", "Who made netlane"),
                    (
                        Part::Terms,
                        "Terms of use",
                        "What you may do, and what nobody guarantees",
                    ),
                ];
                if let Some(picked) = widgets::tabs(ui, part, &parts) {
                    self.open = Some(picked);
                }
            });
            ui.add_space(6.0);
            let height = (ctx.content_rect().height() - 320.0).clamp(140.0, 320.0);
            ui.push_id(part as u8, |ui| {
                ScrollArea::vertical()
                    .auto_shrink([false, false])
                    .max_height(height)
                    .show(ui, |ui| match part {
                        Part::People => show_people(ui),
                        Part::Terms => show_terms(ui),
                    });
            });
            ui.add_space(8.0);
            ui.horizontal(|ui| {
                if ui.button("netlane on GitHub").clicked() {
                    ctx.open_url(egui::OpenUrl::new_tab(about::HOME));
                }
                close |= ui.button("Close").clicked();
            });
        });
        if close || modal.should_close() {
            self.open = None;
        }
    }
}

fn show_people(ui: &mut egui::Ui) {
    theme::muted(ui, "First created by");
    theme::heading(ui, about::CREATOR, theme::SECTION);
    ui.add_space(10.0);
    theme::muted(ui, "With the help of");
    let people = about::contributors();
    if people.is_empty() {
        ui.label("Nobody else yet. You can be the first.");
    }
    for name in people {
        ui.label(RichText::new(name).font(theme::strong(theme::BODY)));
    }
    ui.add_space(10.0);
    theme::muted(
        ui,
        "Everybody can help, also without writing code. The page on GitHub shows how.",
    );
}

fn show_terms(ui: &mut egui::Ui) {
    // The file has line breaks of its own, which a proportional font would make ragged.
    for part in about::TERMS.split("\n\n") {
        let text: Vec<&str> = part.lines().map(str::trim).collect();
        let mut paragraph = String::new();
        for line in text {
            if line.starts_with("- ") && !paragraph.is_empty() {
                paragraph.push('\n');
            } else if !paragraph.is_empty() {
                paragraph.push(' ');
            }
            paragraph.push_str(line);
        }
        let is_title = part.starts_with(|c: char| c.is_ascii_digit());
        if is_title {
            ui.add_space(4.0);
            theme::heading(ui, &paragraph, theme::SECTION);
        } else {
            ui.add(egui::Label::new(paragraph).wrap());
        }
    }
}
