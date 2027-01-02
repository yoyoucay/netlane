//! An iPhone through UxPlay, which is not part of netlane.

use std::{
    path::PathBuf,
    sync::mpsc::{self, Receiver as Answer, TryRecvError},
    thread,
};

use eframe::egui;
use netlane::{
    airplay::{self, Opened, Problem, Receiver, Trouble},
    i18n::tr,
    sys,
    ui::{remembered, theme},
};

pub struct Iphone {
    /// What the player has picked. It is kept for the next start.
    pub chosen: Option<PathBuf>,
    found: Option<PathBuf>,
    /// The window of Windows for picking a file.
    picking: Option<Answer<Option<PathBuf>>>,
    receiver: Option<Receiver>,
    /// UxPlay runs in a window of its own.
    elsewhere: bool,
    /// What to do, and what UxPlay said.
    problem: Option<(String, String)>,
}

fn advice(trouble: Trouble) -> &'static str {
    match trouble {
        Trouble::NoBonjour if cfg!(windows) => tr(
            "Your iPhone can't find this PC, because Apple's Bonjour service isn't running. Install Bonjour, or a newer UxPlay that doesn't need it, then try again.",
        ),
        Trouble::NoBonjour => tr(
            "Your iPhone can't find this PC, because the service Avahi isn't running. Start it, then try again.",
        ),
        Trouble::Other => tr(
            "UxPlay ended by itself. Try again, or open UxPlay without Netlane to see the reason.",
        ),
    }
}

impl Iphone {
    pub fn new(chosen: Option<PathBuf>) -> Self {
        Self {
            found: airplay::find(chosen.as_deref()),
            chosen,
            picking: None,
            receiver: None,
            elsewhere: false,
            problem: None,
        }
    }

    pub fn is_busy(&self) -> bool {
        self.receiver.is_some() || self.picking.is_some()
    }

    pub fn poll(&mut self) {
        if let Some(ended) = self.receiver.as_mut().and_then(Receiver::ended) {
            self.receiver = None;
            self.problem =
                ended.map(|Problem { trouble, detail }| (advice(trouble).into(), detail));
        }
        let Some(picking) = &self.picking else { return };
        let picked = match picking.try_recv() {
            Err(TryRecvError::Empty) => return,
            picked => picked.ok().flatten(),
        };
        self.picking = None;
        let Some(path) = picked else { return };
        if airplay::is_uxplay(&path) {
            self.found = Some(path.clone());
            self.chosen = Some(path);
            self.problem = None;
        } else {
            let text = tr("This isn't UxPlay. Choose the file uxplay.exe or uxplay-windows.exe.");
            self.problem = Some((text.into(), String::new()));
        }
    }

    pub fn show(&mut self, ui: &mut egui::Ui) {
        if self.receiver.is_some() {
            ui.horizontal(|ui| {
                ui.spinner();
                ui.label(tr(
                    "Ready for your iPhone. Its picture opens in a window of its own.",
                ));
            });
            show_steps(ui, airplay::NAME);
            if ui.button(tr("Stop UxPlay")).clicked() {
                self.receiver = None;
            }
        } else if let Some(path) = self.found.clone() {
            self.show_start(ui, path);
        } else {
            self.show_missing(ui);
        }
        if let Some((advice, detail)) = &self.problem {
            ui.add_space(6.0);
            ui.label(advice);
            if !detail.is_empty() {
                theme::muted(ui, detail);
            }
        }
    }

    fn show_start(&mut self, ui: &mut egui::Ui, path: PathBuf) {
        if self.elsewhere {
            ui.label(tr(
                "UxPlay is open. Stop it with its own icon beside the clock.",
            ));
            show_steps(ui, "uxplay-windows");
        } else {
            ui.label(tr(
                "Connect your iPhone to the same network as this PC, then start UxPlay.",
            ));
        }
        ui.horizontal_wrapped(|ui| {
            if ui.add(theme::primary(tr("Start UxPlay"))).clicked() {
                self.problem = None;
                match airplay::open(&path) {
                    Ok(Opened::Receiver(receiver)) => self.receiver = Some(receiver),
                    Ok(Opened::WithWindow) => self.elsewhere = true,
                    Err(error) => self.problem = Some((remembered(error), String::new())),
                }
            }
            if cfg!(windows) {
                self.show_choose(ui, tr("Choose another UxPlay"));
            }
        });
        theme::muted(ui, path.display().to_string());
        if cfg!(windows) {
            theme::muted(ui, tr("If Windows asks, allow UxPlay in private networks."));
        }
        theme::muted(ui, tr("You can watch the iPhone here, but not control it."));
    }

    fn show_missing(&mut self, ui: &mut egui::Ui) {
        ui.label(tr(
            "iPhones need UxPlay, a free program by others. It isn't part of Netlane.",
        ));
        ui.horizontal_wrapped(|ui| {
            if cfg!(windows) {
                self.show_choose(ui, tr("Choose UxPlay"));
            }
            if ui.button(tr("Open UxPlay page")).clicked() {
                ui.ctx().open_url(egui::OpenUrl::new_tab(airplay::HOME));
            }
            if ui.button(tr("Look again")).clicked() {
                self.found = airplay::find(self.chosen.as_deref());
            }
        });
        theme::muted(
            ui,
            if cfg!(windows) {
                tr("If you have it already, choose its file uxplay.exe or uxplay-windows.exe.")
            } else {
                tr("Most Linux systems have it in their package manager as \"uxplay\".")
            },
        );
    }

    fn show_choose(&mut self, ui: &mut egui::Ui, text: &str) {
        let button = egui::Button::new(text);
        if ui.add_enabled(self.picking.is_none(), button).clicked() {
            let (sender, answer) = mpsc::channel();
            let title = tr("Choose UxPlay").to_owned();
            // The window for it waits for the player, and this one has to go on.
            thread::spawn(move || {
                let _ = sender.send(sys::pick_program(&title));
            });
            self.picking = Some(answer);
        }
    }
}

fn show_steps(ui: &mut egui::Ui, name: &str) {
    ui.label(netlane::tr!(
        "On the iPhone, open the Control Center, select \"Screen Mirroring\", then \"{name}\".",
        name = name
    ));
}
