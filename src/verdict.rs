use crate::analysis::{Analyzer, Segment, Summary, ms};

const GOOD_PING_MS: f64 = 60.0;
const HIGH_PING_MS: f64 = 120.0;
const BLOAT_MS: f64 = 30.0;
const LOADED_LOSS_PCT: f64 = 3.0;
const SPIKE_PCT: f64 = 1.0;
const MIN_SPIKES: usize = 2;

/// How a ping feels in a game.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Quality {
    Good,
    Slow,
    Bad,
}

impl Quality {
    pub fn of(ms: f64) -> Self {
        if ms < GOOD_PING_MS {
            Self::Good
        } else if ms < HIGH_PING_MS {
            Self::Slow
        } else {
            Self::Bad
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::Good => "Good",
            Self::Slow => "Slow",
            Self::Bad => "Bad",
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct Finding {
    pub kind: Kind,
    pub evidence: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    Lan,
    Isp,
    Remote,
    UploadBloat,
    DownloadBloat,
    HighPing,
    Clean,
    PartlyClean,
}

impl Kind {
    pub fn title(self) -> &'static str {
        match self {
            Self::Lan => "Local network is unstable (Wi-Fi, cable or router)",
            Self::Isp => "ISP line is unstable",
            Self::Remote => "Problem is beyond your ISP (route or game server)",
            Self::UploadBloat => "Uploads on your line cause lag",
            Self::DownloadBloat => "Downloads on your line cause lag",
            Self::HighPing => "Ping is high even without spikes",
            Self::Clean => "Network path is clean",
            Self::PartlyClean => "Path is clean up to the last hop that answers ping",
        }
    }

    /// Command that applies the fix, when netlane has one.
    pub fn command(self) -> Option<&'static str> {
        match self {
            Self::UploadBloat if cfg!(windows) => Some("netlane tune --cap steam.exe=2 --apply"),
            Self::UploadBloat => Some("netlane tune --uplink <90% of upload Mbit/s> --apply"),
            _ => None,
        }
    }

    pub fn action(self) -> &'static str {
        match self {
            Self::Lan => {
                "Use an Ethernet cable. If Wi-Fi is the only option: 5/6 GHz band, closer to the router, and re-test. No software setting fixes a bad radio link."
            }
            Self::Isp => {
                "Test with every other device offline. If it persists, reboot the modem and send the hop table to the ISP."
            }
            Self::Remote => {
                "Pick another server/gateway in the game and compare. If only this route is bad, a VPN with a nearby exit may avoid it; otherwise only the ISP or game operator can fix it."
            }
            Self::UploadBloat => {
                "Limit the uploads of this machine. For other devices, enable SQM/QoS on the router."
            }
            Self::DownloadBloat => {
                "Pause or limit downloads (Steam, launchers, Windows Update) while playing. Download queues sit at the ISP, so only SQM on the router fixes this for all devices."
            }
            Self::HighPing => "Distance or routing. Choose the closest server region in the game.",
            Self::PartlyClean => {
                "Everything after that hop, including the game server, was not measured. Check the hop table to see how far it got."
            }
            Self::Clean => {
                "Lag seen during this test did not come from your network. Look at game server load and FPS drops."
            }
        }
    }
}

pub struct Context {
    /// False when the destination ignores ping and an earlier hop was measured instead.
    pub reached: bool,
    pub download: Option<Summary>,
    pub upload: Option<Summary>,
}

