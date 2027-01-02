//! Building blocks that all pages share.

use crate::{
    fonts::Face,
    i18n::tr,
    tips::{self, Tip},
};
use std::time::{Duration, Instant};

use eframe::egui::{
    self, Align2, Color32, CornerRadius, FontId, Id, Margin, Pos2, Rect, Response, RichText, Sense,
    Shape, Stroke, Ui, Vec2, WidgetInfo, WidgetType, emath::TSTransform, pos2, vec2,
};

use super::{
    motion::{self, FRAME, QUICK, in_use},
    theme,
};

/// A raised area that holds one topic, as wide as the page.
pub fn card<R>(ui: &mut Ui, add: impl FnOnce(&mut Ui) -> R) -> R {
    motion::enter(ui, |ui| {
        egui::Frame::new()
            .fill(theme::SURFACE)
            .stroke(Stroke::new(1.0, theme::RAISED))
            .corner_radius(CornerRadius::same(10))
            .inner_margin(Margin::same(18))
            .show(ui, |ui| {
                ui.set_width(ui.available_width());
                add(ui)
            })
            .inner
    })
}

/// One of several choices beside each other.
pub fn chip(ui: &mut Ui, on: bool, text: &str) -> Response {
    chip_in(ui, on, text, theme::regular(theme::BODY))
}

/// A choice of fonts, each written in itself. Returns true when another one was picked.
pub fn faces(ui: &mut Ui, current: &mut Face) -> bool {
    let before = *current;
    ui.horizontal_wrapped(|ui| {
        for face in Face::ALL {
            if chip_in(ui, *current == face, face.name(), theme::sample(face)).clicked() {
                *current = face;
            }
        }
    });
    *current != before
}

fn chip_in(ui: &mut Ui, on: bool, text: &str, font: FontId) -> Response {
    let galley = ui
        .painter()
        .layout_no_wrap(text.into(), font, Color32::PLACEHOLDER);
    let size = galley.size() + vec2(24.0, 12.0);
    let (rect, response) = ui.allocate_exact_size(size, Sense::click());
    response.widget_info(|| {
        WidgetInfo::selected(WidgetType::SelectableLabel, ui.is_enabled(), on, text)
    });
    let time = motion::seconds(QUICK);
    let picked = ui.ctx().animate_bool_with_time(response.id, on, time);
    let lit = response.hovered() || response.has_focus();
    let lit = ui
        .ctx()
        .animate_bool_with_time(response.id.with("lit"), lit, time);
    let fill = theme::BACKGROUND
        .lerp_to_gamma(theme::RAISED, lit)
        .lerp_to_gamma(theme::LINE, picked);
    let edge = theme::LINE.lerp_to_gamma(theme::GOOD, picked);
    let ink = theme::MUTED.lerp_to_gamma(theme::TEXT, picked.max(lit));
    let painter = ui.painter();
    painter.rect(
        rect,
        size.y / 2.0,
        fill,
        Stroke::new(1.0, edge),
        egui::StrokeKind::Inside,
    );
    painter.galley(rect.min + vec2(12.0, 6.0), galley, ink);
    response
}

/// An on/off switch with its text. The text can be clicked too.
pub fn switch(ui: &mut Ui, on: &mut bool, text: &str) -> Response {
    const SIZE: Vec2 = vec2(38.0, 22.0);
    ui.horizontal(|ui| {
        let (rect, mut response) = ui.allocate_exact_size(SIZE, Sense::click());
        let label = ui.add(
            egui::Label::new(RichText::new(text).color(theme::TEXT))
                .sense(Sense::click())
                .selectable(false),
        );
        if response.clicked() || label.clicked() {
            *on = !*on;
            response.mark_changed();
        }
        response
            .widget_info(|| WidgetInfo::selected(WidgetType::Checkbox, ui.is_enabled(), *on, text));
        let part = ui
            .ctx()
            .animate_bool_with_time(response.id, *on, motion::seconds(QUICK));
        let hovered = response.hovered() || label.hovered();
        let fill = theme::LINE.lerp_to_gamma(theme::GOOD, part);
        let edge = if hovered || response.has_focus() {
            Stroke::new(1.5, theme::TEXT)
        } else {
            Stroke::NONE
        };
        let radius = rect.height() / 2.0;
        ui.painter()
            .rect(rect, radius, fill, edge, egui::StrokeKind::Outside);
        let x = egui::lerp(rect.left() + radius..=rect.right() - radius, part);
        ui.painter()
            .circle_filled(pos2(x, rect.center().y), radius - 3.5, theme::TEXT);
        response
    })
    .inner
}

