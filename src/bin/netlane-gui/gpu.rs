use eframe::egui::{self, RichText};
use netlane::{
    gpu::{self, App, Detail, Monitor, PowerLimit, Reading, Snapshot},
    tune::{self, Area, Change},
};

use crate::{column, elevated::Job, theme};

pub struct Gpu {
    monitor: Option<Monitor>,
    applied: std::result::Result<Vec<Change>, String>,
    /// What the slider shows. `None` until the card was read.
    wanted: Option<i32>,
    job: Job,
    problem: Option<String>,
    /// Program whose "Close" was clicked once.
    closing: Option<String>,
    close_note: Option<String>,
}

impl Gpu {
    pub fn new() -> Self {
        Self {
            monitor: None,
            applied: applied(),
            wanted: None,
            job: Job::default(),
            problem: None,
            closing: None,
            close_note: None,
        }
    }

    /// While nobody looks at the page, the card is only read for alerts.
    pub fn hide(&mut self, watch: bool) {
        let kept = self.monitor.take().filter(|m| m.detail == Detail::Card);
        self.monitor = watch.then(|| kept.unwrap_or_else(|| Monitor::start(Detail::Card)));
        self.closing = None;
        self.close_note = None;
    }

    /// The card as last read, or `None` before the first reading.
    pub fn latest(&self) -> Option<Snapshot> {
        self.monitor.as_ref()?.latest()
    }

    pub fn poll(&mut self) {
        if let Some(result) = self.job.poll() {
            self.applied = applied();
            self.problem = result.err().map(|e| e.to_string());
            // A new one sees the change at once.
            self.monitor = None;
            self.wanted = None;
        }
    }

    /// `games` are program names that must not be offered for closing.
    pub fn show(&mut self, ui: &mut egui::Ui, games: Vec<String>) {
        let detail = Detail::Everything(games);
        let latest = match &self.monitor {
            Some(monitor) if monitor.detail == detail => monitor.latest(),
            _ => {
                self.monitor = Some(Monitor::start(detail));
                None
            }
        };
        column(ui, |ui| {
            let Some(snapshot) = latest else {
                theme::heading(ui, "Reading the graphics card", theme::HEADLINE);
                ui.spinner();
                return;
            };
            self.show_card(ui, snapshot.card);
            ui.add_space(26.0);
            self.show_apps(ui, snapshot.apps);
        });
    }

    fn show_card(&mut self, ui: &mut egui::Ui, card: std::result::Result<Option<Reading>, String>) {
        match card {
            Err(error) => {
                theme::heading(ui, "Cannot read the graphics card", theme::HEADLINE);
                ui.label("Install the driver of your card again, then restart netlane.");
                theme::muted(ui, error);
            }
            Ok(None) => {
                theme::heading(ui, "No graphics card found", theme::HEADLINE);
                theme::muted(
                    ui,
                    "Install the newest driver from the maker of your card: NVIDIA, AMD or Intel.",
                );
            }
            Ok(Some(reading)) => {
                show_sensors(ui, &reading);
                ui.add_space(26.0);
                self.show_limit(ui, reading.limit);
            }
        }
    }

    fn show_apps(&mut self, ui: &mut egui::Ui, apps: std::result::Result<Vec<App>, String>) {
        theme::heading(ui, "What uses your graphics card", theme::HEADLINE);
        theme::muted(
            ui,
            "Close what you do not need while you play. The game gets more, and the card stays cooler.",
        );
        ui.add_space(8.0);
        match apps {
            Err(error) => {
                ui.label("Windows cannot show this on your PC.");
                theme::muted(ui, error);
            }
            Ok(apps) if apps.is_empty() => {
                ui.label("Nothing right now.");
            }
            Ok(apps) => {
                egui::Grid::new("apps")
                    .num_columns(3)
                    .spacing([28.0, 6.0])
                    .show(ui, |ui| {
                        for app in &apps {
                            self.app_row(ui, app);
                            ui.end_row();
                        }
                    });
            }
        }
        if let Some(note) = &self.close_note {
            theme::muted(ui, note);
        }
    }

    fn app_row(&mut self, ui: &mut egui::Ui, app: &App) {
        ui.label(format!("{:.0}%", app.percent));
        let name = app.title.as_deref().unwrap_or(&app.exe);
        ui.allocate_ui_with_layout(
            egui::vec2(380.0, 24.0),
            egui::Layout::left_to_right(egui::Align::Center),
            |ui| {
                ui.set_width(380.0);
                ui.add(egui::Label::new(name).truncate())
                    .on_hover_text(&app.exe);
            },
        );
        if !app.can_close {
            return;
        }
        ui.horizontal(|ui| {
            if self.closing.as_ref() != Some(&app.exe) {
                if ui.button("Close").clicked() {
                    self.closing = Some(app.exe.clone());
                    self.close_note = None;
                }
                return;
            }
            if ui.button("Close all its windows").clicked() {
                self.closing = None;
                self.close_note = Some(match gpu::close(app) {
                    Ok(()) => format!("Asked {name} to close. It may ask you to save first."),
                    Err(error) => format!("{name} could not be closed: {error}"),
                });
            }
            if ui.button("Keep").clicked() {
                self.closing = None;
            }
        });
    }

