use std::{
    sync::mpsc::{self, Receiver, TryRecvError},
    thread,
};

use eframe::egui::{self, RichText};
use netlane::{
    analysis::ms,
    error::Result,
    i18n::tr,
    profile::Profile,
    servers::{self, Location},
};

use crate::{column, motion, remembered, theme, widgets};

#[derive(Default)]
enum State {
    #[default]
    Idle,
    Running(Receiver<Result<Vec<Location>>>),
    Done(Vec<Location>),
    Failed(String),
}

#[derive(Default)]
pub struct Servers {
    state: State,
    show_all: bool,
}

impl Servers {
    /// Results belong to one game.
    pub fn game_changed(&mut self) {
        self.state = State::Idle;
    }

    pub fn poll(&mut self) {
        let State::Running(result) = &self.state else {
            return;
        };
        self.state = match result.try_recv() {
            Ok(Ok(locations)) => State::Done(locations),
            Ok(Err(error)) => State::Failed(remembered(error)),
            Err(TryRecvError::Empty) => return,
            Err(TryRecvError::Disconnected) => State::Failed("the search stopped early".into()),
        };
    }

    /// Name and ping of the nearest one, after a search.
    pub fn nearest(&self) -> Option<(&str, f64)> {
        let State::Done(locations) = &self.state else {
            return None;
        };
        let best = locations.first()?;
        Some((&best.name, best.ms?))
    }

    fn start(&mut self, profile: Profile) {
        let (sender, result) = mpsc::channel();
        thread::spawn(move || {
            // The window may be closed by now; then nobody needs the result.
            let _ = sender.send(servers::nearest(&profile));
        });
        self.state = State::Running(result);
    }

    /// Returns the address of a server that the user wants to watch.
    pub fn show(&mut self, ui: &mut egui::Ui, profile: Result<Profile>) -> Option<String> {
        let mut watch = None;
        column(ui, |ui| {
            let profile = match profile {
                Ok(profile) => profile,
                Err(error) => {
                    theme::heading(ui, tr("Choose a game first"), theme::HEADLINE);
                    ui.label(error.for_player());
                    return;
                }
            };
            if profile.servers.is_none() {
                theme::heading(ui, tr("No server list for this game yet"), theme::HEADLINE);
                theme::muted(
                    ui,
                    tr!(
                        "We don't know where the servers of {game} are. If the game shows you the IP address of its server, enter it at the top.",
                        game = profile.name
                    ),
                );
                return;
            }
            match &self.state {
                State::Idle | State::Failed(_) => {
                    let title = tr!("Nearest {game} server", game = profile.name);
                    theme::heading(ui, &title, theme::HEADLINE);
                    theme::muted(
                        ui,
                        tr(
                            "Checks how fast each server location answers this PC. This takes a few seconds.",
                        ),
                    );
                    if let State::Failed(error) = &self.state {
                        ui.label(error);
                    }
                    ui.add_space(8.0);
                    if ui.add(theme::primary(tr("Find nearest server"))).clicked() {
                        self.start(profile);
                    }
                }
                State::Running(_) => {
                    theme::heading(ui, tr("Checking the servers..."), theme::HEADLINE);
                    motion::heartbeat(ui, egui::vec2(220.0, 44.0));
                    ui.add_space(8.0);
                    motion::skeleton(ui, 5, 30.0);
                }
                State::Done(locations) => {
                    watch = show_result(ui, &profile, locations, &mut self.show_all);
                    ui.add_space(12.0);
                    if ui.button(tr("Search again")).clicked() {
                        self.start(profile);
                    }
                }
            }
        });
        watch
    }
}

fn show_result(
    ui: &mut egui::Ui,
    profile: &Profile,
    locations: &[Location],
    show_all: &mut bool,
) -> Option<String> {
    const SHORT_LIST: usize = 5;
    let Some((best, fastest)) = locations.first().and_then(|l| Some((l, l.ms?))) else {
        theme::heading(ui, tr("No server answered"), theme::HEADLINE);
        theme::muted(
            ui,
            tr(
                "Check your internet connection and your firewall, then search again. Your game may still work.",
            ),
        );
        return None;
    };
    let title = tr!(
        "Nearest: {name}, {ping}",
        name = best.name,
        ping = ms(fastest)
    );
    theme::heading(ui, &title, theme::HEADLINE);
    if let Some(setting) = &profile.server_setting {
        ui.add(egui::Label::new(tr(setting)).wrap());
    }
    theme::muted(
        ui,
        tr("Lower is better. The ping in the game can differ a little."),
    );
    ui.add_space(8.0);

    let mut watch = None;
    let shown = if *show_all {
        locations.len()
    } else {
        SHORT_LIST
    };
    egui::Grid::new("servers")
        .num_columns(3)
        .spacing([28.0, 6.0])
        .show(ui, |ui| {
            for location in locations.iter().take(shown) {
                ui.label(&location.name);
                match location.ms {
                    Some(value) => {
                        ui.label(ms(value));
                        if ui
                            .button(tr("Watch server"))
                            .on_hover_text(tr("Watch this server on the Live page"))
                            .clicked()
                        {
                            watch = Some(location.address.to_string());
                        }
                    }
                    None => {
                        ui.label(RichText::new(tr("no answer")).color(theme::MUTED));
                    }
                }
                ui.end_row();
            }
        });
    if locations.len() > SHORT_LIST {
        widgets::switch(
            ui,
            show_all,
            &tr!("Show all {count} servers", count = locations.len()),
        );
    }
    watch
}
