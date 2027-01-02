use std::{
    collections::BTreeMap,
    path::PathBuf,
    time::{Duration, Instant},
};

use eframe::egui::{self, Align, Layout, Margin};
use netlane::{
    about::TERMS_VERSION,
    error::{Error, Result},
    follow::Follower,
    fonts::Face,
    gpu::Detail,
    habits::Habits,
    i18n::{Language, tr},
    look::Look,
    monitor::{Event, Monitor, Source},
    overlay::Values,
    profile::{self, Profile, is_no_game},
    report,
    sys::{self, Program},
    target::Target,
    tips, tune,
};
use serde::{Deserialize, Serialize};

use crate::{
    about::About,
    again::{Again, Answer},
    background::Background,
    extras::Extras,
    fix::{Fix, Shared},
    gpu::Gpu,
    help::Help,
    history::History,
    live::{self, Live},
    motion, notice,
    ready::Ready,
    servers::Servers,
    settings,
    setup::{Forget, Setup},
    size,
    test::Test,
    theme,
    tour::{self, Place, Tour},
    update::Updater,
    welcome::{Facts, Next, Welcome},
    widgets,
};

const SAMPLE_EVERY: Duration = Duration::from_millis(500);
const REPAINT_EVERY: Duration = Duration::from_millis(200);
/// Makes text fields as tall as the buttons beside them.
const FIELD: Margin = Margin::symmetric(8, 6);
const REPAINT_HIDDEN_EVERY: Duration = Duration::from_secs(1);
const LOOK_FOR_GAMES: Duration = Duration::from_secs(5);
/// The window and the sensors both load the driver of the graphics card. At the same moment, they
/// can block each other, and the window never appears. So the sensors wait for the first pictures.
const FIRST_ROUNDS: u8 = 4;
const SETTINGS: &str = "settings";
const VERSION: &str = env!("CARGO_PKG_VERSION");

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
pub enum Page {
    #[default]
    Live,
    Servers,
    Test,
    Fix,
    Gpu,
    History,
    /// Only there if the player has picked one in the setup.
    Extras,
    Settings,
}

/// What the user picked in the top bar.
#[derive(Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Choice {
    /// Empty means a program that is not in the game list, named by `process`.
    pub game: String,
    pub process: String,
    /// What to call `process`. Empty means its file name.
    pub name: String,
    pub server: String,
}

impl Choice {
    /// Tells games apart without the details that can be edited.
    fn game_key(&self) -> (&str, &str) {
        (&self.game, &self.process)
    }

    fn is_chosen(&self) -> bool {
        !self.game.is_empty() || !self.process.trim().is_empty()
    }

    /// One text that tells games apart.
    fn name(&self) -> String {
        format!("{}/{}", self.game, self.process.to_lowercase())
    }

    /// The choice from last time, as it makes sense for a new start. A watched address would hide
    /// the real server of a game that names it. Other games have nothing better to measure.
    /// A browser or a chat runs all the time, and must not keep netlane from the real game.
    fn is_open_game(&self, profiles: &[Profile], programs: &Programs) -> bool {
        match profiles.iter().find(|p| p.id == self.game) {
            Some(profile) => profile.is_game() && programs.is_running(profile),
            None => {
                let process = self.process.trim();
                !is_no_game(process) && programs.all.iter().any(|p| p.eq_ignore_ascii_case(process))
            }
        }
    }

    fn resumed(self, profiles: &[Profile]) -> Self {
        let finds_server = profiles
            .iter()
            .any(|p| p.id == self.game && p.log_file.is_some());
        let unknown = !self.game.is_empty() && !profiles.iter().any(|p| p.id == self.game);
        if unknown {
            Self::default()
        } else if finds_server {
            Self {
                server: String::new(),
                ..self
            }
        } else {
            self
        }
    }
}

impl From<&Program> for Choice {
    fn from(program: &Program) -> Self {
        Self {
            game: String::new(),
            process: program.exe.clone(),
            name: program.name.clone(),
            server: String::new(),
        }
    }
}

/// No game yet. netlane finds it as soon as it is open.
impl Default for Choice {
    fn default() -> Self {
        Self {
            game: String::new(),
            process: String::new(),
            name: String::new(),
            server: String::new(),
        }
    }
}

#[derive(Clone, Serialize, Deserialize)]
#[serde(default)]
struct Settings {
    /// `None` follows the system.
    language: Option<Language>,
    page: Page,
    choice: Choice,
    fix: crate::fix::Form,
    background: crate::background::Form,
    /// Shows the welcome after a start.
    greet: bool,
    /// Of the window.
    face: Face,
    /// When netlane looked for updates, in seconds since 1970.
    looked_for_updates: i64,
    /// The version that ran last, to tell about an update.
    version: String,
    habits: Habits,
    /// Power limits by game, in percent below normal.
    powers: BTreeMap<String, i32>,
    /// The version of the terms that the player has agreed to.
    agreed_to: u32,
    /// The player has taken the tour, or has gone on without it.
    toured: bool,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            language: None,
            page: Page::default(),
            choice: Choice::default(),
            fix: crate::fix::Form::default(),
            background: crate::background::Form::default(),
            greet: true,
            face: Face::default(),
            looked_for_updates: 0,
            version: String::new(),
            habits: Habits::default(),
            powers: BTreeMap::new(),
            agreed_to: 0,
            toured: false,
        }
    }
}

