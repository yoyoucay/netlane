//! What the player can do for a lower ping, judged from what netlane has seen so far.

use crate::{
    analysis::{Segment, ms, times},
    apps::program_name,
    habits::in_words,
    i18n::tr,
    report::Connection,
};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Step {
    FindServer,
    Test,
    /// The page with the programs.
    Programs,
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
    pub(crate) fn fine(text: impl Into<String>) -> Self {
        Self {
            text: text.into(),
            fine: true,
            step: None,
        }
    }

    pub(crate) fn todo(text: impl Into<String>, step: Option<Step>) -> Self {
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
    /// A cable needs less than one, good Wi-Fi two or three.
    const SLOW_MS: f64 = 6.0;
    let cable = tr("Use a network cable, or move closer to your router.");
    let lagged = connection.lagged[Segment::Lan as usize];
    if lagged > 0 {
        let text = tr!(
            "Lag from your home network: {times}. {cable}",
            times = times(lagged),
            cable = cable
        );
        return Some(Tip::todo(text, None));
    }
    let typical = connection.analyzer.summary(Segment::Lan)?.median;
    Some(if typical >= SLOW_MS {
        let text = tr!(
            "Your home network adds {ping} to your ping. {cable}",
            ping = ms(typical),
            cable = cable
        );
        Tip::todo(text, None)
    } else {
        Tip::fine(tr!("Your home network is fast: {ping}", ping = ms(typical)))
    })
}

pub(crate) fn vpn(connection: &Connection<'_>) -> Tip {
    match &connection.path.vpn {
        None => Tip::fine(tr("No VPN is on")),
        Some(vpn) => Tip::todo(
            tr!(
                "{vpn} is on. Run the test once with it on and once with it off, and use the better option.",
                vpn = vpn
            ),
            Some(Step::Test),
        ),
    }
}

fn server(known: &Known<'_>) -> Tip {
    const NOTICEABLE_MS: f64 = 15.0;
    let Some((name, nearest)) = known.nearest else {
        let text = tr("Find the server nearest to you, and choose it in the game.");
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
            tr!(
                "Your server answers in {ping}, and {name} in {nearest}. Change the server in the game.",
                ping = ms(ping),
                name = name,
                nearest = ms(nearest)
            ),
            Some(Step::FindServer),
        ),
        Some(ping) => Tip::fine(tr!(
            "You're playing on a nearby server: {ping}",
            ping = ms(ping)
        )),
        None => Tip::fine(tr!(
            "The nearest server is {name}, {ping}. Choose it in the game.",
            name = name,
            ping = ms(nearest)
        )),
    }
}

fn uploads(uploaders: &[&str]) -> Tip {
    if uploaders.is_empty() {
        return Tip::fine(tr("No uploading programs found"));
    }
    let names: Vec<&str> = uploaders.iter().map(|exe| program_name(exe)).collect();
    Tip::todo(
        tr!(
            "{programs} may upload while you play. Pause the uploads, or limit them below.",
            programs = in_words(&names)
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
        assert!(!tips[0].fine && tips[0].text.starts_with("Steam and Microsoft OneDrive"));
        assert!(tips[1].fine && tips[1].text.contains("Singapore"));
    }

    #[test]
    fn asks_to_search_before_it_judges_the_server() {
        let tips = tips(&known(None, Vec::new()));
        assert_eq!(tips[0].step, Some(Step::FindServer));
        assert!(tips[1].fine);
    }
}
