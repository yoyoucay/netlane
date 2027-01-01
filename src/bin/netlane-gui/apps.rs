//! The list of programs that take something from the game, and closing them.

use std::{
    collections::BTreeSet,
    time::{Duration, Instant},
};

use eframe::egui::{self, Align, Color32, Layout, RichText, Sense};
use netlane::{
    apps::{self, App, HEAVY_CPU, HEAVY_GPU, HEAVY_MEMORY, Kind, Usage, size},
    gpu::Reading,
    i18n::tr,
    report, sys,
};

use crate::{
    motion, theme,
    widgets::{self, Step},
};

/// Programs that were asked to close.
struct Asked {
    /// File name and the name that the player sees.
    waiting: Vec<(String, String)>,
    closed: usize,
    at: Instant,
    memory_before: u64,
}

#[derive(Default)]
pub struct Apps {
    /// File names of the programs that are ticked.
    picked: BTreeSet<String>,
    asked: Option<Asked>,
    /// What closing has brought.
    result: Option<String>,
    /// File names of programs that were asked to close, until `take_closed`.
    closed: Vec<String>,
    /// Whether the player sees the list, and with it the result.
    visible: bool,
}

impl Apps {
    pub fn hide(&mut self) {
        self.picked.clear();
        self.result = None;
        self.visible = false;
    }

    /// Programs that the player has closed since the last call.
    pub fn take_closed(&mut self) -> Vec<String> {
        std::mem::take(&mut self.closed)
    }

    pub fn show(&mut self, ui: &mut egui::Ui, usage: &Usage) {
        self.visible = true;
        theme::heading(ui, tr("What slows this PC down"), theme::HEADLINE);
        let (advice, fine) = usage.advice();
        ui.horizontal(|ui| widgets::step(ui, "", &Step::Done(&advice, fine)));
        if let Some(result) = &self.result {
            ui.horizontal(|ui| widgets::step(ui, "", &Step::Done(result, true)));
        }
        ui.add_space(8.0);
        head_row(ui, usage.gpu.is_some());

        let open: Vec<&App> = usage.of(Kind::Open).collect();
        // A program that is gone cannot stay ticked.
        self.picked
            .retain(|exe| open.iter().any(|app| app.exe == *exe));
        for app in usage.of(Kind::Game) {
            row(ui, app, Mark::Game);
        }
        if !open.is_empty() {
            group(
                ui,
                tr("Open programs. Select the ones you don't need while you play."),
            );
            for app in open {
                self.open_row(ui, app);
            }
            self.close_button(ui, usage);
        }
        let (background, tiny) = usage.background();
        if !background.is_empty() || tiny > 0 {
            group(ui, tr("Running in the background"));
            for app in background {
                row(ui, app, Mark::None);
            }
            if tiny > 0 {
                theme::muted(
                    ui,
                    tr!("{tiny} more programs that use very little", tiny = tiny),
                );
            }
            if cfg!(windows) {
                self.startup_button(ui);
            }
        }
        let windows: Vec<&App> = usage.of(Kind::Windows).collect();
        if !windows.is_empty() {
            group(
                ui,
                if cfg!(windows) {
                    tr("Windows")
                } else {
                    tr("System")
                },
            );
            row(ui, &together(&windows), Mark::None);
        }
    }

    fn open_row(&mut self, ui: &mut egui::Ui, app: &App) {
        let closing = self
            .asked
            .as_ref()
            .is_some_and(|asked| asked.waiting.iter().any(|(exe, _)| *exe == app.exe));
        let ticked = self.picked.contains(&app.exe);
        // Closing works by asking windows, which netlane can only do on Windows.
        let mark = if closing {
            Mark::Closing
        } else if cfg!(windows) {
            Mark::Tick(ticked)
        } else {
            Mark::None
        };
        let clicked = row(ui, app, mark).clicked();
        if clicked && matches!(mark, Mark::Tick(_)) && !self.picked.remove(&app.exe) {
            self.picked.insert(app.exe.clone());
        }
    }

