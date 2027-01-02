mod live;
mod tui;

use std::{io, path::PathBuf, process::ExitCode, sync::atomic::AtomicBool, thread, time::Duration};

use clap::{Args, Parser, Subcommand};

use chrono::Local;

use crate::{
    analysis::ms,
    apps,
    daytime::Day,
    diagnose,
    error::{Error, Result},
    frames::Frames,
    gpu, monitor, netmode,
    profile::{self, Profile},
    ready, report, servers, session, sys,
    target::Target,
    tune::{self, Area},
};

const DEFAULT_GAME: &str = "poe2";

/// Finds where game lag comes from and applies reversible network tuning.
/// Without a command it opens the live monitor.
#[derive(Parser)]
#[command(
    version,
    about,
    after_help = "Free and open source, without any guarantee. You use it at your own risk.\n\
                  Terms of use: https://github.com/yoyoucay/netlane/blob/master/TERMS.txt"
)]
struct Cli {
    #[command(flatten)]
    game: GameArgs,
    #[command(subcommand)]
    command: Option<Action>,
}

#[derive(Args)]
struct GameArgs {
    /// Game id from `netlane games`. Without it, the known game that is running
    #[arg(long, global = true)]
    game: Option<String>,
    /// Any other game, by executable name, e.g. Fallout76.exe. Repeatable
    #[arg(long, global = true, conflicts_with = "game")]
    process: Vec<String>,
    /// TOML file with extra game profiles
    #[arg(long, global = true, env = "NETLANE_PROFILES")]
    profiles: Option<PathBuf>,
}

#[derive(Subcommand)]
enum Action {
    /// Trace, sample and explain where the lag is
    Diagnose {
        /// Host or IPv4 to test instead of the detected game server
        #[arg(long)]
        target: Option<String>,
        /// Sampling time
        #[arg(long, default_value_t = 30, value_parser = clap::value_parser!(u64).range(5..=3600))]
        seconds: u64,
        /// Also measure lag while the line is saturated. Uses a lot of data
        #[arg(long)]
        load: bool,
        /// Speed test server with /__down and /__up endpoints
        #[arg(long, default_value = diagnose::DEFAULT_LOAD_URL)]
        load_url: String,
    },
    /// Watch latency live while playing
    Monitor(MonitorArgs),
    /// Look at this PC and its connection before you play, and say what to put right
    Check,
    /// Show planned OS tuning; --apply activates it
    Tune {
        /// Windows: limit upload of an app in Mbit/s. Repeatable
        #[arg(long = "cap", value_name = "APP.exe=MBIT")]
        caps: Vec<tune::Cap>,
        /// Windows: acknowledge every TCP packet immediately. Only for TCP games
        #[arg(long)]
        fast_ack: bool,
        /// Linux: shape total upload to this rate with CAKE
        #[arg(long, value_name = "MBIT", value_parser = parse_uplink)]
        uplink: Option<f64>,
        /// Make the changes. Needs administrator/root
        #[arg(long)]
        apply: bool,
    },
    /// Show temperature and power of the graphics card, or lower its power limit
    Gpu {
        /// Percent below normal, e.g. -6. 0 is normal
        #[arg(long, value_name = "PERCENT", allow_negative_numbers = true)]
        limit: Option<i32>,
        /// Make the change. Needs administrator rights
        #[arg(long, requires = "limit")]
        apply: bool,
    },
    /// Show the FPS of the open game for a few seconds
    Fps {
        /// Let this Windows user see the FPS without administrator rights
        #[arg(long)]
        allow: bool,
        /// Another user, by security id
        #[arg(long, requires = "allow")]
        user: Option<String>,
        /// Make the change. Needs administrator rights
        #[arg(long, requires = "allow")]
        apply: bool,
        /// Count all events about pictures, to find out what a game uses
        #[arg(long, conflicts_with = "allow")]
        details: bool,
    },
    /// Show what the open programs take: processor, memory and graphics card
    Apps,
    /// Show how your last games went
    History,
    /// Print a text about netlane and this PC for someone who helps you. Sends nothing
    Report,
    /// Undo everything that `--apply` changed
    Restore {
        /// Undo only this part
        #[arg(long)]
        only: Option<Area>,
    },
    /// Show or set the game's own network mode in its config file
    Netmode {
        value: Option<String>,
        /// Config file, when it is not in the default location
        #[arg(long)]
        config: Option<PathBuf>,
    },
    /// Ping the game's listed server locations and show the nearest
    Servers,
    /// List known games and the programs open now
    Games,
    /// Add a game to your list, e.g. netlane add cs2.exe "Counter-Strike 2"
    Add {
        /// Executable name. `netlane games` shows it while the game is open
        process: String,
        /// Name to show. Default: the executable name
        name: Option<String>,
    },
    /// Remove a game you added
    Forget {
        /// Game id from `netlane games`
        id: String,
    },
}

