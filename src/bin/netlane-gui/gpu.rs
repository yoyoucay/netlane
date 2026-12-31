use std::time::{Duration, Instant};

use eframe::egui::{self, Align, Color32, Layout, Margin, RichText};
use netlane::{
    gpu::{self, App, Detail, Kind, Monitor, PowerLimit, Reading, Snapshot},
    report, sys,
    tune::{self, Area, Change},
};

use crate::{
    column,
    elevated::Job,
    remembered, theme,
    widgets::{self, Step},
};

/// From this percentage on, a program takes something away from the game.
const HUNGRY: f64 = 10.0;

/// A program that was asked to close.
struct Asked {
    exe: String,
    name: String,
    at: Instant,
}

pub struct Gpu {
    monitor: Option<Monitor>,
    applied: std::result::Result<Vec<Change>, String>,
    /// What the slider shows. `None` until the card was read.
    wanted: Option<i32>,
    job: Job,
    problem: Option<String>,
    /// Program whose "Close" was clicked once.
    closing: Option<String>,
    asked: Option<Asked>,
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
            asked: None,
        }
    }

    /// While nobody looks at the page, the card is only read for alerts.
    pub fn hide(&mut self, watch: bool) {
        let kept = self.monitor.take().filter(|m| m.detail == Detail::Card);
        self.monitor = watch.then(|| kept.unwrap_or_else(|| Monitor::start(Detail::Card)));
        self.closing = None;
        self.asked = None;
    }

    /// The card as last read, or `None` before the first reading.
    pub fn latest(&self) -> Option<Snapshot> {
        self.monitor.as_ref()?.latest()
    }

    pub fn poll(&mut self, ctx: &egui::Context) {
        if let Some(result) = self.job.poll() {
            self.applied = applied();
            if result.is_ok() {
                let limited = self
                    .applied
                    .as_ref()
                    .is_ok_and(|changes| !changes.is_empty());
                let done = if limited {
                    "Done. Your graphics card uses less power now."
                } else {
                    "Done. Your graphics card has its normal power again."
                };
                widgets::toast(ctx, done);
            }
            self.problem = result.err().map(remembered);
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
            let limit = show_card(ui, snapshot.card);
            ui.add_space(16.0);
            self.show_apps(ui, snapshot.apps);
            if let Some(limit) = limit {
                ui.add_space(12.0);
                widgets::card(ui, |ui| self.show_limit(ui, limit));
            }
        });
    }

    fn show_apps(&mut self, ui: &mut egui::Ui, apps: std::result::Result<Vec<App>, String>) {
        theme::heading(ui, "What uses your graphics card", theme::HEADLINE);
        let apps = match apps {
            Err(error) => {
                report::remember(&error);
                ui.label("Windows cannot show this on your PC.");
                theme::muted(ui, error);
                return;
            }
            Ok(apps) => apps,
        };
        self.follow_closing(ui.ctx());
        let (advice, fine) = gpu::advice(&apps);
        widgets::step(ui, "", &Step::Done(&advice, fine));
        ui.add_space(8.0);
        for (kind, title) in [
            (Kind::Game, "Your game"),
            (Kind::Open, "Open programs"),
            (Kind::Background, "Running in the background"),
        ] {
            // Already sorted, the hungriest first.
            let group: Vec<&App> = apps.iter().filter(|app| app.kind == kind).collect();
            if group.is_empty() {
                continue;
            }
            theme::muted(ui, title);
            for app in group {
                self.app_row(ui, app);
            }
            ui.add_space(8.0);
        }
        let windows: Vec<&App> = apps.iter().filter(|a| a.kind == Kind::Windows).collect();
        if !windows.is_empty() {
            let total = windows
                .iter()
                .map(|app| app.percent)
                .sum::<f64>()
                .min(100.0);
            theme::muted(ui, "Windows itself");
            usage_row(ui, "windows", "Windows", total, theme::MUTED, |_| {}).on_hover_text(
                format!(
                    "Draws your desktop and all windows. It has to run: {}",
                    windows
                        .iter()
                        .map(|app| app.exe.as_str())
                        .collect::<Vec<_>>()
                        .join(", ")
                ),
            );
        }
    }

    /// Tells what became of a program that was asked to close.
    fn follow_closing(&mut self, ctx: &egui::Context) {
        const PATIENCE: Duration = Duration::from_secs(8);
        let Some(asked) = &self.asked else { return };
        if sys::find_processes(std::slice::from_ref(&asked.exe)).is_ok_and(|p| p.is_empty()) {
            widgets::toast(ctx, format!("{} is closed", asked.name));
        } else if asked.at.elapsed() < PATIENCE {
            return;
        } else if sys::open_programs()
            .is_ok_and(|open| !open.iter().any(|p| p.exe.eq_ignore_ascii_case(&asked.exe)))
        {
            let text = format!(
                "{} closed its window, but keeps running beside the clock",
                asked.name
            );
            widgets::toast(ctx, text);
        } else {
            let text = format!(
                "{} is still open. Look at its window: it may ask you something.",
                asked.name
            );
            widgets::toast(ctx, text);
        }
        self.asked = None;
    }

    fn app_row(&mut self, ui: &mut egui::Ui, app: &App) {
        let color = match app.kind {
            Kind::Game => theme::GOOD,
            _ if app.percent >= HUNGRY => theme::SLOW,
            _ => theme::MUTED,
        };
        let name = app.name().to_owned();
        usage_row(ui, &app.exe, &name, app.percent, color, |ui| {
            if app.kind != Kind::Open {
                return;
            }
            if self.asked.as_ref().is_some_and(|a| a.exe == app.exe) {
                ui.spinner();
                ui.label("Closing");
            } else if self.closing.as_ref() == Some(&app.exe) {
                // Drawn from the right.
                if ui.button("Keep").clicked() {
                    self.closing = None;
                }
                if ui
                    .add(theme::primary("Close it"))
                    .on_hover_text("Closes all its windows. It may ask you to save first.")
                    .clicked()
                {
                    self.closing = None;
                    match gpu::close(app) {
                        Ok(()) => {
                            self.asked = Some(Asked {
                                exe: app.exe.clone(),
                                name: name.clone(),
                                at: Instant::now(),
                            });
                        }
                        Err(error) => {
                            report::remember(&error);
                            widgets::toast(
                                ui.ctx(),
                                format!("{name} could not be closed: {error}"),
                            );
                        }
                    }
                }
            } else if ui.button("Close").clicked() {
                self.closing = Some(app.exe.clone());
            }
        })
        .on_hover_text(&app.exe);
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
    tune::applied(Area::Gpu).map_err(remembered)
}

