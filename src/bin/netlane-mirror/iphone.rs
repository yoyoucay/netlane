//! An iPhone through UxPlay, which the setup brings along.

use eframe::egui;
use netlane::{
    airplay::{self, Receiver, Trouble},
    i18n::tr,
    ui::{remembered, theme, widgets},
};

use crate::picture::{self, Picture};

#[derive(Default)]
pub struct Iphone {
    receiver: Option<Receiver>,
    picture: Picture,
    /// What to do, and what UxPlay said.
    problem: Option<(String, String)>,
}

fn advice(trouble: Trouble) -> &'static str {
    match trouble {
        Trouble::NoBonjour if cfg!(windows) => tr(
            "Your iPhone can't find this PC. Close other programs that receive AirPlay, then try again.",
        ),
        Trouble::NoBonjour => tr(
            "Your iPhone can't find this PC, because the service Avahi isn't running. Start it, then try again.",
        ),
        Trouble::Other => tr("The receiver for your iPhone ended by itself. Try again."),
    }
}

impl Iphone {
    pub fn is_busy(&self) -> bool {
        self.receiver.is_some()
    }

    pub fn poll(&mut self) {
        let Some(receiver) = &mut self.receiver else {
            return;
        };
        if let Some(ended) = receiver.ended() {
            // The player has closed the picture, and not something went wrong.
            let was_shown = self.picture.is_there();
            self.stop();
            self.problem = ended
                .filter(|_| !was_shown)
                .map(|problem| (advice(problem.trouble).into(), problem.detail));
            return;
        }
        self.picture.look(receiver.process(), airplay::TITLE);
    }

    fn stop(&mut self) {
        (self.receiver, self.picture) = (None, Picture::default());
    }

    pub fn show(&mut self, ui: &mut egui::Ui) {
        if self.picture.is_there() {
            if self.picture.show(ui, tr("Your iPhone is connected")) {
                self.stop();
            }
        } else if self.receiver.is_some() {
            let name = netlane::tr!(
                "Select \"{name}\". The picture opens by itself.",
                name = airplay::NAME
            );
            let steps = [
                tr("Connect the iPhone to the same network as this PC."),
                tr("On the iPhone, open the Control Center and select \"Screen Mirroring\"."),
                &name,
            ];
            if picture::show_waiting(ui, tr("Waiting for your iPhone..."), &steps) {
                self.stop();
            }
        } else {
            self.show_start(ui);
        }
        if let Some((advice, detail)) = &self.problem {
            ui.add_space(6.0);
            ui.label(advice);
            if !detail.is_empty() {
                theme::muted(ui, detail);
            }
        }
    }

    fn show_start(&mut self, ui: &mut egui::Ui) {
        widgets::card(ui, |ui| {
            ui.label(tr("Shows your iPhone over the network, without a cable."));
            ui.add_space(4.0);
            if ui.add(theme::primary(tr("Show iPhone"))).clicked() {
                match Receiver::start() {
                    Ok(receiver) => (self.receiver, self.problem) = (Some(receiver), None),
                    Err(error) => self.problem = Some((remembered(error), String::new())),
                }
            }
            if cfg!(windows) {
                theme::muted(ui, tr("If Windows asks, allow UxPlay in private networks."));
            }
            theme::muted(ui, tr("You can watch the iPhone here, but not control it."));
        });
    }
}
