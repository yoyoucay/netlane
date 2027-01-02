//! The check before a game.

use std::{
    sync::mpsc::{self, Receiver, TryRecvError},
    thread,
};

use eframe::egui;
use netlane::{
    gpu::Reading,
    i18n::tr,
    ready::{self, Pc},
    report::Connection,
    tips::{Step, Tip},
};

use crate::{theme, widgets};

#[derive(Default)]
pub struct Ready {
    looking: Option<Receiver<Pc>>,
    /// What was found last time. Empty if nothing could be read.
    found: Option<Vec<Tip>>,
}

impl Ready {
    pub fn start(&mut self) {
        if self.looking.is_some() {
            return;
        }
        let (sender, receiver) = mpsc::channel();
        thread::spawn(move || {
            // The window may be closed before this is done.
            let _ = sender.send(Pc::read());
        });
        self.looking = Some(receiver);
    }

    /// Returns where the player wants to go to put something right.
    pub fn show(
        &mut self,
        ui: &mut egui::Ui,
        connection: Option<&Connection<'_>>,
        card: Option<&Reading>,
    ) -> Option<Step> {
        if let Some(looking) = &self.looking {
            match looking.try_recv() {
                Err(TryRecvError::Empty) => {}
                found => {
                    let pc = found.unwrap_or_default();
                    let mut tips = ready::check(&pc, connection, card, ready::today());
                    for tip in &mut tips {
                        // The button for a test is beside this.
                        tip.step = tip.step.filter(|step| *step != Step::Test);
                    }
                    self.found = Some(tips);
                    self.looking = None;
                }
            }
        }
        let mut step = None;
        widgets::card(ui, |ui| {
            theme::heading(ui, tr("Before you play"), theme::SECTION);
            if self.looking.is_some() {
                let name = tr("Checking your PC and connection...");
                widgets::step(ui, name, &widgets::Step::Running);
                return;
            }
            match &self.found {
                None => {
                    theme::muted(
                        ui,
                        tr(
                            "Checks your ping, downloads, memory, disk, graphics driver and more in a few seconds, and says what to put right.",
                        ),
                    );
                }
                Some(tips) => {
                    let open = tips.iter().filter(|tip| !tip.fine).count();
                    ui.label(match open {
                        0 => tr("You are ready to play.").to_owned(),
                        1 => tr("Put 1 thing right before you play.").into(),
                        count => {
                            netlane::tr!("Put {count} things right before you play.", count = count)
                        }
                    });
                    ui.add_space(4.0);
                    step = widgets::tips(ui, tips);
                }
            }
            ui.add_space(6.0);
            let label = if self.found.is_some() {
                tr("Check again")
            } else {
                tr("Check my PC")
            };
            if ui.button(label).clicked() {
                self.start();
            }
        });
        step
    }
}