#[derive(Args)]
struct MonitorArgs {
    /// Host or IPv4 to watch instead of the detected game server
    #[arg(long)]
    target: Option<String>,
    /// Milliseconds between samples
    #[arg(long, default_value_t = 500, value_parser = clap::value_parser!(u64).range(100..=10_000))]
    interval: u64,
    /// Stop after this many seconds
    #[arg(long)]
    seconds: Option<u64>,
    /// Write every sample to a new CSV file
    #[arg(long)]
    csv: Option<PathBuf>,
    /// Line output instead of the dashboard
    #[arg(long)]
    plain: bool,
}

impl Default for MonitorArgs {
    fn default() -> Self {
        Self {
            target: None,
            interval: 500,
            seconds: None,
            csv: None,
            plain: false,
        }
    }
}

fn show_fps(game: &Profile, details: bool) -> Result<()> {
    const SECONDS: u32 = 8;
    let programs: Vec<u32> = sys::find_processes(&game.processes)?
        .iter()
        .map(|process| process.pid)
        .collect();
    if programs.is_empty() {
        println!(
            "{} is not open. Start it first, or choose another with --game.",
            game.name
        );
        return Ok(());
    }
    let watch = if details {
        sys::FrameWatch::diagnose()?
    } else {
        sys::FrameWatch::start_beside()?
    };
    watch.follow(&programs);
    let mut frames = Frames::default();
    for _ in 0..SECONDS {
        thread::sleep(Duration::from_secs(1));
        watch
            .take()
            .into_iter()
            .for_each(|picture| frames.push(picture));
        match frames.per_second() {
            Some(fps) => println!("{fps:>6.1} FPS, {} stutters", frames.stutters()),
            None => println!("no picture yet"),
        }
    }
    for ((source, event), count) in watch.counts() {
        println!("{source:<8} event {event:>5}  {count}");
    }
    Ok(())
}

fn parse_uplink(text: &str) -> std::result::Result<f64, String> {
    match text.parse::<f64>() {
        Ok(mbit) if (0.1..=100_000.0).contains(&mbit) => Ok(mbit),
        _ => Err("must be a number between 0.1 and 100000".into()),
    }
}

impl GameArgs {
    fn profile(&self) -> Result<Profile> {
        if !self.process.is_empty() {
            return Profile::ad_hoc(&self.process.join(", "), self.process.clone());
        }
        let profiles = profile::load(self.profiles.as_deref())?;
        if let Some(id) = &self.game {
            return profile::select(profiles, id);
        }
        if let Some(&game) = profile::running(&profiles)?.first() {
            return Ok(game.clone());
        }
        let game = profile::select(profiles, DEFAULT_GAME)?;
        eprintln!(
            "No known game is running, so this uses {}. `netlane games` shows how to pick another.",
            game.name
        );
        Ok(game)
    }
}

pub fn main() -> ExitCode {
    sys::init();
    let cli = Cli::parse();
    let code = match run(cli) {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("error: {error}");
            // The window starts this program elevated and cannot read its output directly.
            sys::save_last_error(&error);
            ExitCode::from(error.exit_code())
        }
    };
    if sys::owns_console() {
        println!("\nPress Enter to close.");
        let _ = io::stdin().read_line(&mut String::new());
    }
    code
}

fn show_gpu(card: &gpu::Reading) {
    let show = |value: Option<f64>, unit: &str| {
        value.map_or_else(|| "not known".into(), |v| format!("{v:.0} {unit}"))
    };
    println!("{}", card.name);
    println!("  Hottest point  {}", show(card.hotspot, "C"));
    println!("  Chip           {}", show(card.temperature, "C"));
    match card.power_percent {
        Some(percent) => println!("  Power          {percent:.0}% of the maximum"),
        None => println!("  Power          {}", show(card.watts, "W")),
    }
    println!(
        "  Fan            {}",
        show(card.fan_rpm.map(f64::from), "rpm")
    );
    match card.limit {
        Some(limit) => println!(
            "  Power limit    {}% (this card allows {}% to 0%)",
            limit.percent, limit.lowest
        ),
        None => println!("  Power limit    cannot be changed on this card"),
    }
}

