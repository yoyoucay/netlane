//! The line at the bottom of every page, and feedback from the player.

use std::time::{Duration, Instant};

use eframe::egui::{self, RichText};
use netlane::{
    about::SUPPORT,
    feedback::{self, Kind, LONGEST_WORDS},
    gpu::Snapshot,
    i18n::{Language, tr},
};

use crate::{
    about::About,
    motion, theme,
    tour::{self, Place, Tour},
    update::Updater,
    widgets,
};

/// The technical text that helps with a problem.
#[derive(Default)]
enum Report {
    #[default]
    None,
    /// Waits for the graphics card.
    Collecting(Instant),
    Ready(String),
}

#[derive(Default)]
pub struct Help {
    /// `None` while the window for feedback is closed.
    kind: Option<Kind>,
    /// Stays when the window is closed by mistake.
    words: String,
    report: Report,
}

impl Help {
    /// Whether the graphics card has to be read for the report.
    pub fn needs_card(&self) -> bool {
        matches!(self.report, Report::Collecting(_))
    }

    pub fn show_line(
        &mut self,
        ui: &mut egui::Ui,
        updater: &mut Updater,
        about: &mut About,
        tour: &mut Tour,
        language: &mut Option<Language>,
    ) {
        ui.horizontal(|ui| {
            theme::small(ui, concat!("Netlane ", env!("CARGO_PKG_VERSION")));
            about.show_button(ui);
            tour.show_button(ui);
            updater.show(ui);
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                let text = RichText::new(tr("Feedback")).small();
                let feedback = ui
                    .add(egui::Button::new(text).frame_when_inactive(false))
                    .on_hover_text(tr("Report a problem or share your ideas with us"));
                tour::mark(ui.ctx(), Place::Feedback, feedback.rect);
                if feedback.clicked() {
                    self.kind = Some(Kind::Problem);
                    self.report = Report::Collecting(Instant::now());
                }
                language_buttons(ui, language);
            });
        });
    }

    /// `write` makes the report as soon as `card` is there.
    pub fn show(
        &mut self,
        ctx: &egui::Context,
        card: Option<Snapshot>,
        write: impl FnOnce(Option<Snapshot>) -> String,
    ) {
        const PATIENCE: Duration = Duration::from_secs(5);
        if let Report::Collecting(since) = self.report
            && (card.is_some() || since.elapsed() > PATIENCE)
        {
            self.report = Report::Ready(write(card));
        }
        let Some(kind) = self.kind else { return };
        let mut close = false;
        let frame = egui::Frame::popup(&ctx.global_style()).inner_margin(20);
        let modal = egui::Modal::new(egui::Id::new("feedback"));
        let modal = modal.frame(frame).show(ctx, |ui| {
            ui.set_width(620.0_f32.min(ctx.content_rect().width() - 80.0));
            theme::heading(ui, tr("Feedback"), theme::HEADLINE);
            ui.horizontal(|ui| {
                let kinds = [
                    (Kind::Problem, tr("Report a problem"), tr("Something shows an error or doesn't work as it should")),
                    (Kind::Idea, tr("Suggest an idea"), tr("Something that would make Netlane better")),
                    (Kind::Opinion, tr("Share an opinion"), tr("What you like, or what you don't like")),
                ];
                if let Some(picked) = widgets::tabs(ui, kind, &kinds) {
                    self.kind = Some(picked);
                }
            });
            ui.add_space(4.0);
            let hint = match kind {
                Kind::Problem => tr("What did you do, and what happened?"),
                Kind::Idea => tr("What would you like to do, and what stops you now?"),
                Kind::Opinion => tr("What do you think of Netlane?"),
            };
            ui.label(hint);
            ui.add(
                egui::TextEdit::multiline(&mut self.words)
                    .hint_text(tr("Write in English or Bahasa Indonesia"))
                    .char_limit(LONGEST_WORDS)
                    .desired_rows(5)
                    .desired_width(f32::INFINITY)
                    .margin(egui::Margin::same(12)),
            );
            if kind == Kind::Problem {
                self.show_report(ui);
            }
            theme::muted(
                ui,
                tr("Your browser opens a GitHub form with this text filled in, and you send it there. You need a free GitHub account. Everyone can read your message."),
            );
            theme::muted(
                ui,
                tr!(
                    "To write to us privately, copy the text and email it to {email}.",
                    email = SUPPORT
                ),
            );
            ui.add_space(4.0);
            ui.horizontal(|ui| {
                close = self.show_buttons(ui, kind);
            });
        });
        if close || modal.should_close() {
            self.kind = None;
            self.report = Report::None;
        }
    }

    fn show_report(&self, ui: &mut egui::Ui) {
        const HEIGHT: f32 = 150.0;
        let Report::Ready(report) = &self.report else {
            ui.horizontal(|ui| {
                motion::heartbeat(ui, egui::vec2(90.0, 28.0));
                ui.label(tr("Checking this PC..."));
            });
            return;
        };
        egui::CollapsingHeader::new(tr("Technical report added to your message"))
            .default_open(false)
            .show(ui, |ui| {
                egui::ScrollArea::vertical()
                    .max_height(HEIGHT)
                    .show(ui, |ui| {
                        ui.add(
                            egui::TextEdit::multiline(&mut report.as_str())
                                .desired_width(f32::INFINITY)
                                .margin(egui::Margin::same(12)),
                        );
                    });
            });
        theme::muted(
            ui,
            tr(
                "The report includes the names of your games and programs. Network addresses and your user name are left out.",
            ),
        );
    }

    /// Returns true when the window can close.
    fn show_buttons(&mut self, ui: &mut egui::Ui, kind: Kind) -> bool {
        let report = match &self.report {
            Report::Ready(report) if kind == Kind::Problem => Some(report.as_str()),
            _ => None,
        };
        let words = self.words.trim();
        // A problem can speak for itself through the report, the others cannot.
        let ready = match kind {
            Kind::Problem => report.is_some(),
            Kind::Idea | Kind::Opinion => !words.is_empty(),
        };
        let mut done = None;
        let send = ui.add_enabled(ready, theme::primary(tr("Open GitHub form")));
        if send.clicked() {
            let page = feedback::page(kind, words, report);
            ui.ctx().open_url(egui::OpenUrl::new_tab(page.address));
            done = Some(if page.complete {
                tr("GitHub form opened in your browser. Send your message there.")
            } else {
                tr(
                    "GitHub form opened in your browser. Paste the report there with Ctrl+V, then send your message.",
                )
            });
        }
        let copy = ui.add_enabled(ready, egui::Button::new(tr("Copy text")));
        if copy.clicked() {
            done = Some(tr("Text copied. Paste it into an email or a message."));
        }
        let Some(message) = done else {
            return ui.button(tr("Close window")).clicked();
        };
        // Also after "Send", in case the browser loses the text while the player signs in.
        let all = match report {
            Some(report) => format!("{words}\n\n{report}"),
            None => words.to_owned(),
        };
        ui.ctx().copy_text(all.trim().to_owned());
        widgets::toast(ui.ctx(), message);
        if send.clicked() {
            self.words.clear();
        }
        true
    }
}
/// Switches to another language.
pub fn language_buttons(ui: &mut egui::Ui, language: &mut Option<Language>) {
    for other in Language::ALL {
        if other != Language::current() {
            let text = RichText::new(other.name()).small();
            let button = egui::Button::new(text).frame_when_inactive(false);
            if ui.add(button).clicked() {
                other.select();
                *language = Some(other);
            }
        }
    }
}