    fn close_button(&mut self, ui: &mut egui::Ui, usage: &Usage) {
        if !cfg!(windows) {
            return;
        }
        ui.add_space(4.0);
        let picked: Vec<App> = usage
            .of(Kind::Open)
            .filter(|app| self.picked.contains(&app.exe))
            .cloned()
            .collect();
        let memory = picked.iter().map(|app| app.memory).sum();
        ui.horizontal(|ui| {
            let label = widgets::close_label(picked.len());
            let ready = !picked.is_empty() && self.asked.is_none();
            if ui.add_enabled(ready, theme::primary(&label)).clicked() {
                self.close(ui.ctx(), &picked);
            }
            if picked.is_empty() {
                theme::small(ui, tr("Select a program first."));
            } else {
                let text = tr!("Frees about {size} of memory. Programs with unsaved work ask you before they close.", size = size(memory));
                ui.add(egui::Label::new(RichText::new(text).small().color(theme::MUTED)).wrap());
            }
        });
    }

    pub fn close(&mut self, ctx: &egui::Context, picked: &[App]) {
        let memory_before = memory_in_use();
        let mut waiting = Vec::new();
        for app in picked {
            match apps::close(app) {
                Ok(()) => {
                    self.closed.push(app.exe.clone());
                    waiting.push((app.exe.clone(), app.name().to_owned()));
                }
                Err(error) => {
                    report::remember(&error);
                    widgets::toast(
                        ctx,
                        tr!(
                            "{name} is still open. {reason}",
                            name = app.name(),
                            reason = error.for_player()
                        ),
                    );
                }
            }
        }
        self.picked.clear();
        self.result = None;
        self.asked = (!waiting.is_empty()).then(|| Asked {
            waiting,
            closed: 0,
            at: Instant::now(),
            memory_before,
        });
    }

    /// Tells what became of the programs that were asked to close.
    pub fn poll(&mut self, ctx: &egui::Context) {
        const PATIENCE: Duration = Duration::from_secs(8);
        /// The figures of the PC follow a little later.
        const SETTLED: Duration = Duration::from_secs(3);
        let Some(asked) = &mut self.asked else { return };
        let before = asked.waiting.len();
        asked.waiting.retain(|(exe, _)| {
            !sys::find_processes(std::slice::from_ref(exe)).is_ok_and(|found| found.is_empty())
        });
        asked.closed += before - asked.waiting.len();
        let waited = asked.at.elapsed();
        if waited < SETTLED || (!asked.waiting.is_empty() && waited < PATIENCE) {
            return;
        }
        let open = sys::open_programs().unwrap_or_default();
        for (exe, name) in &asked.waiting {
            let has_window = open.iter().any(|p| p.exe.eq_ignore_ascii_case(exe));
            let text = if has_window {
                tr!(
                    "{name} is still open. Check its window, it may be asking you something.",
                    name = name
                )
            } else {
                tr!(
                    "{name} closed its window but keeps running beside the clock",
                    name = name
                )
            };
            widgets::toast(ctx, text);
        }
        if asked.closed > 0 {
            let programs = match asked.closed {
                1 => tr("1 program closed").to_owned(),
                count => tr!("{count} programs closed", count = count),
            };
            let freed = asked.memory_before.saturating_sub(memory_in_use());
            // Less than this is only the usual up and down.
            let result = if freed >= 50 << 20 {
                tr!(
                    "{programs}. {size} of memory is free again.",
                    programs = programs,
                    size = size(freed)
                )
            } else {
                format!("{programs}.")
            };
            if self.visible {
                self.result = Some(result);
            } else {
                widgets::toast(ctx, result);
            }
        }
        self.asked = None;
    }

