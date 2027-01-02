//! Shows new players what each page is for. Everything but the part in question is dimmed.

use eframe::egui::{
    self, Align2, Area, Color32, CornerRadius, Id, Key, Label, Modifiers, Order, Rect, Sense,
    Stroke, StrokeKind, pos2, vec2,
};
use netlane::i18n::tr;

use crate::{app::Page, motion, theme};

/// Parts of the window that the tour points at.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Place {
    Game,
    Tab(Page),
    Feedback,
}

/// Call it while the part is drawn, so that the tour finds it.
pub fn mark(ctx: &egui::Context, place: Place, area: Rect) {
    ctx.data_mut(|data| data.insert_temp(Id::new(("tour", place)), area));
}

struct Stop {
    place: Place,
    title: &'static str,
    text: &'static str,
}

fn stops() -> [Stop; 9] {
    [
        Stop {
            place: Place::Game,
            title: tr("Choose your game"),
            text: tr(
                "Netlane finds most games as soon as they open. If yours isn't found, choose or add it here.",
            ),
        },
        Stop {
            place: Place::Tab(Page::Live),
            title: tr("Live"),
            text: tr(
                "Watch your ping while you play. The line shows whether lag comes from your home, your internet or the game server.",
            ),
        },
        Stop {
            place: Place::Tab(Page::Servers),
            title: tr("Servers"),
            text: tr(
                "Find the server nearest to you, then choose it in your game. This often lowers the ping the most.",
            ),
        },
        Stop {
            place: Place::Tab(Page::Test),
            title: tr("Test"),
            text: tr(
                "Start a test while your game lags. After about 35 seconds, you see the cause and what you can do.",
            ),
        },
        Stop {
            place: Place::Tab(Page::Fix),
            title: tr("Optimize"),
            text: tr(
                "See what lowers your ping, and give your game priority. You can undo the changes to your PC here.",
            ),
        },
        Stop {
            place: Place::Tab(Page::Gpu),
            title: tr("PC"),
            text: tr(
                "See how warm your graphics card is and which programs slow your PC down. Close the ones you don't need.",
            ),
        },
        Stop {
            place: Place::Tab(Page::History),
            title: tr("History"),
            text: tr(
                "See how your games went and at which hours they lag. You can also save a report for your internet provider.",
            ),
        },
        Stop {
            place: Place::Tab(Page::Settings),
            title: tr("Settings"),
            text: if cfg!(windows) {
                tr(
                    "Choose messages, the overlay, the language and the look of Netlane behind the gear.",
                )
            } else {
                tr("Choose the language and the look of Netlane behind the gear.")
            },
        },
        Stop {
            place: Place::Feedback,
            title: tr("Feedback"),
            text: tr(
                "Report a problem or share an idea here. To see this tour again, select Tour at the bottom left.",
            ),
        },
    ]
}

#[derive(Default)]
pub struct Tour {
    /// The stop that is shown, while the tour runs.
    at: Option<usize>,
    /// The stop that has just begun, so that its page opens once.
    begun: bool,
}

enum Go {
    On,
    Back,
    End,
}

impl Tour {
    pub fn start(&mut self) {
        self.go_to(Some(0));
    }

    fn go_to(&mut self, stop: Option<usize>) {
        self.at = stop;
        self.begun = true;
    }

    /// Part of the line at the bottom of every page.
    pub fn show_button(&mut self, ui: &mut egui::Ui) {
        let text = egui::RichText::new(tr("Tour")).small();
        if ui
            .add(egui::Button::new(text).frame_when_inactive(false))
            .on_hover_text(tr("See what each page is for"))
            .clicked()
        {
            self.start();
        }
    }

    /// Draws above the page, and returns the page that has to open behind it.
    pub fn show(&mut self, ctx: &egui::Context) -> Option<Page> {
        let at = self.at?;
        let stops = stops();
        let stop = stops.get(at)?;
        let begun = std::mem::take(&mut self.begun);
        let window = ctx.content_rect();
        let marked: Option<Rect> = ctx.data(|data| data.get_temp(Id::new(("tour", stop.place))));
        let spot = glide(ctx, marked.unwrap_or(window).expand(4.0).intersect(window));
        dim(ctx, window, spot);
        let keys = ctx.input_mut(|input| {
            let mut pressed = |key| input.consume_key(Modifiers::NONE, key);
            if pressed(Key::Escape) {
                Some(Go::End)
            } else if pressed(Key::ArrowRight) {
                Some(Go::On)
            } else if pressed(Key::ArrowLeft) {
                Some(Go::Back)
            } else {
                None
            }
        });
        match show_card(ctx, window, spot, stop, [at, stops.len()], begun).or(keys) {
            None => {}
            Some(Go::On) if at + 1 < stops.len() => self.go_to(Some(at + 1)),
            Some(Go::Back) => self.go_to(Some(at.saturating_sub(1))),
            Some(Go::On) => {
                self.go_to(None);
                return Some(Page::Live);
            }
            Some(Go::End) => self.go_to(None),
        }
        match stop.place {
            Place::Tab(page) if begun => Some(page),
            _ => None,
        }
    }
}

