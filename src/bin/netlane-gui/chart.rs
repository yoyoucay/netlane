use std::collections::VecDeque;

use chrono::{DateTime, Duration, Local};
use eframe::egui::{self, Align2, Pos2, Rect, Sense, Shape, Stroke, vec2};
use netlane::{
    analysis::{Probe, Segment, ms},
    i18n::tr,
    verdict::Quality,
};

use crate::{
    live::Sample,
    theme::{self, SURFACE},
};

const AXIS_WIDTH: f32 = 58.0;
const AXIS_HEIGHT: f32 = 24.0;
const MIN_TOP_MS: f64 = 40.0;

pub fn show(ui: &mut egui::Ui, samples: &VecDeque<Sample>, span: Duration) {
    let (area, response) = ui.allocate_exact_size(ui.available_size(), Sense::hover());
    if area.height() < AXIS_HEIGHT * 3.0 {
        return;
    }
    let painter = ui.painter_at(area);
    painter.rect_filled(area, 4.0, SURFACE);
    let plot = Rect::from_min_max(
        area.min + vec2(AXIS_WIDTH, 14.0),
        area.max - vec2(12.0, AXIS_HEIGHT),
    );

    let now = samples.back().map_or_else(Local::now, |s| s.at);
    let start = now - span;
    let visible: Vec<&Sample> = samples.iter().filter(|s| s.at >= start).collect();
    let peak = visible
        .iter()
        .filter_map(|s| s.tick.get(Segment::Remote).ms())
        .fold(0.0, f64::max);
    let step = nice_step(peak.max(MIN_TOP_MS));
    let top = (peak.max(MIN_TOP_MS) * 1.08 / step).ceil() * step;

    let scale = Scale {
        plot,
        start,
        span,
        top,
    };
    draw_axes(&painter, &scale, step);

    // Parts of the line with the same quality are drawn as one shape.
    let mut run: Vec<Pos2> = Vec::new();
    let mut quality = Quality::Good;
    let flush = |run: &mut Vec<Pos2>, quality| {
        painter.add(Shape::line(
            std::mem::take(run),
            Stroke::new(2.5, theme::quality(quality)),
        ));
    };
    let mut route = None;
    for sample in &visible {
        if route.replace(sample.route) != Some(sample.route) {
            flush(&mut run, quality);
        }
        let Probe::Ms(value) = sample.tick.get(Segment::Remote) else {
            // Lost probes break the line instead of being drawn as a value.
            flush(&mut run, quality);
            continue;
        };
        let next = Quality::of(value);
        if next != quality {
            let joint = run.last().copied();
            flush(&mut run, quality);
            run.extend(joint);
            quality = next;
        }
        run.push(scale.at(sample.at, value));
    }
    flush(&mut run, quality);

    for sample in &visible {
        let Some(spike) = sample.spike else { continue };
        let position = scale.at(sample.at, spike.rtt.unwrap_or(top));
        if spike.rtt.is_none() {
            painter.vline(
                position.x,
                plot.y_range(),
                Stroke::new(1.0, theme::color(spike.cause)),
            );
        }
        painter.add(theme::marker(spike.cause, position, 6.0));
    }

    if visible.is_empty() {
        painter.text(
            plot.center(),
            Align2::CENTER_CENTER,
            tr("Waiting for the first results..."),
            theme::regular(theme::BODY),
            theme::MUTED,
        );
    }
    if let Some(pointer) = response.hover_pos()
        && let Some(nearest) = visible.iter().min_by(|a, b| {
            let distance = |s: &Sample| (scale.x(s.at) - pointer.x).abs();
            distance(a).total_cmp(&distance(b))
        })
    {
        painter.vline(
            scale.x(nearest.at),
            plot.y_range(),
            Stroke::new(1.0, theme::MUTED),
        );
        let sample = **nearest;
        response.on_hover_ui_at_pointer(|ui| readout(ui, sample));
    }
}

fn readout(ui: &mut egui::Ui, sample: Sample) {
    ui.label(egui::RichText::new(sample.at.format("%H:%M:%S").to_string()).color(theme::MUTED));
    egui::Grid::new("readout").num_columns(2).show(ui, |ui| {
        for (segment, name) in [
            (Segment::Remote, tr("Game server")),
            (Segment::Isp, tr("Internet provider")),
            (Segment::Lan, tr("Router")),
        ] {
            ui.label(match sample.tick.get(segment) {
                Probe::Ms(value) => ms(value),
                Probe::Lost => tr("lost").into(),
                Probe::Absent => tr("no answer").into(),
            });
            ui.label(egui::RichText::new(name).color(theme::MUTED));
            ui.end_row();
        }
    });
    if let Some(spike) = sample.spike {
        ui.label(tr!(
            "Lag at this moment: {place}",
            place = theme::name(spike.cause)
        ));
    }
}

struct Scale {
    plot: Rect,
    start: DateTime<Local>,
    span: Duration,
    top: f64,
}

impl Scale {
    fn x(&self, at: DateTime<Local>) -> f32 {
        let part = (at - self.start).as_seconds_f32() / self.span.as_seconds_f32();
        self.plot.left() + part * self.plot.width()
    }

    fn at(&self, at: DateTime<Local>, value: f64) -> Pos2 {
        let part = (value / self.top).clamp(0.0, 1.0) as f32;
        Pos2::new(self.x(at), self.plot.bottom() - part * self.plot.height())
    }
}

fn draw_axes(painter: &egui::Painter, scale: &Scale, step: f64) {
    let plot = scale.plot;
    let font = theme::regular(theme::SMALL);
    let mut value = 0.0;
    while value <= scale.top {
        let y = scale.at(scale.start, value).y;
        painter.hline(plot.x_range(), y, Stroke::new(1.0, theme::RAISED));
        painter.text(
            Pos2::new(plot.left() - 8.0, y),
            Align2::RIGHT_CENTER,
            format!("{value:.0} ms"),
            font.clone(),
            theme::MUTED,
        );
        value += step;
    }
    for part in 0..=2 {
        let left = scale.span * (2 - part) / 2;
        let (x, align) = match part {
            0 => (plot.left(), Align2::LEFT_CENTER),
            1 => (plot.center().x, Align2::CENTER_CENTER),
            _ => (plot.right(), Align2::RIGHT_CENTER),
        };
        let text = match left.num_minutes() {
            0 => tr("now").to_owned(),
            minutes => tr!("{minutes} min ago", minutes = minutes),
        };
        painter.text(
            Pos2::new(x, plot.bottom() + AXIS_HEIGHT / 2.0),
            align,
            text,
            font.clone(),
            theme::MUTED,
        );
    }
}

/// Largest of 1, 2, 5 times a power of ten that yields about two grid lines above zero.
fn nice_step(top: f64) -> f64 {
    let rough = top / 2.0;
    let power = 10f64.powf(rough.log10().floor());
    [5.0, 2.0, 1.0]
        .into_iter()
        .map(|m| m * power)
        .find(|&s| s <= rough)
        .unwrap_or(power)
}

#[cfg(test)]
mod tests {
    use super::nice_step;

    #[test]
    fn grid_steps_are_round() {
        assert_eq!(nice_step(40.0), 20.0);
        assert_eq!(nice_step(130.0), 50.0);
        assert_eq!(nice_step(900.0), 200.0);
    }
}
