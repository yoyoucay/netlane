use eframe::egui;
use netlane::{
    boost::{GameMode, Status},
    error::{Error, Result},
    extras::Extra,
    fonts::Face,
    i18n::tr,
    netmode::{self, Setting},
    profile::Profile,
    tips::{Step, Tip},
    tune::{self, Area, Change, Options},
};
use serde::{Deserialize, Serialize};

use crate::{
    Side,
    app::{Programs, program_picker},
    background::Background,
    elevated::Job,
    remembered,
    setup::{self, Forget, Setup},
    sides, size, theme, widgets,
};

#[derive(Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Form {
    caps: Vec<(String, f64)>,
    fast_ack: bool,
    uplink: f64,
    game_mode: bool,
}

impl Default for Form {
    fn default() -> Self {
        Self {
            caps: vec![("steam.exe".into(), 2.0)],
            fast_ack: false,
            uplink: 10.0,
            game_mode: false,
        }
    }
}

impl Form {
    fn options(&self) -> Result<Options> {
        if cfg!(not(windows)) {
            return Ok(Options {
                caps: Vec::new(),
                fast_ack: false,
                uplink_mbit: Some(self.uplink),
            });
        }
        let caps = self
            .caps
            .iter()
            .filter(|(exe, _)| !exe.trim().is_empty())
            .map(|(exe, mbit)| {
                // The field for the number allows no wrong one, so it can only be the name.
                format!("{}={mbit}", exe.trim())
                    .parse()
                    .map_err(|_| Error::InvalidExecutable(exe.trim().into()))
            })
            .collect::<Result<_>>()?;
        Ok(Options {
            caps,
            fast_ack: self.fast_ack,
            uplink_mbit: None,
        })
    }

    fn args(options: &Options) -> Vec<String> {
        let mut args = vec!["tune".to_owned(), "--apply".to_owned()];
        for cap in &options.caps {
            args.extend(["--cap".to_owned(), format!("{}={}", cap.exe, cap.mbit)]);
        }
        if options.fast_ack {
            args.push("--fast-ack".to_owned());
        }
        if let Some(mbit) = options.uplink_mbit {
            args.extend(["--uplink".to_owned(), mbit.to_string()]);
        }
        args
    }
}

struct Plan {
    form: Form,
    /// A plain sentence and the technical details of each change.
    result: std::result::Result<Vec<(String, String)>, String>,
}

/// What this page shows or changes, but other parts of the window own.
pub struct Shared<'a> {
    /// Names the game for the elevated copy of this program.
    pub game_args: &'a [String],
    pub programs: &'a mut Programs,
    pub background: &'a mut Background,
    pub tips: &'a [Tip],
    /// Whether the welcome is shown after a start.
    pub welcome: &'a mut bool,
    pub face: &'a mut Face,
    pub setup: &'a Setup,
    /// What the player removes from it.
    pub forget: &'a mut Option<Forget>,
}

pub struct Fix {
    pub form: Form,
    applied: std::result::Result<Vec<Change>, String>,
    plan: Option<Plan>,
    job: Job,
    outcome: Option<String>,
    mode: Option<std::result::Result<Setting, String>>,
    mode_outcome: Option<String>,
    game_mode: Option<GameMode>,
    search_note: Option<String>,
}

impl Fix {
    pub fn new(form: Form) -> Self {
        Self {
            form,
            applied: tune::applied(Area::Network).map_err(remembered),
            plan: None,
            job: Job::default(),
            outcome: None,
            mode: None,
            mode_outcome: None,
            game_mode: None,
            search_note: None,
        }
    }

    /// Starts, stops or moves game mode to another game.
    pub fn follow_game(&mut self, profile: Result<Profile>) {
        // The old one has to end first, or its end would switch off the new one.
        self.game_mode = None;
        if self.form.game_mode && cfg!(windows) {
            self.game_mode = profile.ok().map(GameMode::start);
        }
    }

    pub fn status(&self) -> Option<Status> {
        self.game_mode.as_ref().map(GameMode::status)
    }

    pub fn game_mode_in_words(&self) -> String {
        match self.status() {
            None => "off".into(),
            Some(Status::WaitingForGame) => "waits for the game".into(),
            Some(Status::Active) => "active".into(),
            Some(Status::NoWifi) => "not needed, no Wi-Fi".into(),
            Some(Status::Failed(error)) => format!("failed: {error}"),
        }
    }

    pub fn game_changed(&mut self) {
        self.plan = None;
        self.mode = None;
        self.mode_outcome = None;
    }

