use eframe::egui::{self, RichText};
use netlane::{
    error::Result,
    gpu::Heat,
    session::{self, Session},
    verdict::Quality,
};

use crate::{column, theme, widgets};

#[derive(Default)]
pub struct History {
    /// `None` until the page is opened, and after something was added.
    sessions: Option<std::result::Result<Vec<Session>, String>>,
    problem: Option<String>,
    deleting: bool,
}

impl History {
    pub fn add(&mut self, session: &Session) {
        self.problem = session::save(session).err().map(|e| e.to_string());
        self.sessions = None;
    }

    pub fn show(&mut self, ui: &mut egui::Ui) {
        column(ui, |ui| {
            let sessions = self
                .sessions
                .get_or_insert_with(|| session::load().map_err(|e| e.to_string()));
            match sessions {
                Err(error) => {
                    theme::heading(ui, "Your history cannot be read", theme::HEADLINE);
                    theme::muted(ui, error.as_str());
                }
                Ok(sessions) => match sessions.first() {
                    None => {
                        theme::heading(ui, "Nothing here yet", theme::HEADLINE);
                        theme::muted(
                            ui,
                            "Play with netlane running. After you close the game, you find here how it went.",
                        );
                    }
                    Some(last) => {
                        widgets::card(ui, |ui| show_last(ui, last));
                        ui.add_space(14.0);
                        widgets::card(ui, |ui| show_all(ui, sessions));
                        ui.add_space(14.0);
                        self.show_delete(ui);
                    }
                },
            }
            if let Some(problem) = &self.problem {
                ui.label("The last game could not be saved.");
                theme::muted(ui, problem);
            }
        });
    }

    fn show_delete(&mut self, ui: &mut egui::Ui) {
        ui.horizontal(|ui| {
            if !self.deleting {
                self.deleting = ui.button("Delete history").clicked();
                return;
            }
            if ui.button("Delete everything here").clicked() {
                self.finish_delete(ui.ctx(), session::delete_all());
            }
            if ui.button("Keep").clicked() {
                self.deleting = false;
            }
        });
        theme::muted(
            ui,
            "Only this PC knows your history. Nothing is sent anywhere.",
        );
    }

    fn finish_delete(&mut self, ctx: &egui::Context, result: Result<()>) {
        self.deleting = false;
        if result.is_ok() {
            widgets::toast(ctx, "Your history is deleted");
        }
        self.sessions = result.err().map(|error| Err(error.to_string()));
    }
}

fn show_last(ui: &mut egui::Ui, last: &Session) {
    let title = format!("Last time: {} for {}", last.game, last.length());
    theme::heading(ui, &title, theme::HEADLINE);
    ui.label(last.lag_in_words());
    let advice = match last.main_cause() {
        None => return,
        Some(netlane::analysis::Segment::Lan) => {
            "Use a network cable if you can, or move closer to the router."
        }
        Some(netlane::analysis::Segment::Isp) => {
            "Pause downloads and videos while you play, also on other devices."
        }
        Some(netlane::analysis::Segment::Remote) => "Try another server in the game.",
    };
    theme::muted(ui, advice);
}

fn show_all(ui: &mut egui::Ui, sessions: &[Session]) {
    const SHOWN: usize = 50;
    theme::heading(ui, "Your games", theme::SECTION);
    egui::Grid::new("sessions")
        .num_columns(5)
        .spacing([24.0, 8.0])
        .show(ui, |ui| {
            for title in ["When", "Game", "How long", "Ping", "Lag", "Graphics card"] {
                ui.label(RichText::new(title).color(theme::MUTED));
            }
            ui.end_row();
            for session in sessions.iter().take(SHOWN) {
                let when = session
                    .start()
                    .map_or_else(String::new, |s| s.format("%d %b, %H:%M").to_string());
                ui.label(when);
                ui.label(&session.game);
                ui.label(session.length());
                match session.ping {
                    Some(ping) => ui
                        .label(
                            RichText::new(netlane::analysis::ms(ping))
                                .color(theme::quality(Quality::of(ping))),
                        )
                        .on_hover_text(if session.to_server {
                            "To the game server"
                        } else {
                            "To the internet. The game did not show its server"
                        }),
                    None => ui.label("no answer"),
                };
                ui.label(match session.lagged() {
                    0 => "none".into(),
                    count => netlane::analysis::times(count),
                })
                .on_hover_text(session.lag_in_words());
                match session.hottest {
                    Some(degrees) => {
                        let heat = theme::heat(Heat::of(degrees));
                        ui.label(RichText::new(format!("{degrees:.0} °C")).color(heat))
                    }
                    None => ui.label(""),
                };
                ui.end_row();
            }
        });
}
