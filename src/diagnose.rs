use std::{
    fmt::{self, Write as _},
    sync::atomic::{AtomicBool, Ordering},
    thread,
    time::{Duration, Instant},
};

use crate::{
    analysis::{Analyzer, Segment, Summary, ms},
    error::{Error, Result},
    i18n::tr,
    load::{Direction, Load, Transferred},
    path::NetPath,
    target::Target,
    verdict::{Context, Finding, judge},
};

const INTERVAL: Duration = Duration::from_millis(250);
const TIMEOUT: Duration = Duration::from_millis(1500);
/// TCP needs a moment to fill the queue; earlier samples would dilute the result.
const RAMP_UP: Duration = Duration::from_secs(3);
const TRACE_ESTIMATE: Duration = Duration::from_secs(4);
pub const DEFAULT_LOAD_URL: &str = "https://speed.cloudflare.com";

pub struct Options {
    pub idle: Duration,
    pub load: Option<LoadOptions>,
}

pub struct LoadOptions {
    pub url: String,
    pub duration: Duration,
}

impl Options {
    pub fn expected_duration(&self) -> Duration {
        let load = self
            .load
            .as_ref()
            .map_or(Duration::ZERO, |l| (RAMP_UP + l.duration) * 2);
        TRACE_ESTIMATE + self.idle + load
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Step {
    Tracing,
    Sampling,
    Downloading,
    Uploading,
}

impl fmt::Display for Step {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::Tracing => tr("Finding the route to the server..."),
            Self::Sampling => tr("Checking your connection..."),
            Self::Downloading => tr("Checking your connection during a download..."),
            Self::Uploading => tr("Checking your connection during an upload..."),
        })
    }
}

pub struct LoadResult {
    pub moved: Transferred,
    pub latency: Summary,
}

pub struct Report {
    pub target: String,
    /// False if only the way to the internet was tested.
    pub to_server: bool,
    pub path: NetPath,
    pub idle: Analyzer,
    pub download: Option<LoadResult>,
    pub upload: Option<LoadResult>,
    pub warnings: Vec<String>,
    pub findings: Vec<Finding>,
}

pub fn run(
    target: &Target,
    options: &Options,
    cancel: &AtomicBool,
    progress: &dyn Fn(Step),
) -> Result<Report> {
    progress(Step::Tracing);
    let path = NetPath::trace(target.address)?;
    progress(Step::Sampling);
    let idle = sample(&path, options.idle, cancel)?;

    let mut warnings = Vec::new();
    if !target.is_game_server() {
        warnings.push(
            tr("This test checked your internet connection, but not the route to the game server. Start it again during a match.")
                .to_owned(),
        );
    }
    if let Some(vpn) = &path.vpn {
        warnings.push(tr!(
            "{vpn} was on during this test. Turn it off and test again to compare.",
            vpn = vpn
        ));
    }
    let mut loaded = |step, direction| {
        let Some(load) = &options.load else {
            return Ok(None);
        };
        progress(step);
        match measure_loaded(&path, load, direction, cancel) {
            // The idle result is still valid without this part.
            Err(error @ Error::LoadUnavailable { .. }) => {
                warnings.push(error.to_string());
                Ok(None)
            }
            other => other,
        }
    };
    let download = loaded(Step::Downloading, Direction::Download)?;
    let upload = loaded(Step::Uploading, Direction::Upload)?;

    let findings = judge(
        &idle,
        &Context {
            reached: path.reached,
            download: download.as_ref().map(|r| r.latency),
            upload: upload.as_ref().map(|r| r.latency),
        },
    );
    Ok(Report {
        target: target.to_string(),
        to_server: target.is_game_server(),
        path,
        idle,
        download,
        upload,
        warnings,
        findings,
    })
}

