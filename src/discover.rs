use std::{
    fs::File,
    io::{self, Read, Seek, SeekFrom},
    net::{Ipv4Addr, SocketAddrV4, ToSocketAddrs},
    path::Path,
};

use crate::{
    error::{Error, Result},
    profile::Profile,
    sys::{self, Process},
};

const LOG_TAIL_BYTES: u64 = 2 * 1024 * 1024;
const WEB_PORTS: [u16; 4] = [80, 443, 8080, 8443];

#[derive(Debug, Clone, PartialEq)]
pub enum Session {
    NotRunning,
    /// Running, but no server is visible: still in menus, or the game uses UDP.
    NoServer,
    Server(SocketAddrV4),
}

pub fn find_session(profile: &Profile) -> Result<Session> {
    let processes = sys::find_processes(&profile.processes)?;
    if processes.is_empty() {
        return Ok(Session::NotRunning);
    }
    let pids: Vec<u32> = processes.iter().map(|p| p.pid).collect();
    let live = sys::tcp_endpoints(&pids)?;
    Ok(choose(&live, last_logged_server(profile, &processes))
        .map_or(Session::NoServer, Session::Server))
}

/// The log names the exact game server, but can be stale. A live connection confirms it.
fn choose(live: &[SocketAddrV4], logged: Option<SocketAddrV4>) -> Option<SocketAddrV4> {
    let is_game = |e: &&SocketAddrV4| !e.ip().is_loopback() && !WEB_PORTS.contains(&e.port());
    logged
        .filter(|server| live.contains(server))
        .or_else(|| live.iter().find(is_game).copied())
        .or(logged)
}

fn last_logged_server(profile: &Profile, processes: &[Process]) -> Option<SocketAddrV4> {
    let (file, marker) = profile.log_file.as_ref().zip(profile.log_marker.as_ref())?;
    processes
        .iter()
        .flat_map(|p| &p.dirs)
        .find_map(|dir| read_tail(&dir.join(file)).ok())
        .and_then(|text| parse_last_server(&text, marker))
}

fn read_tail(path: &Path) -> io::Result<String> {
    let mut file = File::open(path)?;
    let start = file.metadata()?.len().saturating_sub(LOG_TAIL_BYTES);
    file.seek(SeekFrom::Start(start))?;
    let mut bytes = Vec::new();
    file.take(LOG_TAIL_BYTES).read_to_end(&mut bytes)?;
    Ok(String::from_utf8_lossy(&bytes).into_owned())
}

fn parse_last_server(text: &str, marker: &str) -> Option<SocketAddrV4> {
    text.rmatch_indices(marker).find_map(|(at, _)| {
        let rest = &text[at + marker.len()..];
        let end = rest
            .find(|c: char| !(c.is_ascii_digit() || c == '.' || c == ':'))
            .unwrap_or(rest.len());
        rest[..end].trim_end_matches('.').parse().ok()
    })
}

pub fn resolve(host: &str) -> Result<Ipv4Addr> {
    let fail = |reason: String| Error::Resolve {
        host: host.into(),
        reason,
    };
    (host, 0u16)
        .to_socket_addrs()
        .map_err(|e| fail(e.to_string()))?
        .find_map(|address| match address.ip() {
            std::net::IpAddr::V4(ip) => Some(ip),
            std::net::IpAddr::V6(_) => None,
        })
        .ok_or_else(|| fail("no IPv4 record".into()))
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    const MARKER: &str = "Connecting to instance server at ";

    fn at(text: &str) -> SocketAddrV4 {
        text.parse().unwrap()
    }

    #[test]
    fn takes_latest_parsable_server_from_log() {
        let log =
            format!("x {MARKER}198.51.100.7:6112\r\ny {MARKER}203.0.113.9:6112.\n{MARKER}203.0");
        assert_eq!(
            parse_last_server(&log, MARKER),
            Some(at("203.0.113.9:6112"))
        );
        assert_eq!(parse_last_server("nothing", MARKER), None);
    }

    #[test]
    fn live_connection_overrides_stale_log() {
        let web = at("192.0.2.1:443");
        let game = at("203.0.113.9:6112");
        let stale = at("198.51.100.7:6112");
        assert_eq!(choose(&[web, game], Some(stale)), Some(game));
        assert_eq!(choose(&[web, game], Some(game)), Some(game));
        assert_eq!(choose(&[web], Some(stale)), Some(stale));
        assert_eq!(choose(&[web], None), None);
    }
}