/// Lists for the pickers, refreshed whenever one opens.
#[derive(Default)]
pub struct Programs {
    open: Vec<Program>,
    pub all: Vec<String>,
}

impl Programs {
    /// A failed listing just leaves the list empty; typing the name still works.
    pub fn refresh(&mut self) {
        self.open = sys::open_programs().unwrap_or_default();
        self.all = sys::process_names().unwrap_or_default();
        self.all.sort_by_key(|p| p.to_lowercase());
        self.all.dedup_by(|a, b| a.eq_ignore_ascii_case(b));
    }

    fn is_running(&self, profile: &Profile) -> bool {
        profile
            .processes
            .iter()
            .any(|exe| self.all.iter().any(|p| p.eq_ignore_ascii_case(exe)))
    }
}

pub struct App {
    language: Option<Language>,
    page: Page,
    /// When the page was opened, for its fade.
    opened: Instant,
    /// `Some` until the player goes on from the first screen.
    welcome: Option<Welcome>,
    greet: bool,
    face: Face,
    agreed_to: u32,
    toured: bool,
    tour: Tour,
    choice: Choice,
    active: Choice,
    profiles: Vec<Profile>,
    profiles_file: Option<PathBuf>,
    /// Ids of games the user added, which can be removed again.
    saved: Vec<String>,
    list_error: Option<String>,
    /// The list of added games cannot be used.
    list_damaged: bool,
    /// Shows the fields for program and name.
    editing: bool,
    programs: Programs,
    monitor: Option<Monitor>,
    live: Live,
    servers: Servers,
    test: Test,
    ready: Ready,
    fix: Fix,
    gpu: Gpu,
    background: Background,
    history: History,
    help: Help,
    updater: Updater,
    about: About,
    habits: Habits,
    powers: BTreeMap<String, i32>,
    extras: Extras,
    settings: settings::Settings,
    size: size::Memory,
    again: Again,
    follower: Follower,
    looked: Instant,
    /// How often the program has looked after everything since the start.
    rounds: u8,
    /// How large the text is.
    zoom: f32,
}

impl App {
    pub fn new(context: &eframe::CreationContext<'_>, in_background: bool) -> Self {
        // The toolkit keeps them, and a page would open where it was scrolled to days ago.
        context
            .egui_ctx
            .data_mut(|data| data.remove_by_type::<egui::scroll_area::State>());
        let settings: Settings = context
            .storage
            .and_then(|s| eframe::get_value(s, SETTINGS))
            .unwrap_or_default();
        settings
            .language
            .unwrap_or_else(Language::of_system)
            .select();
        let profiles_file = std::env::var_os("NETLANE_PROFILES").map(PathBuf::from);
        if settings.face != Face::default() {
            theme::set_face(&context.egui_ctx, settings.face);
        }
        let extras = Extras::new();
        let (profiles, problem) = profile::load_what_works(profiles_file.as_deref());
        let mut choice = settings.choice.resumed(&profiles);
        let mut programs = Programs::default();
        programs.refresh();
        // Open on the game being played, unless the last choice is a game that runs too.
        if !choice.is_open_game(&profiles, &programs)
            && let Some(open) = open_games(&profiles, &programs).into_iter().next()
        {
            choice = open;
        }
        let mut app = Self {
            language: settings.language,
            // The programs of this page can be gone since the last time.
            page: if settings.page == Page::Extras && !extras.any() {
                Page::default()
            } else {
                settings.page
            },
            opened: Instant::now(),
            // After a start with Windows nobody asked for the window.
            welcome: (settings.greet && !in_background).then(Welcome::new),
            greet: settings.greet,
            face: settings.face,
            agreed_to: settings.agreed_to,
            toured: settings.toured,
            tour: Tour::default(),
            active: choice.clone(),
            choice,
            profiles,
            profiles_file,
            saved: saved_ids(),
            list_error: None,
            list_damaged: false,
            editing: false,
            programs,
            monitor: None,
            live: Live::default(),
            servers: Servers::default(),
            test: Test::default(),
            ready: Ready::default(),
            fix: Fix::new(settings.fix),
            gpu: Gpu::new(),
            background: Background::new(&context.egui_ctx, settings.background, in_background),
            history: History::default(),
            help: Help::default(),
            updater: Updater::new(settings.looked_for_updates),
            about: About::default(),
            habits: settings.habits,
            powers: settings.powers,
            extras,
            settings: settings::Settings::default(),
            size: size::Memory::new(context.storage),
            again: Again::default(),
            follower: Follower::default(),
            looked: Instant::now(),
            rounds: 0,
            zoom: context.egui_ctx.zoom_factor(),
        };
        app.fix.follow_game(app.profile());
        app.restart_monitor();
        if let Some(error) = problem {
            app.list_failed(&error);
        }
        if !settings.version.is_empty() && settings.version != VERSION {
            let text = tr!(
                "Netlane was updated to version {version}",
                version = VERSION
            );
            widgets::toast(&context.egui_ctx, text);
        }
        app
    }

