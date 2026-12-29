use std::{path::PathBuf, time::Duration};

use eframe::egui::{self, Align, Layout, Margin, RichText};
use netlane::{
    error::Result,
    monitor::{Monitor, Source},
    profile::{self, Profile},
    sys,
    target::Target,
};
use serde::{Deserialize, Serialize};

use crate::{fix::Fix, live::Live, test::Test, theme};

const SAMPLE_EVERY: Duration = Duration::from_millis(500);
const REPAINT_EVERY: Duration = Duration::from_millis(200);
/// Makes text fields as tall as the buttons beside them.
const FIELD: Margin = Margin::symmetric(8, 6);
const SETTINGS: &str = "settings";

#[derive(Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum Page {
    #[default]
    Live,
    Test,
    Fix,
}

/// What the user picked in the top bar.
#[derive(Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Choice {
    /// Empty means "another program", named by `process`.
    pub game: String,
    pub process: String,
    pub server: String,
}

impl Default for Choice {
    fn default() -> Self {
        Self {
            game: "poe2".into(),
            process: String::new(),
            server: String::new(),
        }
    }
}

#[derive(Clone, Default, Serialize, Deserialize)]
#[serde(default)]
struct Settings {
    page: Page,
    choice: Choice,
    fix: crate::fix::Form,
}

pub struct App {
    page: Page,
    choice: Choice,
    active: Choice,
    profiles: Vec<Profile>,
    profiles_file: Option<PathBuf>,
    programs: Vec<String>,
    monitor: Option<Monitor>,
    live: Live,
    test: Test,
    fix: Fix,
}

impl App {
    pub fn new(context: &eframe::CreationContext<'_>) -> Result<Self> {
        let settings: Settings = context
            .storage
            .and_then(|s| eframe::get_value(s, SETTINGS))
            .unwrap_or_default();
        let profiles_file = std::env::var_os("NETLANE_PROFILES").map(PathBuf::from);
        let profiles = profile::load(profiles_file.as_deref())?;
        let mut choice = settings.choice;
        if !choice.game.is_empty() && !profiles.iter().any(|p| p.id == choice.game) {
            choice = Choice::default();
        }
        let mut app = Self {
            page: settings.page,
            active: choice.clone(),
            choice,
            profiles,
            profiles_file,
            programs: Vec::new(),
            monitor: None,
            live: Live::default(),
            test: Test::default(),
            fix: Fix::new(settings.fix),
        };
        app.restart_monitor();
        Ok(app)
    }

    fn profile(&self) -> Result<Profile> {
        if self.active.game.is_empty() {
            Profile::ad_hoc(self.active.process.trim())
        } else {
            profile::select(self.profiles.clone(), &self.active.game)
        }
    }

    /// Command line form of the choice, for the elevated copy of this program.
    fn choice_args(&self) -> Vec<String> {
        if self.active.game.is_empty() {
            return vec!["--process".into(), self.active.process.trim().into()];
        }
        let mut args = vec!["--game".into(), self.active.game.clone()];
        if let Some(file) = &self.profiles_file {
            args.extend(["--profiles".into(), file.display().to_string()]);
        }
        args
    }

    fn restart_monitor(&mut self) {
        self.live = Live::default();
        self.monitor = None;
        let server = self.active.server.trim();
        let source = if server.is_empty() {
            self.profile().map(Source::Game)
        } else {
            Target::manual(server).map(Source::Fixed)
        };
        match source {
            Ok(source) => self.monitor = Some(Monitor::start(source, SAMPLE_EVERY)),
            Err(error) => self.live.stop_with(error.to_string()),
        }
    }

