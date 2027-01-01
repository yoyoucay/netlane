//! Movement: how things appear, and what shows that netlane is working. All of it stops when the
//! player has switched off the animations of Windows, and decoration also while the window is not
//! in use, so that it costs the game nothing.

use std::{
    sync::OnceLock,
    time::{Duration, Instant},
};

use eframe::egui::{
    self, Color32, Id, LayerId, Order, Pos2, Rect, Sense, Shape, Stroke, Ui, Vec2, WidgetInfo,
    WidgetType, collapsing_header::CollapsingState, emath::TSTransform, pos2, vec2,
};
use netlane::sys;

use crate::theme;

/// Time between pictures of a movement that only decorates.
pub const FRAME: Duration = Duration::from_millis(33);
pub const QUICK: f32 = 0.18;
/// How long one part of a page takes to appear.
const APPEAR: f32 = 0.32;
/// How much later the bottom of the page begins than its top.
const SPREAD: f32 = 0.22;

pub fn allowed() -> bool {
    static ALLOWED: OnceLock<bool> = OnceLock::new();
    *ALLOWED.get_or_init(sys::wants_motion)
}

/// The time for a movement, or none at all.
pub fn seconds(time: f32) -> f32 {
    if allowed() { time } else { 0.0 }
}

/// Whether something may move that only decorates.
pub fn in_use(ui: &Ui) -> bool {
    allowed() && ui.input(|i| i.focused)
}

/// Fast at first, then slower.
fn ease(part: f32) -> f32 {
    1.0 - (1.0 - part.clamp(0.0, 1.0)).powi(3)
}

/// The same, but goes a little too far before it settles.
fn ease_over(part: f32) -> f32 {
    const OVER: f32 = 1.7;
    let left = part.clamp(0.0, 1.0) - 1.0;
    1.0 + (OVER + 1.0) * left.powi(3) + OVER * left.powi(2)
}

fn start_id() -> Id {
    Id::new("motion start")
}

/// Call it at every picture with the moment in which the page was opened.
pub fn page_opened(ctx: &egui::Context, at: Instant) {
    ctx.data_mut(|data| {
        let start: &mut Instant = data.get_temp_mut_or_insert_with(start_id(), || at);
        *start = (*start).max(at);
    });
}

/// Lets the page appear again, because it shows something new.
pub fn replay(ctx: &egui::Context) {
    page_opened(ctx, Instant::now());
}

/// Seconds since the page appeared.
pub fn age(ctx: &egui::Context) -> f32 {
    let start: Option<Instant> = ctx.data(|data| data.get_temp(start_id()));
    match start {
        Some(start) if allowed() => start.elapsed().as_secs_f32(),
        _ => f32::INFINITY,
    }
}

/// Between 0 and 1 for something that appears `delay` seconds after the page.
pub fn appearing(ctx: &egui::Context, delay: f32) -> f32 {
    let part = ease((age(ctx) - delay) / APPEAR);
    if part < 1.0 {
        ctx.request_repaint();
    }
    part
}

/// A part of a page that moves up a little while it appears. What is further down comes later.
pub fn enter<R>(ui: &mut Ui, add: impl FnOnce(&mut Ui) -> R) -> R {
    const WAY: f32 = 18.0;
    let page = ui.clip_rect();
    let depth = (ui.cursor().top() - page.top()) / page.height().max(1.0);
    let part = appearing(ui.ctx(), depth.clamp(0.0, 1.0) * SPREAD);
    let moved = TSTransform::from_translation(vec2(0.0, (1.0 - part) * WAY));
    ui.with_visual_transform(moved, |ui| {
        ui.scope(|ui| {
            ui.multiply_opacity(part);
            add(ui)
        })
        .inner
    })
    .inner
}

