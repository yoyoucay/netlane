use std::sync::Arc;

use eframe::egui::{
    self, Color32, CornerRadius, FontData, FontDefinitions, FontFamily, FontId, FontTweak, Pos2,
    Shape, Stroke, TextStyle, Vec2, Visuals,
};
use netlane::{analysis::Segment, fonts::Face, gpu::Heat, i18n::tr, verdict::Quality};

use crate::motion;

pub const BACKGROUND: Color32 = Color32::from_rgb(0x12, 0x21, 0x2a);
pub const SURFACE: Color32 = Color32::from_rgb(0x18, 0x2a, 0x33);
pub const RAISED: Color32 = Color32::from_rgb(0x24, 0x3b, 0x47);
pub const LINE: Color32 = Color32::from_rgb(0x3d, 0x5a, 0x68);
pub const TEXT: Color32 = Color32::from_rgb(0xe6, 0xee, 0xf0);
pub const MUTED: Color32 = Color32::from_rgb(0xa3, 0xb7, 0xbf);

pub const SMALL: f32 = 13.0;
pub const BODY: f32 = 15.0;
pub const SECTION: f32 = 18.0;
pub const HEADLINE: f32 = 26.0;
pub const WELCOME: f32 = 40.0;

pub const GOOD: Color32 = Color32::from_rgb(0x5f, 0xc4, 0x8f);
pub const SLOW: Color32 = Color32::from_rgb(0xf0, 0xcf, 0x5a);
pub const BAD: Color32 = Color32::from_rgb(0xff, 0x7a, 0x66);

const STRONG_FAMILY: &str = "strong";

/// Validated as distinguishable for colour-blind viewers on `SURFACE`. Shapes repeat the meaning.
pub fn color(segment: Segment) -> Color32 {
    match segment {
        Segment::Lan => Color32::from_rgb(0xc9, 0x85, 0x00),
        Segment::Isp => Color32::from_rgb(0xd5, 0x51, 0x81),
        Segment::Remote => Color32::from_rgb(0x39, 0x87, 0xe5),
    }
}

/// Always shown next to the word or the height of the line, never as the only sign.
pub fn quality(quality: Quality) -> Color32 {
    match quality {
        Quality::Good => GOOD,
        Quality::Slow => SLOW,
        Quality::Bad => BAD,
    }
}

pub fn heat(heat: Heat) -> Color32 {
    quality(match heat {
        Heat::Cool => Quality::Good,
        Heat::Warm => Quality::Slow,
        Heat::Hot => Quality::Bad,
    })
}

pub fn name(segment: Segment) -> &'static str {
    match segment {
        Segment::Lan => tr("Your home"),
        Segment::Isp => tr("Your internet"),
        Segment::Remote => tr("To the game"),
    }
}

pub fn marker(segment: Segment, center: Pos2, radius: f32) -> Shape {
    let fill = color(segment);
    let ring = Stroke::new(2.0, SURFACE);
    match segment {
        Segment::Lan => Shape::Circle(egui::epaint::CircleShape {
            center,
            radius,
            fill,
            stroke: ring,
        }),
        Segment::Isp => {
            let r = radius * 0.9;
            Shape::convex_polygon(
                vec![
                    center + Vec2::new(-r, -r),
                    center + Vec2::new(r, -r),
                    center + Vec2::new(r, r),
                    center + Vec2::new(-r, r),
                ],
                fill,
                ring,
            )
        }
        Segment::Remote => Shape::convex_polygon(
            vec![
                center + Vec2::new(0.0, -radius * 1.2),
                center + Vec2::new(radius * 1.1, radius * 0.8),
                center + Vec2::new(-radius * 1.1, radius * 0.8),
            ],
            fill,
            ring,
        ),
    }
}

pub fn strong(size: f32) -> FontId {
    FontId::new(size, FontFamily::Name(STRONG_FAMILY.into()))
}

pub fn regular(size: f32) -> FontId {
    FontId::proportional(size)
}

/// A font by itself, to show what it looks like.
pub fn sample(face: Face) -> FontId {
    FontId::new(BODY, FontFamily::Name(face.name().into()))
}