    fn profile(&self) -> Result<Profile> {
        if self.active.game.is_empty() {
            let process = self.active.process.trim();
            if process.is_empty() {
                return Err(Error::NoGameChosen);
            }
            let name = match self.active.name.trim() {
                "" => process,
                name => name,
            };
            Profile::ad_hoc(name, vec![process.into()])
        } else {
            profile::select(self.profiles.clone(), &self.active.game)
        }
    }

    /// Command line form of the choice, for the elevated copy of this program. Names the programs
    /// instead of the game: that copy may run as another user, who has another game list.
    fn choice_args(&self) -> Vec<String> {
        self.profile()
            .map(|p| p.processes)
            .unwrap_or_default()
            .into_iter()
            .flat_map(|exe| ["--process".to_owned(), exe])
            .collect()
    }

    fn reload_games(&mut self) {
        match profile::load(self.profiles_file.as_deref()) {
            Ok(profiles) => self.profiles = profiles,
            Err(error) => self.list_failed(&error),
        }
        self.saved = saved_ids();
    }

    fn list_failed(&mut self, error: &Error) {
        report::remember(error);
        self.list_damaged = profile::is_list_damaged();
        self.list_error = Some(error.for_player());
    }

    fn setup(&self) -> Setup {
        if !self.active.is_chosen() {
            return Setup::default();
        }
        let game = self.active.name();
        Setup {
            programs: self.habits.programs(&game).to_vec(),
            power: self.powers.get(&game).copied(),
            own_overlay: self.background.has_own_overlay(),
            game: self.profile().map(|p| p.name).unwrap_or_default(),
        }
    }

    fn forget_setting(&mut self, forget: &Forget) {
        let game = self.active.name();
        match forget {
            Forget::Program(exe) => self.habits.forget(&game, exe),
            Forget::Power => {
                self.powers.remove(&game);
            }
            Forget::Overlay => self.background.forget_own_overlay(),
        }
    }

    fn go(&mut self, step: tips::Step) {
        self.open(match step {
            tips::Step::FindServer => Page::Servers,
            tips::Step::Test => Page::Test,
            tips::Step::Programs => Page::Gpu,
        });
    }

    fn show_damaged_list(&mut self, ui: &mut egui::Ui) {
        ui.horizontal_wrapped(|ui| {
            ui.label(tr("We couldn't read the games you added."));
            let button = ui
                .button(tr("Start new list"))
                .on_hover_text(tr("The old list is kept as a file, in case you need it."));
            if button.clicked() {
                match profile::start_over() {
                    Ok(aside) => {
                        self.list_error = None;
                        self.list_damaged = false;
                        self.reload_games();
                        let name = aside.file_name().unwrap_or_default().to_string_lossy();
                        widgets::toast(
                            ui.ctx(),
                            tr!(
                                "New list started. The old one is kept as {name}.",
                                name = name
                            ),
                        );
                    }
                    Err(error) => {
                        report::remember(&error);
                        widgets::toast(ui.ctx(), error.for_player());
                    }
                }
            }
        });
    }

    fn save_game(&mut self) {
        match profile::save(&self.choice.name, &self.choice.process) {
            Ok(game) => {
                self.list_error = None;
                self.reload_games();
                self.choice = Choice {
                    game: game.id,
                    server: self.choice.server.clone(),
                    ..Choice::default()
                };
                self.accept_choice();
            }
            Err(error) => self.list_failed(&error),
        }
    }

    fn forget_game(&mut self) {
        match profile::forget(&self.choice.game) {
            Ok(game) => {
                self.list_error = None;
                self.reload_games();
                // Keeps measuring the same program, so a wrong click costs nothing.
                self.choice = Choice {
                    game: String::new(),
                    process: game.processes.into_iter().next().unwrap_or_default(),
                    name: game.name,
                    server: self.choice.server.clone(),
                };
                self.accept_choice();
            }
            Err(error) => self.list_failed(&error),
        }
    }

    fn restart_monitor(&mut self) {
        self.live = Live::default();
        self.monitor = None;
        let server = self.active.server.trim();
        let source = if server.is_empty() {
            match self.profile() {
                Ok(profile) => Ok(Source::Game(Box::new(profile))),
                Err(Error::NoGameChosen) => Ok(Source::Fixed(Target::internet())),
                Err(error) => Err(error),
            }
        } else {
            Target::manual(server).map(Source::Fixed)
        };
        match source {
            Ok(source) => self.monitor = Some(Monitor::start(source, SAMPLE_EVERY)),
            Err(error) => self.live.stop_with(&error),
        }
    }

    fn open(&mut self, page: Page) {
        if self.page != page {
            self.page = page;
            self.opened = Instant::now();
        }
    }

    fn must_agree(&self) -> bool {
        self.agreed_to != TERMS_VERSION
    }

    fn show_notice(&mut self, ui: &mut egui::Ui) {
        match notice::show(ui, &mut self.language) {
            Some(notice::Answer::Agree) => {
                self.agreed_to = TERMS_VERSION;
                self.opened = Instant::now();
                // Its checks would have run unseen behind the notice.
                self.welcome = self.welcome.take().map(|_| Welcome::new());
            }
            Some(notice::Answer::ReadTerms) => self.about.open_terms(),
            Some(notice::Answer::Quit) => self.background.quit(ui.ctx()),
            None => {}
        }
    }