/// Opens and closes a part of a page smoothly.
pub fn reveal(ui: &mut Ui, name: &str, open: bool, add: impl FnOnce(&mut Ui)) {
    let id = ui.make_persistent_id(name);
    let mut state = CollapsingState::load_with_default_open(ui.ctx(), id, open);
    state.set_open(open);
    state.show_body_unindented(ui, add);
}

/// The time for a figure that changes all the time. None while the player is in the game: the
/// window may still be visible on a second screen.
pub fn figure_seconds(ctx: &egui::Context, time: f32) -> f32 {
    if ctx.input(|i| i.focused) {
        seconds(time)
    } else {
        0.0
    }
}

/// Moves to a new value instead of jumping there.
pub fn number(ctx: &egui::Context, id: Id, value: f64) -> f64 {
    if !value.is_finite() {
        return value;
    }
    let time = figure_seconds(ctx, 0.35);
    f64::from(ctx.animate_value_with_time(id, value as f32, time))
}

/// The size of a sign that pops up once it is there, as part of its full size.
pub fn pop(ui: &Ui, id: Id, there: bool) -> f32 {
    ease_over(ui.ctx().animate_bool_with_time(id, there, seconds(0.3)))
}

/// The line of a heartbeat, as in the icon of netlane. Across from 0 to 1, up from -1 to 1.
const BEAT: [(f32, f32); 9] = [
    (0.0, 0.0),
    (0.24, 0.0),
    (0.32, 0.28),
    (0.40, -0.35),
    (0.50, 1.0),
    (0.60, -0.9),
    (0.68, 0.22),
    (0.76, 0.0),
    (1.0, 0.0),
];

fn beat_height(at: f32) -> f32 {
    BEAT.windows(2)
        .find(|pair| at <= pair[1].0)
        .map_or(0.0, |pair| {
            let ((from, low), (to, high)) = (pair[0], pair[1]);
            egui::lerp(low..=high, ((at - from) / (to - from)).clamp(0.0, 1.0))
        })
}

/// Shows that netlane is working on something: a beat that runs along a line.
pub fn heartbeat(ui: &mut Ui, size: Vec2) {
    const STEPS: usize = 96;
    /// How much of the line is lit behind the beat.
    const TAIL: f32 = 0.45;
    let (rect, response) = ui.allocate_exact_size(size, Sense::hover());
    response.widget_info(|| WidgetInfo::new(WidgetType::ProgressIndicator));
    let inside = rect.shrink2(vec2(4.0, 5.0));
    let at = |part: f32| -> Pos2 {
        let y = inside.center().y - beat_height(part) * inside.height() / 2.0;
        pos2(egui::lerp(inside.x_range(), part), y)
    };
    let painter = ui.painter();
    let line: Vec<Pos2> = (0..=STEPS).map(|i| at(i as f32 / STEPS as f32)).collect();
    painter.add(Shape::line(line.clone(), Stroke::new(2.0, theme::RAISED)));
    if !allowed() {
        painter.add(Shape::line(line, Stroke::new(2.0, theme::GOOD)));
        return;
    }
    let time = ui.input(|i| i.time) as f32;
    // Runs out at the end before it begins again.
    let head = (time * 0.75).fract() * (1.0 + TAIL);
    for (index, pair) in line.windows(2).enumerate() {
        let part = index as f32 / STEPS as f32;
        let behind = head - part;
        if (0.0..TAIL).contains(&behind) {
            let strength = 1.0 - behind / TAIL;
            let color = theme::GOOD.gamma_multiply(strength);
            painter.line_segment([pair[0], pair[1]], Stroke::new(2.5, color));
        }
    }
    if head <= 1.0 {
        painter.circle_filled(at(head), 7.0, theme::GOOD.gamma_multiply(0.25));
        painter.circle_filled(at(head), 3.5, theme::GOOD);
    }
    ui.ctx().request_repaint_after(FRAME);
}