    pub fn poll(&mut self, ctx: &egui::Context) {
        let Some(result) = self.job.poll() else {
            return;
        };
        self.plan = None;
        self.applied = tune::applied(Area::Network).map_err(remembered);
        if result.is_ok() {
            let active = self
                .applied
                .as_ref()
                .is_ok_and(|changes| !changes.is_empty());
            let done = if active {
                tr("Changes applied. Your game has priority now.")
            } else {
                tr("Changes undone. Your settings are as they were before.")
            };
            widgets::toast(ctx, done);
        }
        self.outcome = result.err().map(remembered);
    }

    fn run_elevated(&mut self, args: Vec<String>) {
        self.outcome = None;
        self.job.start(args);
    }

    pub fn show(
        &mut self,
        ui: &mut egui::Ui,
        profile: Result<Profile>,
        shared: Shared<'_>,
    ) -> Option<Step> {
        let Shared {
            game_args,
            programs,
            background,
            tips,
            welcome,
            face,
            setup,
            forget,
        } = shared;
        let mut step = None;
        sides(ui, |ui, side| {
            if side == Side::Left {
                step = show_tips(ui, tips);
                ui.add_space(26.0);
                match &profile {
                    Ok(profile) => self.show_network(ui, profile, game_args, programs),
                    Err(error) => {
                        theme::heading(ui, tr("Give your game priority"), theme::HEADLINE);
                        ui.label(error.for_player());
                    }
                }
                if !setup.game.is_empty() {
                    ui.add_space(26.0);
                    *forget = setup::show(ui, setup);
                }
                return;
            }
            if let Ok(profile) = &profile
                && cfg!(windows)
            {
                self.show_game_mode(ui, profile);
                ui.add_space(26.0);
            }
            show_settings(ui, background, welcome, face);
        });
        step
    }

    fn show_network(
        &mut self,
        ui: &mut egui::Ui,
        profile: &Profile,
        game_args: &[String],
        programs: &mut Programs,
    ) {
        match &self.applied {
            Err(error) => {
                theme::heading(
                    ui,
                    tr("We couldn't read the list of changes"),
                    theme::HEADLINE,
                );
                ui.label(error);
            }
            Ok(changes) if changes.is_empty() => {
                self.show_form(ui, profile, game_args, programs);
            }
            Ok(_) => self.show_applied(ui),
        }
        if let Some(error) = &self.outcome {
            ui.add_space(6.0);
            ui.label(match &self.applied {
                Ok(changes) if changes.is_empty() => {
                    tr("The changes weren't applied. Your settings are as they were before.")
                }
                _ => tr("The changes weren't undone and may still be active. Try again."),
            });
            theme::muted(ui, error);
        }
        if profile.net_mode.is_some() {
            ui.add_space(26.0);
            self.show_mode(ui, profile);
        }
    }

    fn show_game_mode(&mut self, ui: &mut egui::Ui, profile: &Profile) {
        theme::heading(ui, tr("Game mode"), theme::HEADLINE);
        let mut on = self.form.game_mode;
        if widgets::switch(ui, &mut on, tr("Pause Wi-Fi searches while you play")).changed() {
            self.form.game_mode = on;
            self.follow_game(Ok(profile.clone()));
        }
        theme::muted(
            ui,
            tr(
                "Windows searches for Wi-Fi networks from time to time, and your game can lag for a moment each time. This pauses the search while you play and Netlane is running.",
            ),
        );
        match self.status() {
            None => {}
            Some(Status::WaitingForGame) => {
                ui.label(tr!(
                    "Ready. Starts when you open {game}.",
                    game = profile.name
                ));
            }
            Some(Status::Active) => {
                ui.label(tr("Active. Windows isn't searching for networks."));
            }
            Some(Status::NoWifi) => {
                ui.label(tr("Not needed. This PC isn't using Wi-Fi."));
            }
            Some(Status::Failed(error)) => {
                ui.label(tr("We couldn't pause the search. Nothing was changed. Restart Netlane to try again."));
                theme::muted(ui, error);
            }
        }
    }