impl fmt::Display for Report {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        writeln!(f, "Target   {}", self.target)?;
        writeln!(f, "{}", hop_table(&self.path))?;
        writeln!(f, "{}", segment_table(&self.idle))?;
        for (name, result) in [("download", &self.download), ("upload", &self.upload)] {
            if let Some(LoadResult { moved, latency }) = result {
                writeln!(
                    f,
                    "During {name:<9} {:>7.1} Mbit/s  {:>6.0} MB used  ping {}  loss {:.1}%",
                    moved.mbit_per_s,
                    moved.megabytes,
                    ms(latency.median),
                    latency.loss_pct
                )?;
            }
        }
        for warning in &self.warnings {
            writeln!(f, "warning: {warning}")?;
        }
        write!(f, "\nVerdict\n{}", findings(&self.findings))
    }
}

fn sample(path: &NetPath, duration: Duration, cancel: &AtomicBool) -> Result<Analyzer> {
    let started = Instant::now();
    let mut analyzer = Analyzer::default();
    while started.elapsed() < duration {
        if cancel.load(Ordering::Relaxed) {
            return Err(Error::Cancelled);
        }
        let next = Instant::now() + INTERVAL;
        analyzer.push(path.tick(TIMEOUT)?);
        thread::sleep(next.saturating_duration_since(Instant::now()));
    }
    Ok(analyzer)
}

fn measure_loaded(
    path: &NetPath,
    options: &LoadOptions,
    direction: Direction,
    cancel: &AtomicBool,
) -> Result<Option<LoadResult>> {
    let load = Load::start(&options.url, direction);
    thread::sleep(RAMP_UP);
    let analyzer = sample(path, options.duration, cancel)?;
    let moved = load.finish()?;
    Ok(analyzer
        .summary(Segment::Remote)
        .map(|latency| LoadResult { moved, latency }))
}

fn hop_table(path: &NetPath) -> String {
    let mut out = String::from("  hop  address          best\n");
    for hop in &path.hops {
        let role = Segment::ALL
            .into_iter()
            .find(|&s| path.boundary(s) == Some(hop.address))
            .map_or("", |s| match s {
                Segment::Lan => "your router",
                Segment::Isp => "ISP edge",
                Segment::Remote if path.reached => "far end",
                Segment::Remote => "last answering hop",
            });
        let _ = writeln!(
            out,
            "  {:>3}  {:<15}  {:>8}  {role}",
            hop.ttl,
            hop.address,
            ms(hop.best_ms)
        );
    }
    if !path.reached {
        out.push_str("  Destination ignores ping; the last answering hop is measured instead.\n");
    }
    out
}

pub fn segment_table(analyzer: &Analyzer) -> String {
    let mut out =
        String::from("  measured up to    median       p95    jitter   loss  spikes caused here\n");
    for segment in Segment::ALL {
        let name = match segment {
            Segment::Lan => "your router",
            Segment::Isp => "ISP edge",
            Segment::Remote => "far end",
        };
        let _ = match analyzer.summary(segment) {
            Some(s) => writeln!(
                out,
                "  {name:<14}  {:>8}  {:>8}  {:>8}  {:>4.1}%  {}{}",
                ms(s.median),
                ms(s.p95),
                ms(s.jitter),
                s.loss_pct,
                analyzer.spikes(segment),
                if analyzer.throttles_ping(segment) {
                    "  (throttles ping, ignore its loss)"
                } else {
                    ""
                }
            ),
            None => writeln!(out, "  {name:<14}  does not answer, not measured"),
        };
    }
    out
}

pub fn findings(findings: &[Finding]) -> String {
    if findings.is_empty() {
        return "  No samples, no verdict.\n".into();
    }
    findings.iter().fold(String::new(), |mut out, finding| {
        let kind = finding.kind;
        let _ = writeln!(out, "  - {}\n    {}", kind.title(), finding.evidence);
        let _ = writeln!(out, "    {}", kind.action());
        if let Some(command) = kind.command() {
            let _ = writeln!(out, "    {command}");
        }
        out
    })
}