    fn show_welcome(&mut self, ui: &mut egui::Ui) {
        let Some(mut welcome) = self.welcome.take() else {
            return;
        };
        let game = self.profile().ok();
        let facts = Facts {
            game_is_open: game.as_ref().is_some_and(|p| self.programs.is_running(p)),
            has_servers: game.as_ref().is_some_and(|p| p.servers.is_some()),
            game: game.map(|p| p.name).unwrap_or_default(),
            card: self.gpu.latest(),
            is_new: !self.toured,
            ..self.live.facts()
        };
        // With lag, the tour is not offered, so the next start can do it.
        let offered = !facts.lags;
        match welcome.show(ui, &facts, &mut self.greet) {
            None => self.welcome = Some(welcome),
            Some(next) => {
                self.toured |= offered;
                if next == Next::Tour {
                    self.tour.start();
                }
                self.page = match next {
                    Next::Live | Next::Tour => Page::Live,
                    Next::Servers => Page::Servers,
                    Next::Test => Page::Test,
                };
                self.opened = Instant::now();
            }
        }
    }

    fn top_bar(&mut self, ui: &mut egui::Ui) {
        ui.horizontal(|ui| {
            let mut pages = vec![
                (
                    Page::Live,
                    tr("Live"),
                    tr("Watch your connection while you play"),
                ),
                (
                    Page::Servers,
                    tr("Servers"),
                    tr("Find the server nearest to you"),
                ),
                (
                    Page::Test,
                    tr("Test"),
                    tr("Find out where the lag comes from"),
                ),
                (
                    Page::Fix,
                    tr("Optimize"),
                    tr("Give your game priority on this PC"),
                ),
                (
                    Page::Gpu,
                    tr("PC"),
                    tr("See which programs slow this PC down, and how warm the graphics card is"),
                ),
                (
                    Page::History,
                    tr("History"),
                    tr("See how your last games went"),
                ),
            ];
            if self.extras.any() {
                pages.push((
                    Page::Extras,
                    tr("Extras"),
                    tr("Open Screen Mirroring or Livestream"),
                ));
            }
            /// With less, the tabs move together.
            const ROOMY: f32 = 900.0;
            let ctx = ui.ctx().clone();
            if ui.available_width() < ROOMY {
                ui.spacing_mut().item_spacing.x = 2.0;
            }
            let place = |page, area| tour::mark(&ctx, Place::Tab(page), area);
            if let Some(page) = widgets::tabs_with_places(ui, self.page, &pages, place) {
                self.open(page);
            }
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                let on = self.page == Page::Settings;
                let place = |area| tour::mark(&ctx, Place::Tab(Page::Settings), area);
                if widgets::gear(ui, on, tr("Settings"), place) {
                    self.open(Page::Settings);
                }
                self.game_picker(ui);
            });
        });
        // Games with a log file name their server themselves.
        let has_log = self
            .profiles
            .iter()
            .any(|p| p.id == self.choice.game && p.log_file.is_some());
        let nothing_chosen = self.choice == Choice::default() && !self.editing;
        if !nothing_chosen && (!has_log || !self.choice.server.is_empty()) {
            self.program_row(ui);
        }
        if self.list_damaged {
            self.show_damaged_list(ui);
        } else if let Some(error) = &self.list_error {
            ui.label(error);
        }
    }

    fn show_help(&mut self, ctx: &egui::Context) {
        let mut help = std::mem::take(&mut self.help);
        help.show(ctx, self.gpu.latest(), |card| {
            let game = self.profile().ok();
            let mut settings = self.background.settings();
            settings.push(("Game mode", self.fix.game_mode_in_words()));
            let facts = report::Facts {
                game: game.as_ref(),
                connection: self.live.connection(),
                card: card.map(|snapshot| snapshot.card),
                settings,
            };
            // The team has to be able to read it.
            Language::English.during(|| report::text(&facts))
        });
        self.help = help;
    }

    fn show_page(&mut self, ui: &mut egui::Ui) {
        match self.page {
            Page::Live => {
                let hint = self.profile().map_or("", |p| no_server_hint(&p));
                match self.live.show(ui, self.test.running(), hint) {
                    None => {}
                    Some(live::Go::Test) => self.open(Page::Test),
                    Some(live::Go::Check) => {
                        self.ready.start();
                        self.open(Page::Test);
                    }
                }
            }
            Page::Servers => {
                let profile = self.profile();
                if let Some(address) = self.servers.show(ui, profile)
                    && !self.test.running()
                {
                    widgets::toast(ui.ctx(), tr("Now watching this server"));
                    self.choice.server = address;
                    self.accept_choice();
                    self.open(Page::Live);
                }
            }
            Page::Test => {
                let has_mode = self.profile().is_ok_and(|p| p.net_mode.is_some());
                let connection = self.live.connection();
                let card = self.gpu.latest().and_then(|s| s.card.ok().flatten());
                let ready = &mut self.ready;
                let action = self.test.show(ui, has_mode, |ui| {
                    ready.show(ui, connection.as_ref(), card.as_ref())
                });
                match action {
                    crate::test::Action::None => {}
                    crate::test::Action::Start => {
                        self.monitor = None;
                        let server = self.active.server.trim().to_owned();
                        self.test.start(self.profile(), server);
                    }
                    crate::test::Action::OpenFixes => self.open(Page::Fix),
                    crate::test::Action::Go(step) => self.go(step),
                }
            }
            Page::History => self.history.show(ui),
            Page::Gpu => {
                let games = self.game_programs();
                self.gpu.show(ui, games);
            }
            Page::Extras => self.extras.show(ui),
            Page::Settings => {
                let shared = settings::Shared {
                    background: &mut self.background,
                    welcome: &mut self.greet,
                    face: &mut self.face,
                    language: &mut self.language,
                };
                self.settings.show(ui, shared);
            }
            Page::Fix => {
                let (profile, args) = (self.profile(), self.choice_args());
                let tips = tips::tips(&tips::Known {
                    connection: self.live.connection(),
                    has_servers: profile.as_ref().is_ok_and(|p| p.servers.is_some()),
                    nearest: self.servers.nearest(),
                    uploaders: tune::running_uploaders(&self.programs.all),
                });
                let setup = self.setup();
                let mut forget = None;
                let shared = Shared {
                    game_args: &args,
                    programs: &mut self.programs,
                    tips: &tips,
                    setup: &setup,
                    forget: &mut forget,
                };
                let step = self.fix.show(ui, profile, shared);
                if let Some(step) = step {
                    self.go(step);
                }
                if let Some(forget) = forget {
                    self.forget_setting(&forget);
                }
            }
        }
    }

    fn game_picker(&mut self, ui: &mut egui::Ui) {
        // Wide fonts and long words leave less room beside the tabs.
        let width = (ui.available_width() - 16.0).clamp(80.0, 240.0);
        ui.add_enabled_ui(!self.test.running(), |ui| {
            let mut picked = None;
            let selected = self
                .profiles
                .iter()
                .find(|p| p.id == self.choice.game)
                .map(|p| p.name.as_str())
                .or_else(|| Some(self.choice.name.trim()).filter(|n| !n.is_empty()))
                .or_else(|| Some(self.choice.process.trim()).filter(|p| !p.is_empty()))
                .unwrap_or(tr("Choose a game"))
                .to_owned();
            let menu = egui::ComboBox::from_id_salt("game")
                .width(width)
                .height(420.0)
                .truncate()
                .selected_text(selected)
                .show_ui(ui, |ui| {
                    ui.set_width(300.0);
                    ui.style_mut().wrap_mode = Some(egui::TextWrapMode::Truncate);
                    theme::muted(ui, tr("Your games"));
                    for profile in &self.profiles {
                        let label = if self.programs.is_running(profile) {
                            tr!("{game} (running)", game = profile.name)
                        } else {
                            profile.name.clone()
                        };
                        let current = profile.id == self.choice.game;
                        if ui.selectable_label(current, label).clicked() {
                            picked = Some(Choice {
                                game: profile.id.clone(),
                                ..Choice::default()
                            });
                        }
                    }
                    let is_new = |program: &&Program| {
                        !self.profiles.iter().any(|p| {
                            p.processes
                                .iter()
                                .any(|exe| exe.eq_ignore_ascii_case(&program.exe))
                        })
                    };
                    let (games, others): (Vec<_>, Vec<_>) = self
                        .programs
                        .open
                        .iter()
                        .filter(is_new)
                        .partition(|p| p.is_game);
                    for (title, programs) in [
                        (tr("Other open games"), games),
                        (tr("Other open programs"), others),
                    ] {
                        if programs.is_empty() {
                            continue;
                        }
                        ui.separator();
                        theme::muted(ui, title);
                        for program in programs {
                            let current = self.choice.game.is_empty()
                                && self.choice.process.eq_ignore_ascii_case(&program.exe);
                            if ui
                                .selectable_label(current, &program.name)
                                .on_hover_text(&program.exe)
                                .clicked()
                            {
                                picked = Some(Choice::from(program));
                            }
                        }
                    }
                    ui.separator();
                    if ui
                        .selectable_label(false, tr("Enter a program name"))
                        .clicked()
                    {
                        self.list_error = None;
                        self.choice = Choice::default();
                        self.editing = true;
                    }
                });
            tour::mark(ui.ctx(), Place::Game, menu.response.rect);
            if menu.response.clicked() {
                self.programs.refresh();
            }
            if let Some(choice) = picked
                && choice.game_key() != self.choice.game_key()
            {
                self.list_error = None;
                self.editing = false;
                self.choice = choice;
                if !self.choice.game.is_empty() || !self.choice.process.is_empty() {
                    self.accept_choice();
                }
            }
        });
    }

    /// Details of a game whose server netlane may not find, and buttons to keep or remove it.
    fn program_row(&mut self, ui: &mut egui::Ui) {
        let listed = !self.choice.game.is_empty();
        ui.add_enabled_ui(!self.test.running(), |ui| {
            ui.horizontal_wrapped(|ui| {
                let mut done = false;
                if !listed && self.editing {
                    ui.label(tr("Program"));
                    done |=
                        program_picker(ui, "game", &mut self.choice.process, &mut self.programs);
                    ui.label(tr("Name"));
                    done |= ui
                        .add(
                            egui::TextEdit::singleline(&mut self.choice.name)
                                .desired_width(150.0)
                                .margin(FIELD)
                                .hint_text(tr("optional")),
                        )
                        .lost_focus();
                }
                ui.label(tr("Server"));
                done |= ui
                    .add(
                        egui::TextEdit::singleline(&mut self.choice.server)
                            .desired_width(150.0)
                            .margin(FIELD)
                            .hint_text(tr("automatic")),
                    )
                    .on_hover_text(tr("The IP address of the game server. Leave this empty unless Netlane can't find the server."))
                    .lost_focus();
                if !self.active.server.trim().is_empty()
                    && ui
                        .button(tr("Use automatic server"))
                        .on_hover_text(
                            tr("Netlane checks only this address now, not the server you play on. Select this to follow your game again."),
                        )
                        .clicked()
                {
                    self.choice.server.clear();
                    done = true;
                }
                let has_program = listed || !self.choice.process.trim().is_empty();
                if done && has_program {
                    self.accept_choice();
                }
                if listed {
                    if self.saved.contains(&self.choice.game)
                        && ui.button(tr("Remove game")).clicked()
                    {
                        self.forget_game();
                        if self.list_error.is_none() {
                            widgets::toast(ui.ctx(), tr("Game removed from your list"));
                        }
                    }
                } else {
                    let add = egui::Button::new(tr("Add game"));
                    if ui.add_enabled(has_program, add).clicked() {
                        self.save_game();
                        if self.list_error.is_none() {
                            widgets::toast(ui.ctx(), tr("Game added to your list"));
                        }
                    }
                    if !self.editing && ui.button(tr("Change name")).clicked() {
                        self.editing = true;
                    }
                }
            });
        });
    }

    /// Moves on to a game that was started after netlane.
    fn follow_games(&mut self, ctx: &egui::Context) {
        // Nobody fills in the fields of a closed window.
        let filling_in = !self.background.hidden() && (self.editing || self.choice != self.active);
        let busy = self.test.running() || filling_in;
        if busy || self.looked.elapsed() < LOOK_FOR_GAMES {
            return;
        }
        self.looked = Instant::now();
        self.programs.refresh();
        let chosen_is_open = self.choice.is_open_game(&self.profiles, &self.programs);
        let open = open_games(&self.profiles, &self.programs);
        let names = open.iter().map(Choice::name).collect();
        if let Some(name) = self.follower.look(chosen_is_open, names)
            && let Some(game) = open.into_iter().find(|game| game.name() == name)
        {
            self.list_error = None;
            self.editing = false;
            self.choice = game;
            self.accept_choice();
            if let Ok(profile) = self.profile() {
                widgets::toast(
                    ctx,
                    tr!(
                        "{game} started. Netlane is watching it now.",
                        game = profile.name
                    ),
                );
            }
        }
    }

    /// For the overlay above the game.
    fn values(&self, lagged: [usize; 3]) -> Values {
        let (ping, to_server) = self.live.newest_ping();
        let (card, usage) = self.gpu.latest().map_or((None, None), |s| {
            (s.card.ok().flatten(), s.usage.ok().flatten())
        });
        Values {
            ping,
            to_server,
            lagged: lagged.iter().sum(),
            temperature: card
                .as_ref()
                .and_then(|card| Some((card.hottest()?, card.heat()))),
            card: usage.as_ref().and_then(|usage| usage.gpu),
            processor: usage.as_ref().map(|usage| usage.cpu),
            memory: usage.as_ref().map(|usage| usage.memory.percent()),
            fps: None,
            stutters: None,
            since: None,
        }
    }

    /// Programs that are games, and so are never offered for closing.
    fn game_programs(&self) -> Vec<String> {
        self.profiles
            .iter()
            .flat_map(|p| p.processes.iter().cloned())
            .chain(std::iter::once(self.active.process.trim().to_owned()))
            .collect()
    }

    fn remember_and_ask(&mut self, ctx: &egui::Context, profile: Option<&Profile>) {
        let game = self.active.name();
        for exe in self.gpu.apps.take_closed() {
            self.habits.closed(&game, &exe);
        }
        if let Some(percent) = self.gpu.take_set()
            && self.active.is_chosen()
        {
            self.powers.insert(game.clone(), percent);
        }
        let name = profile.map(|p| p.name.clone()).unwrap_or_default();
        self.background
            .choose(self.active.is_chosen().then(|| (game.clone(), name)));
        let ask = self.background.form.close_again && self.background.playing();
        let power = self.powers.get(&game).copied();
        let power = power.filter(|_| self.gpu.limit().is_none());
        let programs = self.again.update(
            ask.then_some(game.as_str()),
            &self.habits,
            &self.programs.open,
            &self.game_programs(),
            power,
        );
        if let Some((programs, profile)) = programs.zip(profile) {
            self.background
                .tell_open_again(ctx, &profile.name, &programs);
        }
    }

    fn show_question(&mut self, ui: &mut egui::Ui) {
        let name = self.profile().map(|p| p.name).unwrap_or_default();
        let (close, keep) = match self.again.show(ui, &name) {
            None | Some(Answer::NotNow) => return,
            Some(Answer::Power(percent)) => {
                self.gpu.set_limit(percent);
                return;
            }
            Some(Answer::Close(close, keep)) => (close, keep),
        };
        let game = self.active.name();
        for app in &keep {
            self.habits.forget(&game, &app.exe);
        }
        self.gpu.apps.close(ui.ctx(), &close);
    }

    fn accept_choice(&mut self) {
        if self.choice != self.active {
            let previous = std::mem::replace(&mut self.active, self.choice.clone());
            if self.choice.game_key() != previous.game_key() {
                self.follower.chosen();
                self.servers.game_changed();
            }
            self.fix.game_changed();
            let profile = self.profile();
            self.fix.follow_game(profile);
            if let Some(session) = self.background.game_changed() {
                self.history.add(&session);
            }
            self.restart_monitor();
        }
    }
}

