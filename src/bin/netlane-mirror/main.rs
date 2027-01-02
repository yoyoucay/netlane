#![cfg_attr(windows, windows_subsystem = "windows")]

//! Netlane Screen Mirroring: an Android phone on this PC.

use std::{
    process::ExitCode,
    sync::mpsc::{self, Receiver, TryRecvError},
    thread,
    time::Duration,
};

use eframe::egui::{self, vec2};
use netlane::{
    error::Result,
    extras::Extra,
    i18n::tr,
    phone::{self, Mirror, Options, Trouble, Way},
    ui::{self, remembered, theme, widgets},
};

const SETTINGS: &str = "phone";

fn main() -> ExitCode {
    ui::run(Extra::Mirror, vec2(600.0, 460.0), Window::new)
}

struct Window {
    options: Options,
    /// Whether scrcpy is there.
    found: bool,
    installing: Option<Receiver<Result<()>>>,
    mirror: Option<Mirror>,
    problem: Option<String>,
}

fn advice(trouble: Trouble) -> &'static str {
    match trouble {
        Trouble::NoPhone => tr(
            "We can't find a phone. Connect it with a USB cable, switch on \"USB debugging\" in its developer options, then try again.",
        ),
        Trouble::NotAllowed => tr(
            "Your phone asks whether it may trust this PC. Select \"Allow\" on the phone, then try again.",
        ),
        Trouble::SeveralPhones => {
            tr("More than one phone is connected. Disconnect the others, then try again.")
        }
        Trouble::NoWifi => tr(
            "We can't reach your phone over Wi-Fi. Connect it to the same network as this PC and plug in the cable once, then try again.",
        ),
        Trouble::Other => tr("The picture of your phone ended. Unlock the phone, then try again."),
    }
}

impl Window {
    fn new(context: &eframe::CreationContext<'_>) -> Self {
        Self {
            options: context
                .storage
                .and_then(|storage| eframe::get_value(storage, SETTINGS))
                .unwrap_or_default(),
            found: phone::find().is_some(),
            installing: None,
            mirror: None,
            problem: None,
        }
    }

    fn show_install(&mut self, ui: &mut egui::Ui) {
        ui.label(tr(
            "This uses scrcpy, a free and open source tool by Genymobile.",
        ));
        ui.horizontal_wrapped(|ui| {
            if cfg!(windows) && ui.add(theme::primary(tr("Install scrcpy"))).clicked() {
                self.problem = None;
                let (sender, receiver) = mpsc::channel();
                thread::spawn(move || {
                    let _ = sender.send(phone::install());
                });
                self.installing = Some(receiver);
            }
            if ui.button(tr("Open scrcpy page")).clicked() {
                ui.ctx().open_url(egui::OpenUrl::new_tab(phone::HOME));
            }
            if ui.button(tr("Look again")).clicked() {
                self.found = phone::find().is_some();
            }
        });
        if cfg!(windows) {
            theme::muted(
                ui,
                tr("Windows downloads it from its own list of programs, about 10 MB."),
            );
        }
    }

    fn show_start(&mut self, ui: &mut egui::Ui) {
        theme::muted(
            ui,
            tr(
                "On your phone, switch on \"USB debugging\" in the developer options. Switch it off again when you no longer need it.",
            ),
        );
        ui.add_space(6.0);
        theme::small(ui, tr("Picture"));
        ui.horizontal_wrapped(|ui| {
            for (size, name) in [(1280, tr("Light")), (1920, tr("Sharp"))] {
                if widgets::chip(ui, self.options.size == size, name).clicked() {
                    self.options.size = size;
                }
            }
        });
        widgets::switch(
            ui,
            &mut self.options.dark,
            tr("Keep the screen of the phone dark"),
        );
        ui.add_space(6.0);
        let mut way = None;
        ui.horizontal_wrapped(|ui| {
            if ui.add(theme::primary(tr("Show by cable"))).clicked() {
                way = Some(Way::Cable);
            }
            if ui.button(tr("Show over Wi-Fi")).clicked() {
                way = Some(Way::Wifi);
            }
        });
        theme::muted(
            ui,
            tr(
                "A cable has the least delay. For Wi-Fi, connect the cable once, and unplug it when the picture appears.",
            ),
        );
        if let Some(way) = way {
            self.problem = None;
            match Mirror::start(way, self.options) {
                Ok(mirror) => self.mirror = Some(mirror),
                Err(error) => self.problem = Some(remembered(error)),
            }
        }
    }
}

impl eframe::App for Window {
    fn logic(&mut self, ctx: &egui::Context, _: &mut eframe::Frame) {
        const LOOK_EVERY: Duration = Duration::from_millis(300);
        if let Some(installing) = &self.installing {
            match installing.try_recv() {
                Err(TryRecvError::Empty) => {}
                done => {
                    self.installing = None;
                    self.found = phone::find().is_some();
                    self.problem = done.ok().and_then(Result::err).map(remembered);
                }
            }
        }
        if let Some(trouble) = self.mirror.as_mut().and_then(Mirror::ended) {
            self.problem = trouble.map(|trouble| advice(trouble).into());
            self.mirror = None;
        }
        if self.mirror.is_some() || self.installing.is_some() {
            ctx.request_repaint_after(LOOK_EVERY);
        }
    }

    fn ui(&mut self, ui: &mut egui::Ui, _: &mut eframe::Frame) {
        ui::page(ui, |ui| {
            theme::heading(ui, tr("Your phone on this PC"), theme::HEADLINE);
            if self.installing.is_some() {
                ui.horizontal(|ui| {
                    ui.spinner();
                    ui.label(tr("Installing scrcpy..."));
                });
            } else if !self.found {
                self.show_install(ui);
            } else if self.mirror.is_some() {
                ui.label(tr("Your phone is open in its own window. You can also control it with mouse and keyboard."));
                if ui.button(tr("Close phone")).clicked() {
                    self.mirror = None;
                }
            } else {
                self.show_start(ui);
            }
            if let Some(problem) = &self.problem {
                ui.add_space(6.0);
                ui.label(problem);
            }
        });
    }

    fn save(&mut self, storage: &mut dyn eframe::Storage) {
        eframe::set_value(storage, SETTINGS, &self.options);
    }
}