/// Grey rows in place of a list that is still loading.
pub fn skeleton(ui: &mut Ui, rows: usize, height: f32) {
    let time = ui.input(|i| i.time) as f32;
    for row in 0..rows {
        let size = vec2(ui.available_width(), height);
        let (rect, _) = ui.allocate_exact_size(size, Sense::hover());
        let strength = if allowed() {
            0.55 + 0.35 * (time * 3.2 - row as f32 * 0.7).sin()
        } else {
            0.7
        };
        ui.painter()
            .rect_filled(rect, 8.0, theme::RAISED.gamma_multiply(strength));
    }
    if allowed() {
        ui.ctx().request_repaint_after(FRAME);
    }
}

#[derive(Clone, Copy)]
struct Click {
    widget: Id,
    since: Instant,
    at: Pos2,
    on: Rect,
}

/// Answers every click on something with a wave from the pointer. Call it after the page.
pub fn clicks(ctx: &egui::Context) {
    const TIME: f32 = 0.4;
    /// Larger areas are no buttons, such as the dark ground behind a question.
    const TALLEST: f32 = 64.0;
    if !allowed() {
        return;
    }
    let id = Id::new("click wave");
    let clicked = ctx.interaction_snapshot(|snapshot| snapshot.clicked);
    let pointer = ctx.input(|i| i.pointer.interact_pos());
    if let Some(widget) = clicked
        && let Some(response) = ctx.read_response(widget)
        && let Some(at) = pointer
        && response.interact_rect.contains(at)
        && response.rect.height() <= TALLEST
    {
        let click = Click {
            widget,
            since: Instant::now(),
            at,
            on: response.interact_rect,
        };
        ctx.data_mut(|data| data.insert_temp(id, click));
    }
    let Some(click) = ctx.data(|data| data.get_temp::<Click>(id)) else {
        return;
    };
    let part = click.since.elapsed().as_secs_f32() / TIME;
    // What was clicked can be gone, for example when a page has changed.
    let still_there = ctx
        .read_response(click.widget)
        .is_some_and(|response| response.interact_rect == click.on);
    if part >= 1.0 || !still_there {
        ctx.data_mut(|data| data.remove::<Click>(id));
        return;
    }
    let reach = click.on.width().min(260.0);
    ctx.layer_painter(LayerId::new(Order::Foreground, id))
        .with_clip_rect(click.on.shrink(1.0))
        .circle_filled(
            click.at,
            egui::lerp(6.0..=reach, ease(part)),
            theme::TEXT.gamma_multiply((1.0 - part) * 0.22),
        );
    ctx.request_repaint();
}

/// A packet on its way from this PC to the server and back, as the distance from 0 to 1.
pub fn packets(ui: &Ui) -> Option<[f32; 2]> {
    const ROUND_TRIP: f32 = 4.0;
    if !in_use(ui) {
        return None;
    }
    ui.ctx().request_repaint_after(FRAME);
    let time = ui.input(|i| i.time) as f32 / ROUND_TRIP;
    Some([0.0, 0.35].map(|offset| {
        let part = (time + offset).fract() * 2.0;
        if part < 1.0 { part } else { 2.0 - part }
    }))
}

pub const fn faint(color: Color32) -> Color32 {
    Color32::from_rgba_premultiplied(color.r() / 4, color.g() / 4, color.b() / 4, 64)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn movements_begin_and_end_where_they_should() {
        for easing in [ease, ease_over] {
            assert!(easing(0.0).abs() < 1e-5 && easing(-1.0).abs() < 1e-5);
            assert!((easing(1.0) - 1.0).abs() < 1e-5 && (easing(9.0) - 1.0).abs() < 1e-5);
        }
        assert!(ease_over(0.7) > 1.0, "goes a little too far");
    }

    #[test]
    fn the_beat_starts_and_ends_on_the_line() {
        assert!(beat_height(0.0).abs() < 1e-6 && beat_height(1.0).abs() < 1e-6);
        assert!((beat_height(0.5) - 1.0).abs() < 1e-6);
        assert!(beat_height(0.6) < -0.8);
    }
}
