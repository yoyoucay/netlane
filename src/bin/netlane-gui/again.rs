//! Asks once after a game was started whether to close the same programs as last time.

use eframe::egui;
use netlane::{
    apps::App,
    habits::{Habits, in_words},
    sys::Program,
};

use crate::{theme, widgets};

#[derive(Default)]
pub struct Again {
    /// The game that is open and was asked about already.
    asked_for: Option<String>,
    /// Programs on offer, and whether they are ticked.
    offer: Vec<(App, bool)>,
}

pub enum Answer {
    /// Programs to close, and those that the player wants to keep from now on.
    Close(Vec<App>, Vec<App>),
    NotNow,
}

impl Again {
    /// `playing` is the game that is open. Returns the names of programs when there is something
    /// new to ask.
    pub fn update(
        &mut self,
        playing: Option<&str>,
        habits: &Habits,
        open: &[Program],
        games: &[String],
    ) -> Option<String> {
        let Some(game) = playing else {
            *self = Self::default();
            return None;
        };
        if self.asked_for.as_deref() == Some(game) {
            // The player may have closed some of them by hand.
            self.offer
                .retain(|(app, _)| open.iter().any(|p| p.exe == app.exe));
            return None;
        }
        self.asked_for = Some(game.into());
        self.offer = habits
            .open_again(game, open, games)
            .into_iter()
            .map(|app| (app, true))
            .collect();
        let names: Vec<&str> = self.offer.iter().map(|(app, _)| app.name()).collect();
        (!names.is_empty()).then(|| in_words(&names))
    }

    /// The question above every page.
    pub fn show(&mut self, ui: &mut egui::Ui, game: &str) -> Option<Answer> {
        if self.offer.is_empty() {
            return None;
        }
        let mut answer = None;
        widgets::card(ui, |ui| {
            theme::heading(ui, "Close the same programs as last time?", theme::SECTION);
            theme::muted(
                ui,
                format!("{game} is open, and so are these. Switch off what you want to keep."),
            );
            ui.horizontal_wrapped(|ui| {
                for (app, ticked) in &mut self.offer {
                    widgets::switch(ui, ticked, app.name());
                    ui.add_space(18.0);
                }
            });
            let count = self.offer.iter().filter(|(_, ticked)| *ticked).count();
            ui.horizontal(|ui| {
                let label = widgets::close_label(count);
                if ui
                    .add_enabled(count > 0, theme::primary(&label))
                    .on_hover_text(
                        "Works like their own X button: with unsaved work, they ask first.",
                    )
                    .clicked()
                {
                    let (close, keep): (Vec<_>, Vec<_>) =
                        self.offer.drain(..).partition(|(_, ticked)| *ticked);
                    let apps = |list: Vec<(App, bool)>| list.into_iter().map(|(app, _)| app);
                    answer = Some(Answer::Close(apps(close).collect(), apps(keep).collect()));
                } else if ui.button("Not now").clicked() {
                    answer = Some(Answer::NotNow);
                }
            });
        });
        ui.add_space(12.0);
        if matches!(answer, Some(Answer::NotNow)) {
            self.offer.clear();
        }
        answer
    }
}
