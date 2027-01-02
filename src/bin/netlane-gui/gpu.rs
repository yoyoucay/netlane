use eframe::egui::{self, RichText};
use netlane::{
    apps::Usage,
    gpu::{Detail, Monitor, PowerLimit, Reading, Snapshot},
    i18n::tr,
    report,
    tune::{self, Area, Change},
};

use crate::{
    Side,
    apps::{self, Apps},
    column,
    elevated::Job,
    motion, remembered, sides, theme, widgets,
};

pub struct Gpu {
    monitor: Option<Monitor>,
    applied: std::result::Result<Vec<Change>, String>,
    /// What the slider shows. `None` until the card was read.
    wanted: Option<i32>,
    job: Job,
    problem: Option<String>,
    /// The limit that the player has just set.
    just_set: Option<i32>,
    /// Nothing was read yet since the page was opened.
    loading: bool,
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
            just_set: None,
            loading: false,
            apps: Apps::default(),
        }
    }

    /// While nobody looks at the page, only what is needed elsewhere is read.
    pub fn hide(&mut self, watch: Option<Detail>) {
        let kept = self.monitor.take();
        self.monitor = watch.map(|detail| match kept {
            Some(monitor) if monitor.detail == detail => monitor,
            _ => Monitor::start(detail),
        });
        self.apps.hide();
    }

    /// The card as last read, or `None` before the first reading.
    pub fn latest(&self) -> Option<Snapshot> {
        self.monitor.as_ref()?.latest()
    }

    /// The power limit that netlane has set, in percent.
    pub fn limit(&self) -> Option<i32> {
        self.applied
            .as_ref()
            .ok()
            .and_then(|changes| tune::gpu_limit(changes))
    }

    /// The limit that the player has just set, once.
    pub fn take_set(&mut self) -> Option<i32> {
        self.just_set.take()
    }

    /// Windows asks for permission.
    pub fn set_limit(&mut self, percent: i32) {
        self.start(vec![
            "gpu".into(),
            format!("--limit={percent}"),
            "--apply".into(),
        ]);
    }

    pub fn poll(&mut self, ctx: &egui::Context) {
        self.apps.poll(ctx);
        if let Some(result) = self.job.poll() {
            self.applied = applied();
            if result.is_ok() {
                self.just_set = self.limit();
                let limited = self.just_set.is_some();
                let done = if limited {
                    tr("Power limit set. Your graphics card uses less power now.")
                } else {
                    tr("Normal power restored")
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
            theme::heading(ui, tr("Checking this PC..."), theme::HEADLINE);
            motion::heartbeat(ui, egui::vec2(220.0, 44.0));
            ui.add_space(8.0);
            column(ui, |ui| motion::skeleton(ui, 6, 38.0));
            self.loading = true;
            return;
        };
        if std::mem::take(&mut self.loading) {
            motion::replay(ui.ctx());
        }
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
                theme::heading(
                    ui,
                    tr("We couldn't load the list of programs. Restart Netlane and try again."),
                    theme::HEADLINE,
                );
                theme::muted(ui, error);
            }
        }
    }

    fn show_limit(&mut self, ui: &mut egui::Ui, limit: Option<PowerLimit>) {
        theme::heading(ui, tr("Cool your graphics card"), theme::HEADLINE);
        theme::muted(
            ui,
            tr(
                "First, set an FPS limit in the graphics settings of your game. Use the same number as your monitor's refresh rate (Hz).",
            ),
        );
        ui.add_space(8.0);
        match &self.applied {
            Err(error) => {
                ui.label(tr("We couldn't read the list of changes."));
                theme::muted(ui, error);
            }
            Ok(changes) if !changes.is_empty() => self.show_applied(ui, limit),
            Ok(_) => match limit {
                Some(limit) if limit.can_be_lowered() => self.show_slider(ui, limit),
                _ => {
                    theme::muted(
                        ui,
                        tr(
                            "Netlane can also lower the power of many AMD Radeon cards, but not of this one.",
                        ),
                    );
                }
            },
        }
        if let Some(problem) = &self.problem {
            ui.add_space(6.0);
            ui.label(tr("We couldn't change the power limit."));
            theme::muted(ui, problem);
        }
    }

    fn show_slider(&mut self, ui: &mut egui::Ui, limit: PowerLimit) {
        ui.label(tr("You can also lower the power of your card. It gets cooler and quieter, and a little slower."));
        let wanted = self.wanted.get_or_insert(limit.lowest);
        ui.horizontal(|ui| {
            ui.label(tr("Power"));
            ui.add(
                egui::Slider::new(wanted, limit.lowest..=0)
                    .step_by(f64::from(limit.step))
                    .suffix("%"),
            );
        });
        theme::muted(
            ui,
            tr!(
                "0% is normal. Your card allows down to {lowest}%. It's at {now}% now.",
                lowest = limit.lowest,
                now = limit.percent
            ),
        );
        ui.add_space(6.0);
        let wanted = *wanted;
        let label = if self.job.running() {
            tr("Applying changes...")
        } else {
            tr("Lower power")
        };
        let ready = !self.job.running() && wanted != limit.percent;
        if ui.add_enabled(ready, theme::primary(label)).clicked() {
            self.set_limit(wanted);
        }
        theme::muted(
            ui,
            tr(
                "Windows will ask for permission. You can undo this at any time. Fans and voltage aren't changed.",
            ),
        );
    }

    fn show_applied(&mut self, ui: &mut egui::Ui, limit: Option<PowerLimit>) {
        let Ok(changes) = &self.applied else { return };
        let holds = tune::gpu_limit_holds(changes, limit);
        for change in changes {
            let text = match limit {
                Some(limit) if holds => tr!(
                    "Your card now runs with a power limit of {percent}% below normal.",
                    percent = -limit.percent
                ),
                _ => change.describe(),
            };
            ui.label(text).on_hover_text(change.technical());
        }
        if !self.job.running() && !holds {
            theme::muted(
                ui,
                tr(
                    "This limit isn't active anymore, for example after a restart. Restore normal power, then set the limit again.",
                ),
            );
        }
        ui.add_space(6.0);
        let label = if self.job.running() {
            tr("Undoing changes...")
        } else {
            tr("Restore normal power")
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
            theme::heading(
                ui,
                tr("We couldn't read your graphics card"),
                theme::HEADLINE,
            );
            ui.label(tr(
                "Install the driver of your card again, then restart Netlane.",
            ));
            theme::muted(ui, error);
            None
        }
        Ok(None) => {
            theme::heading(ui, tr("No graphics card found"), theme::HEADLINE);
            theme::muted(
                ui,
                tr("Install the newest driver from the maker of your card: NVIDIA, AMD or Intel."),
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
                tr("Your card doesn't report its temperature"),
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
            .map(|p| tr!("{p}% of the maximum", p = format!("{p:.0}")))
    });
    // What a card does not tell is left out.
    let rows = [
        (tr("Hottest point"), degrees(reading.hotspot)),
        // The only temperature is already in the headline.
        (
            tr("Average"),
            degrees(reading.temperature.filter(|_| reading.hotspot.is_some())),
        ),
        (tr("Power"), power),
        (tr("Fan"), reading.fan_rpm.map(|rpm| format!("{rpm} rpm"))),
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