/// Games that are open now: those in the list first, then others that a game store installed.
fn open_games(profiles: &[Profile], programs: &Programs) -> Vec<Choice> {
    let listed = profiles
        .iter()
        .filter(|p| p.is_game() && programs.is_running(p));
    let others = programs.open.iter().filter(|program| {
        let is_listed = |p: &Profile| {
            p.processes
                .iter()
                .any(|exe| exe.eq_ignore_ascii_case(&program.exe))
        };
        program.is_game && !profiles.iter().any(is_listed)
    });
    listed
        .map(|profile| Choice {
            game: profile.id.clone(),
            ..Choice::default()
        })
        .chain(others.map(Choice::from))
        .collect()
}

/// What to do while the running game shows no server.
fn no_server_hint(profile: &Profile) -> &'static str {
    if profile.log_file.is_some() {
        tr("This is normal in menus. Enter the game world, and Netlane will find the server.")
    } else if profile.servers.is_some() {
        tr(
            "Some games never show their server. Open Servers, find the nearest one and select Watch server.",
        )
    } else {
        tr("Some games never show their server. If you know its IP address, enter it at the top.")
    }
}

/// A list that cannot be read has already been reported by `profile::load`.
fn saved_ids() -> Vec<String> {
    let saved = profile::saved().unwrap_or_default();
    saved.into_iter().map(|p| p.id).collect()
}