    fn show_limit(&mut self, ui: &mut egui::Ui, limit: Option<PowerLimit>) {
        theme::heading(ui, "Make it cooler", theme::HEADLINE);
        theme::muted(
            ui,
            "Best way: set an FPS limit in the graphics settings of the game, the same as your monitor's Hz.",
        );
        ui.add_space(8.0);
        match &self.applied {
            Err(error) => {
                ui.label("Cannot read what was changed.");
                theme::muted(ui, error);
            }
            Ok(changes) if !changes.is_empty() => self.show_applied(ui, limit),
            Ok(_) => match limit {
                Some(limit) if limit.can_be_lowered() => self.show_slider(ui, limit),
                _ => {
                    theme::muted(
                        ui,
                        "netlane can also lower the power of many AMD Radeon cards, but not of this card.",
                    );
                }
            },
        }
        if let Some(problem) = &self.problem {
            ui.add_space(6.0);
            ui.label("That did not work.");
            theme::muted(ui, problem);
        }
    }

    fn show_slider(&mut self, ui: &mut egui::Ui, limit: PowerLimit) {
        ui.label("You can also let the card use less power. It gets cooler and quieter, and a little slower.");
        let wanted = self.wanted.get_or_insert(limit.lowest);
        ui.horizontal(|ui| {
            ui.label("Power");
            ui.add(
                egui::Slider::new(wanted, limit.lowest..=0)
                    .step_by(f64::from(limit.step))
                    .suffix("%"),
            );
        });
        theme::muted(
            ui,
            format!(
                "0% is normal. Your card allows {}% at most. Now it is at {}%.",
                limit.lowest, limit.percent
            ),
        );
        ui.add_space(6.0);
        let wanted = *wanted;
        let label = if self.job.running() {
            "Applying"
        } else {
            "Use less power"
        };
        let ready = !self.job.running() && wanted != limit.percent;
        if ui.add_enabled(ready, theme::primary(label)).clicked() {
            self.start(vec![
                "gpu".into(),
                format!("--limit={wanted}"),
                "--apply".into(),
            ]);
        }
        theme::muted(
            ui,
            "Windows asks for permission. One click undoes it. This is safe: fans and voltage are not touched.",
        );
    }

    fn show_applied(&mut self, ui: &mut egui::Ui, limit: Option<PowerLimit>) {
        let Ok(changes) = &self.applied else { return };
        for change in changes {
            ui.label(change.describe())
                .on_hover_text(change.technical());
        }
        if !self.job.running() && !tune::gpu_limit_holds(changes, limit) {
            theme::muted(
                ui,
                "This is not active any more, for example after a restart. Click undo, then set it again.",
            );
        }
        ui.add_space(6.0);
        let label = if self.job.running() {
            "Undoing"
        } else {
            "Back to normal power"
        };
        if ui
            .add_enabled(!self.job.running(), theme::primary(label))
            .clicked()
        {
            self.start(vec!["restore".into(), "--only=gpu".into()]);
        }
    }

    fn start(&mut self, args: Vec<String>) {
        self.problem = None;
        self.job.start(args);
    }
}

fn applied() -> std::result::Result<Vec<Change>, String> {
    tune::applied(Area::Gpu).map_err(|e| e.to_string())
}

fn show_sensors(ui: &mut egui::Ui, reading: &Reading) {
    ui.horizontal(|ui| match reading.hottest().zip(reading.heat()) {
        Some((hottest, heat)) => {
            theme::heading(ui, &format!("{hottest:.0} °C"), theme::HEADLINE);
            ui.label(
                RichText::new(heat.label())
                    .font(theme::strong(theme::SECTION))
                    .color(theme::heat(heat)),
            );
        }
        None => {
            theme::heading(
                ui,
                "Your card does not tell its temperature",
                theme::HEADLINE,
            );
        }
    });
    theme::muted(ui, &reading.name);
    ui.add_space(8.0);
    let degrees = |value: Option<f64>| value.map(|v| format!("{v:.0} °C"));
    let power = reading.watts.map(|w| format!("{w:.0} W")).or_else(|| {
        reading
            .power_percent
            .map(|p| format!("{p:.0}% of the maximum"))
    });
    // What a card does not tell is left out.
    let rows = [
        ("Hottest point", degrees(reading.hotspot)),
        // The only temperature is already in the headline.
        (
            "Average",
            degrees(reading.temperature.filter(|_| reading.hotspot.is_some())),
        ),
        ("Power", power),
        ("Fan", reading.fan_rpm.map(|rpm| format!("{rpm} rpm"))),
    ];
    egui::Grid::new("sensors")
        .num_columns(2)
        .spacing([28.0, 6.0])
        .show(ui, |ui| {
            for (name, value) in rows {
                if let Some(value) = value {
                    ui.label(RichText::new(name).color(theme::MUTED));
                    ui.label(value);
                    ui.end_row();
                }
            }
        });
}
