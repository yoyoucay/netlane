//! A page about the connection that players can print or send to their internet provider.

use std::{collections::BTreeMap, fmt::Write as _, fs, path::PathBuf};

use chrono::{DateTime, Local, TimeDelta};

use crate::{
    analysis::{Segment, ms, times},
    daytime::{Day, Played},
    error::{Error, Result},
    i18n::{Language, tr},
    session::{self, Session},
    sys,
};

/// As many days as the chart of the history.
const DAYS: i64 = 30;
const ROWS: usize = 60;

/// Saves the page in the folder for documents and returns its path.
pub fn save(sessions: &[Session], now: DateTime<Local>) -> Result<PathBuf> {
    let page = page(sessions, now).ok_or(Error::NothingToReport)?;
    let folder = sys::documents_dir().ok_or(Error::NoConfigDir)?;
    fs::create_dir_all(&folder).map_err(Error::file("create", &folder))?;
    let path = folder.join(format!("netlane-report-{}.html", now.format("%Y-%m-%d")));
    sys::write_atomic(&path, &page)?;
    Ok(path)
}

/// Names no game, no address and no person. `None` if there was no play in the last days.
pub fn page(sessions: &[Session], now: DateTime<Local>) -> Option<String> {
    let since = now - TimeDelta::days(DAYS);
    let recent: Vec<(&Session, DateTime<Local>)> = sessions
        .iter()
        .filter_map(|session| Some((session, session.start()?)))
        .filter(|(_, start)| *start >= since && *start <= now)
        .collect();
    let mut all = Played::default();
    for (session, _) in &recent {
        all += session.played();
    }
    if all.seconds == 0 {
        return None;
    }
    let day = Day::of(sessions, now);
    let language = match Language::current() {
        Language::English => "en",
        Language::Indonesian => "id",
    };
    let mut html = String::new();
    // Writing to a String cannot fail.
    let _ = write!(
        html,
        "<!DOCTYPE html>\n<html lang=\"{language}\">\n<meta charset=\"utf-8\">\n<meta name=\"viewport\" content=\"width=device-width\">\n<title>{title}</title>\n<style>{STYLE}</style>\n<h1>{title}</h1>\n<p>{period}</p>\n",
        title = tr("Internet connection report"),
        period = tr!(
            "{from} to {to}",
            from = since.format("%Y-%m-%d"),
            to = now.format("%Y-%m-%d")
        ),
    );
    let _ = write!(
        html,
        "<table class=\"form\"><tr><th>{}<td><tr><th>{}<td></table>\n<h2>{}</h2>\n<ul>\n",
        tr("Name"),
        tr("Customer number"),
        tr("Summary")
    );
    for line in summary(&all, &day) {
        let _ = writeln!(html, "<li>{line}");
    }
    html.push_str("</ul>\n");
    write_hours(&mut html, &day);
    write_days(&mut html, &recent);
    let _ = write!(
        html,
        "<h2>{}</h2>\n<p>{}</p>\n<p>{}</p>\n</html>\n",
        tr("How this was measured"),
        tr(
            "While a game was open, Netlane sent a small packet twice a second to three points: the router, the first point of the internet provider, and the game server or a server on the internet. A delay that begins at one of these points, and not before it, is counted there. Delays within 10 seconds count as one."
        ),
        tr!(
            "Made with Netlane {version}, a free program: {address}",
            version = env!("CARGO_PKG_VERSION"),
            address = crate::about::HOME
        ),
    );
    Some(html)
}

fn summary(all: &Played, day: &Day) -> Vec<String> {
    let place = |segment: Segment| times(all.lags[segment as usize]);
    let mut lines = vec![
        tr!(
            "Measured for {length}.",
            length = session::length(i64::from(all.seconds))
        ),
        tr!(
            "Lag between the router and the internet provider: {times}.",
            times = place(Segment::Isp)
        ),
        tr!(
            "Lag behind the internet provider, up to the server: {times}.",
            times = place(Segment::Remote)
        ),
        tr!(
            "Lag in the home network: {times}.",
            times = place(Segment::Lan)
        ),
    ];
    if let Some(stretch) = day.worst() {
        lines.push(tr!("Most lag: {time}.", time = stretch.in_words()));
    }
    lines
}

