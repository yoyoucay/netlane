use eframe::egui::{self, RichText};
use netlane::{
    apps::Usage,
    gpu::{Detail, Monitor, PowerLimit, Reading, Snapshot},
    report,
    tune::{self, Area, Change},
};

use crate::{
    Side,
    apps::{self, Apps},
    column,
    elevated::Job,
    remembered, sides, theme, widgets,
};

pub struct Gpu {
    monitor: Option<Monitor>,
    applied: std::result::Result<Vec<Change>, String>,
    /// What the slider shows. `None` until the card was read.
    wanted: Option<i32>,
    job: Job,
    problem: Option<String>,
    pub apps: Apps,
}

impl Gpu {
    pub fn new() -> Self {
        Self {
            monitor: None,
            applied: applied(),
            wanted: None,
            job: Job::default(),
            problem: None,
            apps: Apps::default(),
        }
    }

    /// While nobody looks at the page, the card is only read for alerts.
    pub fn hide(&mut self, watch: bool) {
        let kept = self.monitor.take().filter(|m| m.detail == Detail::Card);
        self.monitor = watch.then(|| kept.unwrap_or_else(|| Monitor::start(Detail::Card)));
        self.apps.hide();
    }

    /// The card as last read, or `None` before the first reading.
    pub fn latest(&self) -> Option<Snapshot> {
        self.monitor.as_ref()?.latest()
    }

    pub fn poll(&mut self, ctx: &egui::Context) {
        self.apps.poll(ctx);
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
        // The first reading has no usage yet, because there is nothing to compare with.
        let Some(Snapshot { card, usage }) = latest.filter(|s| !matches!(s.usage, Ok(None))) else {
            theme::heading(ui, "Looking at this PC", theme::HEADLINE);
            ui.spinner();
            return;
        };
        let reading = card.as_ref().ok().and_then(Option::as_ref);
        // Only Windows tells about the card, so elsewhere there is no second side.
        if !cfg!(windows) {
            column(ui, |ui| self.show_programs(ui, &usage, reading));
            return;
        }
        sides(ui, |ui, side| match side {
            Side::Left => self.show_programs(ui, &usage, reading),
            Side::Right => {
                if let Some(limit) = show_card(ui, &card) {
                    ui.add_space(6.0);
                    widgets::card(ui, |ui| self.show_limit(ui, limit));
                }
            }
        });
    }

    fn show_programs(
        &mut self,
        ui: &mut egui::Ui,
        usage: &std::result::Result<Option<Usage>, String>,
        reading: Option<&Reading>,
    ) {
        match usage {
            Ok(Some(usage)) => {
                widgets::card(ui, |ui| apps::show_pc(ui, usage, reading));
                ui.add_space(12.0);
                self.apps.show(ui, usage);
            }
            Ok(None) => {}
            Err(error) => {
                report::remember(error);
                theme::heading(ui, "The programs cannot be listed", theme::HEADLINE);
                theme::muted(ui, error);
            }
        }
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
    card: &std::result::Result<Option<Reading>, String>,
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
            widgets::card(ui, |ui| show_sensors(ui, reading));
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
