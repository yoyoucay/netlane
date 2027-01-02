//! What netlane keeps for one game: programs to close, the power limit, and its own overlay.

use eframe::egui;
use netlane::{apps::program_name, i18n::tr};

use crate::{theme, widgets};

/// The settings of the game that is chosen.
#[derive(Default)]
pub struct Setup {
    /// Empty while no game is chosen.
    pub game: String,
    pub programs: Vec<String>,
    /// Percent below normal.
    pub power: Option<i32>,
    pub own_overlay: bool,
}

pub enum Forget {
    Program(String),
    Power,
    Overlay,
}

/// Returns what the player does not want any more.
pub fn show(ui: &mut egui::Ui, setup: &Setup) -> Option<Forget> {
    let mut forget = None;
    let title = netlane::tr!("Your settings for {game}", game = setup.game);
    theme::heading(ui, &title, theme::HEADLINE);
    if setup.programs.is_empty() && setup.power.is_none() && !setup.own_overlay {
        theme::muted(
            ui,
            tr(
                "Nothing yet. While this game is chosen, Netlane remembers the programs you close, the power limit you set and an overlay of its own.",
            ),
        );
        return None;
    }
    theme::muted(
        ui,
        tr(
            "Netlane offers to close programs and to set the power limit when the game starts. Its own overlay is used by itself.",
        ),
    );
    ui.add_space(4.0);
    widgets::card(ui, |ui| {
        for exe in &setup.programs {
            let text = netlane::tr!("Close {program}", program = program_name(exe));
            if row(ui, &text) {
                forget = Some(Forget::Program(exe.clone()));
            }
        }
        if let Some(power) = setup.power {
            let text = netlane::tr!("Power limit {percent}%", percent = power);
            if row(ui, &text) {
                forget = Some(Forget::Power);
            }
        }
        if setup.own_overlay && row(ui, tr("Own overlay")) {
            forget = Some(Forget::Overlay);
        }
    });
    forget
}

fn row(ui: &mut egui::Ui, text: &str) -> bool {
    ui.horizontal(|ui| {
        ui.label(text);
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            widgets::cross(ui, tr("Remove from this game")).clicked()
        })
        .inner
    })
    .inner
}
