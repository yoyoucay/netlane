//! Pictures for the stops on the road, drawn as shapes so that no image files are needed.

use eframe::egui::{Color32, Painter, Pos2, Rect, Stroke, StrokeKind, vec2};

use crate::theme;

#[derive(Clone, Copy)]
pub enum Icon {
    Computer,
    Router,
    Tower,
    Server,
}

const HALF: f32 = 15.0;

/// Clears the road behind the icon, then draws it centred on `at`.
pub fn draw(painter: &Painter, at: Pos2, icon: Icon) {
    let color = theme::TEXT;
    let line = Stroke::new(2.0, color);
    let point = |x: f32, y: f32| at + vec2(x, y);
    let area = |left: f32, top: f32, right: f32, bottom: f32| {
        Rect::from_min_max(point(left, top), point(right, bottom))
    };
    let frame = |rect: Rect| {
        painter.rect(rect, 2.0, theme::BACKGROUND, line, StrokeKind::Inside);
    };
    let segment = |from: Pos2, to: Pos2| {
        painter.line_segment([from, to], line);
    };
    let dot = |x: f32, y: f32| {
        painter.circle_filled(point(x, y), 1.8, color);
    };

    painter.rect_filled(
        Rect::from_center_size(at, vec2(HALF * 2.0 + 14.0, HALF * 2.0 + 4.0)),
        0.0,
        theme::BACKGROUND,
    );
    match icon {
        Icon::Computer => {
            frame(area(-HALF, -13.0, HALF, 7.0));
            segment(point(0.0, 7.0), point(0.0, 13.0));
            segment(point(-7.0, 13.0), point(7.0, 13.0));
        }
        Icon::Router => {
            segment(point(-9.0, 1.0), point(-9.0, -13.0));
            segment(point(9.0, 1.0), point(9.0, -13.0));
            frame(area(-HALF, 1.0, HALF, 12.0));
            for x in [-8.0, -2.0, 4.0] {
                dot(x, 6.5);
            }
        }
        Icon::Tower => {
            segment(point(0.0, -8.0), point(-8.0, 14.0));
            segment(point(0.0, -8.0), point(8.0, 14.0));
            segment(point(-5.0, 5.0), point(5.0, 5.0));
            painter.circle_filled(point(0.0, -8.0), 3.0, color);
            for side in [-1.0, 1.0] {
                for reach in [7.0, 12.0] {
                    wave(painter, point(0.0, -8.0), side * reach, color);
                }
            }
        }
        Icon::Server => {
            for top in [-14.0, -4.0, 6.0] {
                frame(area(-13.0, top, 13.0, top + 9.0));
                dot(-7.0, top + 4.5);
                segment(point(1.0, top + 4.5), point(8.0, top + 4.5));
            }
        }
    }
}

/// Part of a circle around `center`, opening to the side given by the sign of `radius`.
fn wave(painter: &Painter, center: Pos2, radius: f32, color: Color32) {
    const STEPS: i32 = 6;
    let points = (-STEPS..=STEPS)
        .map(|step| {
            let angle = step as f32 / STEPS as f32 * 0.8;
            center + vec2(radius * angle.cos(), radius.abs() * angle.sin())
        })
        .collect();
    painter.line(points, Stroke::new(2.0, color));
}
