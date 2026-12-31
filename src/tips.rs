//! What the player can do for a lower ping, judged from what netlane has seen so far.

use crate::{
    analysis::{Segment, ms, times},
    report::Connection,
};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Step {
    FindServer,
    Test,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Tip {
    pub text: String,
    /// Nothing to do here.
    pub fine: bool,
    /// The page that helps, if there is one.
    pub step: Option<Step>,
}

impl Tip {
    fn fine(text: impl Into<String>) -> Self {
        Self {
            text: text.into(),
            fine: true,
            step: None,
        }
    }

    fn todo(text: impl Into<String>, step: Option<Step>) -> Self {
        Self {
            text: text.into(),
            fine: false,
            step,
        }
    }
}

pub struct Known<'a> {
    pub connection: Option<Connection<'a>>,
    /// Whether netlane has a list of servers for the game.
    pub has_servers: bool,
    /// Name and ping of the nearest server, once the player has searched.
    pub nearest: Option<(&'a str, f64)>,
    /// Programs that are open and can upload while the player plays.
    pub uploaders: Vec<&'static str>,
}

pub fn tips(known: &Known<'_>) -> Vec<Tip> {
    let mut tips = Vec::new();
    if let Some(connection) = &known.connection {
        tips.extend(home(connection));
        tips.push(vpn(connection));
    }
    if known.has_servers {
        tips.push(server(known));
    }
    tips.push(uploads(&known.uploaders));
    // What needs attention comes first.
    tips.sort_by_key(|tip| tip.fine);
    tips
}

fn home(connection: &Connection<'_>) -> Option<Tip> {
    const CABLE: &str = "Use a network cable, or move closer to your router.";
    /// A cable needs less than one, good Wi-Fi two or three.
    const SLOW_MS: f64 = 6.0;
    let lagged = connection.lagged[Segment::Lan as usize];
    if lagged > 0 {
        let text = format!("Your home network lagged {}. {CABLE}", times(lagged));
        return Some(Tip::todo(text, None));
    }
    let typical = connection.analyzer.summary(Segment::Lan)?.median;
    Some(if typical >= SLOW_MS {
        let text = format!(
            "Your home network adds {} to your ping. {CABLE}",
            ms(typical)
        );
        Tip::todo(text, None)
    } else {
        Tip::fine(format!("Your home network is fast: {}", ms(typical)))
    })
}

fn vpn(connection: &Connection<'_>) -> Tip {
    match &connection.path.vpn {
        None => Tip::fine("No VPN is in the way"),
        Some(vpn) => Tip::todo(
            format!("{vpn} is on. Test once with it and once without it, and keep what is better."),
            Some(Step::Test),
        ),
    }
}

fn server(known: &Known<'_>) -> Tip {
    const NOTICEABLE_MS: f64 = 15.0;
    let Some((name, nearest)) = known.nearest else {
        let text = "Find the server that is nearest to you, and pick it in the game.";
        return Tip::todo(text, Some(Step::FindServer));
    };
    let playing = known
        .connection
        .as_ref()
        .filter(|c| c.target.is_game_server())
        .and_then(|c| c.analyzer.summary(Segment::Remote))
        .map(|s| s.median);
    match playing {
        Some(ping) if ping >= nearest + NOTICEABLE_MS => Tip::todo(
            format!(
                "Your server needs {}. {name} needs only {}. Change the server in the game.",
                ms(ping),
                ms(nearest)
            ),
            Some(Step::FindServer),
        ),
        Some(ping) => Tip::fine(format!("You play on a near server: {}", ms(ping))),
        None => Tip::fine(format!(
            "The nearest server is {name}, {}. Pick it in the game.",
            ms(nearest)
        )),
    }
}

fn uploads(uploaders: &[&str]) -> Tip {
    if uploaders.is_empty() {
        return Tip::fine("No program that is known to upload is open");
    }
    let names: Vec<&str> = uploaders
        .iter()
        .map(|exe| exe.trim_end_matches(".exe"))
        .collect();
    Tip::todo(
        format!(
            "{} can upload while you play. Pause it, or slow it down below.",
            names.join(", ")
        ),
        None,
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    fn known(nearest: Option<(&'static str, f64)>, uploaders: Vec<&'static str>) -> Known<'static> {
        Known {
            connection: None,
            has_servers: true,
            nearest,
            uploaders,
        }
    }

    #[test]
    fn what_needs_attention_comes_first() {
        let tips = tips(&known(
            Some(("Singapore", 4.0)),
            vec!["steam.exe", "OneDrive.exe"],
        ));
        assert_eq!(tips.len(), 2);
        assert!(!tips[0].fine && tips[0].text.starts_with("steam, OneDrive"));
        assert!(tips[1].fine && tips[1].text.contains("Singapore"));
    }

    #[test]
    fn asks_to_search_before_it_judges_the_server() {
        let tips = tips(&known(None, Vec::new()));
        assert_eq!(tips[0].step, Some(Step::FindServer));
        assert!(tips[1].fine);
    }
}
