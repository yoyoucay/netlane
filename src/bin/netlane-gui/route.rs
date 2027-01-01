use eframe::egui::{self, Align2, Pos2, Sense, Stroke, vec2};
use netlane::{
    analysis::{Analyzer, Segment, ms, times},
    i18n::tr,
    path::NetPath,
};

use crate::{
    icons::{self, Icon},
    motion, theme,
};

const HEIGHT: f32 = 126.0;
const ROAD_Y: f32 = 44.0;
const EDGE: f32 = 70.0;

/// The road from this PC to the server. A stretch lights up only while it causes lag.
pub fn show(
    ui: &mut egui::Ui,
    analyzer: &Analyzer,
    path: Option<&NetPath>,
    on_game: bool,
    recent: [usize; 3],
    totals: [usize; 3],
) {
    let (rect, response) =
        ui.allocate_exact_size(vec2(ui.available_width(), HEIGHT), Sense::hover());
    let painter = ui.painter_at(rect);
    let y = rect.top() + ROAD_Y;
    let step = (rect.width() - EDGE * 2.0) / 3.0;
    let stop = |index: usize| Pos2::new(rect.left() + EDGE + step * index as f32, y);

    let mut spoken = Vec::new();
    for segment in Segment::ALL {
        let index = segment as usize;
        let (from, to) = (stop(index), stop(index + 1));
        let bad = recent[index] > 0;
        let stroke = if bad {
            Stroke::new(8.0, theme::color(segment))
        } else {
            Stroke::new(4.0, theme::LINE)
        };
        painter.line_segment([from, to], stroke);

        let middle = from + (to - from) * 0.5;
        let label = painter.text(
            Pos2::new(middle.x + 9.0, rect.top() + 12.0),
            Align2::CENTER_CENTER,
            theme::name(segment),
            theme::strong(theme::BODY),
            theme::TEXT,
        );
        painter.add(theme::marker(
            segment,
            Pos2::new(label.left() - 12.0, label.center().y),
            6.0,
        ));
        let state = match totals[index] {
            0 => tr("no lag").to_owned(),
            count => tr!("lagged {times}", times = times(count)),
        };
        painter.text(
            Pos2::new(middle.x, y + 20.0),
            Align2::CENTER_CENTER,
            &state,
            theme::regular(theme::SMALL),
            theme::MUTED,
        );
        spoken.push(format!("{}: {state}", theme::name(segment)));
    }

    if let Some(packets) = path.and_then(|_| motion::packets(ui)) {
        for part in packets {
            let at = Pos2::new(egui::lerp(stop(0).x..=stop(3).x, part), y);
            let segment = Segment::ALL[((part * 3.0) as usize).min(2)];
            let color = if recent[segment as usize] > 0 {
                theme::TEXT
            } else {
                theme::GOOD
            };
            painter.circle_filled(at, 8.0, motion::faint(color));
            painter.circle_filled(at, 4.0, color);
        }
    }

    place(&painter, stop(0), Icon::Computer, tr("This PC"), "", "");
    for segment in Segment::ALL {
        let name = match segment {
            Segment::Lan => tr("Router"),
            Segment::Isp if path.is_some_and(|p| p.vpn.is_some()) => tr("VPN"),
            Segment::Isp => tr("Internet provider"),
            Segment::Remote if path.is_some_and(|p| !p.reached) => tr("Last answer"),
            Segment::Remote if on_game => tr("Game server"),
            Segment::Remote => tr("Internet"),
        };
        let latency = match (path, analyzer.summary(segment)) {
            (Some(_), Some(s)) if s.loss_pct >= 0.1 && !analyzer.throttles_ping(segment) => {
                tr!(
                    "{ping}, {lost}% lost",
                    ping = ms(s.median),
                    lost = format!("{:.1}", s.loss_pct)
                )
            }
            (Some(_), Some(s)) => ms(s.median),
            (Some(p), None) if p.boundary(segment).is_none() => tr("no answer").into(),
            _ => String::new(),
        };
        let address = path
            .and_then(|p| p.boundary(segment))
            .map_or_else(String::new, |a| a.to_string());
        place(
            &painter,
            stop(segment as usize + 1),
            match segment {
                Segment::Lan => Icon::Router,
                Segment::Isp => Icon::Tower,
                Segment::Remote => Icon::Server,
            },
            name,
            &latency,
            &address,
        );
        spoken.push(format!("{name} {latency}"));
    }
    response.widget_info(|| {
        egui::WidgetInfo::labeled(egui::WidgetType::Label, true, spoken.join(". "))
    });
}

fn place(painter: &egui::Painter, at: Pos2, icon: Icon, name: &str, latency: &str, address: &str) {
    icons::draw(painter, at, icon);
    let mut y = at.y + 32.0;
    for (text, font, color) in [
        (name, theme::strong(theme::BODY), theme::TEXT),
        (latency, theme::regular(theme::BODY), theme::TEXT),
        (address, theme::regular(theme::SMALL), theme::MUTED),
    ] {
        painter.text(Pos2::new(at.x, y), Align2::CENTER_CENTER, text, font, color);
        y += 18.0;
    }
}
