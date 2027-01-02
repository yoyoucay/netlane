//! The settings of the small window above the game, and what goes into it.

use chrono::Local;
use eframe::egui;
use netlane::{
    i18n::tr,
    overlay::{Content, Corner, Direction, Form, Rgb, Size, Stat, Values, When, lines},
    sys,
};

use crate::{motion, theme, widgets};

#[derive(Default)]
pub struct Overlay {
    /// `None` while it is switched off, and where the system has none.
    window: Option<sys::Overlay>,
    /// The player has been told that the game hides it.
    told: bool,
}

impl Overlay {
    /// `values` is `None` while there is neither a game nor the page with the settings.
    pub fn update(
        &mut self,
        form: &Form,
        programs: &[String],
        preview: bool,
        values: Option<Values>,
    ) {
        let Some(values) = values.filter(|_| form.on) else {
            self.window = None;
            return;
        };
        if self.window.is_none() {
            self.window = sys::Overlay::start();
        }
        if let Some(window) = &self.window {
            window.show(Content {
                lines: lines(form, &values, Local::now()),
                form: form.clone(),
                programs: programs.to_vec(),
                preview,
            });
        }
    }
}

impl Overlay {
    pub fn is_shut_out(&self) -> bool {
        self.window.as_ref().is_some_and(sys::Overlay::is_shut_out)
    }

    /// True once, when the game begins to hide the overlay.
    pub fn has_to_tell(&mut self) -> bool {
        let now = self.is_shut_out() && !self.told;
        self.told |= now;
        now
    }
}

pub fn shut_out() -> &'static str {
    tr(
        "Your game runs in exclusive full screen, which hides the overlay. Choose borderless or windowed full screen in the graphics settings of your game.",
    )
}

pub fn show_form(ui: &mut egui::Ui, form: &mut Form, preview: &mut bool, shut_out_now: bool) {
    theme::heading(ui, tr("Overlay"), theme::HEADLINE);
    widgets::switch(ui, &mut form.on, tr("Show an overlay on top of your game"));
    theme::muted(
        ui,
        tr(
            "A small window above the game, also while Netlane is minimized or closed to its icon. Use borderless or windowed mode in your game, because exclusive full screen can hide it.",
        ),
    );
    motion::reveal(ui, "overlay", form.on, |ui| {
        show_choices(ui, form, preview, shut_out_now)
    });
}

fn show_choices(ui: &mut egui::Ui, form: &mut Form, preview: &mut bool, shut_out_now: bool) {
    if shut_out_now {
        ui.label(shut_out());
    }
    title(ui, tr("What it shows"));
    ui.horizontal_wrapped(|ui| {
        for stat in Stat::ALL {
            if widgets::chip(ui, form.stats.contains(&stat), stat.name()).clicked() {
                form.toggle(stat);
            }
        }
    });
    if form.stats.is_empty() {
        theme::muted(ui, tr("Choose at least one value to see the overlay."));
    }
    title(ui, tr("When it shows"));
    choose(ui, &mut form.when, &When::ALL.map(|w| (w, w.name())));
    title(ui, tr("Position"));
    choose(ui, &mut form.corner, &Corner::ALL.map(|c| (c, c.name())));
    title(ui, tr("Layout"));
    choose(
        ui,
        &mut form.direction,
        &Direction::ALL.map(|d| (d, d.name())),
    );
    title(ui, tr("Text size"));
    choose(ui, &mut form.size, &Size::ALL.map(|s| (s, s.name())));

    title(ui, tr("Font"));
    widgets::faces(ui, &mut form.font);
    title(ui, tr("Transparency"));
    let mut clear = 100 - form.opacity.min(100);
    ui.add(egui::Slider::new(&mut clear, 0..=100).suffix("%"));
    form.opacity = 100 - clear;
    theme::muted(
        ui,
        tr("Only the background becomes transparent. The text stays clear."),
    );
    title(ui, tr("Background color"));
    swatches(ui, &mut form.background, &BACKGROUNDS);
    title(ui, tr("Text color"));
    swatches(ui, &mut form.text, &TEXTS);
    if !form.is_readable() {
        ui.label(tr(
            "The text is hard to read on this background. Choose colors that differ more.",
        ));
    }
    ui.add_space(4.0);
    widgets::switch(
        ui,
        &mut form.status_colors,
        tr("Color values green, yellow or red by how good they are"),
    );
    ui.add_space(4.0);
    ui.horizontal(|ui| {
        let text = if *preview {
            tr("Hide preview")
        } else {
            tr("Show preview")
        };
        if ui.button(text).clicked() {
            *preview = !*preview;
        }
        if ui.button(tr("Reset appearance")).clicked() {
            form.reset_look();
        }
    });
    theme::muted(
        ui,
        tr(
            "When you change something here, a preview appears in the corner of your screen. The overlay lets clicks through and doesn't touch your game. If your game doesn't allow other windows above it, switch the overlay off.",
        ),
    );
}

fn title(ui: &mut egui::Ui, text: &str) {
    ui.add_space(6.0);
    ui.label(text);
}

fn choose<T: Copy + PartialEq>(ui: &mut egui::Ui, current: &mut T, all: &[(T, &str)]) {
    ui.horizontal_wrapped(|ui| {
        for &(value, name) in all {
            if widgets::chip(ui, *current == value, name).clicked() {
                *current = value;
            }
        }
    });
}

const BACKGROUNDS: [Rgb; 6] = [
    [0x12, 0x21, 0x2a],
    [0x00, 0x00, 0x00],
    [0x14, 0x1e, 0x46],
    [0x2b, 0x17, 0x3d],
    [0x3a, 0x14, 0x18],
    [0xf4, 0xf6, 0xf7],
];
const TEXTS: [Rgb; 6] = [
    [0xe6, 0xee, 0xf0],
    [0x7d, 0xe3, 0xff],
    [0x8d, 0xf0, 0xa8],
    [0xff, 0xd9, 0x66],
    [0xff, 0xa8, 0xd8],
    [0x12, 0x21, 0x2a],
];

/// Ready colours, and one that the player mixes.
fn swatches(ui: &mut egui::Ui, current: &mut Rgb, ready: &[Rgb]) {
    const SIZE: f32 = 28.0;
    ui.horizontal(|ui| {
        for color in ready {
            let (rect, response) =
                ui.allocate_exact_size(egui::Vec2::splat(SIZE), egui::Sense::click());
            let picked = current == color;
            let [red, green, blue] = *color;
            response.widget_info(|| {
                let name = format!("#{red:02x}{green:02x}{blue:02x}");
                egui::WidgetInfo::selected(egui::WidgetType::RadioButton, true, picked, name)
            });
            let grown = ui.ctx().animate_bool_with_time(
                response.id,
                picked || response.hovered() || response.has_focus(),
                motion::seconds(motion::QUICK),
            );
            let edge = if picked { theme::GOOD } else { theme::LINE };
            let painter = ui.painter();
            painter.circle(
                rect.center(),
                egui::lerp(10.0..=12.5, grown),
                egui::Color32::from_rgb(red, green, blue),
                egui::Stroke::new(if picked { 2.5 } else { 1.0 }, edge),
            );
            if response.clicked() {
                *current = *color;
            }
        }
        ui.color_edit_button_srgb(current)
            .on_hover_text(tr("Choose your own color"));
    });
}
