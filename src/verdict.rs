use crate::{
    analysis::{Analyzer, Segment, Summary, ms, times},
    i18n::tr,
};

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
            Self::Good => tr("Good"),
            Self::Slow => tr("Slow"),
            Self::Bad => tr("Bad"),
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
            Self::Lan => tr("The lag comes from your home network"),
            Self::Isp => tr("The lag comes from your internet connection"),
            Self::Remote => tr("The lag comes from the game server or the route to it"),
            Self::UploadBloat => tr("Uploads cause lag in your game"),
            Self::DownloadBloat => tr("Downloads cause lag in your game"),
            Self::HighPing => tr("Your ping is always high"),
            Self::Clean => tr("Your connection looks good"),
            Self::PartlyClean => tr("Your connection looks good, as far as we can check"),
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
            Self::Lan => tr(
                "Use a network cable instead of Wi-Fi if you can. Otherwise, move closer to your router and restart it. No setting on this PC can fix a weak Wi-Fi signal.",
            ),
            Self::Isp => tr(
                "Turn off other devices and test again. If the lag continues, restart your modem. If that doesn't help, send the report to your internet provider.",
            ),
            Self::Remote => tr(
                "Your home network and your internet look good. Choose another server in the game and test again. If only one server lags, wait a while or try a VPN.",
            ),
            Self::UploadBloat => tr(
                "A program or device is uploading while you play, such as cloud storage or a video upload. Limit it on the Optimize page, or pause it, including on other devices.",
            ),
            Self::DownloadBloat => tr(
                "Pause downloads while you play, such as Steam and other launchers, Windows Update, and videos on other devices.",
            ),
            Self::HighPing => tr(
                "The server is probably far away. Open Servers to find the nearest one, then choose it in the game.",
            ),
            Self::PartlyClean => tr(
                "The game server doesn't answer the test, which is normal for many games. We couldn't check the last part of the route.",
            ),
            Self::Clean => tr(
                "If your game lagged during this test, your internet wasn't the cause. The game server may be busy, or the graphics settings may be too high for this PC. Check your FPS.",
            ),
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
                evidence: tr!("Lag during the test: {times}.", times = times(spikes)),
            });
        }
    }

    if let Some(idle) = remote {
        for (kind, name, load) in [
            (Kind::UploadBloat, tr("an upload"), context.upload),
            (Kind::DownloadBloat, tr("a download"), context.download),
        ] {
            let Some(load) = load else { continue };
            let added = load.median - idle.median;
            if added >= BLOAT_MS || load.loss_pct - idle.loss_pct >= LOADED_LOSS_PCT {
                findings.push(Finding {
                    kind,
                    evidence: tr!(
                        "During {name}, your ping went from {before} to {after}{lost}.",
                        name = name,
                        before = ms(idle.median),
                        after = ms(load.median),
                        lost = lost(load.loss_pct)
                    ),
                });
            }
        }
        if idle.median >= HIGH_PING_MS {
            findings.push(Finding {
                kind: Kind::HighPing,
                evidence: tr!(
                    "Your ping is {ping}. Below {good} ms feels good in most games.",
                    ping = ms(idle.median),
                    good = format!("{GOOD_PING_MS:.0}")
                ),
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
            evidence: tr!(
                "Your ping is {ping}{lost}.",
                ping = ms(remote.median),
                lost = lost(remote.loss_pct)
            ),
        });
    }
    findings
}

/// Ends a sentence about the ping.
fn lost(percent: f64) -> String {
    if percent < 0.05 {
        String::new()
    } else {
        tr!(
            ", and {percent}% of the data was lost",
            percent = format!("{percent:.1}")
        )
    }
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
