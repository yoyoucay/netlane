use chrono::Local;
use eframe::egui::{self, Align2, CornerRadius, Rect, RichText, Sense, Stroke, pos2, vec2};
use netlane::{
    analysis::times,
    daytime::Day,
    gpu::Heat,
    i18n::tr,
    provider,
    session::{self, Blame, Session},
    sys,
    verdict::Quality,
    week::Week,
};

use crate::{Side, motion, remembered, sides, theme, widgets};

#[derive(Default)]
pub struct History {
    /// `None` until the page is opened, and after something was added.
    sessions: Option<std::result::Result<Vec<Session>, String>>,
    problem: Option<String>,
    /// What the player is asked about.
    deleting: Option<Deleting>,
}

enum Deleting {
    One(Session),
    All,
}

impl History {
    pub fn add(&mut self, session: &Session) {
        self.problem = session::save(session).err().map(remembered);
        self.sessions = None;
    }

    pub fn show(&mut self, ui: &mut egui::Ui) {
        let sessions = self
            .sessions
            .get_or_insert_with(|| session::load().map_err(remembered))
            .clone();
        sides(ui, |ui, side| match (&sessions, side) {
            (Err(error), Side::Left) => {
                theme::heading(ui, tr("We couldn't read your history"), theme::HEADLINE);
                theme::muted(ui, error.as_str());
            }
            (Ok(sessions), Side::Left) => {
                if let Some(problem) = &self.problem {
                    ui.label(tr("We couldn't save your last game to the history."));
                    theme::muted(ui, problem);
                }
                let Some(last) = sessions.first() else {
                    theme::heading(ui, tr("No games in your history yet"), theme::HEADLINE);
                    theme::muted(
                        ui,
                        tr(
                            "Play a game while Netlane is running. After you close it, the result appears here.",
                        ),
                    );
                    return;
                };
                widgets::card(ui, |ui| show_last(ui, last));
                ui.add_space(14.0);
                widgets::card(ui, |ui| show_week(ui, &Week::of(sessions, Local::now())));
                ui.add_space(14.0);
                let day = Day::of(sessions, Local::now());
                widgets::card(ui, |ui| show_daytime(ui, &day));
                ui.add_space(14.0);
                widgets::card(ui, |ui| show_provider(ui, sessions));
            }
            (Ok(sessions), Side::Right) if !sessions.is_empty() => {
                widgets::card(ui, |ui| self.show_all(ui, sessions));
                ui.add_space(14.0);
                self.show_delete(ui);
            }
            (_, Side::Right) => {}
        });
        self.ask(ui.ctx());
    }

    fn show_all(&mut self, ui: &mut egui::Ui, sessions: &[Session]) {
        const SHOWN: usize = 50;
        let mut removed = None;
        theme::heading(ui, tr("Played games"), theme::SECTION);
        egui::Grid::new("sessions")
            .num_columns(5)
            .spacing([18.0, 8.0])
            .show(ui, |ui| {
                for title in [
                    tr("Date"),
                    tr("Game"),
                    tr("Length"),
                    tr("Ping"),
                    tr("Lag"),
                    tr("FPS"),
                    tr("Card"),
                    "",
                ] {
                    ui.label(RichText::new(title).color(theme::MUTED));
                }
                ui.end_row();
                for session in sessions.iter().take(SHOWN) {
                    ui.label(date(session));
                    ui.label(&session.game);
                    ui.label(session.length());
                    match session.ping {
                        Some(ping) => ui
                            .label(
                                RichText::new(netlane::analysis::ms(ping))
                                    .color(theme::quality(Quality::of(ping))),
                            )
                            .on_hover_text(if session.to_server {
                                tr("To the game server")
                            } else {
                                tr("To the internet, because the game didn't show its server")
                            }),
                        None => ui.label(tr("no answer")),
                    };
                    ui.label(match session.lagged() {
                        0 => tr("none").into(),
                        count => netlane::analysis::times(count),
                    })
                    .on_hover_text(session.lag_in_words());
                    match (session.pictures, session.fps_in_words()) {
                        (Some(pictures), Some(text)) => ui
                            .label(format!("{:.0}", pictures.average))
                            .on_hover_text(text),
                        _ => ui.label(""),
                    };
                    match session.hottest {
                        Some(degrees) => {
                            let heat = theme::heat(Heat::of(degrees));
                            ui.label(RichText::new(format!("{degrees:.0} °C")).color(heat))
                        }
                        None => ui.label(""),
                    };
                    if widgets::cross(ui, tr("Delete game")).clicked() {
                        removed = Some(session.clone());
                    }
                    ui.end_row();
                }
            });
        if let Some(session) = removed {
            self.deleting = Some(Deleting::One(session));
        }
    }

