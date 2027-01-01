use crate::i18n::tr;
use std::collections::VecDeque;

const WINDOW: usize = 120;
const WARMUP: usize = 10;
const MIN_SPIKE_MS: f64 = 20.0;
/// Hops that drop this much on a healthy path are rate-limiting ICMP, not losing traffic.
const UNRELIABLE_HOP_LOSS: f64 = 0.2;

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Probe {
    Ms(f64),
    Lost,
    Absent,
}

impl Probe {
    pub fn ms(self) -> Option<f64> {
        match self {
            Self::Ms(ms) => Some(ms),
            _ => None,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Segment {
    Lan,
    Isp,
    Remote,
}

impl Segment {
    pub const ALL: [Self; 3] = [Self::Lan, Self::Isp, Self::Remote];

    pub fn label(self) -> &'static str {
        match self {
            Self::Lan => tr("your home"),
            Self::Isp => tr("your internet"),
            Self::Remote => tr("to the game"),
        }
    }
}

/// Probes sent at the same moment to each segment boundary, indexed by `Segment`.
#[derive(Debug, Clone, Copy)]
pub struct Tick(pub [Probe; 3]);

impl Tick {
    pub fn get(&self, segment: Segment) -> Probe {
        self.0[segment as usize]
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Spike {
    pub cause: Segment,
    /// `None` means the probe was lost.
    pub rtt: Option<f64>,
    pub baseline: Option<f64>,
}

#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct Summary {
    pub samples: usize,
    pub loss_pct: f64,
    pub min: f64,
    pub median: f64,
    pub p95: f64,
    pub jitter: f64,
}

/// "3 times" in words that fit after "it lagged".
pub fn times(count: usize) -> String {
    match count {
        0 => tr("never").into(),
        1 => tr("1 time").into(),
        n => tr!("{n} times", n = n),
    }
}

/// Formats milliseconds. NaN means every probe was lost.
pub fn ms(value: f64) -> String {
    if value.is_nan() {
        "-".into()
    } else if value < 1.0 {
        "<1 ms".into()
    } else {
        format!("{value:.0} ms")
    }
}

#[derive(Default)]
struct Track {
    window: VecDeque<f64>,
    all: Vec<f64>,
    jitter_sum: f64,
    jitter_count: usize,
    previous: Option<f64>,
    lost: usize,
    lost_while_healthy: usize,
    healthy: usize,
}

impl Track {
    fn baseline(&self) -> Option<f64> {
        (self.window.len() >= WARMUP).then(|| {
            let mut sorted: Vec<f64> = self.window.iter().copied().collect();
            sorted.sort_by(f64::total_cmp);
            percentile(&sorted, 0.5)
        })
    }

    fn push(&mut self, probe: Probe, path_healthy: bool) {
        match probe {
            Probe::Absent => return,
            Probe::Lost => {
                self.lost += 1;
                self.lost_while_healthy += usize::from(path_healthy);
            }
            Probe::Ms(ms) => {
                if let Some(previous) = self.previous {
                    self.jitter_sum += (ms - previous).abs();
                    self.jitter_count += 1;
                }
                self.previous = Some(ms);
                self.all.push(ms);
                self.window.push_back(ms);
                if self.window.len() > WINDOW {
                    self.window.pop_front();
                }
            }
        }
        self.healthy += usize::from(path_healthy);
    }

    fn loss_is_evidence(&self) -> bool {
        self.healthy == 0
            || (self.lost_while_healthy as f64 / self.healthy as f64) < UNRELIABLE_HOP_LOSS
    }

    fn summary(&self) -> Option<Summary> {
        let samples = self.all.len() + self.lost;
        if samples == 0 {
            return None;
        }
        let mut sorted = self.all.clone();
        sorted.sort_by(f64::total_cmp);
        Some(Summary {
            samples,
            loss_pct: 100.0 * self.lost as f64 / samples as f64,
            min: percentile(&sorted, 0.0),
            median: percentile(&sorted, 0.5),
            p95: percentile(&sorted, 0.95),
            jitter: self.jitter_sum / self.jitter_count.max(1) as f64,
        })
    }
}

fn percentile(sorted: &[f64], q: f64) -> f64 {
    if sorted.is_empty() {
        return f64::NAN;
    }
    sorted[((sorted.len() - 1) as f64 * q).round() as usize]
}

#[derive(Default)]
pub struct Analyzer {
    tracks: [Track; 3],
    ticks: usize,
    spikes: [usize; 3],
}

impl Analyzer {
    pub fn push(&mut self, tick: Tick) -> Option<Spike> {
        let spike = self.classify(tick);
        for segment in Segment::ALL {
            self.tracks[segment as usize].push(tick.get(segment), spike.is_none());
        }
        self.ticks += 1;
        if let Some(spike) = spike {
            self.spikes[spike.cause as usize] += 1;
        }
        spike
    }

    /// Only the far end decides whether there was a spike: routers often answer probes late
    /// while forwarding game traffic normally, so a slow hop alone means nothing.
    fn classify(&self, tick: Tick) -> Option<Spike> {
        let remote = &self.tracks[Segment::Remote as usize];
        let baseline = remote.baseline();
        let rtt = match tick.get(Segment::Remote) {
            Probe::Absent => return None,
            Probe::Lost => None,
            Probe::Ms(ms) => {
                let base = baseline?;
                if ms - base < MIN_SPIKE_MS.max(base * 0.5) {
                    return None;
                }
                Some(ms)
            }
        };
        let excess = rtt.zip(baseline).map(|(ms, base)| ms - base);
        let cause = [Segment::Lan, Segment::Isp]
            .into_iter()
            .find(|&hop| self.hop_explains(hop, tick.get(hop), excess))
            .unwrap_or(Segment::Remote);
        Some(Spike {
            cause,
            rtt,
            baseline,
        })
    }

    fn hop_explains(&self, hop: Segment, probe: Probe, excess: Option<f64>) -> bool {
        let track = &self.tracks[hop as usize];
        match probe {
            Probe::Absent => false,
            Probe::Lost => track.loss_is_evidence(),
            Probe::Ms(ms) => match (excess, track.baseline()) {
                (Some(excess), Some(base)) => ms - base >= excess * 0.5,
                _ => false,
            },
        }
    }

    /// A new server has a different normal latency, so its samples must not be judged by the old one.
    pub fn forget_baseline(&mut self) {
        for track in &mut self.tracks {
            track.window.clear();
            track.previous = None;
        }
    }

    pub fn summary(&self, segment: Segment) -> Option<Summary> {
        self.tracks[segment as usize].summary()
    }

    /// The hop throttles its replies, so its loss figure says nothing about game traffic.
    pub fn throttles_ping(&self, segment: Segment) -> bool {
        segment != Segment::Remote && !self.tracks[segment as usize].loss_is_evidence()
    }

    pub fn spikes(&self, segment: Segment) -> usize {
        self.spikes[segment as usize]
    }

    pub fn ticks(&self) -> usize {
        self.ticks
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;
    use Probe::{Absent, Lost, Ms};

    fn warmed() -> Analyzer {
        let mut analyzer = Analyzer::default();
        for _ in 0..30 {
            assert_eq!(analyzer.push(Tick([Ms(1.0), Ms(8.0), Ms(30.0)])), None);
        }
        analyzer
    }

    fn cause(tick: [Probe; 3]) -> Option<Segment> {
        warmed().push(Tick(tick)).map(|s| s.cause)
    }

    #[test]
    fn blames_first_segment_that_shares_the_spike() {
        assert_eq!(cause([Ms(90.0), Ms(98.0), Ms(120.0)]), Some(Segment::Lan));
        assert_eq!(cause([Ms(1.0), Ms(98.0), Ms(120.0)]), Some(Segment::Isp));
        assert_eq!(cause([Ms(1.0), Ms(8.0), Ms(120.0)]), Some(Segment::Remote));
    }

    #[test]
    fn blames_first_segment_that_loses_packets() {
        assert_eq!(cause([Lost, Lost, Lost]), Some(Segment::Lan));
        assert_eq!(cause([Ms(1.0), Lost, Lost]), Some(Segment::Isp));
        assert_eq!(cause([Absent, Ms(8.0), Lost]), Some(Segment::Remote));
    }

    #[test]
    fn slow_hop_with_healthy_far_end_is_not_a_spike() {
        assert_eq!(cause([Ms(300.0), Lost, Ms(31.0)]), None);
    }

    #[test]
    fn small_variation_is_not_a_spike() {
        assert_eq!(cause([Ms(1.0), Ms(8.0), Ms(45.0)]), None);
    }

    #[test]
    fn rate_limited_hop_is_not_blamed_for_loss() {
        let mut analyzer = Analyzer::default();
        for i in 0..40 {
            let isp = if i % 2 == 0 { Lost } else { Ms(8.0) };
            analyzer.push(Tick([Ms(1.0), isp, Ms(30.0)]));
        }
        let spike = analyzer.push(Tick([Ms(1.0), Lost, Lost])).unwrap();
        assert_eq!(spike.cause, Segment::Remote);
    }

    #[test]
    fn new_server_does_not_inherit_old_baseline() {
        let mut analyzer = warmed();
        analyzer.forget_baseline();
        assert_eq!(analyzer.push(Tick([Ms(1.0), Ms(8.0), Ms(180.0)])), None);
    }

    #[test]
    fn summary_reports_loss_and_percentiles() {
        let mut analyzer = Analyzer::default();
        for ms in 1..=99 {
            analyzer.push(Tick([Absent, Absent, Ms(f64::from(ms))]));
        }
        analyzer.push(Tick([Absent, Absent, Lost]));
        let summary = analyzer.summary(Segment::Remote).unwrap();
        assert_eq!((summary.median, summary.samples), (50.0, 100));
        assert_eq!((summary.loss_pct, summary.jitter), (1.0, 1.0));
        assert_eq!(analyzer.summary(Segment::Lan), None);
    }
}