pub fn judge(idle: &Analyzer, context: &Context) -> Vec<Finding> {
    let mut findings = Vec::new();
    let remote = idle.summary(Segment::Remote);
    let ticks = idle.ticks().max(1) as f64;

    for (segment, kind) in [
        (Segment::Lan, Kind::Lan),
        (Segment::Isp, Kind::Isp),
        (Segment::Remote, Kind::Remote),
    ] {
        let spikes = idle.spikes(segment);
        if spikes >= MIN_SPIKES && 100.0 * spikes as f64 / ticks >= SPIKE_PCT {
            findings.push(Finding {
                kind,
                evidence: format!("{spikes} spikes or losses in {} samples", idle.ticks()),
            });
        }
    }

    if let Some(idle) = remote {
        for (kind, name, load) in [
            (Kind::UploadBloat, "upload", context.upload),
            (Kind::DownloadBloat, "download", context.download),
        ] {
            let Some(load) = load else { continue };
            let added = load.median - idle.median;
            if added >= BLOAT_MS || load.loss_pct - idle.loss_pct >= LOADED_LOSS_PCT {
                findings.push(Finding {
                    kind,
                    evidence: format!(
                        "ping {} -> {}, loss {:.1} -> {:.1}% during {name}",
                        ms(idle.median),
                        ms(load.median),
                        idle.loss_pct,
                        load.loss_pct
                    ),
                });
            }
        }
        if idle.median >= HIGH_PING_MS {
            findings.push(Finding {
                kind: Kind::HighPing,
                evidence: format!("median {}", ms(idle.median)),
            });
        }
    }

    if findings.is_empty()
        && let Some(remote) = remote
    {
        findings.push(Finding {
            kind: if context.reached {
                Kind::Clean
            } else {
                Kind::PartlyClean
            },
            evidence: format!(
                "median {}, p95 {}, loss {:.1}% over {} samples",
                ms(remote.median),
                ms(remote.p95),
                remote.loss_pct,
                remote.samples
            ),
        });
    }
    findings
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::analysis::{Probe::Ms, Tick};

    const IDLE_ONLY: Context = Context {
        reached: true,
        download: None,
        upload: None,
    };

    fn idle(spike_every: usize, spike: [f64; 3], base: f64) -> Analyzer {
        let mut analyzer = Analyzer::default();
        for i in 1..=100 {
            let [a, b, c] = if i > 20 && i % spike_every == 0 {
                spike
            } else {
                [1.0, 8.0, base]
            };
            analyzer.push(Tick([Ms(a), Ms(b), Ms(c)]));
        }
        analyzer
    }

    fn kinds(analyzer: &Analyzer, context: &Context) -> Vec<Kind> {
        judge(analyzer, context).iter().map(|f| f.kind).collect()
    }

    #[test]
    fn names_the_failing_segment() {
        let wifi = idle(10, [150.0, 158.0, 180.0], 30.0);
        assert_eq!(kinds(&wifi, &IDLE_ONLY), [Kind::Lan]);
        let route = idle(10, [1.0, 8.0, 180.0], 30.0);
        assert_eq!(kinds(&route, &IDLE_ONLY), [Kind::Remote]);
    }

    #[test]
    fn clean_and_far_paths_are_distinguished() {
        let never = 1000;
        assert_eq!(
            kinds(&idle(never, [0.0; 3], 30.0), &IDLE_ONLY),
            [Kind::Clean]
        );
        assert_eq!(
            kinds(&idle(never, [0.0; 3], 220.0), &IDLE_ONLY),
            [Kind::HighPing]
        );
    }

    #[test]
    fn unreachable_destination_is_never_called_clean() {
        let context = Context {
            reached: false,
            ..IDLE_ONLY
        };
        assert_eq!(
            kinds(&idle(1000, [0.0; 3], 30.0), &context),
            [Kind::PartlyClean]
        );
    }

    #[test]
    fn quality_changes_at_its_limits() {
        let labels = [59.9, 60.0, 119.9, 120.0].map(|ms| Quality::of(ms).label());
        assert_eq!(labels, ["Good", "Slow", "Slow", "Bad"]);
    }

    #[test]
    fn detects_bufferbloat() {
        let upload = Summary {
            median: 240.0,
            ..Summary::default()
        };
        let context = Context {
            reached: true,
            upload: Some(upload),
            download: Some(Summary {
                median: 35.0,
                ..Summary::default()
            }),
        };
        assert_eq!(
            kinds(&idle(1000, [0.0; 3], 30.0), &context),
            [Kind::UploadBloat]
        );
    }

    #[test]
    fn no_data_gives_no_verdict() {
        assert!(judge(&Analyzer::default(), &IDLE_ONLY).is_empty());
    }
}