/// Text box plus a list of what is running now. Returns true once a name is settled.
pub fn program_picker(
    ui: &mut egui::Ui,
    salt: &str,
    value: &mut String,
    programs: &mut Programs,
) -> bool {
    ui.push_id(salt, |ui| {
        let mut done = ui
            .add(
                egui::TextEdit::singleline(value)
                    .desired_width(170.0)
                    .margin(FIELD)
                    .hint_text("program.exe"),
            )
            .lost_focus();
        let menu = ui.menu_button(tr("Choose program"), |ui| {
            ui.set_width(260.0);
            ui.style_mut().wrap_mode = Some(egui::TextWrapMode::Truncate);
            egui::ScrollArea::vertical()
                .max_height(320.0)
                .min_scrolled_height(320.0)
                .show(ui, |ui| {
                    for program in &programs.all {
                        if ui.button(program).clicked() {
                            value.clone_from(program);
                            done = true;
                            ui.close();
                        }
                    }
                });
        });
        if menu.response.clicked() {
            programs.refresh();
        }
        done
    })
    .inner
}

impl eframe::App for App {
    fn logic(&mut self, ctx: &egui::Context, _: &mut eframe::Frame) {
        if let Some(monitor) = &self.monitor {
            for event in monitor.events.try_iter() {
                if let Event::Path(target, _) = &event {
                    self.background.new_server(target);
                }
                let tick = match event {
                    Event::Tick(_, tick) => Some(tick),
                    _ => None,
                };
                let spike = self.live.handle(event);
                if let Some(tick) = tick {
                    self.background.tick(tick, spike);
                }
            }
        }
        // The load test would show up as lag that the user did not cause.
        if self.test.poll() {
            self.restart_monitor();
        }
        self.follow_games(ctx);
        self.fix.poll(ctx);
        self.gpu.poll(ctx);
        self.servers.poll();
        self.updater
            .poll(ctx, self.background.form.look_for_updates);
        self.background.start_hidden(ctx);
        // Nobody who has not agreed wants it to go on beside the clock.
        if !self.must_agree() {
            self.background.handle_close(ctx);
        }
        let hidden = self.background.hidden();
        self.rounds = self.rounds.saturating_add(1);
        if (self.zoom - ctx.zoom_factor()).abs() > 0.01 {
            self.zoom = ctx.zoom_factor();
            size::make_room(ctx);
        }
        let greeting = self.welcome.is_some() || self.must_agree();
        let preview =
            !hidden && !greeting && self.page == Page::Settings && self.settings.shows_overlay();
        if hidden || greeting || self.page != Page::Gpu {
            let needed = greeting || self.help.needs_card() || self.background.playing();
            self.gpu.hide(if self.rounds < FIRST_ROUNDS {
                None
            } else if self.background.overlay_needs_usage(preview) {
                Some(Detail::Overlay)
            } else {
                needed.then_some(Detail::Card)
            });
        }
        let profile = self.profile().ok();
        let ended = self.background.update(profile.as_ref(), self.gpu.latest());
        if let Some(session) = ended {
            self.history.add(&session);
        }
        self.remember_and_ask(ctx, profile.as_ref());
        let (ping, lagged) = self.live.at_a_glance();
        let programs = profile.as_ref().map_or(&[][..], |p| &p.processes);
        let values = self.values(lagged);
        self.background.show_overlay(programs, preview, values);
        let game = profile.map(|p| p.name).unwrap_or_default();
        self.background.show_on_icon(&game, ping, lagged);
        ctx.request_repaint_after(if hidden {
            REPAINT_HIDDEN_EVERY
        } else {
            REPAINT_EVERY
        });
    }

