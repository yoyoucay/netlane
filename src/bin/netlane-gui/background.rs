//! What goes on while the window is closed: the icon beside the clock, and alerts during a game.

use std::{
    collections::BTreeMap,
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
    time::{Duration, Instant},
};

use chrono::Local;
use eframe::egui::{self, ViewportCommand, ViewportId};
use netlane::{
    alerts::{Alert, Alerts},
    analysis::{Spike, Tick},
    glance::{Glance, Seen, glance},
    gpu::{Heat, Reading, Snapshot},
    i18n::tr,
    overlay::{self, Values},
    profile::Profile,
    session::{Recorder, Session},
    sys::{self, Tray, TrayEvent},
    target::Target,
};
use serde::{Deserialize, Serialize};

use crate::{
    fps::Fps,
    overlay::{Overlay, show_form, shut_out},
    remembered, theme, widgets,
};

const LOOK_FOR_GAME: Duration = Duration::from_secs(5);

#[derive(Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct Form {
    alerts: bool,
    sound: bool,
    keep_running: bool,
    /// Says how it went when the game was closed.
    summary: bool,
    /// Asks to close the same programs as last time.
    pub close_again: bool,
    /// Looks for a newer version once a day.
    /// The name changed when the releases became public: before, it was off for everybody.
    pub look_for_updates: bool,
    /// Reads the FPS while the game is open, where Windows allows it.
    fps: bool,
    pub overlay: overlay::Form,
    /// Overlays of single games. They replace the usual one.
    own_overlays: BTreeMap<String, overlay::Form>,
    /// The player has been told once where the window went.
    explained: bool,
}

impl Default for Form {
    fn default() -> Self {
        Self {
            alerts: true,
            sound: true,
            keep_running: true,
            summary: true,
            close_again: true,
            look_for_updates: true,
            fps: true,
            overlay: overlay::Form::default(),
            own_overlays: BTreeMap::new(),
            explained: false,
        }
    }
}

#[derive(Default)]
struct Shared {
    quit: AtomicBool,
    hidden: AtomicBool,
    /// The overlay was picked in the menu of the icon.
    overlay: AtomicBool,
}

pub struct Background {
    pub form: Form,
    /// `None` where the system has no such icon. Then nothing here has an effect.
    tray: Option<Tray>,
    shared: Arc<Shared>,
    alerts: Alerts,
    /// `Some` while the game is open.
    recorder: Option<Recorder>,
    fps: Fps,
    overlay: Overlay,
    /// The key and the name of the game that is chosen.
    game: Option<(String, String)>,
    /// The player has changed the overlay or asked for the preview, since the page is open.
    previewing: bool,
    /// Whether the game's own server is measured now.
    at_server: bool,
    looked: Option<Instant>,
    /// What the icon shows, and since when.
    shown: Option<(Glance, Instant)>,
    /// Temperature of the card while it is too hot.
    hot: Option<f64>,
    start_hidden: bool,
    autostart: bool,
    autostart_problem: Option<String>,
}

impl Background {
    pub fn new(ctx: &egui::Context, form: Form, start_hidden: bool) -> Self {
        let shared = Arc::<Shared>::default();
        let tray = Tray::start({
            let (ctx, shared) = (ctx.clone(), Arc::clone(&shared));
            move |event| {
                let send = |command| ctx.send_viewport_cmd_to(ViewportId::ROOT, command);
                match event {
                    TrayEvent::Open => {
                        shared.hidden.store(false, Ordering::Relaxed);
                        send(ViewportCommand::Visible(true));
                        send(ViewportCommand::Minimized(false));
                        send(ViewportCommand::Focus);
                    }
                    TrayEvent::Overlay => shared.overlay.store(true, Ordering::Relaxed),
                    TrayEvent::Quit => {
                        shared.quit.store(true, Ordering::Relaxed);
                        send(ViewportCommand::Close);
                    }
                }
                ctx.request_repaint_of(ViewportId::ROOT);
            }
        });
        Self {
            form,
            tray,
            shared,
            alerts: Alerts::default(),
            recorder: None,
            fps: Fps::new(),
            overlay: Overlay::default(),
            game: None,
            previewing: false,
            at_server: false,
            looked: None,
            shown: None,
            hot: None,
            start_hidden,
            autostart: sys::starts_with_system(),
            // Without this repair, only the next sign-in would show that something is wrong.
            autostart_problem: sys::repair_autostart().err().map(remembered),
        }
    }

