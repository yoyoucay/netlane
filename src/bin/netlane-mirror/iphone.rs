//! An iPhone through UxPlay, which the setup brings along.

use eframe::egui;
use netlane::{
    airplay::{self, Receiver, Trouble},
    i18n::tr,
    ui::{remembered, theme},
};

#[derive(Default)]
pub struct Iphone {
    receiver: Option<Receiver>,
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
        if let Some(ended) = self.receiver.as_mut().and_then(Receiver::ended) {
            self.receiver = None;
            self.problem = ended.map(|problem| (advice(problem.trouble).into(), problem.detail));
        }
    }

    pub fn show(&mut self, ui: &mut egui::Ui) {
        if self.receiver.is_some() {
            ui.horizontal(|ui| {
                ui.spinner();
                ui.label(tr(
                    "Ready for your iPhone. Its picture opens in a window of its own.",
                ));
            });
            ui.label(tr("1. Connect the iPhone to the same network as this PC."));
            ui.label(netlane::tr!(
                "2. On the iPhone, open the Control Center, select \"Screen Mirroring\", then \"{name}\".",
                name = airplay::NAME
            ));
            if ui.button(tr("Stop")).clicked() {
                self.receiver = None;
            }
        } else {
            ui.label(tr("Shows your iPhone over the network, without a cable."));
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
        }
        if let Some((advice, detail)) = &self.problem {
            ui.add_space(6.0);
            ui.label(advice);
            if !detail.is_empty() {
                theme::muted(ui, detail);
            }
        }
    }
}