    fn ui(&mut self, ui: &mut egui::Ui, _: &mut eframe::Frame) {
        let content = egui::Frame::new()
            .fill(theme::BACKGROUND)
            .inner_margin(Margin::symmetric(20, 18));
        widgets::show_toasts(ui.ctx());
        if self.welcome.is_some() || self.must_agree() {
            self.about.show(ui.ctx());
            egui::CentralPanel::no_frame()
                .frame(content)
                .show(ui, |ui| {
                    motion::page_opened(ui.ctx(), self.opened);
                    if self.must_agree() {
                        self.show_notice(ui);
                    } else {
                        self.show_welcome(ui);
                    }
                });
            motion::clicks(ui.ctx());
            return;
        }
        let bar = egui::Frame::new()
            .fill(theme::SURFACE)
            .inner_margin(Margin::symmetric(20, 10));
        egui::Panel::top("bar")
            .frame(bar)
            .show_separator_line(false)
            .show(ui, |ui| self.top_bar(ui));
        egui::Panel::bottom("help")
            .frame(bar.inner_margin(Margin::symmetric(20, 2)))
            .show_separator_line(false)
            .show(ui, |ui| {
                self.help
                    .show_line(ui, &mut self.updater, &mut self.about, &mut self.tour);
            });
        self.show_help(ui.ctx());
        self.about.show(ui.ctx());

        egui::CentralPanel::no_frame()
            .frame(content)
            .show(ui, |ui| {
                motion::page_opened(ui.ctx(), self.opened);
                ui.multiply_opacity(motion::appearing(ui.ctx(), 0.0));
                self.show_question(ui);
                // Each page keeps its own scroll position.
                ui.push_id(self.page as u8, |ui| self.show_page(ui));
            });
        if let Some(page) = self.tour.show(ui.ctx()) {
            self.open(page);
        }
        motion::clicks(ui.ctx());
    }

