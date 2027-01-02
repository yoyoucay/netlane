//! Opens the programs that the player has picked in the setup.

use eframe::egui;
use netlane::{extras::Extra, i18n::tr};

use crate::{remembered, theme, widgets};

pub struct Extras {
    /// The setup closes netlane, so this cannot change while it runs.
    installed: Vec<Extra>,
}

impl Extras {
    pub fn new() -> Self {
        Self {
            installed: Extra::ALL
                .into_iter()
                .filter(|extra| extra.is_installed())
                .collect(),
        }
    }

    pub fn any(&self) -> bool {
        !self.installed.is_empty()
    }

    pub fn show(&self, ui: &mut egui::Ui) {
        egui::ScrollArea::vertical()
            .auto_shrink(false)
            .show(ui, |ui| {
                for &extra in &self.installed {
                    show_card(ui, extra);
                    ui.add_space(14.0);
                }
                theme::muted(
                    ui,
                    tr("They run on their own, and are also in the Start menu. To add or remove them, run the setup again."),
                );
            });
    }
}

fn show_card(ui: &mut egui::Ui, extra: Extra) {
    let (name, text, button) = match extra {
        Extra::Mirror => (
            "Screen Mirroring",
            tr(
                "Shows your phone on this PC. Android works right away, and iPhones need the free program UxPlay.",
            ),
            tr("Open Screen Mirroring"),
        ),
        Extra::Livestream => (
            "Livestream",
            tr("Sends the window of your game to YouTube, Twitch or another service."),
            tr("Open Livestream"),
        ),
    };
    widgets::card(ui, |ui| {
        theme::heading(ui, name, theme::SECTION);
        ui.label(text);
        ui.add_space(4.0);
        if ui.add(theme::primary(button)).clicked()
            && let Err(error) = extra.open()
        {
            widgets::toast(ui.ctx(), remembered(error));
        }
    });
}