    /// For the text that helps to find a problem.
    pub fn settings(&self) -> Vec<(&'static str, String)> {
        let icon = self.tray.as_ref().is_some_and(Tray::is_shown);
        [
            ("Icon beside the clock", icon),
            ("Messages", self.form.alerts),
            ("Sound", self.form.sound),
            ("Message after a game", self.form.summary),
            ("Ask to close programs again", self.form.close_again),
            ("Keep running", self.form.keep_running),
            ("Look for updates", self.form.look_for_updates),
            ("FPS", self.form.fps && self.fps.is_allowed()),
            ("Overlay", self.overlay_form().on),
            ("Start with Windows", self.autostart),
        ]
        .map(|(name, on)| (name, if on { "on" } else { "off" }.to_owned()))
        .into()
    }

    pub fn hidden(&self) -> bool {
        self.shared.hidden.load(Ordering::Relaxed)
    }

    /// After a start with Windows, only the icon appears.
    pub fn start_hidden(&mut self, ctx: &egui::Context) {
        if std::mem::take(&mut self.start_hidden) && self.tray.as_ref().is_some_and(Tray::is_shown)
        {
            ctx.send_viewport_cmd(ViewportCommand::Visible(false));
            self.shared.hidden.store(true, Ordering::Relaxed);
        }
    }

    /// Closes the program and not only its window.
    pub fn quit(&self, ctx: &egui::Context) {
        self.shared.quit.store(true, Ordering::Relaxed);
        ctx.send_viewport_cmd(ViewportCommand::Close);
    }

    /// Keeps the program running when only the window was closed.
    pub fn handle_close(&mut self, ctx: &egui::Context) {
        if !ctx.input(|i| i.viewport().close_requested())
            || self.shared.quit.load(Ordering::Relaxed)
            || !self.form.keep_running
        {
            return;
        }
        let Some(tray) = self.tray.as_ref().filter(|t| t.is_shown()) else {
            return;
        };
        ctx.send_viewport_cmd(ViewportCommand::CancelClose);
        ctx.send_viewport_cmd(ViewportCommand::Visible(false));
        self.shared.hidden.store(true, Ordering::Relaxed);
        if !self.form.explained {
            self.form.explained = true;
            tray.notify(
                tr("Netlane is still running"),
                tr("Click its icon beside the clock to open it. Right-click the icon to quit."),
                false,
            );
        }
    }

    pub fn playing(&self) -> bool {
        self.recorder.is_some()
    }

    /// `looking` while the player looks at the settings of the overlay.
    pub fn overlay_needs_usage(&self, looking: bool) -> bool {
        (looking && self.previewing || self.playing()) && self.overlay_form().needs_usage()
    }

    /// `values` has what goes on outside. The rest is filled in here.
    pub fn show_overlay(&mut self, programs: &[String], looking: bool, values: Values) {
        self.previewing &= looking;
        let preview = self.previewing;
        if self.shared.overlay.swap(false, Ordering::Relaxed) {
            let form = self.overlay_form_mut();
            form.on = !form.on;
            // Otherwise it would look as if nothing had happened.
            if self.overlay_form().on
                && !self.playing()
                && let Some(tray) = &self.tray
            {
                tray.notify(
                    tr("Overlay switched on"),
                    tr("It appears as soon as your game is open."),
                    false,
                );
            }
        }
        if let Some(tray) = &self.tray {
            tray.mark_overlay(self.overlay_form().on);
        }
        let values = (preview || self.playing()).then(|| Values {
            since: self.recorder.as_ref().map(Recorder::start),
            fps: self.fps.per_second(),
            stutters: self.fps.stutters(),
            ..values
        });
        let form = self.overlay_form().clone();
        self.overlay.update(&form, programs, preview, values);
        if let Some(tray) = &self.tray
            && self.overlay.has_to_tell()
        {
            tray.notify(tr("The overlay is hidden"), shut_out(), false);
        }
    }

    pub fn show_fps_form(&mut self, ui: &mut egui::Ui) {
        self.fps.show(ui, &mut self.form.fps);
    }

    pub fn show_overlay_form(&mut self, ui: &mut egui::Ui) {
        let mut form = self.overlay_form().clone();
        show_form(
            ui,
            &mut form,
            &mut self.previewing,
            self.overlay.is_shut_out(),
        );
        if form != *self.overlay_form() {
            self.previewing = true;
            *self.overlay_form_mut() = form;
        }
        let Some((key, name)) = self.game.clone() else {
            return;
        };
        let mut own = self.has_own_overlay();
        ui.add_space(4.0);
        let text = tr!("Only for {game}", game = name);
        if widgets::switch(ui, &mut own, &text).changed() {
            if own {
                let form = self.form.overlay.clone();
                self.form.own_overlays.insert(key, form);
            } else {
                self.forget_own_overlay();
            }
        }
        theme::muted(
            ui,
            tr("Keeps the overlay settings of this game apart from those of other games."),
        );
    }