    fn show_form(
        &mut self,
        ui: &mut egui::Ui,
        profile: &Profile,
        game_args: &[String],
        programs: &mut Programs,
    ) {
        theme::heading(ui, tr("Give your game priority"), theme::HEADLINE);
        theme::muted(
            ui,
            tr(
                "Use this when other programs on this PC cause lag. If you aren't sure, open Test and include downloads and uploads.",
            ),
        );
        ui.add_space(8.0);
        if cfg!(windows) {
            self.cap_rows(ui, programs);
            ui.add_space(8.0);
            widgets::switch(
                ui,
                &mut self.form.fast_ack,
                tr("Answer the game server without delay"),
            );
            theme::muted(
                ui,
                tr(
                    "Helps only in a few games, such as Path of Exile 2. It makes no difference in most shooters. If you aren't sure, leave it off.",
                ),
            );
        } else {
            ui.horizontal(|ui| {
                ui.label(tr("Limit all uploads to"));
                ui.add(mbit_box(&mut self.form.uplink));
            });
            theme::muted(ui, tr("Enter about 90% of your upload speed."));
        }

        let options = self.form.options();
        if self.plan.as_ref().is_none_or(|p| p.form != self.form) {
            let result = options
                .as_ref()
                .map_err(ToString::to_string)
                .and_then(|o| tune::plan(profile, o).map_err(|e| e.for_player()))
                .map(|changes| {
                    changes
                        .iter()
                        .map(|change| (change.describe(), change.technical()))
                        .collect()
                });
            self.plan = Some(Plan {
                form: self.form.clone(),
                result,
            });
        }
        ui.add_space(12.0);
        let mut ready = !self.job.running();
        match self.plan.as_ref().map(|p| &p.result) {
            Some(Ok(lines)) => {
                theme::heading(ui, tr("What will change"), theme::SECTION);
                for (line, technical) in lines {
                    theme::muted(ui, line).on_hover_text(technical);
                }
            }
            Some(Err(error)) => {
                ready = false;
                ui.add(egui::Label::new(error).wrap());
            }
            None => {}
        }
        ui.add_space(6.0);
        let label = if self.job.running() {
            tr("Applying changes...")
        } else {
            tr("Apply changes")
        };
        if ui.add_enabled(ready, theme::primary(label)).clicked()
            && let Ok(options) = options
        {
            let mut args = game_args.to_vec();
            args.extend(Form::args(&options));
            self.run_elevated(args);
        }
        theme::muted(
            ui,
            if cfg!(windows) {
                tr("Windows will ask for permission. You can undo all changes at any time.")
            } else {
                tr("Your system will ask for your password. You can undo all changes at any time.")
            },
        );
    }

    fn cap_rows(&mut self, ui: &mut egui::Ui, programs: &mut Programs) {
        theme::heading(ui, tr("Limit uploads of"), theme::SECTION);
        let mut remove = None;
        for (index, (exe, mbit)) in self.form.caps.iter_mut().enumerate() {
            ui.horizontal(|ui| {
                program_picker(ui, &format!("cap{index}"), exe, programs);
                ui.add(mbit_box(mbit));
                if ui.button(tr("Remove program")).clicked() {
                    remove = Some(index);
                }
            });
        }
        if let Some(index) = remove {
            self.form.caps.remove(index);
        }
        ui.horizontal(|ui| {
            if ui.button(tr("Add program")).clicked() {
                self.form.caps.push((String::new(), 2.0));
            }
            if ui
                .button(tr("Find uploading programs"))
                .on_hover_text(tr(
                    "Adds open cloud storage, game launcher and torrent programs to the list",
                ))
                .clicked()
            {
                programs.refresh();
                self.add_uploaders(&programs.all);
            }
        });
        if let Some(note) = &self.search_note {
            theme::muted(ui, note);
        }
    }

    fn add_uploaders(&mut self, running: &[String]) {
        const LIMIT_MBIT: f64 = 2.0;
        let caps = &mut self.form.caps;
        caps.retain(|(exe, _)| !exe.trim().is_empty());
        let before = caps.len();
        for exe in tune::running_uploaders(running) {
            if !caps
                .iter()
                .any(|(known, _)| known.eq_ignore_ascii_case(exe))
            {
                caps.push((exe.into(), LIMIT_MBIT));
            }
        }
        self.search_note = Some(match caps.len() - before {
            0 => tr("No other uploading programs found").into(),
            1 => tr("1 program added").into(),
            count => tr!("{count} programs added", count = count),
        });
    }

    fn show_applied(&mut self, ui: &mut egui::Ui) {
        let Ok(changes) = &self.applied else { return };
        theme::heading(ui, tr("Your game has priority"), theme::HEADLINE);
        for change in changes {
            theme::muted(ui, change.describe()).on_hover_text(change.technical());
        }
        if tune::needs_restart(changes) {
            ui.label(tr("Restart Windows once for all changes to take effect."));
        }
        ui.add_space(6.0);
        let label = if self.job.running() {
            tr("Undoing changes...")
        } else {
            tr("Undo changes")
        };
        if ui
            .add_enabled(!self.job.running(), theme::primary(label))
            .clicked()
        {
            self.run_elevated(vec!["restore".into(), "--only=network".into()]);
        }
    }