    fn on_exit(&mut self, _: Option<&eframe::glow::Context>) {
        if let Some(session) = self.background.finish() {
            self.history.add(&session);
        }
    }

    fn save(&mut self, storage: &mut dyn eframe::Storage) {
        let look = Look {
            language: self.language,
            face: self.face,
        };
        if let Err(error) = look.save() {
            netlane::report::remember(&error);
        }
        let settings = Settings {
            language: self.language,
            page: self.page,
            choice: self.active.clone(),
            fix: self.fix.form.clone(),
            background: self.background.form.clone(),
            greet: self.greet,
            face: self.face,
            looked_for_updates: self.updater.looked,
            version: VERSION.into(),
            habits: self.habits.clone(),
            powers: self.powers.clone(),
            agreed_to: self.agreed_to,
            toured: self.toured,
        };
        eframe::set_value(storage, SETTINGS, &settings);
        self.size.save(storage);
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    #[test]
    fn watched_server_is_only_kept_for_games_that_hide_theirs() {
        let profiles = profile::load(None).unwrap();
        let watching = |game: &str| Choice {
            game: game.into(),
            server: "192.0.2.7".into(),
            ..Choice::default()
        };
        assert_eq!(watching("poe2").resumed(&profiles).server, "");
        assert_eq!(watching("poe2").resumed(&profiles).game, "poe2");
        assert_eq!(watching("cs2").resumed(&profiles).server, "192.0.2.7");
        assert!(watching("removed-game").resumed(&profiles) == Choice::default());
        let unlisted = Choice {
            process: "x.exe".into(),
            ..watching("")
        };
        assert_eq!(unlisted.resumed(&profiles).server, "192.0.2.7");
    }

    #[test]
    fn a_running_chat_does_not_keep_netlane_from_the_game() {
        let profiles = profile::load(None).unwrap();
        let programs = Programs {
            open: Vec::new(),
            all: ["steamwebhelper.exe", "PathOfExileSteam.exe", "x.exe"]
                .map(String::from)
                .into(),
        };
        let program = |process: &str| Choice {
            process: process.into(),
            ..Choice::default()
        };
        let unlisted = |process| Choice {
            game: String::new(),
            ..program(process)
        };
        assert!(!unlisted("SteamWebHelper.exe").is_open_game(&profiles, &programs));
        assert!(unlisted("x.exe").is_open_game(&profiles, &programs));
        assert!(!unlisted("closed.exe").is_open_game(&profiles, &programs));
        let listed = |game: &str| Choice {
            game: game.into(),
            ..Choice::default()
        };
        assert!(listed("poe2").is_open_game(&profiles, &programs));
        assert!(!listed("cs2").is_open_game(&profiles, &programs));
    }
}
