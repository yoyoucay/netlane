//! Everything about netlane itself, behind the gear. What helps the game is under Optimize.

use eframe::egui::{self, vec2};
use netlane::{
    fonts::Face,
    i18n::{Language, tr},
};

use crate::{
    background::Background,
    size,
    theme::{self, HEADLINE},
    widgets,
};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
enum Section {
    #[default]
    General,
    Notifications,
    Overlay,
    Appearance,
}

/// What the settings change, but other parts of the window own.
pub struct Shared<'a> {
    pub background: &'a mut Background,
    /// Whether the welcome is shown after a start.
    pub welcome: &'a mut bool,
    pub face: &'a mut Face,
    pub language: &'a mut Option<Language>,
}

#[derive(Default)]
pub struct Settings {
    section: Section,
}

impl Settings {
    pub fn shows_overlay(&self) -> bool {
        self.section == Section::Overlay
    }

    pub fn show(&mut self, ui: &mut egui::Ui, shared: Shared<'_>) {
        const WIDEST: f32 = 760.0;
        theme::heading(ui, tr("Settings"), HEADLINE);
        let all = [
            (Section::General, tr("General")),
            (Section::Notifications, tr("Notifications")),
            (Section::Overlay, tr("Overlay")),
            (Section::Appearance, tr("Appearance")),
        ];
        ui.horizontal_wrapped(|ui| {
            for (section, name) in all {
                // Messages and the overlay need Windows.
                let only_windows = matches!(section, Section::Notifications | Section::Overlay);
                if (cfg!(windows) || !only_windows)
                    && widgets::chip(ui, self.section == section, name).clicked()
                {
                    self.section = section;
                }
            }
        });
        ui.add_space(10.0);
        ui.push_id(self.section as u8, |ui| {
            egui::ScrollArea::vertical()
                .auto_shrink(false)
                .show(ui, |ui| {
                    ui.set_max_width(ui.available_width().min(WIDEST));
                    self.show_section(ui, shared);
                });
        });
    }

    fn show_section(&self, ui: &mut egui::Ui, shared: Shared<'_>) {
        let Shared {
            background,
            welcome,
            face,
            language,
        } = shared;
        match self.section {
            Section::General => {
                group(ui, tr("Language"), |ui| show_languages(ui, language));
                group(ui, tr("Start and updates"), |ui| {
                    background.show_start(ui);
                    widgets::switch_with_hint(
                        ui,
                        welcome,
                        tr("Show the welcome page"),
                        tr("It looks for your game and checks your connection and graphics card."),
                    );
                });
            }
            Section::Notifications => {
                group(ui, tr("While you play"), |ui| {
                    background.show_notifications(ui)
                });
            }
            Section::Overlay => {
                widgets::card(ui, |ui| background.show_overlay_form(ui));
                ui.add_space(14.0);
                group(ui, tr("FPS and stutter"), |ui| background.show_fps_form(ui));
            }
            Section::Appearance => {
                group(ui, tr("Text size"), show_text_size);
                group(ui, tr("Font"), |ui| {
                    if widgets::faces(ui, face) {
                        theme::set_face(ui.ctx(), *face);
                    }
                });
            }
        }
    }
}

fn group(ui: &mut egui::Ui, title: &str, add: impl FnOnce(&mut egui::Ui)) {
    widgets::card(ui, |ui| {
        ui.spacing_mut().item_spacing = vec2(10.0, 12.0);
        theme::heading(ui, title, theme::SECTION);
        add(ui);
    });
    ui.add_space(14.0);
}

fn show_languages(ui: &mut egui::Ui, language: &mut Option<Language>) {
    ui.horizontal_wrapped(|ui| {
        for other in Language::ALL {
            if widgets::chip(ui, other == Language::current(), other.name()).clicked() {
                other.select();
                *language = Some(other);
            }
        }
    });
}

/// The toolkit keeps the size for the next start.
fn show_text_size(ui: &mut egui::Ui) {
    let now = ui.ctx().zoom_factor();
    ui.horizontal_wrapped(|ui| {
        for (text, factor) in [
            (tr("Normal"), 1.0),
            (tr("Large"), 1.15),
            (tr("Very large"), size::LARGEST_TEXT),
        ] {
            if widgets::chip(ui, (now - factor).abs() < 0.05, text).clicked() {
                ui.ctx().set_zoom_factor(factor);
            }
        }
    });
}