fn run(cli: Cli) -> Result<()> {
    match cli
        .command
        .unwrap_or(Action::Monitor(MonitorArgs::default()))
    {
        Action::Diagnose {
            target,
            seconds,
            load,
            load_url,
        } => {
            let target = match target {
                Some(host) => Target::manual(&host)?,
                None => Target::from_game(&cli.game.profile()?)?,
            };
            let options = diagnose::Options {
                idle: Duration::from_secs(seconds),
                load: load.then(|| diagnose::LoadOptions {
                    url: load_url,
                    duration: Duration::from_secs(8),
                }),
            };
            let report = diagnose::run(&target, &options, &AtomicBool::new(false), &|step| {
                eprintln!("{step}");
            })?;
            println!("{report}");
            if !load {
                println!(
                    "Add --load to also test lag while the line is busy (uses a lot of data)."
                );
            }
            Ok(())
        }
        Action::Monitor(args) => {
            let source = match args.target {
                Some(host) => monitor::Source::Fixed(Target::manual(&host)?),
                None => monitor::Source::Game(Box::new(cli.game.profile()?)),
            };
            let options = live::Options {
                interval: Duration::from_millis(args.interval),
                duration: args.seconds.map(Duration::from_secs),
                csv: args.csv,
                plain: args.plain,
            };
            live::run(source, &options)
        }
        Action::Tune {
            caps,
            fast_ack,
            uplink,
            apply,
        } => {
            let plan = tune::plan(
                &cli.game.profile()?,
                &tune::Options {
                    caps,
                    fast_ack,
                    uplink_mbit: uplink,
                },
            )?;
            println!("Planned changes");
            for change in &plan {
                println!("  - {}\n      {}", change.describe(), change.technical());
            }
            if !apply {
                println!("\nNothing changed yet. Repeat with --apply to use it.");
                return Ok(());
            }
            tune::apply(Area::Network, &plan)?;
            println!("\nApplied. Undo with `netlane restore`.");
            if tune::needs_restart(&plan) {
                println!("Restart Windows for the registry changes to take effect.");
            }
            Ok(())
        }
        Action::Gpu { limit, apply } => {
            let Some(percent) = limit else {
                show_gpu(&gpu::read()?.ok_or(Error::NoGpu)?);
                println!("\nPrograms that use the card");
                // The card itself was read, so this is no failure of the command.
                match apps::read(&[]) {
                    Ok(usage) => {
                        for app in &usage.apps {
                            if let Some(percent) = app.gpu.filter(|p| *p > 0.0) {
                                println!("  {percent:>3.0}%  {}", app.exe);
                            }
                        }
                    }
                    Err(error) => println!("  {error}"),
                }
                return Ok(());
            };
            let plan = tune::plan_gpu(percent)?;
            for change in &plan {
                println!("{}\n  {}", change.describe(), change.technical());
            }
            if !apply {
                println!("\nNothing changed yet. Repeat with --apply to use it.");
                return Ok(());
            }
            tune::apply(Area::Gpu, &plan)?;
            println!("\nApplied. Undo with `netlane restore --only gpu`.");
            Ok(())
        }
        Action::Fps {
            allow: true,
            user,
            apply,
            ..
        } => {
            let plan = tune::plan_frames(user)?;
            for change in &plan {
                println!("{}\n  {}", change.describe(), change.technical());
            }
            if !apply {
                println!("\nNothing changed yet. Repeat with --apply to use it.");
                return Ok(());
            }
            tune::apply(Area::Frames, &plan)?;
            println!(
                "\nApplied. Sign in to Windows again. Undo with `netlane restore --only frames`."
            );
            Ok(())
        }
        Action::Fps { details, .. } => show_fps(&cli.game.profile()?, details),
        Action::Check => {
            let card = gpu::read().ok().flatten();
            for tip in ready::check(&ready::Pc::read(), None, card.as_ref(), ready::today()) {
                println!("{}  {}", if tip.fine { "ok " } else { "fix" }, tip.text);
            }
            Ok(())
        }
        Action::Apps => {
            const SHOWN: usize = 25;
            let known = profile::load(cli.game.profiles.as_deref())?;
            let games: Vec<String> = known.into_iter().flat_map(|p| p.processes).collect();
            let usage = apps::read(&games)?;
            let memory = usage.memory;
            println!(
                "Processor {:.0}%, memory {} of {}\n{}\n",
                usage.cpu,
                apps::size(memory.used),
                apps::size(memory.total),
                usage.advice().0
            );
            println!("  CPU     MEMORY   GPU  PROGRAM");
            for app in usage.apps.iter().take(SHOWN) {
                let gpu = app.gpu.map_or_else(|| "-".into(), |g| format!("{g:.0}%"));
                let memory = apps::size(app.memory);
                println!("{:>4.0}% {memory:>10} {gpu:>5}  {}", app.cpu, app.exe);
            }
            Ok(())
        }
        Action::History => {
            let sessions = session::load()?;
            if sessions.is_empty() {
                println!("Nothing here yet. The window records your games while it is running.");
            }
            let day = Day::of(&sessions, Local::now());
            if day.is_known() {
                println!("{}\n", day.in_words().0);
            }
            for session in sessions {
                let when = session
                    .start()
                    .map_or_else(String::new, |s| s.format("%Y-%m-%d %H:%M").to_string());
                let ping = session.ping_in_words().unwrap_or_default();
                println!(
                    "{when}  {}, {}. {ping} {}",
                    session.game,
                    session.length(),
                    session.lag_in_words()
                );
            }
            Ok(())
        }
        Action::Report => {
            let game = cli.game.profile()?;
            let facts = report::Facts {
                game: Some(&game),
                card: Some(gpu::read().map_err(|e| e.to_string())),
                ..report::Facts::default()
            };
            println!("{}", report::text(&facts));
            Ok(())
        }
        Action::Restore { only } => {
            let mut reverted = Vec::new();
            for area in Area::ALL {
                if only.is_none_or(|only| only == area) {
                    reverted.extend(tune::restore(area)?);
                }
            }
            if reverted.is_empty() {
                println!("Nothing to restore.");
            }
            for change in &reverted {
                println!("  - undone: {}", change.describe());
            }
            Ok(())
        }
        Action::Netmode { value, config } => {
            let profile = cli.game.profile()?;
            let current = netmode::read(&profile, config)?;
            let Some(value) = value else {
                println!(
                    "{} = {}  ({})",
                    current.key,
                    current.value,
                    current.path.display()
                );
                return Ok(());
            };
            match netmode::write(&profile, &current, &value)? {
                Some(backup) => println!(
                    "{}: {} -> {value}\nOriginal kept at {}",
                    current.key,
                    current.value,
                    backup.display()
                ),
                None => println!("{} is already {value}", current.key),
            }
            Ok(())
        }
        Action::Servers => {
            let profile = cli.game.profile()?;
            let locations = servers::nearest(&profile)?;
            println!("{} servers, nearest first", profile.name);
            for location in locations {
                let time = location.ms.map_or_else(|| "no answer".into(), ms);
                println!("  {:<34} {time:<10} {}", location.name, location.address);
            }
            if let Some(setting) = &profile.server_setting {
                println!("\n{setting}");
            }
            Ok(())
        }
        Action::Games => {
            let games = profile::load(cli.game.profiles.as_deref())?;
            let running = profile::running(&games)?;
            println!("Known games (use with --game ID)");
            for game in &games {
                let mark = if running.iter().any(|r| r.id == game.id) {
                    "  running"
                } else {
                    ""
                };
                println!(
                    "  {:<18} {}  [{}]{mark}",
                    game.id,
                    game.name,
                    game.processes.join(", ")
                );
            }
            println!("\nOpen now (add one with: netlane add PROGRAM \"NAME\")");
            for program in sys::open_programs()? {
                let mark = if program.is_game { "  game" } else { "" };
                println!("  {:<34} {}{mark}", program.exe, program.name);
            }
            Ok(())
        }
        Action::Add { process, name } => {
            let game = profile::save(name.as_deref().unwrap_or_default(), &process)?;
            println!(
                "Added {}. Use it with: netlane --game {}",
                game.name, game.id
            );
            Ok(())
        }
        Action::Forget { id } => {
            println!("Removed {}.", profile::forget(&id)?.name);
            Ok(())
        }
    }
}
