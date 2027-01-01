//! A text about netlane and this PC, for someone who helps the player. Nothing is sent.

use std::{
    collections::VecDeque,
    fmt::Write as _,
    net::Ipv4Addr,
    sync::{Mutex, PoisonError},
};

use chrono::{DateTime, Local};

use crate::{
    analysis::{Analyzer, Segment, ms, times},
    crash,
    gpu::Reading,
    path::NetPath,
    profile::Profile,
    session, sys,
    target::Target,
    tune::{self, Area},
};

const KEEP_PROBLEMS: usize = 20;
const LAST_GAMES: usize = 5;

static PROBLEMS: Mutex<VecDeque<(DateTime<Local>, String)>> = Mutex::new(VecDeque::new());

/// Remembers what went wrong until netlane is closed.
pub fn remember(problem: impl ToString) {
    let text = problem.to_string();
    let mut problems = PROBLEMS.lock().unwrap_or_else(PoisonError::into_inner);
    // The same one can come back every second. When it began says more than when it was last.
    if problems.iter().any(|(_, known)| *known == text) {
        return;
    }
    if problems.len() == KEEP_PROBLEMS {
        problems.pop_front();
    }
    problems.push_back((Local::now(), text));
}

pub struct Connection<'a> {
    pub target: &'a Target,
    pub path: &'a NetPath,
    pub analyzer: &'a Analyzer,
    /// How often it lagged since netlane was opened, by the place that caused it.
    pub lagged: [usize; 3],
}

/// What only the running program knows. The rest is read from this PC.
#[derive(Default)]
pub struct Facts<'a> {
    pub game: Option<&'a Profile>,
    pub connection: Option<Connection<'a>>,
    /// `None` if the card was not read in time.
    pub card: Option<std::result::Result<Option<Reading>, String>>,
    pub settings: Vec<(&'static str, String)>,
}

pub fn text(facts: &Facts<'_>) -> String {
    let mut lines = vec![
        format!("netlane {}", env!("CARGO_PKG_VERSION")),
        format!("System: {}", sys::os_name()),
    ];
    if let Some(game) = facts.game {
        let open = match sys::find_processes(&game.processes) {
            Ok(found) if found.is_empty() => "not open".into(),
            Ok(_) => "open".into(),
            Err(error) => error.to_string(),
        };
        let programs = game.processes.join(", ");
        lines.push(format!("Game: {} ({programs}), {open}", game.name));
    }
    if let Some(connection) = &facts.connection {
        lines.push(String::new());
        lines.extend(connection_lines(connection));
    }
    lines.push(String::new());
    lines.extend(card_lines(facts.card.as_ref()));
    lines.push(String::new());
    lines.extend(change_lines());
    for (name, value) in &facts.settings {
        lines.push(format!("{name}: {value}"));
    }
    lines.push(String::new());
    lines.extend(game_lines());
    lines.push(String::new());
    lines.extend(problem_lines());
    let crash = crash::last().unwrap_or_else(|| "none".into());
    lines.push(format!("Last crash: {crash}"));
    without_private_details(&lines.join("\n"), home().as_deref())
}

fn connection_lines(connection: &Connection<'_>) -> Vec<String> {
    let Connection {
        target,
        path,
        analyzer,
        lagged,
    } = connection;
    // The name of the target can hold an address that the player typed in.
    let measured = if target.is_game_server() {
        "game server"
    } else if target.waits_for_game() {
        "internet, the game is not open"
    } else {
        "internet, the game shows no server"
    };
    let answers = if path.reached {
        "yes"
    } else {
        "no, so the last stop before it is measured"
    };
    let vpn = path.vpn.as_deref().unwrap_or("none");
    let mut lines = vec![
        format!("Measured: {measured}"),
        format!("It answers: {answers}"),
        format!("VPN: {vpn}"),
    ];
    for segment in Segment::ALL {
        let mut line = format!("{}: ", segment.label());
        match analyzer.summary(segment) {
            Some(s) => {
                // Writing to a String cannot fail.
                let _ = write!(
                    line,
                    "{} typical, {} slowest 5%, {:.1}% lost",
                    ms(s.median),
                    ms(s.p95),
                    s.loss_pct
                );
            }
            None => line.push_str("no answer"),
        }
        let _ = write!(line, ", lagged {}", times(lagged[segment as usize]));
        lines.push(line);
    }
    lines
}

fn card_lines(card: Option<&std::result::Result<Option<Reading>, String>>) -> Vec<String> {
    let reading = match card {
        None => return vec!["Graphics card: not read in time".into()],
        Some(Err(error)) => return vec![format!("Graphics card: {error}")],
        Some(Ok(None)) => return vec!["Graphics card: none found".into()],
        Some(Ok(Some(reading))) => reading,
    };
    let known = |value: Option<f64>, unit: &str| {
        value.map_or_else(|| "unknown".into(), |v| format!("{v:.0}{unit}"))
    };
    let limit = reading.limit.map_or_else(
        || "cannot be changed".into(),
        |l| format!("{}%, lowest {}%, step {}", l.percent, l.lowest, l.step),
    );
    vec![
        format!("Graphics card: {}", reading.name),
        format!(
            "Temperature: {}, hottest point {}",
            known(reading.temperature, " °C"),
            known(reading.hotspot, " °C")
        ),
        format!(
            "Power: {}",
            match reading.power_percent {
                Some(percent) if reading.watts.is_none() => format!("{percent:.0}% of the maximum"),
                _ => known(reading.watts, " W"),
            }
        ),
        format!("Power limit: {limit}"),
    ]
}

