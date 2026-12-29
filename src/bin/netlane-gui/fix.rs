use std::{
    sync::mpsc::{self, Receiver, TryRecvError},
    thread,
};

use eframe::egui;
use netlane::{
    error::{Error, Result},
    netmode::{self, Setting},
    profile::Profile,
    sys,
    tune::{self, Change, Options},
};
use serde::{Deserialize, Serialize};

use crate::{
    app::{Programs, program_picker},
    column, theme,
};

#[derive(Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Form {
    caps: Vec<(String, f64)>,
    fast_ack: bool,
    uplink: f64,
}

impl Default for Form {
    fn default() -> Self {
        Self {
            caps: vec![("steam.exe".into(), 2.0)],
            fast_ack: false,
            uplink: 10.0,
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
                format!("{}={mbit}", exe.trim())
                    .parse()
                    .map_err(Error::Elevated)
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
    result: std::result::Result<Vec<String>, String>,
}

pub struct Fix {
    pub form: Form,
    applied: std::result::Result<Vec<Change>, String>,
    plan: Option<Plan>,
    job: Option<Receiver<Result<()>>>,
    outcome: Option<String>,
    mode: Option<std::result::Result<Setting, String>>,
    mode_outcome: Option<String>,
}

impl Fix {
    pub fn new(form: Form) -> Self {
        Self {
            form,
            applied: tune::applied().map_err(|e| e.to_string()),
            plan: None,
            job: None,
            outcome: None,
            mode: None,
            mode_outcome: None,
        }
    }

    pub fn game_changed(&mut self) {
        self.plan = None;
        self.mode = None;
        self.mode_outcome = None;
    }

    pub fn poll(&mut self) {
        let Some(job) = &self.job else { return };
        let result = match job.try_recv() {
            Err(TryRecvError::Empty) => return,
            Ok(result) => result,
            Err(TryRecvError::Disconnected) => {
                Err(Error::Elevated("the step stopped early".into()))
            }
        };
        self.job = None;
        self.plan = None;
        self.applied = tune::applied().map_err(|e| e.to_string());
        self.outcome = result.err().map(|e| e.to_string());
    }

    fn run_elevated(&mut self, args: Vec<String>) {
        let (sender, receiver) = mpsc::channel();
        thread::spawn(move || {
            // Nobody is listening if the window closed meanwhile; the change itself still counts.
            let _ = sender.send(sys::run_elevated(&args));
        });
        self.outcome = None;
        self.job = Some(receiver);
    }

    pub fn show(
        &mut self,
        ui: &mut egui::Ui,
        profile: Result<Profile>,
        game_args: &[String],
        programs: &mut Programs,
    ) {
        column(ui, |ui| {
            let profile = match profile {
                Ok(profile) => profile,
                Err(error) => {
                    ui.label(error.to_string());
                    return;
                }
            };
            match &self.applied {
                Err(error) => {
                    theme::heading(ui, "Cannot read the saved tuning", theme::HEADLINE);
                    ui.label(error);
                }
                Ok(changes) if changes.is_empty() => {
                    self.show_form(ui, &profile, game_args, programs);
                }
                Ok(_) => self.show_applied(ui),
            }
            if let Some(error) = &self.outcome {
                ui.add_space(6.0);
                ui.label(match &self.applied {
                    Ok(changes) if changes.is_empty() => {
                        "Not applied. Your settings are as they were."
                    }
                    _ => "Not undone. The tuning may still be active; try again.",
                });
                theme::muted(ui, error);
            }
            if profile.net_mode.is_some() {
                ui.add_space(26.0);
                self.show_mode(ui, &profile);
            }
        });
    }

    fn show_form(
        &mut self,
        ui: &mut egui::Ui,
        profile: &Profile,
        game_args: &[String],
        programs: &mut Programs,
    ) {
        theme::heading(ui, "Keep the line free for the game", theme::HEADLINE);
        theme::muted(
            ui,
            "Helps when uploads on this PC cause the lag. Run the busy-line test first to find out.",
        );
        ui.add_space(8.0);
        if cfg!(windows) {
            self.cap_rows(ui, programs);
            ui.add_space(8.0);
            ui.checkbox(&mut self.form.fast_ack, "Confirm every packet immediately");
            theme::muted(
                ui,
                "Only for games that use TCP, such as Path of Exile 2. Most shooters use UDP, where this does nothing. Leave it off if unsure.",
            );
        } else {
            ui.horizontal(|ui| {
                ui.label("Limit all uploads to");
                ui.add(mbit_box(&mut self.form.uplink));
            });
            theme::muted(ui, "Use about 90% of your real upload speed.");
        }

        let options = self.form.options();
        if self.plan.as_ref().is_none_or(|p| p.form != self.form) {
            let result = options
                .as_ref()
                .map_err(ToString::to_string)
                .and_then(|o| tune::plan(profile, o).map_err(|e| e.to_string()))
                .map(|changes| changes.iter().map(Change::describe).collect());
            self.plan = Some(Plan {
                form: self.form.clone(),
                result,
            });
        }
        ui.add_space(12.0);
        let mut ready = self.job.is_none();
        match self.plan.as_ref().map(|p| &p.result) {
            Some(Ok(lines)) => {
                theme::heading(ui, "What will change", theme::SECTION);
                for line in lines {
                    theme::muted(ui, line);
                }
            }
            Some(Err(error)) => {
                ready = false;
                ui.add(egui::Label::new(error).wrap());
            }
            None => {}
        }
        ui.add_space(6.0);
        let label = if self.job.is_some() {
            "Applying"
        } else {
            "Apply changes"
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
            "Asks for administrator rights. One click undoes everything.",
        );
    }

    fn cap_rows(&mut self, ui: &mut egui::Ui, programs: &mut Programs) {
        theme::heading(ui, "Upload limits", theme::SECTION);
        let mut remove = None;
        for (index, (exe, mbit)) in self.form.caps.iter_mut().enumerate() {
            ui.horizontal(|ui| {
                program_picker(ui, &format!("cap{index}"), exe, programs);
                ui.add(mbit_box(mbit));
                if ui.button("Remove").clicked() {
                    remove = Some(index);
                }
            });
        }
        if let Some(index) = remove {
            self.form.caps.remove(index);
        }
        if ui.button("Add program").clicked() {
            self.form.caps.push((String::new(), 2.0));
        }
    }

    fn show_applied(&mut self, ui: &mut egui::Ui) {
        let Ok(changes) = &self.applied else { return };
        theme::heading(ui, "Tuning is active", theme::HEADLINE);
        for change in changes {
            theme::muted(ui, change.describe());
        }
        if tune::needs_restart(changes) {
            ui.label("Restart Windows once so all of it takes effect.");
        }
        ui.add_space(6.0);
        let label = if self.job.is_some() {
            "Undoing"
        } else {
            "Undo changes"
        };
        if ui
            .add_enabled(self.job.is_none(), theme::primary(label))
            .clicked()
        {
            self.run_elevated(vec!["restore".into()]);
        }
    }

    fn show_mode(&mut self, ui: &mut egui::Ui, profile: &Profile) {
        theme::heading(
            ui,
            &format!("{} network mode", profile.name),
            theme::SECTION,
        );
        theme::muted(
            ui,
            "Lockstep waits for the server on every action. Predictive hides lag but can snap you back. The game does not document this setting, and players report mixed results.",
        );
        let mode = self
            .mode
            .get_or_insert_with(|| netmode::read(profile, None).map_err(|e| e.to_string()));
        match mode {
            Err(_) => {
                ui.label("Game settings file not found. Start the game once, then check again.");
                if ui.button("Check again").clicked() {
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
                        Ok(Some(backup)) => {
                            Some(format!("Saved. Original kept at {}", backup.display()))
                        }
                        Ok(None) => None,
                        Err(error) => Some(error.to_string()),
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

fn mbit_box(value: &mut f64) -> egui::DragValue<'_> {
    egui::DragValue::new(value)
        .range(0.1..=10_000.0)
        .speed(0.1)
        .max_decimals(1)
        .suffix(" Mbit/s")
}
