//! What players have to know before they use netlane. Shown once for each version of the terms.

use eframe::egui::{self, Align, Label, Layout, RichText, ScrollArea};
use netlane::i18n::{Language, tr};

use crate::{help, theme, widgets};

const WIDTH: f32 = 600.0;
/// Enough for the longest language without scrolling.
const HEIGHT: f32 = 470.0;

#[derive(Clone, Copy, PartialEq)]
pub enum Answer {
    Agree,
    ReadTerms,
    Quit,
}

pub fn show(ui: &mut egui::Ui, language: &mut Option<Language>) -> Option<Answer> {
    let points = [
        (
            tr("What Netlane is for"),
            tr(
                "Netlane finds the cause of lag, helps to lower your ping, and frees up your PC while you play. It isn't a cheat and doesn't change your games. We can't promise an improvement for every PC and connection.",
            ),
        ),
        (
            tr("What it can change"),
            tr(
                "Netlane changes settings of your PC only after you choose it, and you can undo them in Netlane. Closing a program can lose unsaved work, so save it first.",
            ),
        ),
        (
            tr("Your responsibility"),
            tr(
                "Netlane is free and open source, and comes without any guarantee. You use it at your own risk and follow the rules of your games. As far as the law allows, we aren't liable for damage, lost data or blocked game accounts.",
            ),
        ),
    ];
    let mut answer = None;
    let side = ((ui.available_width() - WIDTH) / 2.0).max(0.0);
    let above = ((ui.available_height() - HEIGHT) / 2.0).clamp(0.0, 120.0);
    ScrollArea::vertical()
        .auto_shrink([false, false])
        .show(ui, |ui| {
            ui.add_space(above);
            ui.horizontal(|ui| {
                ui.add_space(side);
                ui.allocate_ui_with_layout(
                    egui::vec2(WIDTH, 0.0),
                    Layout::top_down(Align::Min),
                    |ui| {
                        ui.set_width(WIDTH);
                        theme::heading(ui, tr("Before you start"), theme::WELCOME);
                        ui.add_space(10.0);
                        widgets::card(ui, |ui| {
                            for (index, (title, text)) in points.into_iter().enumerate() {
                                if index > 0 {
                                    ui.add_space(10.0);
                                }
                                let title = RichText::new(title).font(theme::strong(theme::BODY));
                                ui.label(title);
                                ui.add(Label::new(text).wrap());
                            }
                        });
                        ui.add_space(14.0);
                        ui.horizontal(|ui| {
                            // No key agrees, so that nobody does it by accident.
                            if ui.add(theme::primary(tr("Agree and continue"))).clicked() {
                                answer = Some(Answer::Agree);
                            }
                            if ui.button(tr("Read terms of use")).clicked() {
                                answer = Some(Answer::ReadTerms);
                            }
                            if ui.button(tr("Quit Netlane")).clicked() {
                                answer = Some(Answer::Quit);
                            }
                            help::language_buttons(ui, language);
                        });
                    },
                );
            });
        });
    answer
}