    /// Call it with the key and the name of the game whenever another one is chosen.
    pub fn choose(&mut self, game: Option<(String, String)>) {
        self.game = game;
    }

    pub fn has_own_overlay(&self) -> bool {
        self.game
            .as_ref()
            .is_some_and(|(key, _)| self.form.own_overlays.contains_key(key))
    }

    pub fn forget_own_overlay(&mut self) {
        if let Some((key, _)) = &self.game {
            self.form.own_overlays.remove(key);
        }
    }

    fn overlay_form(&self) -> &overlay::Form {
        self.game
            .as_ref()
            .and_then(|(key, _)| self.form.own_overlays.get(key))
            .unwrap_or(&self.form.overlay)
    }

    fn overlay_form_mut(&mut self) -> &mut overlay::Form {
        let own = self
            .game
            .as_ref()
            .and_then(|(key, _)| self.form.own_overlays.get_mut(key));
        own.unwrap_or(&mut self.form.overlay)
    }

    pub fn tick(&mut self, tick: Tick, spike: Option<Spike>) {
        let Some(recorder) = &mut self.recorder else {
            return;
        };
        recorder.tick(Local::now(), tick);
        if let Some(spike) = spike {
            recorder.spike(Local::now(), spike.cause);
            self.alerts.spike(Instant::now(), spike.cause);
        }
    }

    pub fn new_server(&mut self, target: &Target) {
        self.at_server = target.is_game_server();
        self.alerts.new_server();
        if let Some(recorder) = &mut self.recorder {
            recorder.at_server(self.at_server);
        }
    }

    /// Ends the session of the old game, tells how it went, and returns it.
    pub fn game_changed(&mut self) -> Option<Session> {
        self.at_server = false;
        let session = self.finish();
        if let Some(session) = &session {
            self.tell(session);
        }
        session
    }

    /// Call it when the game or netlane ends.
    pub fn finish(&mut self) -> Option<Session> {
        self.alerts = Alerts::default();
        self.looked = None;
        self.hot = None;
        self.fps.stop();
        self.recorder.take()?.finish(Local::now())
    }

    /// `card` is `None` until the graphics card was read for the first time. Returns the session
    /// when the game was closed.
    pub fn update(&mut self, profile: Option<&Profile>, card: Option<Snapshot>) -> Option<Session> {
        let now = Instant::now();
        if self.looked.is_none_or(|at| now - at >= LOOK_FOR_GAME) {
            // What is no game gets no alerts, no icon and no place in the history.
            let open = profile
                .filter(|p| p.is_game())
                .and_then(|p| Some((p, sys::find_processes(&p.processes).ok()?)))
                .filter(|(_, found)| !found.is_empty());
            if let Some((_, found)) = open.as_ref().filter(|_| self.form.fps) {
                let programs: Vec<u32> = found.iter().map(|process| process.pid).collect();
                self.fps.follow(&programs);
            } else {
                self.fps.stop();
            }
            match open {
                Some((game, _)) if self.recorder.is_none() => {
                    self.recorder = Some(Recorder::new(&game.name, Local::now(), self.at_server));
                }
                None if self.recorder.is_some() => {
                    let session = self.finish();
                    self.looked = Some(now);
                    if let Some(session) = &session {
                        self.tell(session);
                    }
                    return session;
                }
                _ => {}
            }
            self.looked = Some(now);
            if let Ok(memory) = sys::memory() {
                self.alerts.memory(now, memory.percent());
            }
        }
        let recorder = self.recorder.as_mut()?;
        self.fps.read();
        recorder.pictures(self.fps.smoothness());
        if let Some(Snapshot { card, .. }) = card {
            let reading = card.ok().flatten();
            let hottest = reading.as_ref().and_then(Reading::hottest);
            if let Some(degrees) = hottest {
                recorder.heat(degrees);
            }
            let hot = reading.is_some_and(|r| r.heat() == Some(Heat::Hot));
            self.hot = hottest.filter(|_| hot);
            self.alerts.heat(now, self.hot);
        }
        if let Some(tray) = self.tray.as_ref().filter(|_| self.form.alerts)
            && let Some(Alert { title, text }) = self.alerts.due(now)
        {
            tray.notify(title, &text, self.form.sound);
        }
        None
    }

