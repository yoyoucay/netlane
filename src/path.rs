use std::{net::Ipv4Addr, thread, time::Duration};

use crate::{
    analysis::{Probe, Segment, Tick},
    error::{Error, Result},
    sys::{self, Reply},
    vpn,
};

const MAX_TTL: u8 = 30;
const TRACE_ROUNDS: usize = 3;
const TRACE_TIMEOUT: Duration = Duration::from_millis(1000);
const FULL_TTL: u8 = 64;

#[derive(Debug, Clone, PartialEq)]
pub struct Hop {
    pub ttl: u8,
    pub address: Ipv4Addr,
    pub best_ms: f64,
}

/// How to measure one segment boundary.
#[derive(Debug, Clone, Copy, PartialEq)]
struct Beacon {
    hop: Ipv4Addr,
    address: Ipv4Addr,
    ttl: u8,
}

impl Beacon {
    fn direct(hop: Ipv4Addr) -> Self {
        Self {
            hop,
            address: hop,
            ttl: FULL_TTL,
        }
    }

    /// Works for hops that ignore pings, but many routers cap these replies at about one per second.
    fn expiring(hop: &Hop, destination: Ipv4Addr) -> Self {
        Self {
            hop: hop.address,
            address: destination,
            ttl: hop.ttl,
        }
    }

    fn prefer_direct(self) -> Result<Self> {
        let direct = Self::direct(self.hop);
        for _ in 0..TRACE_ROUNDS {
            if matches!(direct.probe(TRACE_TIMEOUT)?, Probe::Ms(_)) {
                return Ok(direct);
            }
        }
        Ok(self)
    }