/// Returns what is known about the power limit, or `None` without a card.
#[allow(clippy::option_option)]
fn show_card(
    ui: &mut egui::Ui,
    card: std::result::Result<Option<Reading>, String>,
) -> Option<Option<PowerLimit>> {
    match card {
        Err(error) => {
            theme::heading(ui, "Cannot read the graphics card", theme::HEADLINE);
            ui.label("Install the driver of your card again, then restart netlane.");
            theme::muted(ui, error);
            None
        }
        Ok(None) => {
            theme::heading(ui, "No graphics card found", theme::HEADLINE);
            theme::muted(
                ui,
                "Install the newest driver from the maker of your card: NVIDIA, AMD or Intel.",
            );
            None
        }
        Ok(Some(reading)) => {
            widgets::card(ui, |ui| show_sensors(ui, &reading));
            Some(reading.limit)
        }
    }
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
    ui.horizontal_wrapped(|ui| {
        ui.spacing_mut().item_spacing.x = 44.0;
        for (name, value) in rows {
            if let Some(value) = value {
                ui.vertical(|ui| {
                    ui.spacing_mut().item_spacing.y = 2.0;
                    ui.label(RichText::new(name).small().color(theme::MUTED));
                    ui.label(RichText::new(value).font(theme::strong(theme::SECTION)));
                });
            }
        }
    });
}

/// One program: its name, how much it uses, and room for buttons at the right.
fn usage_row(
    ui: &mut egui::Ui,
    id: &str,
    name: &str,
    percent: f64,
    color: Color32,
    buttons: impl FnOnce(&mut egui::Ui),
) -> egui::Response {
    const HEIGHT: f32 = 46.0;
    const BAR: egui::Vec2 = egui::vec2(170.0, 8.0);
    const NUMBER: f32 = 48.0;
    const BUTTONS: f32 = 180.0;
    egui::Frame::new()
        .fill(theme::SURFACE)
        .corner_radius(8.0)
        .inner_margin(Margin::symmetric(14, 0))
        .show(ui, |ui| {
            let size = egui::vec2(ui.available_width(), HEIGHT);
            ui.allocate_ui_with_layout(size, Layout::left_to_right(Align::Center), |ui| {
                ui.set_min_size(size);
                let gaps = 3.0 * ui.spacing().item_spacing.x;
                let width = (size.x - BAR.x - NUMBER - BUTTONS - gaps).max(80.0);
                let fixed = |ui: &mut egui::Ui, width: f32, text: RichText| {
                    ui.allocate_ui_with_layout(
                        egui::vec2(width, HEIGHT),
                        Layout::left_to_right(Align::Center),
                        |ui| {
                            ui.set_min_width(width);
                            ui.add(egui::Label::new(text).truncate());
                        },
                    );
                };
                fixed(
                    ui,
                    width,
                    RichText::new(name).font(theme::strong(theme::BODY)),
                );
                let part = (percent / 100.0) as f32;
                widgets::bar(ui, egui::Id::new(("usage", id)), BAR, part, color);
                fixed(ui, NUMBER, RichText::new(format!("{percent:.0}%")));
                ui.with_layout(Layout::right_to_left(Align::Center), buttons);
            });
        })
        .response
}