/// Writes everything in this font.
pub fn set_face(ctx: &egui::Context, face: Face) {
    let mut fonts = FontDefinitions::default();
    let fallback = fonts
        .families
        .get(&FontFamily::Proportional)
        .cloned()
        .unwrap_or_default();
    let mut add = |family: FontFamily, key: String, bytes, scale| {
        let tweak = FontTweak {
            scale,
            ..FontTweak::default()
        };
        let data = FontData::from_static(bytes).tweak(tweak);
        fonts.font_data.insert(key.clone(), Arc::new(data));
        let mut list = vec![key];
        list.extend(fallback.iter().cloned());
        fonts.families.insert(family, list);
    };
    for face in Face::ALL {
        let family = FontFamily::Name(face.name().into());
        add(family, face.name().into(), face.regular(), face.scale());
    }
    let strong = FontFamily::Name(STRONG_FAMILY.into());
    add(
        FontFamily::Proportional,
        "regular".into(),
        face.regular(),
        face.scale(),
    );
    add(strong, STRONG_FAMILY.into(), face.strong(), face.scale());
    ctx.set_fonts(fonts);
}

pub fn install(ctx: &egui::Context) {
    set_face(ctx, Face::default());
    ctx.set_theme(egui::Theme::Dark);
    ctx.all_styles_mut(|style| {
        style.text_styles = [
            (TextStyle::Small, regular(SMALL)),
            (TextStyle::Body, regular(BODY)),
            (TextStyle::Button, regular(BODY)),
            (TextStyle::Heading, strong(SECTION)),
            (TextStyle::Monospace, FontId::monospace(SMALL)),
        ]
        .into();
        style.spacing.item_spacing = Vec2::new(10.0, 8.0);
        style.spacing.button_padding = Vec2::new(12.0, 6.0);
        style.spacing.interact_size.y = 30.0;
        // Buttons that move a little when used feel answered.
        style.animation_time = motion::seconds(motion::QUICK);
        style.visuals = visuals();
    });
}

fn visuals() -> Visuals {
    let mut visuals = Visuals::dark();
    visuals.panel_fill = BACKGROUND;
    visuals.window_fill = RAISED;
    visuals.window_stroke = Stroke::new(1.0, LINE);
    visuals.extreme_bg_color = SURFACE;
    visuals.faint_bg_color = SURFACE;
    visuals.override_text_color = Some(TEXT);
    visuals.weak_text_color = Some(MUTED);
    visuals.selection.bg_fill = LINE;
    visuals.selection.stroke = Stroke::new(2.0, TEXT);
    let corner = CornerRadius::same(6);
    let widgets = &mut visuals.widgets;
    for (state, fill, edge) in [
        (&mut widgets.noninteractive, BACKGROUND, LINE),
        (&mut widgets.inactive, RAISED, LINE),
        (&mut widgets.hovered, LINE, TEXT),
        (&mut widgets.active, LINE, TEXT),
        (&mut widgets.open, RAISED, MUTED),
    ] {
        state.bg_fill = fill;
        state.weak_bg_fill = fill;
        state.bg_stroke = Stroke::new(1.0, edge);
        state.corner_radius = corner;
    }
    visuals.widgets.hovered.expansion = 1.0;
    visuals.widgets.active.expansion = -1.0;
    visuals
}

pub fn primary(text: &str) -> egui::Button<'_> {
    egui::Button::new(
        egui::RichText::new(text)
            .font(strong(BODY))
            .color(BACKGROUND),
    )
    .fill(TEXT)
}

pub fn small(ui: &mut egui::Ui, text: &str) -> egui::Response {
    ui.label(egui::RichText::new(text).small().color(MUTED))
}

pub fn muted(ui: &mut egui::Ui, text: impl Into<String>) -> egui::Response {
    ui.add(egui::Label::new(egui::RichText::new(text).color(MUTED)).wrap())
}

pub fn heading(ui: &mut egui::Ui, text: &str, size: f32) -> egui::Response {
    ui.add(egui::Label::new(egui::RichText::new(text).font(strong(size))).wrap())
}