    fn probe(self, timeout: Duration) -> Result<Probe> {
        Ok(match sys::echo(self.address, self.ttl, timeout)? {
            Reply::Echo { ms } => Probe::Ms(ms),
            // TTL exhausted on a full-TTL probe means a routing loop.
            Reply::Hop { .. } if self.ttl == FULL_TTL => Probe::Lost,
            Reply::Hop { ms, .. } => Probe::Ms(ms),
            Reply::Timeout => Probe::Lost,
        })
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct NetPath {
    pub hops: Vec<Hop>,
    pub reached: bool,
    /// Name of the VPN that the route leads through.
    pub vpn: Option<String>,
    beacons: [Option<Beacon>; 3],
}

impl NetPath {
    pub fn trace(destination: Ipv4Addr) -> Result<Self> {
        let vpn = vpn::on_the_way_to(destination);
        let mut replies: Vec<Vec<Reply>> = vec![Vec::new(); usize::from(MAX_TTL)];
        for _ in 0..TRACE_ROUNDS {
            let round = thread::scope(|scope| {
                let probes: Vec<_> = (1..=MAX_TTL)
                    .map(|ttl| scope.spawn(move || sys::echo(destination, ttl, TRACE_TIMEOUT)))
                    .collect();
                probes
                    .into_iter()
                    .map(|p| p.join().unwrap_or(Ok(Reply::Timeout)))
                    .collect::<Result<Vec<_>>>()
            })?;
            for (slot, reply) in replies.iter_mut().zip(round) {
                slot.push(reply);
            }
        }
        let mut path = Self::from_replies(destination, &replies, vpn)?;
        let beacons = path.beacons;
        for (slot, beacon) in path.beacons.iter_mut().zip(beacons) {
            *slot = beacon.map(Beacon::prefer_direct).transpose()?;
        }
        Ok(path)
    }

    fn from_replies(
        destination: Ipv4Addr,
        replies: &[Vec<Reply>],
        vpn: Option<String>,
    ) -> Result<Self> {
        let mut hops = Vec::new();
        let mut reached = false;
        for (index, round) in replies.iter().enumerate() {
            let best = round
                .iter()
                .filter_map(|reply| match *reply {
                    Reply::Echo { ms } => Some((destination, ms, true)),
                    Reply::Hop { from, ms } => Some((from, ms, from == destination)),
                    Reply::Timeout => None,
                })
                .min_by(|a, b| b.2.cmp(&a.2).then(a.1.total_cmp(&b.1)));
            if let Some((address, best_ms, is_destination)) = best {
                hops.push(Hop {
                    ttl: index as u8 + 1,
                    address,
                    best_ms,
                });
                if is_destination {
                    reached = true;
                    break;
                }
            }
        }
        let last = hops.last().ok_or(Error::NoRoute(destination))?;
        let remote = if reached {
            Beacon::direct(destination)
        } else {
            Beacon::expiring(last, destination)
        };
        // The destination is not a router, but an unreached path ends at one.
        let transit = &hops[..hops.len() - usize::from(reached)];
        // A tunnel starts at this PC. Its first hop is the VPN's server, often with an address that
        // looks like one at home, and the real home network cannot be seen.
        let home = match vpn {
            Some(_) => 0,
            None => transit.iter().take_while(|h| is_home(h)).count(),
        };
        let beacon = |hop| Beacon::expiring(hop, destination);
        let lan = transit[..home].last().map(beacon);
        let isp = transit[home..].first().map(beacon);
        Ok(Self {
            beacons: [lan, isp, Some(remote)],
            hops,
            reached,
            vpn,
        })
    }

    pub fn boundary(&self, segment: Segment) -> Option<Ipv4Addr> {
        self.beacons[segment as usize].map(|b| b.hop)
    }

    pub fn tick(&self, timeout: Duration) -> Result<Tick> {
        let [lan, isp, remote] = thread::scope(|scope| {
            self.beacons
                .map(|beacon| {
                    scope.spawn(move || beacon.map_or(Ok(Probe::Absent), |b| b.probe(timeout)))
                })
                .map(|probe| probe.join().unwrap_or(Ok(Probe::Lost)))
        });
        Ok(Tick([lan?, isp?, remote?]))
    }
}

/// Many ISPs number their own routers from 10/8, so that range counts as home on the first hop only.
fn is_home(hop: &Hop) -> bool {
    let [a, b, ..] = hop.address.octets();
    match (a, b) {
        (192, 168) | (172, 16..=31) => true,
        _ => hop.ttl == 1 && hop.address.is_private(),
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    const GAME: Ipv4Addr = Ipv4Addr::new(203, 0, 113, 9);

    fn hop(address: &str) -> Vec<Reply> {
        vec![
            Reply::Timeout,
            Reply::Hop {
                from: address.parse().unwrap(),
                ms: 2.0,
            },
        ]
    }

    fn boundary(path: &NetPath, segment: Segment) -> Option<String> {
        path.boundary(segment).map(|a| a.to_string())
    }

    #[test]
    fn double_nat_still_counts_as_local() {
        let replies = [
            hop("192.168.1.1"),
            hop("192.168.100.1"),
            hop("10.20.0.1"),
            vec![Reply::Timeout],
            vec![Reply::Echo { ms: 20.0 }],
            vec![Reply::Echo { ms: 20.0 }],
        ];
        let path = NetPath::from_replies(GAME, &replies, None).unwrap();
        assert!(path.reached);
        assert_eq!(path.hops.len(), 4);
        assert_eq!(boundary(&path, Segment::Lan).unwrap(), "192.168.100.1");
        assert_eq!(boundary(&path, Segment::Isp).unwrap(), "10.20.0.1");
        assert_eq!(path.beacons[2], Some(Beacon::direct(GAME)));
    }

    #[test]
    fn a_vpn_server_is_not_the_home_network() {
        let replies = [
            hop("172.16.0.1"),
            hop("198.51.100.1"),
            vec![Reply::Echo { ms: 9.0 }],
        ];
        let path = NetPath::from_replies(GAME, &replies, Some("VPN".into())).unwrap();
        assert_eq!(boundary(&path, Segment::Lan), None);
        assert_eq!(boundary(&path, Segment::Isp).unwrap(), "172.16.0.1");
    }

    #[test]
    fn ten_net_gateway_is_local() {
        let replies = [
            hop("10.0.0.1"),
            hop("10.99.0.1"),
            hop("198.51.100.1"),
            vec![Reply::Echo { ms: 9.0 }],
        ];
        let path = NetPath::from_replies(GAME, &replies, None).unwrap();
        assert_eq!(boundary(&path, Segment::Lan).unwrap(), "10.0.0.1");
        assert_eq!(boundary(&path, Segment::Isp).unwrap(), "10.99.0.1");
    }

    #[test]
    fn silent_destination_uses_deepest_hop() {
        let replies = [
            hop("192.168.1.1"),
            hop("100.64.0.1"),
            hop("198.51.100.1"),
            vec![Reply::Timeout],
        ];
        let path = NetPath::from_replies(GAME, &replies, None).unwrap();
        assert!(!path.reached);
        assert_eq!(boundary(&path, Segment::Remote).unwrap(), "198.51.100.1");
        assert_eq!(path.beacons[2].map(|b| b.ttl), Some(3));
    }

    #[test]
    fn router_is_known_even_when_nothing_behind_it_answers() {
        let replies = [hop("192.168.1.1"), vec![Reply::Timeout]];
        let path = NetPath::from_replies(GAME, &replies, None).unwrap();
        assert_eq!(boundary(&path, Segment::Lan).unwrap(), "192.168.1.1");
        assert_eq!(boundary(&path, Segment::Isp), None);
    }

    #[test]
    fn silent_path_is_an_error() {
        let replies = vec![vec![Reply::Timeout]; 5];
        assert!(matches!(
            NetPath::from_replies(GAME, &replies, None),
            Err(Error::NoRoute(_))
        ));
    }
}