/// A small question mark that explains something, so that the page itself stays short.
pub fn hint(ui: &mut Ui, text: &str) {
    const RADIUS: f32 = 8.0;
    let (area, response) = ui.allocate_exact_size(Vec2::splat(22.0), Sense::click());
    let lit = response.hovered() || response.has_focus();
    let color = if lit { theme::TEXT } else { theme::MUTED };
    let painter = ui.painter();
    painter.circle_stroke(area.center(), RADIUS, Stroke::new(1.0, color));
    painter.text(
        area.center(),
        Align2::CENTER_CENTER,
        "?",
        theme::regular(theme::SMALL),
        color,
    );
    response.widget_info(|| WidgetInfo::labeled(WidgetType::Label, true, text));
    let show = |ui: &mut Ui| {
        ui.set_max_width(360.0);
        ui.label(text);
    };
    // Also for the keyboard, which cannot hover.
    if response.has_focus() {
        response.show_tooltip_ui(show);
    } else {
        response.on_hover_ui(show);
    }
}

pub fn switch_with_hint(ui: &mut Ui, on: &mut bool, text: &str, explanation: &str) -> Response {
    ui.horizontal(|ui| {
        let response = switch(ui, on, text);
        hint(ui, explanation);
        response
    })
    .inner
}

/// Opens the settings. Returns true when it was clicked.
pub fn gear(ui: &mut Ui, on: bool, name: &str, mut place: impl FnMut(Rect)) -> bool {
    const TEETH: usize = 8;
    let (area, response) = ui.allocate_exact_size(Vec2::splat(34.0), Sense::click());
    place(area);
    let lit = response.hovered() || response.has_focus();
    if on || lit {
        ui.painter().rect_filled(area, 6.0, theme::RAISED);
    }
    let color = if on {
        theme::GOOD
    } else if lit {
        theme::TEXT
    } else {
        theme::MUTED
    };
    let (center, line) = (area.center(), Stroke::new(2.0, color));
    for tooth in 0..TEETH {
        let way = Vec2::angled(std::f32::consts::TAU * tooth as f32 / TEETH as f32);
        let ends = [center + way * 6.5, center + way * 10.0];
        ui.painter().line_segment(ends, Stroke::new(3.5, color));
    }
    ui.painter().circle_stroke(center, 6.5, line);
    response.widget_info(|| WidgetInfo::selected(WidgetType::Button, true, on, name));
    response.on_hover_text(name).clicked()
}

/// A filled part of a line. `part` is between 0 and 1 and moves smoothly to a new value.
pub fn bar(ui: &mut Ui, id: Id, size: Vec2, part: f32, color: Color32) {
    let (rect, _) = ui.allocate_exact_size(size, Sense::hover());
    let part = ui.ctx().animate_value_with_time(
        id,
        part.clamp(0.0, 1.0),
        motion::figure_seconds(ui.ctx(), 0.6),
    );
    let radius = size.y / 2.0;
    ui.painter().rect_filled(rect, radius, theme::RAISED);
    if part > 0.0 {
        let width = (rect.width() * part).max(size.y);
        let filled = Rect::from_min_size(rect.min, vec2(width, size.y));
        ui.painter().rect_filled(filled, radius, color);
    }
}

