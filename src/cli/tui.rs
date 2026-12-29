use std::{collections::VecDeque, time::Duration};

use ratatui::{
    DefaultTerminal, Frame,
    crossterm::event::{self, Event, KeyCode, KeyEventKind, KeyModifiers},
    layout::{Constraint, Layout, Rect},
    style::{Color, Style, Stylize},
    text::Line,
    widgets::{Block, List, Paragraph, Sparkline, SparklineBar, Wrap},
};

use crate::{
    analysis::{Analyzer, Probe, Segment, Tick, ms},
    error::{Error, Result},
    path::NetPath,
};

const HISTORY: usize = 400;
const SPIKES: usize = 200;

pub struct Dashboard {
    terminal: DefaultTerminal,
    view: View,
}

#[derive(Default)]
struct View {
    target: String,
    path: Option<NetPath>,
    history: VecDeque<Tick>,
    spikes: VecDeque<String>,
    notice: Option<String>,
}

impl Dashboard {
    pub fn open() -> Result<Self> {
        Ok(Self {
            terminal: ratatui::try_init().map_err(terminal_error)?,
            view: View::default(),
        })
    }

    pub fn quit_requested(&self) -> Result<bool> {
        while event::poll(Duration::ZERO).map_err(terminal_error)? {
            if let Event::Key(key) = event::read().map_err(terminal_error)?
                && key.kind == KeyEventKind::Press
            {
                let interrupt =
                    key.modifiers.contains(KeyModifiers::CONTROL) && key.code == KeyCode::Char('c');
                if interrupt || matches!(key.code, KeyCode::Char('q') | KeyCode::Esc) {
                    return Ok(true);
                }
            }
        }
        Ok(false)
    }

    pub fn set_target(&mut self, target: String, path: NetPath) {
        self.view.target = target;
        self.view.path = Some(path);
        self.view.notice = None;
    }

    pub fn notice(&mut self, text: String) {
        self.view.notice = Some(text);
    }

    pub fn record(&mut self, tick: Tick, spike: Option<String>) {
        self.view.history.push_back(tick);
        if self.view.history.len() > HISTORY {
            self.view.history.pop_front();
        }
        if let Some(spike) = spike {
            self.view.spikes.push_front(spike);
            self.view.spikes.truncate(SPIKES);
        }
    }

    pub fn draw(&mut self, analyzer: &Analyzer) -> Result<()> {
        let view = &self.view;
        self.terminal
            .draw(|frame| view.render(frame, analyzer))
            .map(drop)
            .map_err(terminal_error)
    }
}

impl Drop for Dashboard {
    fn drop(&mut self) {
        ratatui::restore();
    }
}

fn terminal_error(source: std::io::Error) -> Error {
    Error::Os("terminal", source)
}

impl View {
    fn render(&self, frame: &mut Frame, analyzer: &Analyzer) {
        let [header, lan, isp, remote, spikes, footer] = Layout::vertical([
            Constraint::Length(2),
            Constraint::Length(5),
            Constraint::Length(5),
            Constraint::Length(5),
            Constraint::Min(3),
            Constraint::Length(1),
        ])
        .areas(frame.area());

        let status = match (&self.notice, &self.path) {
            (Some(notice), _) => notice.as_str(),
            (None, None) => "Looking for the game and tracing the route...",
            (None, Some(_)) => self.target.as_str(),
        };
        let style = if self.notice.is_some() {
            Style::new().fg(Color::Yellow)
        } else {
            Style::new().bold()
        };
        frame.render_widget(
            Paragraph::new(status)
                .style(style)
                .wrap(Wrap { trim: true }),
            header,
        );
        for (segment, area) in Segment::ALL.into_iter().zip([lan, isp, remote]) {
            self.render_segment(frame, area, segment, analyzer);
        }

        let items = self.spikes.iter().map(String::as_str);
        let title = format!(
            " Lag spikes ({}) ",
            Segment::ALL
                .map(|s| analyzer.spikes(s))
                .iter()
                .sum::<usize>()
        );
        frame.render_widget(
            List::new(items).block(Block::bordered().title(title)),
            spikes,
        );
        frame.render_widget(Line::from("q quit and show verdict").dim(), footer);
    }

    fn render_segment(&self, frame: &mut Frame, area: Rect, segment: Segment, analyzer: &Analyzer) {
        let name = match segment {
            Segment::Lan => "Your router",
            Segment::Isp => "ISP edge",
            Segment::Remote => "Far end",
        };
        let address = self.path.as_ref().and_then(|p| p.boundary(segment));
        let title = match (address, analyzer.summary(segment)) {
            (Some(address), Some(s)) => format!(
                " {name} {address}  now {}  median {}  p95 {}  loss {:.1}% ",
                self.history.back().map_or_else(
                    || "-".into(),
                    |t| match t.get(segment) {
                        Probe::Ms(value) => ms(value),
                        Probe::Lost => "lost".into(),
                        Probe::Absent => "-".into(),
                    }
                ),
                ms(s.median),
                ms(s.p95),
                s.loss_pct
            ),
            (Some(address), None) => format!(" {name} {address} "),
            (None, _) if self.path.is_some() => format!(" {name}: does not answer "),
            (None, _) => format!(" {name} "),
        };
        let block = Block::bordered().title(title);
        let width = block.inner(area).width as usize;
        let skip = self.history.len().saturating_sub(width);
        let recent = || self.history.iter().skip(skip).map(|t| t.get(segment));
        let peak = recent().filter_map(Probe::ms).fold(1.0, f64::max);
        let bars = recent().map(|probe| match probe {
            Probe::Ms(value) => SparklineBar::from((value * 10.0) as u64),
            Probe::Lost => {
                SparklineBar::from((peak * 10.0) as u64).style(Some(Style::new().fg(Color::Red)))
            }
            Probe::Absent => SparklineBar::from(None),
        });
        frame.render_widget(
            Sparkline::default()
                .data(bars.collect::<Vec<_>>())
                .max((peak * 10.0) as u64)
                .style(Style::new().fg(Color::Cyan))
                .block(block),
            area,
        );
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use ratatui::{Terminal, backend::TestBackend};

    use super::*;

    fn screen(view: &View, analyzer: &Analyzer, width: u16, height: u16) -> String {
        let mut terminal = Terminal::new(TestBackend::new(width, height)).unwrap();
        terminal.draw(|f| view.render(f, analyzer)).unwrap();
        terminal.backend().to_string()
    }

    #[test]
    fn renders_empty_and_tiny_terminals() {
        let view = View::default();
        let analyzer = Analyzer::default();
        assert!(screen(&view, &analyzer, 100, 30).contains("Looking for the game"));
        screen(&view, &analyzer, 5, 3);
    }

    #[test]
    fn shows_spikes_and_loss() {
        let mut view = View::default();
        let mut analyzer = Analyzer::default();
        let tick = Tick([Probe::Ms(1.0), Probe::Absent, Probe::Lost]);
        analyzer.push(tick);
        view.history.push_back(tick);
        view.spikes.push_front("12:00:00  packet lost".into());
        let text = screen(&view, &analyzer, 100, 30);
        assert!(
            text.contains("Lag spikes (1)") && text.contains("packet lost"),
            "{text}"
        );
    }
}
