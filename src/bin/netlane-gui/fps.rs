//! FPS and stutter of the game that is open.

use std::time::{Duration, Instant};

use eframe::egui;
use netlane::{
    frames::{Access, Frames, Smoothness, Watch},
    i18n::tr,
    sys,
    tune::{self, Area},
};

use crate::{elevated::Job, remembered, theme, widgets};

pub struct Fps {
    access: Access,
    /// Netlane has set the permission, and can take it back.
    is_ours: bool,
    watch: Option<Watch>,
    frames: Frames,
    /// When the newest picture was heard of.
    heard: Option<Instant>,
    /// Why there is nothing to see. It is tried again with the next game.
    problem: Option<String>,
    job: Job,
}

impl Fps {
    pub fn new() -> Self {
        Self {
            access: Access::now(),
            is_ours: is_ours(),
            watch: None,
            frames: Frames::default(),
            heard: None,
            problem: None,
            job: Job::default(),
        }
    }

    pub fn is_allowed(&self) -> bool {
        self.access == Access::Allowed
    }

    /// `programs` are the numbers of the processes of the game.
    pub fn follow(&mut self, programs: &[u32]) {
        if self.watch.is_none() && self.problem.is_none() && self.is_allowed() {
            match Watch::start() {
                Ok(watch) => self.watch = Some(watch),
                Err(error) => self.problem = Some(remembered(error)),
            }
        }
        if let Some(watch) = &self.watch {
            watch.follow(programs);
        }
    }

    pub fn stop(&mut self) {
        self.watch = None;
        self.problem = None;
        self.frames = Frames::default();
        self.heard = None;
    }

    pub fn read(&mut self) {
        if let Some(watch) = &mut self.watch {
            for picture in watch.take() {
                self.frames.push(picture);
                self.heard = Some(Instant::now());
            }
            if watch.has_ended() {
                // `follow` starts a new one. What was counted so far stays.
                self.watch = None;
            }
        }
    }

    /// `None` while the game draws nothing, for example in a loading screen.
    pub fn per_second(&self) -> Option<f64> {
        /// Windows delivers once a second.
        const FRESH: Duration = Duration::from_secs(3);
        self.heard.filter(|heard| heard.elapsed() < FRESH)?;
        self.frames.per_second()
    }

    pub fn stutters(&self) -> Option<usize> {
        self.heard.map(|_| self.frames.stutters())
    }

    pub fn smoothness(&self) -> Option<Smoothness> {
        self.frames.smoothness()
    }

    pub fn show(&mut self, ui: &mut egui::Ui, on: &mut bool) {
        if let Some(result) = self.job.poll() {
            self.access = Access::now();
            self.is_ours = is_ours();
            let text = match result {
                Ok(()) if !self.is_ours => tr("Permission removed").to_owned(),
                Ok(()) => tr("Permission given. Sign in to Windows again to see the FPS.").into(),
                Err(error) => remembered(error),
            };
            widgets::toast(ui.ctx(), text);
        }
        theme::heading(ui, tr("FPS and stutter"), theme::HEADLINE);
        theme::muted(
            ui,
            tr(
                "Shows whether a bad moment came from your PC or from the internet. Windows tells Netlane when your game draws a picture, so nothing goes into the game.",
            ),
        );
        ui.add_space(4.0);
        match self.access {
            Access::Impossible => {}
            Access::Denied => {
                ui.label(tr(
                    "Windows needs your permission once. Your user joins the Windows group Performance Log Users, which may see such information. You can undo this at any time.",
                ));
                let ready = !self.job.running();
                if ui
                    .add_enabled(ready, theme::primary(tr("Allow FPS")))
                    .clicked()
                {
                    self.allow();
                }
            }
            Access::AfterSignIn => {
                ui.label(tr(
                    "Almost done. Sign out of Windows and sign in again, or restart your PC.",
                ));
                self.show_remove(ui);
            }
            Access::Allowed => {
                widgets::switch(ui, on, tr("Read FPS while you play"));
                theme::muted(
                    ui,
                    tr(
                        "You see the FPS in History after the game, and in the overlay if you choose it there.",
                    ),
                );
                if let Some(problem) = &self.problem {
                    ui.label(tr("We couldn't read the FPS of this game."));
                    theme::muted(ui, problem);
                }
                self.show_remove(ui);
            }
        }
    }

    fn show_remove(&mut self, ui: &mut egui::Ui) {
        if !self.is_ours {
            return;
        }
        let remove = egui::Button::new(tr("Remove permission"));
        if ui.add_enabled(!self.job.running(), remove).clicked() {
            self.stop();
            self.job
                .start(vec!["restore".into(), "--only=frames".into()]);
        }
    }

    /// The elevated copy can run as another user, so it has to be told who this is.
    fn allow(&mut self) {
        match sys::own_user() {
            Ok(user) => self.job.start(vec![
                "fps".into(),
                "--allow".into(),
                format!("--user={user}"),
                "--apply".into(),
            ]),
            Err(error) => self.problem = Some(remembered(error)),
        }
    }
}

fn is_ours() -> bool {
    tune::applied(Area::Frames).is_ok_and(|changes| !changes.is_empty())
}