    fn top_bar(&mut self, ui: &mut egui::Ui) {
        ui.horizontal(|ui| {
            for (page, label) in [
                (Page::Live, "Live"),
                (Page::Test, "Test"),
                (Page::Fix, "Fix"),
            ] {
                let text = RichText::new(label).font(theme::strong(theme::SECTION));
                if ui.selectable_label(self.page == page, text).clicked() {
                    self.page = page;
                }
            }
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                self.game_picker(ui);
            });
        });
        if self.choice.game.is_empty() {
            self.program_row(ui);
        }
    }

    fn game_picker(&mut self, ui: &mut egui::Ui) {
        const OTHER: &str = "Another program";
        ui.add_enabled_ui(!self.test.running(), |ui| {
            let mut done = false;
            let selected = self
                .profiles
                .iter()
                .find(|p| p.id == self.choice.game)
                .map_or(OTHER, |p| p.name.as_str());
            egui::ComboBox::from_id_salt("game")
                .selected_text(selected)
                .show_ui(ui, |ui| {
                    for profile in &self.profiles {
                        done |= ui
                            .selectable_value(
                                &mut self.choice.game,
                                profile.id.clone(),
                                &profile.name,
                            )
                            .clicked();
                    }
                    ui.selectable_value(&mut self.choice.game, String::new(), OTHER);
                });
            if done {
                self.choice.server.clear();
                self.accept_choice();
            }
        });
    }

    fn program_row(&mut self, ui: &mut egui::Ui) {
        ui.add_enabled_ui(!self.test.running(), |ui| {
            ui.horizontal(|ui| {
                ui.label("Program");
                let mut done =
                    program_picker(ui, "game", &mut self.choice.process, &mut self.programs);
                ui.add_space(12.0);
                ui.label("Server IP");
                done |= ui
                    .add(
                        egui::TextEdit::singleline(&mut self.choice.server)
                            .desired_width(170.0)
                            .margin(FIELD)
                            .hint_text("found automatically"),
                    )
                    .lost_focus();
                if done && !self.choice.process.trim().is_empty() {
                    self.accept_choice();
                }
            });
        });
    }

    fn accept_choice(&mut self) {
        if self.choice != self.active {
            self.active = self.choice.clone();
            self.fix.game_changed();
            self.restart_monitor();
        }
    }
}

/// Text box plus a list of what is running now. Returns true once a name is settled.
pub fn program_picker(
    ui: &mut egui::Ui,
    salt: &str,
    value: &mut String,
    programs: &mut Vec<String>,
) -> bool {
    ui.push_id(salt, |ui| {
        let mut done = ui
            .add(
                egui::TextEdit::singleline(value)
                    .desired_width(170.0)
                    .margin(FIELD)
                    .hint_text("program.exe"),
            )
            .lost_focus();
        let menu = ui.menu_button("Running", |ui| {
            ui.set_width(260.0);
            ui.style_mut().wrap_mode = Some(egui::TextWrapMode::Truncate);
            egui::ScrollArea::vertical()
                .max_height(320.0)
                .min_scrolled_height(320.0)
                .show(ui, |ui| {
                    for program in programs.iter() {
                        if ui.button(program).clicked() {
                            value.clone_from(program);
                            done = true;
                            ui.close();
                        }
                    }
                });
        });
        if menu.response.clicked() {
            // A failed listing just leaves the list empty; typing the name still works.
            *programs = sys::process_names().unwrap_or_default();
            programs.sort_by_key(|p| p.to_lowercase());
            programs.dedup_by(|a, b| a.eq_ignore_ascii_case(b));
        }
        done
    })
    .inner
}

impl eframe::App for App {
    fn logic(&mut self, ctx: &egui::Context, _: &mut eframe::Frame) {
        if let Some(monitor) = &self.monitor {
            for event in monitor.events.try_iter() {
                self.live.handle(event);
            }
        }
        // The load test would show up as lag that the user did not cause.
        if self.test.poll() {
            self.restart_monitor();
        }
        self.fix.poll();
        ctx.request_repaint_after(REPAINT_EVERY);
    }

    fn ui(&mut self, ui: &mut egui::Ui, _: &mut eframe::Frame) {
        let bar = egui::Frame::new()
            .fill(theme::SURFACE)
            .inner_margin(Margin::symmetric(20, 10));
        egui::Panel::top("bar")
            .frame(bar)
            .show_separator_line(false)
            .show(ui, |ui| self.top_bar(ui));

        let content = egui::Frame::new()
            .fill(theme::BACKGROUND)
            .inner_margin(Margin::symmetric(20, 18));
        egui::CentralPanel::no_frame()
            .frame(content)
            .show(ui, |ui| match self.page {
                Page::Live => self.live.show(ui, self.test.running()),
                Page::Test => {
                    let has_mode = self.profile().is_ok_and(|p| p.net_mode.is_some());
                    let action = self.test.show(ui, has_mode);
                    match action {
                        crate::test::Action::None => {}
                        crate::test::Action::Start => {
                            self.monitor = None;
                            let server = self.active.server.trim().to_owned();
                            self.test.start(self.profile(), server);
                        }
                        crate::test::Action::OpenFixes => self.page = Page::Fix,
                    }
                }
                Page::Fix => {
                    let (profile, args) = (self.profile(), self.choice_args());
                    self.fix.show(ui, profile, &args, &mut self.programs);
                }
            });
    }

    fn save(&mut self, storage: &mut dyn eframe::Storage) {
        let settings = Settings {
            page: self.page,
            choice: self.active.clone(),
            fix: self.fix.form.clone(),
        };
        eframe::set_value(storage, SETTINGS, &settings);
    }
}