    fn startup_button(&self, ui: &mut egui::Ui) {
        ui.add_space(4.0);
        if ui
            .button(tr("Manage startup apps"))
            .on_hover_text(tr(
                "Opens Windows settings. Apps you switch off there no longer start with Windows.",
            ))
            .clicked()
            && let Err(error) = sys::open_startup_settings()
        {
            report::remember(&error);
            widgets::toast(
                ui.ctx(),
                tr("We couldn't open Windows settings. Open Task Manager and go to Startup apps."),
            );
        }
    }
}

/// Zero if it cannot be read, which only leaves out how much became free.
fn memory_in_use() -> u64 {
    sys::memory().map_or(0, |memory| memory.used)
}

/// Three figures for the whole PC, with the temperature if the card tells it.
pub fn show_pc(ui: &mut egui::Ui, usage: &Usage, card: Option<&Reading>) {
    let ctx = ui.ctx().clone();
    let smooth = |name, value| motion::number(&ctx, egui::Id::new(("figure", name)), value);
    ui.columns(3, |columns| {
        meter(
            &mut columns[0],
            tr("Processor"),
            &format!("{:.0}%", smooth("cpu", usage.cpu)),
            "",
            usage.cpu,
        );
        let memory = usage.memory;
        meter(
            &mut columns[1],
            tr("Memory"),
            &format!("{:.0}%", smooth("memory", memory.percent())),
            &tr!(
                "{used} of {total}",
                used = size(memory.used),
                total = size(memory.total)
            ),
            memory.percent(),
        );
        let warmth = card
            .and_then(Reading::hottest)
            .map_or_else(String::new, |degrees| format!("{degrees:.0} °C"));
        match usage.gpu {
            Some(percent) => meter(
                &mut columns[2],
                tr("Graphics card"),
                &format!("{:.0}%", smooth("card", percent)),
                &warmth,
                percent,
            ),
            None => meter(
                &mut columns[2],
                tr("Graphics card"),
                tr("Not available"),
                &warmth,
                0.0,
            ),
        }
    });
}

fn meter(ui: &mut egui::Ui, name: &str, value: &str, detail: &str, percent: f64) {
    theme::muted(ui, name);
    ui.horizontal(|ui| {
        theme::heading(ui, value, theme::HEADLINE);
        theme::small(ui, detail);
    });
    let color = match percent {
        p if p >= 90.0 => theme::BAD,
        p if p >= 75.0 => theme::SLOW,
        _ => theme::GOOD,
    };
    let size = egui::vec2(ui.available_width(), 8.0);
    let part = (percent / 100.0) as f32;
    widgets::bar(ui, egui::Id::new(("pc", name)), size, part, color);
}

fn together(apps: &[&App]) -> App {
    let gpu: Vec<f64> = apps.iter().filter_map(|app| app.gpu).collect();
    App {
        exe: tr("Your PC needs these to run").into(),
        title: Some(
            if cfg!(windows) {
                tr("Windows and its services")
            } else {
                tr("System and services")
            }
            .into(),
        ),
        kind: Kind::Windows,
        cpu: apps.iter().map(|app| app.cpu).sum::<f64>().min(100.0),
        memory: apps.iter().map(|app| app.memory).sum(),
        gpu: (!gpu.is_empty()).then(|| gpu.iter().sum::<f64>().min(100.0)),
    }
}

fn group(ui: &mut egui::Ui, title: &str) {
    ui.add_space(8.0);
    theme::muted(ui, title);
}

const FIGURE: f32 = 84.0;
const MARK: f32 = 24.0;
const ROW: f32 = 38.0;
const SIDE: f32 = 12.0;

fn head_row(ui: &mut egui::Ui, with_card: bool) {
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 0.0;
        let figures = if with_card { 3.0 } else { 2.0 };
        let width = ui.available_width() - SIDE - figures * FIGURE;
        ui.add_space(width.max(0.0));
        for name in [tr("Processor"), tr("Memory"), tr("Graphics")]
            .into_iter()
            .take(figures as usize)
        {
            cell(ui, FIGURE, Layout::right_to_left(Align::Center), |ui| {
                theme::small(ui, name);
            });
        }
    });
}

