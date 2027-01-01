//! The settings of the small window above the game, and what goes into it.

use chrono::Local;
use eframe::egui;
use netlane::{
    i18n::tr,
    overlay::{Content, Corner, Form, Size, Stat, Values, lines},
    sys,
};

use crate::{theme, widgets};

#[derive(Default)]
pub struct Overlay {
    /// `None` while it is switched off, and where the system has none.
    window: Option<sys::Overlay>,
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
                corner: form.corner,
                size: form.size,
                programs: programs.to_vec(),
                preview,
            });
        }
    }
}

pub fn show_form(ui: &mut egui::Ui, form: &mut Form) {
    theme::heading(ui, tr("Overlay"), theme::HEADLINE);
    widgets::switch(ui, &mut form.on, tr("Show an overlay on top of your game"));
    theme::muted(
        ui,
        tr(
            "A small window above the game, also while Netlane is minimized or closed to its icon. Use borderless or windowed mode in your game, because exclusive full screen can hide it.",
        ),
    );
    if !form.on {
        return;
    }
    ui.add_space(6.0);
    ui.label(tr("What it shows"));
    ui.horizontal_wrapped(|ui| {
        for stat in Stat::ALL {
            let on = form.stats.contains(&stat);
            if ui.selectable_label(on, stat.name()).clicked() {
                form.toggle(stat);
            }
        }
    });
    if form.stats.is_empty() {
        theme::muted(ui, tr("Choose at least one value to see the overlay."));
    }
    ui.add_space(6.0);
    ui.label(tr("Position"));
    ui.horizontal_wrapped(|ui| {
        for corner in Corner::ALL {
            ui.selectable_value(&mut form.corner, corner, corner.name());
        }
    });
    ui.add_space(6.0);
    ui.label(tr("Text size"));
    ui.horizontal_wrapped(|ui| {
        for size in Size::ALL {
            ui.selectable_value(&mut form.size, size, size.name());
        }
    });
    theme::muted(
        ui,
        tr(
            "You see a preview in the corner of your screen now. The overlay lets clicks through and doesn't touch your game. If your game doesn't allow other windows above it, switch the overlay off.",
        ),
    );
}