/// Part of a circle, as a thick line. Angles are in turns, starting at the top, clockwise.
pub fn arc(painter: &egui::Painter, center: Pos2, radius: f32, turns: [f32; 2], stroke: Stroke) {
    let [from, to] = turns;
    if to <= from {
        return;
    }
    let steps = ((to - from) * 96.0).ceil().max(2.0) as usize;
    let points = (0..=steps)
        .map(|step| {
            let turn = egui::lerp(from..=to, step as f32 / steps as f32);
            center + radius * Vec2::angled((turn - 0.25) * std::f32::consts::TAU)
        })
        .collect();
    painter.add(Shape::line(points, stroke));
}

/// A ring that fills up, with text in its middle.
pub fn ring(ui: &mut Ui, part: f32, text: &str) {
    const SIZE: f32 = 132.0;
    let (rect, response) = ui.allocate_exact_size(Vec2::splat(SIZE), Sense::hover());
    let radius = SIZE / 2.0 - 8.0;
    let part = part.clamp(0.0, 1.0);
    let painter = ui.painter();
    painter.circle_stroke(rect.center(), radius, Stroke::new(8.0, theme::RAISED));
    arc(
        painter,
        rect.center(),
        radius,
        [0.0, part],
        Stroke::new(8.0, theme::GOOD),
    );
    let end = rect.center() + radius * Vec2::angled((part - 0.25) * std::f32::consts::TAU);
    painter.circle_filled(end, 12.0, motion::faint(theme::GOOD));
    painter.circle_filled(end, 6.0, theme::TEXT);
    painter.text(
        rect.center(),
        Align2::CENTER_CENTER,
        text,
        theme::strong(theme::HEADLINE),
        theme::TEXT,
    );
    response.widget_info(|| WidgetInfo::labeled(WidgetType::ProgressIndicator, true, text));
}

/// A dot that breathes while the window is in use.
pub fn pulse(ui: &mut Ui, color: Color32) {
    let (rect, _) = ui.allocate_exact_size(Vec2::splat(22.0), Sense::hover());
    if in_use(ui) {
        let time = ui.input(|i| i.time) as f32;
        let part = (time * 0.6).fract();
        ui.painter().circle_filled(
            rect.center(),
            egui::lerp(5.0..=11.0, part),
            color.gamma_multiply((1.0 - part) * 0.45),
        );
        ui.ctx().request_repaint_after(FRAME);
    }
    ui.painter().circle_filled(rect.center(), 5.0, color);
}

pub enum Step<'a> {
    Waiting,
    Running,
    /// The result, and whether it is fine.
    Done(&'a str, bool),
}

/// One line of a list that is worked through.
pub fn step(ui: &mut Ui, name: &str, state: &Step<'_>) {
    ui.horizontal(|ui| {
        let (rect, _) = ui.allocate_exact_size(Vec2::splat(24.0), Sense::hover());
        let center = rect.center();
        // A line without a name only ever shows a result, so there is nothing to appear.
        let there = name.is_empty() || matches!(state, Step::Done(..));
        let size = motion::pop(ui, ui.id().with(("step", name)), there);
        let painter = ui.painter();
        match state {
            Step::Waiting => {
                painter.circle_stroke(center, 8.0, Stroke::new(2.0, theme::LINE));
            }
            Step::Running => {
                let turn = ui.input(|i| i.time) as f32;
                let stroke = Stroke::new(2.5, theme::TEXT);
                arc(painter, center, 8.0, [turn, turn + 0.7], stroke);
                ui.ctx().request_repaint_after(FRAME);
            }
            Step::Done(_, fine) => {
                let color = if *fine { theme::GOOD } else { theme::SLOW };
                painter.circle_filled(center, 10.0 * size, color);
                if size < 0.8 {
                    // The sign follows once there is room for it.
                } else if *fine {
                    tick(painter, center);
                } else {
                    let line = Stroke::new(2.5, theme::BACKGROUND);
                    painter.line_segment([center - vec2(0.0, 5.0), center + vec2(0.0, 1.0)], line);
                    painter.circle_filled(center + vec2(0.0, 4.5), 1.6, theme::BACKGROUND);
                }
            }
        }
        match state {
            Step::Done(result, _) => {
                let text = RichText::new(*result).font(theme::strong(theme::BODY));
                ui.add(egui::Label::new(text).wrap());
            }
            Step::Running => {
                ui.label(name);
            }
            Step::Waiting => {
                ui.label(RichText::new(name).color(theme::MUTED));
            }
        }
    });
}