fn write_hours(html: &mut String, day: &Day) {
    if !day.is_known() {
        return;
    }
    let most = day
        .hours
        .iter()
        .filter(|hour| hour.is_known())
        .map(Played::per_hour)
        .fold(1.0, f64::max);
    let _ = write!(
        html,
        "<h2>{}</h2>\n<table>\n<tr><th>{}<th>{}<th>\n",
        tr("Lag by time of day"),
        tr("Time"),
        tr("Lag per hour")
    );
    for (hour, played) in day.hours.iter().enumerate() {
        if played.is_known() {
            let rate = played.per_hour();
            let _ = writeln!(
                html,
                "<tr><td>{hour:02}:00<td>{rate:.1}<td class=\"wide\"><div style=\"width:{:.0}%\"></div>",
                rate / most * 100.0
            );
        }
    }
    html.push_str("</table>\n");
}

fn write_days(html: &mut String, recent: &[(&Session, DateTime<Local>)]) {
    let _ = write!(
        html,
        "<h2>{}</h2>\n<table>\n<tr>",
        tr("Single measurements")
    );
    for title in [
        tr("Date"),
        tr("Length"),
        tr("Ping"),
        tr("Lost"),
        tr("Lag at the provider"),
        tr("Lag behind it"),
        tr("Lag at home"),
    ] {
        let _ = write!(html, "<th>{title}");
    }
    html.push('\n');
    // The newest come first in the history, and a page for reading starts with the oldest.
    let shown: BTreeMap<i64, &Session> = recent
        .iter()
        .take(ROWS)
        .map(|(session, start)| (start.timestamp(), *session))
        .collect();
    for session in shown.values() {
        let Some(start) = session.start() else {
            continue;
        };
        let _ = writeln!(
            html,
            "<tr><td>{}<td>{}<td>{}<td>{:.1}%<td>{}<td>{}<td>{}",
            start.format("%Y-%m-%d %H:%M"),
            session.length(),
            session.ping.map_or_else(|| "-".into(), ms),
            session.lost_percent,
            session.lags[Segment::Isp as usize],
            session.lags[Segment::Remote as usize],
            session.lags[Segment::Lan as usize],
        );
    }
    html.push_str("</table>\n");
}

const STYLE: &str = "body{font:15px/1.5 system-ui,sans-serif;max-width:800px;margin:40px auto;padding:0 20px;color:#14212a}h1{font-size:26px;margin:0}h2{font-size:18px;margin:28px 0 8px}table{border-collapse:collapse;width:100%}th,td{text-align:left;padding:4px 10px 4px 0;border-bottom:1px solid #d5dde2;font-variant-numeric:tabular-nums}.form{width:60%}.form th{width:40%;font-weight:400}.wide{width:60%}.wide div{background:#2b7a9b;height:10px;min-width:2px;print-color-adjust:exact;-webkit-print-color-adjust:exact}tr{break-inside:avoid}";

#[cfg(test)]
mod tests {
    use super::*;

    fn sessions(now: DateTime<Local>) -> Vec<Session> {
        let line = |days: i64, isp: usize| {
            format!(
                r#"{{"game":"Secret <Game>","start":{},"seconds":7200,"ping":23.0,"to_server":true,"lost_percent":0.4,"lags":[1,{isp},2],"hottest":null}}"#,
                now.timestamp() - days * 86_400 - 60
            )
        };
        [line(1, 7), line(2, 5), line(45, 900)]
            .iter()
            .filter_map(|text| serde_json::from_str(text).ok())
            .collect()
    }

    #[test]
    fn the_page_has_the_last_days_and_no_game() {
        let now = Local::now();
        let page = page(&sessions(now), now).unwrap_or_default();
        for part in ["Measured for 4 h.", "provider: 12 times", "<td>7<td>2<td>1"] {
            assert!(page.contains(part), "{part} is missing in {page}");
        }
        assert!(!page.contains("Secret") && !page.contains("900"));
        // The older one comes first.
        assert!(page.find("<td>5<td>2<td>1") < page.find("<td>7<td>2<td>1"));
    }

    #[test]
    fn without_play_there_is_no_page() {
        let now = Local::now();
        assert_eq!(page(&[], now), None);
        assert_eq!(page(&sessions(now + TimeDelta::days(60)), now), None);
    }
}