fn change_lines() -> Vec<String> {
    let mut lines = Vec::new();
    for area in Area::ALL {
        match tune::applied(area) {
            Ok(changes) => lines.extend(
                changes
                    .iter()
                    .map(|change| format!("Changed: {}", change.technical())),
            ),
            Err(error) => lines.push(format!("Changed: {error}")),
        }
    }
    if lines.is_empty() {
        lines.push("Changed: nothing".into());
    }
    lines
}

fn game_lines() -> Vec<String> {
    let sessions = match session::load() {
        Ok(sessions) => sessions,
        Err(error) => return vec![format!("Last games: {error}")],
    };
    if sessions.is_empty() {
        return vec!["Last games: none".into()];
    }
    let mut lines = vec!["Last games:".into()];
    lines.extend(sessions.iter().take(LAST_GAMES).map(|session| {
        let ping = session.ping_in_words().unwrap_or_default();
        format!(
            "- {}, {}. {ping} {}",
            session.game,
            session.length(),
            session.lag_in_words()
        )
    }));
    lines
}

fn problem_lines() -> Vec<String> {
    let problems = PROBLEMS.lock().unwrap_or_else(PoisonError::into_inner);
    if problems.is_empty() {
        return vec!["Problems since the start: none".into()];
    }
    let mut lines = vec!["Problems since the start:".into()];
    lines.extend(
        problems
            .iter()
            .map(|(at, text)| format!("- {} {text}", at.format("%H:%M:%S"))),
    );
    lines
}

fn home() -> Option<String> {
    let name = if cfg!(windows) { "USERPROFILE" } else { "HOME" };
    std::env::var(name).ok().filter(|home| home.len() > 3)
}

/// Leaves out network addresses, and the user name that is part of many paths.
fn without_private_details(text: &str, home: Option<&str>) -> String {
    let mut text = text.to_owned();
    if let Some(home) = home {
        text = text.replace(home, "(your folder)");
    }
    // Error messages can also name the folder of the administrator account.
    for users in [r":\Users\", "/home/"] {
        text = without_next_name(&text, users);
    }
    without_addresses(&text)
}

fn without_next_name(text: &str, before: &str) -> String {
    let mut parts = text.split(before);
    let mut result = parts.next().unwrap_or_default().to_owned();
    for part in parts {
        let end = part
            .find(['\\', '/', '\'', '"', ':', '\n'])
            .unwrap_or(part.len());
        result.push_str(before);
        result.push_str("(name)");
        result.push_str(&part[end..]);
    }
    result
}

fn without_addresses(text: &str) -> String {
    let is_part = |c: char| c.is_ascii_digit() || c == '.';
    let mut result = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(start) = rest.find(is_part) {
        let (before, from) = rest.split_at(start);
        result.push_str(before);
        let end = from.find(|c| !is_part(c)).unwrap_or(from.len());
        let (word, after) = from.split_at(end);
        // A sentence can end right after the address.
        let digits = word.trim_end_matches('.');
        match digits.parse::<Ipv4Addr>() {
            Ok(address) => {
                let at_home =
                    address.is_private() || address.is_loopback() || address.is_link_local();
                result.push_str(if at_home {
                    "(home address)"
                } else {
                    "(internet address)"
                });
                result.push_str(&word[digits.len()..]);
            }
            Err(_) => result.push_str(word),
        }
        rest = after;
    }
    result.push_str(rest);
    result
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn addresses_are_left_out() {
        assert_eq!(
            without_addresses(
                "to 192.168.1.1. Then 203.0.113.9:6112, driver 32.0.31041.1004, 1.5%"
            ),
            "to (home address). Then (internet address):6112, driver 32.0.31041.1004, 1.5%"
        );
        assert_eq!(without_addresses("...12 ms"), "...12 ms");
    }

    #[test]
    fn the_user_name_is_left_out() {
        let hide = |text: &str| without_private_details(text, Some(r"D:\Me Myself"));
        assert_eq!(
            hide(r"read D:\Me Myself\a.toml: denied"),
            r"read (your folder)\a.toml: denied"
        );
        assert_eq!(
            hide(r"write C:\Users\Jö Doe\AppData\x: denied"),
            r"write C:\Users\(name)\AppData\x: denied"
        );
        assert_eq!(hide("open /home/jo"), "open /home/(name)");
    }

    #[test]
    fn a_problem_is_listed_once() {
        remember("the test problem at 10.0.0.7");
        remember("the test problem at 10.0.0.7");
        let text = text(&Facts::default());
        assert_eq!(
            text.matches("the test problem at (home address)").count(),
            1
        );
        assert!(text.starts_with("netlane "), "{text}");
    }
}
