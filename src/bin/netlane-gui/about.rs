//! Who made netlane, and under which terms.

use eframe::egui::{self, RichText, ScrollArea};
use netlane::{
    about,
    i18n::{Language, tr},
};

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
        let text = RichText::new(tr("About")).small();
        if ui
            .add(egui::Button::new(text).frame_when_inactive(false))
            .on_hover_text(tr("The people behind Netlane, and the terms of use"))
            .clicked()
        {
            self.open = Some(Part::People);
        }
    }

    pub fn open_terms(&mut self) {
        self.open = Some(Part::Terms);
    }

    pub fn show(&mut self, ctx: &egui::Context) {
        let Some(part) = self.open else { return };
        let mut close = false;
        let frame = egui::Frame::popup(&ctx.global_style()).inner_margin(20);
        let modal = egui::Modal::new(egui::Id::new("about"));
        let modal = modal.frame(frame).show(ctx, |ui| {
            ui.set_width(560.0_f32.min(ctx.content_rect().width() - 80.0));
            let title = concat!("Netlane ", env!("CARGO_PKG_VERSION"));
            theme::heading(ui, title, theme::HEADLINE);
            theme::muted(
                ui,
                tr("Find out where lag comes from, lower your ping, and free up your PC for your game."),
            );
            ui.add_space(6.0);
            ui.horizontal(|ui| {
                let parts = [
                    (Part::People, tr("People"), tr("The people behind Netlane")),
                    (
                        Part::Terms,
                        tr("Terms of use"),
                        tr("What you may do with Netlane, and what isn't guaranteed"),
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
                if ui.button(tr("Open GitHub page")).clicked() {
                    ctx.open_url(egui::OpenUrl::new_tab(about::HOME));
                }
                close |= ui.button(tr("Close window")).clicked();
            });
        });
        if close || modal.should_close() {
            self.open = None;
        }
    }
}

fn show_people(ui: &mut egui::Ui) {
    theme::muted(ui, tr("First created by"));
    theme::heading(ui, about::CREATOR, theme::SECTION);
    ui.add_space(10.0);
    theme::muted(ui, tr("Contributors"));
    let people = about::contributors();
    if people.is_empty() {
        ui.label(tr(
            "No other contributors yet. Open the GitHub page to become the first.",
        ));
    }
    for name in people {
        ui.label(RichText::new(name).font(theme::strong(theme::BODY)));
    }
    ui.add_space(10.0);
    theme::muted(
        ui,
        tr("Anyone can help, with or without writing code. The GitHub page explains how."),
    );
}

fn show_terms(ui: &mut egui::Ui) {
    if Language::current() != Language::English {
        theme::muted(ui, tr("These terms are available in English only."));
    }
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