#[derive(Clone, Copy)]
enum Mark {
    None,
    Game,
    Tick(bool),
    Closing,
}

fn cell(ui: &mut egui::Ui, width: f32, layout: Layout, add: impl FnOnce(&mut egui::Ui)) {
    let size = egui::vec2(width, ui.available_height().min(ROW));
    ui.allocate_ui_with_layout(size, layout, |ui| {
        ui.set_min_width(width);
        add(ui);
    });
}

/// One program. The whole row can be clicked where it can be ticked.
fn row(ui: &mut egui::Ui, app: &App, mark: Mark) -> egui::Response {
    let size = egui::vec2(ui.available_width(), ROW);
    let sense = if matches!(mark, Mark::Tick(_)) {
        Sense::click()
    } else {
        Sense::hover()
    };
    let (rect, response) = ui.allocate_exact_size(size, sense);
    let ticked = matches!(mark, Mark::Tick(true));
    if sense.senses_click() {
        response.widget_info(|| {
            egui::WidgetInfo::selected(egui::WidgetType::Checkbox, true, ticked, app.name())
        });
    }
    let active = sense.senses_click() && (response.hovered() || response.has_focus());
    let fill = if active || ticked {
        theme::RAISED
    } else {
        theme::SURFACE
    };
    ui.painter().rect_filled(rect, 8.0, fill);
    let inside = rect.shrink2(egui::vec2(SIDE, 0.0));
    let layout = Layout::left_to_right(Align::Center);
    let mut inner = ui.new_child(egui::UiBuilder::new().max_rect(inside).layout(layout));
    let ui = &mut inner;
    ui.spacing_mut().item_spacing.x = 0.0;
    let figures = if app.gpu.is_some() { 3.0 } else { 2.0 };
    let width = inside.width() - MARK - figures * FIGURE;
    cell(ui, MARK, layout, |ui| show_mark(ui, mark));
    cell(ui, width.max(60.0), layout, |ui| {
        let name = RichText::new(app.name())
            .font(theme::strong(theme::BODY))
            .color(theme::TEXT);
        ui.add(egui::Label::new(name).truncate().selectable(false));
    });
    let is_game = app.kind == Kind::Game;
    let mut figure = |text: String, heavy: bool| {
        // A game may take what it wants, and Windows cannot be closed.
        let color = if heavy && matches!(app.kind, Kind::Open | Kind::Background) {
            theme::SLOW
        } else if is_game {
            theme::GOOD
        } else {
            theme::MUTED
        };
        cell(ui, FIGURE, Layout::right_to_left(Align::Center), |ui| {
            ui.add(egui::Label::new(RichText::new(text).color(color)).selectable(false));
        });
    };
    figure(format!("{:.0}%", app.cpu), app.cpu >= HEAVY_CPU);
    figure(apps::size(app.memory), app.memory >= HEAVY_MEMORY);
    if let Some(gpu) = app.gpu {
        figure(format!("{gpu:.0}%"), gpu >= HEAVY_GPU);
    }
    // Over a list that can be ticked, a hint would cover the row or button below.
    if sense.senses_click() {
        response
    } else {
        response.on_hover_text(&app.exe)
    }
}

fn show_mark(ui: &mut egui::Ui, mark: Mark) {
    match mark {
        Mark::None => {}
        Mark::Closing => {
            ui.add(egui::Spinner::new().size(16.0));
        }
        Mark::Game => widgets::pulse(ui, theme::GOOD),
        Mark::Tick(on) => {
            let (rect, _) = ui.allocate_exact_size(egui::vec2(18.0, 18.0), Sense::hover());
            let (fill, edge) = if on {
                (theme::GOOD, theme::GOOD)
            } else {
                (Color32::TRANSPARENT, theme::MUTED)
            };
            ui.painter().rect(
                rect,
                4.0,
                fill,
                egui::Stroke::new(1.5, edge),
                egui::StrokeKind::Inside,
            );
            if on {
                widgets::tick(ui.painter(), rect.center());
            }
        }
    }
}