/// Moves from the last place to the new one.
fn glide(ctx: &egui::Context, to: Rect) -> Rect {
    const TIME: f32 = 0.25;
    let side = |name: &str, to: f32| {
        ctx.animate_value_with_time(Id::new("tour spot").with(name), to, motion::seconds(TIME))
    };
    Rect::from_min_max(
        pos2(side("left", to.left()), side("top", to.top())),
        pos2(side("right", to.right()), side("bottom", to.bottom())),
    )
}

/// Covers the window except for one spot, and takes all clicks.
fn dim(ctx: &egui::Context, window: Rect, spot: Rect) {
    let veil = Area::new(Id::new("tour veil"))
        .order(Order::Foreground)
        .fixed_pos(window.min);
    veil.show(ctx, |ui| {
        ui.allocate_rect(window, Sense::click_and_drag());
        let shade = Color32::from_black_alpha(165);
        for part in [
            window.with_max_y(spot.top()),
            window.with_min_y(spot.bottom()),
            Rect::from_min_max(pos2(window.left(), spot.top()), spot.left_bottom()),
            Rect::from_min_max(spot.right_top(), pos2(window.right(), spot.bottom())),
        ] {
            ui.painter().rect_filled(part, 0.0, shade);
        }
        ui.painter().rect_stroke(
            spot,
            CornerRadius::same(6),
            Stroke::new(2.0, theme::GOOD),
            StrokeKind::Inside,
        );
    });
}

fn show_card(
    ctx: &egui::Context,
    window: Rect,
    spot: Rect,
    stop: &Stop,
    [at, count]: [usize; 2],
    begun: bool,
) -> Option<Go> {
    const WIDTH: f32 = 360.0;
    const AWAY: f32 = 14.0;
    const EDGE: f32 = 12.0;
    let frame = egui::Frame::popup(&ctx.global_style()).inner_margin(18);
    let whole = WIDTH + 2.0 * 18.0;
    let right = (window.right() - whole - EDGE).max(window.left() + EDGE);
    let left = (spot.center().x - whole / 2.0).clamp(window.left() + EDGE, right);
    let (pivot, top) = if spot.center().y < window.center().y {
        (Align2::LEFT_TOP, spot.bottom() + AWAY)
    } else {
        (Align2::LEFT_BOTTOM, spot.top() - AWAY)
    };
    let card = Area::new(Id::new("tour card"))
        .order(Order::Tooltip)
        .pivot(pivot)
        .fixed_pos(pos2(left, top));
    let mut go = None;
    card.show(ctx, |ui| {
        frame.show(ui, |ui| {
            ui.set_width(WIDTH);
            theme::small(
                ui,
                &netlane::tr!("{number} of {count}", number = at + 1, count = count),
            );
            theme::heading(ui, stop.title, theme::SECTION);
            ui.add(Label::new(stop.text).wrap());
            ui.add_space(8.0);
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing = vec2(8.0, 0.0);
                let last = at + 1 == count;
                let text = if last {
                    tr("Finish tour")
                } else {
                    tr("Show next")
                };
                let next = ui.add(theme::primary(text));
                if begun {
                    // Enter and the space bar go on.
                    next.request_focus();
                }
                if next.clicked() {
                    go = Some(Go::On);
                }
                if at > 0 && ui.button(tr("Show previous")).clicked() {
                    go = Some(Go::Back);
                }
                if !last && ui.button(tr("End tour")).clicked() {
                    go = Some(Go::End);
                }
            });
        });
    });
    go
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_tour_has_a_beginning_and_an_end() {
        let ctx = egui::Context::default();
        theme::install(&ctx);
        let mut tour = Tour::default();
        let mut pages = Vec::new();
        let mut press = |tour: &mut Tour, key: Option<Key>| {
            let events = key.map(|key| egui::Event::Key {
                key,
                physical_key: None,
                pressed: true,
                repeat: false,
                modifiers: Modifiers::NONE,
            });
            let input = egui::RawInput {
                events: events.into_iter().collect(),
                ..Default::default()
            };
            let _ = ctx.run_ui(input, |ui| pages.extend(tour.show(ui.ctx())));
        };
        press(&mut tour, None);
        tour.start();
        press(&mut tour, Some(Key::ArrowLeft));
        assert_eq!(tour.at, Some(0));
        for _ in 0..stops().len() {
            press(&mut tour, Some(Key::ArrowRight));
        }
        assert_eq!(tour.at, None);
        tour.start();
        press(&mut tour, Some(Key::Escape));
        assert_eq!(tour.at, None);
        let all = [
            Page::Live,
            Page::Servers,
            Page::Test,
            Page::Fix,
            Page::Gpu,
            Page::History,
            Page::Settings,
            Page::Live,
        ];
        assert_eq!(pages, all);
    }
}