    fn show_delete(&mut self, ui: &mut egui::Ui) {
        if ui.button(tr("Delete history")).clicked() {
            self.deleting = Some(Deleting::All);
        }
        theme::muted(
            ui,
            tr("Your history is stored only on this PC. Nothing is sent."),
        );
    }

    fn ask(&mut self, ctx: &egui::Context) {
        let Some(deleting) = &self.deleting else {
            return;
        };
        let (title, text, button) = match deleting {
            Deleting::One(session) => (
                tr("Delete this game from your history?"),
                tr!(
                    "{game}, {date}. This can't be undone.",
                    game = session.game,
                    date = date(session)
                ),
                tr("Delete game"),
            ),
            Deleting::All => (
                tr("Delete your whole history?"),
                tr("All played games and their results are deleted. This can't be undone.").into(),
                tr("Delete history"),
            ),
        };
        let Some(confirmed) = widgets::confirm(ctx, title, &text, button) else {
            return;
        };
        if confirmed {
            let (result, done) = match deleting {
                Deleting::One(session) => (
                    session::delete(session),
                    tr("Game deleted from your history"),
                ),
                Deleting::All => (session::delete_all(), tr("History deleted")),
            };
            let message = match result {
                Ok(()) => done.to_owned(),
                Err(error) => tr!(
                    "We couldn't delete this. {reason}",
                    reason = remembered(error)
                ),
            };
            widgets::toast(ctx, message);
            self.sessions = None;
        }
        self.deleting = None;
    }
}

fn date(session: &Session) -> String {
    session.start().map_or_else(String::new, |start| {
        start.format(tr("%d %b, %H:%M")).to_string()
    })
}

fn show_last(ui: &mut egui::Ui, last: &Session) {
    let title = tr!(
        "Last game: {game}, {length}",
        game = last.game,
        length = last.length()
    );
    theme::heading(ui, &title, theme::HEADLINE);
    ui.label(last.lag_in_words());
    if let Some(fps) = last.fps_in_words() {
        ui.label(fps);
    }
    if let Some((blame, text)) = last.blame() {
        theme::muted(ui, text);
        if blame == Blame::Pc {
            return;
        }
    }
    let advice = match last.main_cause() {
        None => return,
        Some(netlane::analysis::Segment::Lan) => {
            tr("Use a network cable if you can, or move closer to your router.")
        }
        Some(netlane::analysis::Segment::Isp) => {
            tr("Pause downloads and videos while you play, including on other devices.")
        }
        Some(netlane::analysis::Segment::Remote) => tr("Choose another server in the game."),
    };
    theme::muted(ui, advice);
}

fn show_week(ui: &mut egui::Ui, week: &Week) {
    theme::heading(ui, tr("Last 7 days"), theme::SECTION);
    ui.label(week.in_words());
    if let Some((text, fine)) = week.compared() {
        widgets::step(ui, "", &widgets::Step::Done(text, fine));
    }
}

fn show_provider(ui: &mut egui::Ui, sessions: &[Session]) {
    theme::heading(ui, tr("Report for your internet provider"), theme::SECTION);
    theme::muted(
        ui,
        tr(
            "A page with the lag of the last 30 days, to print or send. It doesn't name your games or your address. Nothing is sent by Netlane.",
        ),
    );
    ui.add_space(4.0);
    if ui.button(tr("Save report")).clicked() {
        let message = match provider::save(sessions, Local::now()) {
            Ok(path) => {
                // The page is saved, so it can still be opened by hand.
                if let Err(error) = sys::open_file(&path) {
                    remembered(error);
                }
                tr!("Report saved as {path}", path = path.display())
            }
            Err(error) => remembered(error),
        };
        widgets::toast(ui.ctx(), message);
    }
}