/// The sign for "done" or "picked", on a bright ground.
pub fn tick(painter: &egui::Painter, center: Pos2) {
    let points = [(-4.0, 0.5), (-1.0, 3.5), (4.5, -3.0)];
    let points = points.map(|(x, y)| center + vec2(x, y)).to_vec();
    painter.add(Shape::line(points, Stroke::new(2.5, theme::BACKGROUND)));
}

/// "Close 2 programs", for the button that does it.
pub fn close_label(count: usize) -> String {
    match count {
        0 => tr("Close programs").into(),
        1 => tr("Close 1 program").into(),
        count => tr!("Close {count} programs", count = count),
    }
}

const TOAST_TIME: Duration = Duration::from_secs(4);

fn toasts_id() -> Id {
    Id::new("toasts")
}

/// What the player can do, with a button where a page of netlane helps.
pub fn tips(ui: &mut Ui, tips: &[Tip]) -> Option<tips::Step> {
    let mut picked = None;
    ui.spacing_mut().item_spacing.y = 10.0;
    for tip in tips {
        step(ui, "", &Step::Done(&tip.text, tip.fine));
        let label = match tip.step {
            Some(tips::Step::FindServer) => tr("Open Servers"),
            Some(tips::Step::Test) => tr("Open Test"),
            Some(tips::Step::Programs) => tr("Open PC"),
            None => continue,
        };
        ui.horizontal(|ui| {
            ui.add_space(34.0);
            if ui.button(label).clicked() {
                picked = tip.step;
            }
        });
    }
    picked
}

/// A small cross for the end of a row, where words have no room.
pub fn cross(ui: &mut Ui, what: &str) -> Response {
    const ARM: f32 = 4.0;
    let (area, response) = ui.allocate_exact_size(Vec2::splat(22.0), Sense::click());
    let active = response.hovered() || response.has_focus();
    if active {
        let corners = CornerRadius::same(6);
        ui.painter().rect_filled(area, corners, theme::RAISED);
    }
    let color = if active { theme::TEXT } else { theme::MUTED };
    for side in [-1.0, 1.0] {
        let arm = Vec2::new(ARM, ARM * side);
        let ends = [area.center() - arm, area.center() + arm];
        ui.painter().line_segment(ends, Stroke::new(1.5, color));
    }
    response.widget_info(|| egui::WidgetInfo::labeled(egui::WidgetType::Button, true, what));
    response.on_hover_text(what)
}

/// Asks before something is deleted. `None` as long as there is no answer.
pub fn confirm(ctx: &egui::Context, title: &str, text: &str, button: &str) -> Option<bool> {
    let mut answer = None;
    let frame = egui::Frame::popup(&ctx.global_style()).inner_margin(20);
    let modal = egui::Modal::new(Id::new("confirm")).frame(frame);
    let modal = modal.show(ctx, |ui| {
        ui.set_width(420.0);
        theme::heading(ui, title, theme::SECTION);
        ui.label(text);
        ui.add_space(6.0);
        ui.horizontal(|ui| {
            if ui.button(button).clicked() {
                answer = Some(true);
            }
            if ui.button(tr("Cancel")).clicked() {
                answer = Some(false);
            }
        });
    });
    answer.or_else(|| modal.should_close().then_some(false))
}

/// Confirms something that the player just did, for a few seconds.
pub fn toast(ctx: &egui::Context, text: impl Into<String>) {
    let entry = (Instant::now(), text.into());
    ctx.data_mut(|data| {
        let list: &mut Vec<(Instant, String)> = data.get_temp_mut_or_default(toasts_id());
        // Only the newest matters if something is clicked repeatedly.
        list.retain(|(_, text)| *text != entry.1);
        list.push(entry);
    });
}

