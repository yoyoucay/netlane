#![cfg_attr(windows, windows_subsystem = "windows")]

//! Netlane Screen Mirroring: a phone on this PC.

mod android;
mod iphone;

use std::{path::PathBuf, process::ExitCode, time::Duration};

use android::Android;
use eframe::egui::{self, vec2};
use iphone::Iphone;
use netlane::{
    extras::Extra,
    i18n::tr,
    phone::Options,
    ui::{self, theme, widgets},
};
use serde::{Deserialize, Serialize};

const SETTINGS: &str = "phone";

fn main() -> ExitCode {
    ui::run(Extra::Mirror, vec2(600.0, 620.0), Window::new)
}

#[derive(Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
enum Kind {
    #[default]
    Android,
    Iphone,
}

#[derive(Default, Serialize, Deserialize)]
#[serde(default)]
struct Settings {
    kind: Kind,
    android: Options,
    knows_how: bool,
    uxplay: Option<PathBuf>,
}

struct Window {
    kind: Kind,
    android: Android,
    iphone: Iphone,
}

impl Window {
    fn new(context: &eframe::CreationContext<'_>) -> Self {
        let settings: Settings = context
            .storage
            .and_then(|storage| eframe::get_value(storage, SETTINGS))
            .unwrap_or_default();
        Self {
            kind: settings.kind,
            android: Android::new(settings.android, settings.knows_how),
            iphone: Iphone::new(settings.uxplay),
        }
    }
}

impl eframe::App for Window {
    fn logic(&mut self, ctx: &egui::Context, _: &mut eframe::Frame) {
        const LOOK_EVERY: Duration = Duration::from_millis(300);
        self.android.poll();
        self.iphone.poll();
        if self.android.is_busy() || self.iphone.is_busy() {
            ctx.request_repaint_after(LOOK_EVERY);
        }
    }

    fn ui(&mut self, ui: &mut egui::Ui, _: &mut eframe::Frame) {
        ui::page(ui, |ui| {
            theme::heading(ui, tr("Your phone on this PC"), theme::HEADLINE);
            ui.horizontal_wrapped(|ui| {
                for (kind, name) in [(Kind::Android, "Android"), (Kind::Iphone, "iPhone")] {
                    if widgets::chip(ui, self.kind == kind, name).clicked() {
                        self.kind = kind;
                    }
                }
            });
            ui.add_space(8.0);
            match self.kind {
                Kind::Android => self.android.show(ui),
                Kind::Iphone => self.iphone.show(ui),
            }
            if self.kind == Kind::Android {
                ui.add_space(10.0);
                theme::muted(ui, tr("Made possible by scrcpy from Genymobile."));
            }
        });
    }

    fn save(&mut self, storage: &mut dyn eframe::Storage) {
        let settings = Settings {
            kind: self.kind,
            android: self.android.options,
            knows_how: self.android.knows_how,
            uxplay: self.iphone.chosen.clone(),
        };
        eframe::set_value(storage, SETTINGS, &settings);
    }
}