    /// Lets the icon show how the game goes. `ping` and `lagged` are those of the last minute.
    pub fn show_on_icon(&mut self, game: &str, ping: Option<f64>, lagged: [usize; 3]) {
        /// The ping changes all the time, and the text on hover need not.
        const TEXT_EVERY: Duration = Duration::from_secs(5);
        let seen = self.recorder.is_some().then(|| Seen {
            game: game.into(),
            ping,
            lagged,
            hot: self.hot,
        });
        let now = glance(seen.as_ref());
        let stays = self.shown.as_ref().is_some_and(|(shown, since)| {
            *shown == now || (shown.light == now.light && since.elapsed() < TEXT_EVERY)
        });
        if let Some(tray) = self.tray.as_mut().filter(|_| !stays) {
            tray.show(&now);
            self.shown = Some((now, Instant::now()));
        }
    }

    fn tell(&self, session: &Session) {
        let Some(tray) = self.tray.as_ref().filter(|_| self.form.summary) else {
            return;
        };
        let ping = session
            .ping_in_words()
            .map_or_else(String::new, |ping| format!("{ping} "));
        tray.notify(
            &tr!(
                "{game}: played for {length}",
                game = session.game,
                length = session.length()
            ),
            &tr!(
                "{ping}{lag} Open History for details.",
                ping = ping,
                lag = session.lag_in_words()
            ),
            false,
        );
    }

    /// Nobody sees the question while there is only the icon, or behind the game.
    pub fn tell_open_again(&self, ctx: &egui::Context, game: &str, programs: &str) {
        let seen = !self.hidden() && ctx.input(|i| i.focused);
        if let Some(tray) = self.tray.as_ref().filter(|_| !seen) {
            tray.notify(
                &tr!("{game} is open", game = game),
                &tr!(
                    "Also open: {programs}. Click here to choose which ones to close.",
                    programs = programs
                ),
                false,
            );
        }
    }

    pub fn show(&mut self, ui: &mut egui::Ui) {
        let Some(tray) = &self.tray else { return };
        theme::heading(ui, tr("While you play"), theme::HEADLINE);
        widgets::switch(
            ui,
            &mut self.form.alerts,
            tr("Notify me about lag, heat and full memory"),
        );
        theme::muted(
            ui,
            tr(
                "Only while your game is open, and at most once a minute. Each message says what to do.",
            ),
        );
        ui.add_enabled_ui(self.form.alerts, |ui| {
            ui.horizontal(|ui| {
                widgets::switch(ui, &mut self.form.sound, tr("Play a sound"));
                if ui.button(tr("Send test message")).clicked() {
                    tray.notify(
                        tr("This is a test message"),
                        tr("When your game lags, you'll see the reason and what to do here."),
                        self.form.sound,
                    );
                }
            });
        });
        theme::muted(
            ui,
            tr(
                "In full-screen games, Windows usually shows messages after the game. You still hear the sound.",
            ),
        );
        ui.add_space(6.0);
        widgets::switch(
            ui,
            &mut self.form.summary,
            tr("Show a summary after each game"),
        );
        ui.add_space(6.0);
        widgets::switch(
            ui,
            &mut self.form.close_again,
            tr("Ask to close the same programs as last time"),
        );
        theme::muted(
            ui,
            tr(
                "Netlane remembers the programs you close on the PC page for each game. It always asks before closing them.",
            ),
        );
        ui.add_space(6.0);
        widgets::switch(
            ui,
            &mut self.form.keep_running,
            tr("Keep running when the window is closed"),
        );
        theme::muted(
            ui,
            tr(
                "Netlane stays as a small icon beside the clock. While you play, a green dot means all good, a yellow triangle means slow or some lag, and a red square means a lot of lag. Right-click the icon to quit.",
            ),
        );
        ui.add_space(6.0);
        if widgets::switch(ui, &mut self.autostart, tr("Start with Windows")).changed() {
            let result = sys::start_with_system(self.autostart);
            self.autostart_problem = result.err().map(remembered);
            self.autostart = sys::starts_with_system();
        }
        theme::muted(
            ui,
            tr("Only the small icon appears, so Netlane is ready when you start a game."),
        );
        if let Some(problem) = &self.autostart_problem {
            ui.label(tr("We couldn't change this setting. Try again."));
            theme::muted(ui, problem);
        }
        ui.add_space(6.0);
        widgets::switch(
            ui,
            &mut self.form.look_for_updates,
            tr("Check for updates once a day"),
        );
        theme::muted(
            ui,
            tr(
                "Checks GitHub for a new version. Nothing is installed until you select Update at the bottom.",
            ),
        );
    }
}
