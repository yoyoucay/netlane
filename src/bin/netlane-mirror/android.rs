//! An Android phone through scrcpy, which the setup brings along.

use eframe::egui;
use netlane::{
    i18n::tr,
    phone::{self, Mirror, Options, Trouble, Way},
    ui::{remembered, theme, widgets},
};

pub struct Android {
    pub options: Options,
    /// Whether scrcpy is there.
    found: bool,
    mirror: Option<Mirror>,
    /// What to do, and what scrcpy said.
    problem: Option<(String, String)>,
    /// A phone has been shown before, so the steps need no room.
    pub knows_how: bool,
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

impl Android {
    pub fn new(options: Options, knows_how: bool) -> Self {
        Self {
            options,
            found: phone::find().is_some(),
            mirror: None,
            problem: None,
            knows_how,
        }
    }

    pub fn is_busy(&self) -> bool {
        self.mirror.is_some()
    }

    pub fn poll(&mut self) {
        if let Some(problem) = self.mirror.as_mut().and_then(Mirror::ended) {
            // It ended because the player closed it, so there was a picture.
            self.knows_how |= problem.is_none();
            self.problem = problem.map(|problem| (advice(problem.trouble).into(), problem.detail));
            self.mirror = None;
        }
    }

    pub fn show(&mut self, ui: &mut egui::Ui) {
        if !self.found {
            self.show_missing(ui);
        } else if self.mirror.is_some() {
            ui.label(tr("Your phone is open in its own window. You can also control it with mouse and keyboard."));
            if ui.button(tr("Close phone")).clicked() {
                self.knows_how = true;
                self.mirror = None;
            }
        } else {
            self.show_start(ui);
        }
        if let Some((advice, detail)) = &self.problem {
            ui.add_space(6.0);
            ui.label(advice);
            if !detail.is_empty() {
                theme::muted(ui, detail);
            }
        }
    }

    /// On Windows, the setup has brought it along.
    fn show_missing(&mut self, ui: &mut egui::Ui) {
        if cfg!(windows) {
            ui.label(tr(
                "A part of Screen Mirroring is missing. Run the Netlane setup again.",
            ));
            return;
        }
        ui.label(tr(
            "Install scrcpy with the package manager of your Linux, then look again.",
        ));
        ui.horizontal_wrapped(|ui| {
            if ui.button(tr("Open scrcpy page")).clicked() {
                ui.ctx().open_url(egui::OpenUrl::new_tab(phone::HOME));
            }
            if ui.button(tr("Look again")).clicked() {
                self.found = phone::find().is_some();
            }
        });
    }

    fn show_steps(&self, ui: &mut egui::Ui) {
        egui::CollapsingHeader::new(tr("Prepare your phone once"))
            .id_salt("steps")
            .default_open(!self.knows_how)
            .show_unindented(ui, |ui| {
                for step in [
                    tr("1. On the phone, open Settings, About phone, and tap \"Build number\" seven times."),
                    tr("2. In the developer options, which are new now, switch on \"USB debugging\"."),
                    tr("3. Connect the phone with a USB cable, and select \"Allow\" on it."),
                ] {
                    ui.label(step);
                }
                theme::muted(
                    ui,
                    tr("The names can differ a little. Switch USB debugging off again when you no longer need it."),
                );
            });
    }

    fn show_start(&mut self, ui: &mut egui::Ui) {
        self.show_steps(ui);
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
                Err(error) => self.problem = Some((remembered(error), String::new())),
            }
        }
    }
}