pub fn show_toasts(ctx: &egui::Context) {
    let list = ctx.data_mut(|data| {
        let list: &mut Vec<(Instant, String)> = data.get_temp_mut_or_default(toasts_id());
        list.retain(|(since, _)| since.elapsed() < TOAST_TIME);
        list.clone()
    });
    if list.is_empty() {
        return;
    }
    egui::Area::new(toasts_id())
        .order(egui::Order::Foreground)
        .anchor(Align2::CENTER_BOTTOM, vec2(0.0, -48.0))
        .interactable(false)
        .default_width(560.0)
        .show(ctx, |ui| {
            for (since, text) in list {
                let age = since.elapsed().as_secs_f32();
                let left = TOAST_TIME.as_secs_f32() - age;
                let part = (age / QUICK).min(left / 0.5).clamp(0.0, 1.0);
                let below = if motion::allowed() {
                    (1.0 - part) * 24.0
                } else {
                    0.0
                };
                let moved = TSTransform::from_translation(vec2(0.0, below));
                ui.with_visual_transform(moved, |ui| {
                    ui.scope(|ui| {
                        ui.set_opacity(part);
                        egui::Frame::new()
                            .fill(theme::TEXT)
                            .corner_radius(CornerRadius::same(8))
                            .inner_margin(Margin::symmetric(16, 10))
                            .show(ui, |ui| {
                                ui.label(
                                    RichText::new(text)
                                        .font(theme::strong(theme::BODY))
                                        .color(theme::BACKGROUND),
                                );
                            });
                    });
                });
            }
        });
    ctx.request_repaint_after(FRAME);
}

/// The page menu. A marker glides to the page that is picked.
pub fn tabs<T: Copy + PartialEq>(ui: &mut Ui, current: T, pages: &[(T, &str, &str)]) -> Option<T> {
    tabs_with_places(ui, current, pages, |_, _| {})
}

/// The same, and tells where each tab is.
pub fn tabs_with_places<T: Copy + PartialEq>(
    ui: &mut Ui,
    current: T,
    pages: &[(T, &str, &str)],
    mut place: impl FnMut(T, Rect),
) -> Option<T> {
    let mut picked = None;
    let mut marked = None;
    for &(page, name, hint) in pages {
        let font = theme::strong(theme::SECTION);
        let galley = ui
            .painter()
            .layout_no_wrap(name.into(), font, Color32::PLACEHOLDER);
        let size = galley.size() + vec2(20.0, 16.0);
        let (rect, response) = ui.allocate_exact_size(size, Sense::click());
        place(page, rect);
        let response = response.on_hover_text(hint);
        response.widget_info(|| {
            WidgetInfo::selected(WidgetType::SelectableLabel, true, page == current, name)
        });
        let hovered = response.hovered() || response.has_focus();
        let part = ui
            .ctx()
            .animate_bool_with_time(response.id, hovered, motion::seconds(QUICK));
        ui.painter()
            .rect_filled(rect, 6.0, theme::RAISED.gamma_multiply(part));
        let color = if page == current {
            marked = Some(rect);
            theme::TEXT
        } else {
            theme::MUTED.lerp_to_gamma(theme::TEXT, part)
        };
        ui.painter()
            .galley(rect.min + vec2(10.0, 8.0), galley, color);
        if response.clicked() {
            picked = Some(page);
        }
    }
    if let Some(rect) = marked {
        let id = ui.id().with("marker");
        let glide = |name, to| {
            ui.ctx()
                .animate_value_with_time(id.with(name), to, motion::seconds(QUICK))
        };
        let (left, right) = (
            glide("left", rect.left() + 10.0),
            glide("right", rect.right() - 10.0),
        );
        let y = rect.bottom() - 1.0;
        ui.painter().rect_filled(
            Rect::from_min_max(pos2(left, y - 3.0), pos2(right, y)),
            1.5,
            theme::GOOD,
        );
    }
    picked
}