    fn show_mode(&mut self, ui: &mut egui::Ui, profile: &Profile) {
        theme::heading(
            ui,
            &tr!("Network mode of {game}", game = profile.name),
            theme::SECTION,
        );
        theme::muted(
            ui,
            tr(
                "Lockstep waits for the server on every action and works well with a low ping. Predictive hides lag, but can move you back a step. If you aren't sure, leave it on Auto.",
            ),
        );
        let mode = self
            .mode
            .get_or_insert_with(|| netmode::read(profile, None).map_err(|e| e.for_player()));
        match mode {
            Err(_) => {
                ui.label(tr("We couldn't find the settings of this game. Start the game once, then check again."));
                if ui.button(tr("Check again")).clicked() {
                    self.mode = None;
                }
            }
            Ok(setting) => {
                let mut picked = None;
                ui.horizontal(|ui| {
                    for value in profile.net_mode.iter().flat_map(|m| &m.values) {
                        if ui
                            .selectable_label(*value == setting.value, value)
                            .clicked()
                        {
                            picked = Some(value.clone());
                        }
                    }
                });
                if let Some(value) = picked {
                    self.mode_outcome = match netmode::write(profile, setting, &value) {
                        Ok(Some(backup)) => Some(tr!(
                            "Network mode saved. A copy of the old settings is at {path}",
                            path = backup.display()
                        )),
                        Ok(None) => None,
                        Err(error) => Some(remembered(error)),
                    };
                    self.mode = None;
                }
            }
        }
        if let Some(outcome) = &self.mode_outcome {
            ui.add(egui::Label::new(outcome).wrap());
        }
    }
}

fn show_settings(
    ui: &mut egui::Ui,
    background: &mut Background,
    welcome: &mut bool,
    face: &mut Face,
) {
    background.show(ui);
    if cfg!(windows) {
        ui.add_space(26.0);
        background.show_fps_form(ui);
        ui.add_space(26.0);
        background.show_overlay_form(ui);
        ui.add_space(26.0);
    }
    show_extras(ui);
    theme::heading(ui, tr("Text size"), theme::HEADLINE);
    show_text_look(ui, face);
    ui.add_space(26.0);
    theme::heading(ui, tr("When Netlane starts"), theme::HEADLINE);
    widgets::switch(ui, welcome, tr("Show the welcome page"));
    theme::muted(
        ui,
        tr("It looks for your game and checks your connection and graphics card."),
    );
}

/// Only those that the player has picked in the setup.
fn show_extras(ui: &mut egui::Ui) {
    let id = ui.id().with("extras");
    // Looking at the disk once per start is enough.
    let there = ui.data_mut(|data| {
        data.get_temp_mut_or_insert_with(id, || Extra::ALL.map(Extra::is_installed))
            .to_owned()
    });
    if !there.contains(&true) {
        return;
    }
    theme::heading(ui, tr("More programs"), theme::HEADLINE);
    ui.horizontal_wrapped(|ui| {
        for (extra, there) in Extra::ALL.into_iter().zip(there) {
            let text = match extra {
                Extra::Mirror => tr("Open Screen Mirroring"),
                Extra::Livestream => tr("Open Livestream"),
            };
            if there
                && ui.button(text).clicked()
                && let Err(error) = extra.open()
            {
                widgets::toast(ui.ctx(), remembered(error));
            }
        }
    });
    theme::muted(
        ui,
        tr("They run on their own. To add or remove them, run the setup again."),
    );
    ui.add_space(26.0);
}

/// The toolkit keeps the size for the next start.
fn show_text_look(ui: &mut egui::Ui, face: &mut Face) {
    let now = ui.ctx().zoom_factor();
    ui.horizontal(|ui| {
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
    theme::muted(ui, tr("Makes everything in this window larger."));
    ui.add_space(26.0);
    theme::heading(ui, tr("Font"), theme::HEADLINE);
    if widgets::faces(ui, face) {
        theme::set_face(ui.ctx(), *face);
    }
    theme::muted(
        ui,
        tr("For this window. The overlay has a font of its own."),
    );
}

/// Returns the page that the player wants to go to.
fn show_tips(ui: &mut egui::Ui, tips: &[Tip]) -> Option<Step> {
    let mut picked = None;
    theme::heading(ui, tr("Lower your ping"), theme::HEADLINE);
    let open = tips.iter().filter(|tip| !tip.fine).count();
    theme::muted(
        ui,
        match open {
            0 => tr("Everything here looks good.").to_owned(),
            1 => tr("1 thing can improve your ping.").into(),
            count => tr!("{count} things can improve your ping.", count = count),
        },
    );
    ui.add_space(4.0);
    widgets::card(ui, |ui| {
        picked = widgets::tips(ui, tips);
    });
    picked
}

fn mbit_box(value: &mut f64) -> egui::DragValue<'_> {
    egui::DragValue::new(value)
        .range(0.1..=10_000.0)
        .speed(0.1)
        .max_decimals(1)
        .suffix(" Mbit/s")
}
