#![cfg_attr(windows, windows_subsystem = "windows")]

//! Netlane Screen Mirroring: a phone on this PC.

mod android;
mod iphone;
mod picture;

use std::{process::ExitCode, time::Duration};

use android::Android;
use eframe::egui::{self, vec2};
use iphone::Iphone;
use netlane::{
    airplay,
    extras::Extra,
    i18n::tr,
    phone::{self, Options},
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

impl Kind {
    /// The setup lets the player choose the parts.
    fn is_installed(self) -> bool {
        match self {
            Self::Android => phone::find().is_some(),
            Self::Iphone => airplay::find().is_some(),
        }
    }

    fn name(self) -> &'static str {
        match self {
            Self::Android => "Android",
            Self::Iphone => "iPhone",
        }
    }
}

#[derive(Default, Serialize, Deserialize)]
#[serde(default)]
struct Settings {
    kind: Kind,
    android: Options,
    knows_how: bool,
}

struct Window {
    kind: Kind,
    installed: Vec<Kind>,
    android: Android,
    iphone: Iphone,
}

fn look() -> Vec<Kind> {
    let mut kinds = vec![Kind::Android, Kind::Iphone];
    kinds.retain(|kind| kind.is_installed());
    kinds
}

impl Window {
    fn new(context: &eframe::CreationContext<'_>) -> Self {
        let settings: Settings = context
            .storage
            .and_then(|storage| eframe::get_value(storage, SETTINGS))
            .unwrap_or_default();
        Self {
            kind: settings.kind,
            installed: look(),
            android: Android::new(settings.android, settings.knows_how),
            iphone: Iphone::default(),
        }
    }

    fn show_kinds(&mut self, ui: &mut egui::Ui) {
        if !self.installed.contains(&self.kind) {
            self.kind = self.installed[0];
        }
        if self.installed.len() > 1 {
            ui.horizontal_wrapped(|ui| {
                for &kind in &self.installed {
                    if widgets::chip(ui, self.kind == kind, kind.name()).clicked() {
                        self.kind = kind;
                    }
                }
            });
        }
        ui.add_space(8.0);
        match self.kind {
            Kind::Android => self.android.show(ui),
            Kind::Iphone => self.iphone.show(ui),
        }
        ui.add_space(10.0);
        theme::muted(
            ui,
            match self.kind {
                Kind::Android => tr("Made possible by scrcpy from Genymobile."),
                Kind::Iphone => tr("Made possible by UxPlay from F. Duncanh and others."),
            },
        );
    }

    fn show_missing(&mut self, ui: &mut egui::Ui) {
        if cfg!(windows) {
            ui.label(tr(
                "No part for a phone is installed. Run the Netlane setup again and select one.",
            ));
            return;
        }
        ui.label(tr("Install scrcpy for Android or uxplay for iPhones with the package manager of your Linux, then look again."));
        ui.horizontal_wrapped(|ui| {
            for (text, page) in [
                (tr("Open scrcpy page"), phone::HOME),
                (tr("Open UxPlay page"), airplay::HOME),
            ] {
                if ui.button(text).clicked() {
                    ui.ctx().open_url(egui::OpenUrl::new_tab(page));
                }
            }
            if ui.button(tr("Look again")).clicked() {
                self.installed = look();
            }
        });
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
            if self.installed.is_empty() {
                self.show_missing(ui);
            } else {
                self.show_kinds(ui);
            }
        });
    }

    fn save(&mut self, storage: &mut dyn eframe::Storage) {
        let settings = Settings {
            kind: self.kind,
            android: self.android.options,
            knows_how: self.android.knows_how,
        };
        eframe::set_value(storage, SETTINGS, &settings);
    }
}
