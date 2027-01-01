use std::{
    fs::File,
    io::{BufWriter, IsTerminal, Write},
    path::PathBuf,
    sync::mpsc::{Receiver, RecvTimeoutError},
    time::{Duration, Instant},
};

use chrono::{DateTime, Local};

use super::tui::Dashboard;
use crate::{
    analysis::{Analyzer, Probe, Segment, Spike, Tick, ms},
    diagnose::{findings, segment_table},
    error::{Error, Result},
    monitor::{Event, Monitor, Source, spike_size},
    verdict::{Context, judge},
};

const STATUS_EVERY: Duration = Duration::from_secs(10);
const POLL: Duration = Duration::from_millis(100);

pub struct Options {
    pub interval: Duration,
    pub duration: Option<Duration>,
    pub csv: Option<PathBuf>,
    pub plain: bool,
}

pub fn run(source: Source, options: &Options) -> Result<()> {
    let mut csv = options.csv.as_ref().map(CsvLog::create).transpose()?;
    let monitor = Monitor::start(source, options.interval);
    let deadline = options.duration.map(|d| Instant::now() + d);

    let mut analyzer = Analyzer::default();
    let reached = if options.plain || !std::io::stdout().is_terminal() {
        run_plain(&monitor.events, &mut analyzer, csv.as_mut(), deadline)?
    } else {
        run_dashboard(&monitor.events, &mut analyzer, csv.as_mut(), deadline)?
    };
    drop(monitor);

    println!("\nSession summary ({} samples)", analyzer.ticks());
    print!("{}", segment_table(&analyzer));
    println!("\nVerdict");
    let context = Context {
        reached,
        download: None,
        upload: None,
    };
    print!("{}", findings(&judge(&analyzer, &context)));
    Ok(())
}

/// Returns whether the latest target answers ping itself.
fn run_plain(
    events: &Receiver<Event>,
    analyzer: &mut Analyzer,
    mut csv: Option<&mut CsvLog>,
    deadline: Option<Instant>,
) -> Result<bool> {
    let mut reached = false;
    let mut next_status = Instant::now() + STATUS_EVERY;
    while deadline.is_none_or(|d| Instant::now() < d) {
        match events.recv_timeout(POLL) {
            Ok(Event::Path(target, path)) => {
                analyzer.forget_baseline();
                reached = path.reached;
                println!("Target {target}, {} hops", path.hops.len());
            }
            Ok(Event::Tick(at, tick)) => {
                let spike = analyzer.push(tick);
                if let Some(csv) = csv.as_deref_mut() {
                    csv.write(at, tick, spike)?;
                }
                if let Some(spike) = spike {
                    println!("{}", describe_spike(at, spike));
                }
            }
            Ok(Event::Notice(error)) => eprintln!("{error}. Retrying"),
            Ok(Event::Fatal(error)) => return Err(error),
            Err(RecvTimeoutError::Timeout) => {}
            Err(RecvTimeoutError::Disconnected) => break,
        }
        if Instant::now() >= next_status {
            next_status += STATUS_EVERY;
            if let Some(s) = analyzer.summary(Segment::Remote) {
                println!(
                    "median {}  p95 {}  jitter {}  loss {:.1}%",
                    ms(s.median),
                    ms(s.p95),
                    ms(s.jitter),
                    s.loss_pct
                );
            }
        }
    }
    Ok(reached)
}

fn run_dashboard(
    events: &Receiver<Event>,
    analyzer: &mut Analyzer,
    mut csv: Option<&mut CsvLog>,
    deadline: Option<Instant>,
) -> Result<bool> {
    let mut reached = false;
    let mut dashboard = Dashboard::open()?;
    while deadline.is_none_or(|d| Instant::now() < d) && !dashboard.quit_requested()? {
        match events.recv_timeout(POLL) {
            Ok(Event::Path(target, path)) => {
                analyzer.forget_baseline();
                reached = path.reached;
                dashboard.set_target(target.to_string(), path);
            }
            Ok(Event::Tick(at, tick)) => {
                let spike = analyzer.push(tick);
                if let Some(csv) = csv.as_deref_mut() {
                    csv.write(at, tick, spike)?;
                }
                dashboard.record(tick, spike.map(|s| describe_spike(at, s)));
            }
            Ok(Event::Notice(error)) => dashboard.notice(format!("{error}. Retrying")),
            Ok(Event::Fatal(error)) => return Err(error),
            Err(RecvTimeoutError::Timeout) => {}
            Err(RecvTimeoutError::Disconnected) => break,
        }
        dashboard.draw(analyzer)?;
    }
    Ok(reached)
}

fn describe_spike(at: DateTime<Local>, spike: Spike) -> String {
    let size = spike_size(spike);
    format!(
        "{}  {size}  cause: {}",
        at.format("%H:%M:%S"),
        spike.cause.label()
    )
}

struct CsvLog {
    path: PathBuf,
    file: BufWriter<File>,
}

impl CsvLog {
    fn create(path: &PathBuf) -> Result<Self> {
        let file = File::create_new(path).map_err(Error::file("create", path))?;
        let mut log = Self {
            path: path.clone(),
            file: BufWriter::new(file),
        };
        log.line("time,router_ms,isp_ms,far_end_ms,spike_cause")?;
        Ok(log)
    }

    fn write(&mut self, at: DateTime<Local>, tick: Tick, spike: Option<Spike>) -> Result<()> {
        let [lan, isp, remote] = Segment::ALL.map(|s| match tick.get(s) {
            Probe::Ms(ms) => format!("{ms:.1}"),
            Probe::Lost => "lost".into(),
            Probe::Absent => String::new(),
        });
        let cause = spike.map_or("", |s| s.cause.label());
        self.line(&format!("{},{lan},{isp},{remote},{cause}", at.to_rfc3339()))
    }

    /// Flushed per line so the log survives a crash or Ctrl+C.
    fn line(&mut self, text: &str) -> Result<()> {
        writeln!(self.file, "{text}")
            .and_then(|()| self.file.flush())
            .map_err(Error::file("write", &self.path))
    }
}