fn show_daytime(ui: &mut egui::Ui, day: &Day) {
    theme::heading(ui, tr("Lag by time of day"), theme::SECTION);
    let (answer, fine) = day.in_words();
    if !day.is_known() {
        theme::muted(ui, answer);
        return;
    }
    widgets::step(ui, "", &widgets::Step::Done(&answer, fine));
    ui.add_space(6.0);
    draw_hours(ui, day);
    theme::muted(
        ui,
        tr(
            "Lag per hour of play in the last 30 days. Hours without a bar have too little play time.",
        ),
    );
}

/// One bar for each hour of the day. The mouse over it says more.
fn draw_hours(ui: &mut egui::Ui, day: &Day) {
    const HEIGHT: f32 = 150.0;
    const LEFT: f32 = 34.0;
    const BOTTOM: f32 = 24.0;
    const TOP: f32 = 10.0;
    const GAP: f32 = 2.0;
    let size = vec2(ui.available_width(), HEIGHT);
    let (area, _) = ui.allocate_exact_size(size, Sense::hover());
    let painter = ui.painter_at(area);
    let plot = Rect::from_min_max(area.min + vec2(LEFT, TOP), area.max - vec2(0.0, BOTTOM));
    let known = day.hours.iter().filter(|hour| hour.is_known());
    let most = known.map(|hour| hour.per_hour()).fold(0.0, f64::max);
    // Never so fine that one lag in a long evening looks like a mountain.
    // Even, so that the middle line is a whole number too.
    let top = (most.max(4.0) / 2.0).ceil() * 2.0;
    let label = |at, align, text: String| {
        painter.text(at, align, text, theme::regular(theme::SMALL), theme::MUTED);
    };
    for value in [0.0, top / 2.0, top] {
        let y = egui::lerp(plot.bottom()..=plot.top(), (value / top) as f32);
        painter.hline(plot.x_range(), y, Stroke::new(1.0, theme::RAISED));
        let at = pos2(plot.left() - 8.0, y);
        label(at, Align2::RIGHT_CENTER, format!("{value:.0}"));
    }
    let worst = day.worst();
    let step = plot.width() / 24.0;
    for (hour, played) in day.hours.iter().enumerate() {
        let left = plot.left() + step * hour as f32;
        let column = Rect::from_min_max(pos2(left, plot.top()), pos2(left + step, area.bottom()));
        if hour % 6 == 0 {
            let at = pos2(left, plot.bottom() + 6.0);
            label(at, Align2::LEFT_TOP, format!("{hour:02}:00"));
        }
        let id = ui.id().with(("hour", hour));
        let response = ui.interact(column, id, Sense::hover());
        let time = tr!(
            "{from}:00 to {to}:00",
            from = format!("{hour:02}"),
            to = format!("{:02}", (hour + 1) % 24)
        );
        let text = if played.is_known() {
            let cause = played.cause().map_or_else(String::new, |cause| {
                tr!(", mostly because of {cause}", cause = cause)
            });
            tr!(
                "{time}\nLag: {lagged} in {length} of play{cause}",
                time = time,
                lagged = times(played.lagged()),
                length = session::length(i64::from(played.seconds)),
                cause = cause
            )
        } else {
            tr!("{time}\nNot enough play time yet", time = time)
        };
        if response.hovered() {
            let lit = column.with_max_y(plot.bottom());
            painter.rect_filled(lit, 0.0, theme::RAISED);
        }
        if played.is_known() {
            let grown = motion::appearing(ui.ctx(), 0.15 + hour as f32 * 0.015);
            let part = (played.per_hour() / top) as f32 * grown;
            // Also without lag there is a low line, so that it differs from an hour without play.
            let height = (plot.height() * part).max(3.0);
            let bar = Rect::from_min_max(
                pos2(left + GAP / 2.0, plot.bottom() - height),
                pos2(left + step - GAP / 2.0, plot.bottom()),
            );
            let color = if worst.is_some_and(|worst| worst.contains(hour)) {
                theme::BAD
            } else {
                theme::LINE
            };
            let round = 4.0_f32.min(height) as u8;
            let corners = CornerRadius {
                nw: round,
                ne: round,
                sw: 0,
                se: 0,
            };
            painter.rect_filled(bar, corners, color);
        }
        response.widget_info(|| {
            egui::WidgetInfo::labeled(egui::WidgetType::Label, true, text.replace('\n', ": "))
        });
        response.on_hover_text(text);
    }
}
