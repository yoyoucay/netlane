//! Published server locations of a game, and which of them is nearest.

use std::{collections::BTreeMap, net::Ipv4Addr, sync::LazyLock, thread, time::Duration};

use crate::{
    error::{Error, Result},
    profile::Profile,
    sys::{self, Reply},
};

const LISTS: &str = include_str!("../profiles/servers.toml");
const ROUNDS: usize = 4;
const TIMEOUT: Duration = Duration::from_millis(1000);

type Lists = BTreeMap<String, BTreeMap<String, Ipv4Addr>>;

/// The file is part of the program, and a test makes sure that it parses.
static KNOWN: LazyLock<Lists> = LazyLock::new(|| toml::from_str(LISTS).unwrap_or_default());

#[derive(Debug, Clone, PartialEq)]
pub struct Location {
    pub name: String,
    pub address: Ipv4Addr,
    /// Fastest answer. `None` when no ping came back.
    pub ms: Option<f64>,
}

pub fn is_known(list: &str) -> bool {
    KNOWN.contains_key(list)
}

/// Pings every listed location of the game, nearest first. Takes up to four seconds.
pub fn nearest(profile: &Profile) -> Result<Vec<Location>> {
    let list = profile
        .servers
        .as_ref()
        .and_then(|list| KNOWN.get(list))
        .ok_or_else(|| Error::NoServerList(profile.name.clone()))?;
    let mut locations = thread::scope(|scope| {
        let probes: Vec<_> = list
            .iter()
            .map(|(name, &address)| {
                scope.spawn(move || {
                    fastest(address).map(|ms| Location {
                        name: name.clone(),
                        address,
                        ms,
                    })
                })
            })
            .collect();
        probes
            .into_iter()
            .filter_map(|probe| probe.join().ok())
            .collect::<Result<Vec<_>>>()
    })?;
    sort(&mut locations);
    Ok(locations)
}

fn fastest(address: Ipv4Addr) -> Result<Option<f64>> {
    const FULL_TTL: u8 = 64;
    let mut best: Option<f64> = None;
    for _ in 0..ROUNDS {
        if let Reply::Echo { ms } = sys::echo(address, FULL_TTL, TIMEOUT)? {
            best = Some(best.map_or(ms, |b| b.min(ms)));
        }
    }
    Ok(best)
}

fn sort(locations: &mut [Location]) {
    let key = |l: &Location| l.ms.unwrap_or(f64::INFINITY);
    locations.sort_by(|a, b| key(a).total_cmp(&key(b)));
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    #[test]
    fn list_file_is_valid() {
        let lists: Lists = toml::from_str(LISTS).unwrap();
        assert!(lists.values().all(|list| list.len() >= 10));
    }

    #[test]
    fn locations_without_an_answer_come_last() {
        let location = |name: &str, ms| Location {
            name: name.into(),
            address: Ipv4Addr::LOCALHOST,
            ms,
        };
        let mut found = [
            location("silent", None),
            location("far", Some(180.0)),
            location("near", Some(12.0)),
        ];
        sort(&mut found);
        assert_eq!(
            found.map(|l| l.name),
            ["near".to_owned(), "far".into(), "silent".into()]
        );
    }
}
