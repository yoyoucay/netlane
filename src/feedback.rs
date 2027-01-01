//! What the player wants to tell, as an issue on GitHub. netlane only prepares the page: the
//! player sends it from the browser, with their own account.

use std::fmt::Write as _;

use crate::about;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    Problem,
    Idea,
    Opinion,
}

impl Kind {
    /// File in `.github/ISSUE_TEMPLATE` and its field for the words of the player.
    fn form(self) -> (&'static str, &'static str) {
        match self {
            Self::Problem => ("problem.yml", "what"),
            Self::Idea => ("idea.yml", "why"),
            Self::Opinion => ("feedback.yml", "text"),
        }
    }

    fn title(self) -> &'static str {
        match self {
            Self::Problem => "Problem",
            Self::Idea => "Idea",
            Self::Opinion => "Feedback",
        }
    }
}

/// Enough for a page of text, and short enough for an address.
pub const LONGEST_WORDS: usize = 1500;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Page {
    pub address: String,
    /// False if the text is too long for an address, and so has to be pasted.
    pub complete: bool,
}

/// The page that opens a new issue with everything filled in. `report` is only for problems.
pub fn page(kind: Kind, words: &str, report: Option<&str>) -> Page {
    /// GitHub refuses addresses above about 8,000 characters.
    const LONGEST: usize = 7000;
    let (form, field) = kind.form();
    let mut address = format!(
        "{}/issues/new?template={form}&title={}",
        about::HOME,
        encoded(&title(kind, words))
    );
    let mut complete = true;
    for (name, text) in [(field, Some(words.trim())), ("report", report)] {
        let Some(text) = text.filter(|text| !text.is_empty()) else {
            continue;
        };
        let part = format!("&{name}={}", encoded(text));
        if address.len() + part.len() <= LONGEST {
            address.push_str(&part);
        } else {
            complete = false;
        }
    }
    Page { address, complete }
}

/// The first line of the words, cut to a length that fits into a list.
fn title(kind: Kind, words: &str) -> String {
    const LONGEST: usize = 60;
    let line = words.trim().lines().next().unwrap_or_default().trim();
    let kind = kind.title();
    if line.is_empty() {
        return format!("{kind} with netlane {}", env!("CARGO_PKG_VERSION"));
    }
    let short: String = line.chars().take(LONGEST).collect();
    let more = if short.len() < line.len() { "..." } else { "" };
    format!("{kind}: {short}{more}")
}

/// For a value in an address.
fn encoded(text: &str) -> String {
    let mut result = String::with_capacity(text.len() * 2);
    for byte in text.bytes() {
        match byte {
            b'a'..=b'z' | b'A'..=b'Z' | b'0'..=b'9' | b'-' | b'.' | b'_' | b'~' => {
                result.push(char::from(byte));
            }
            b' ' => result.push('+'),
            // Writing to a String cannot fail.
            _ => {
                let _ = write!(result, "%{byte:02X}");
            }
        }
    }
    result
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn words_and_report_are_filled_in() {
        let page = page(Kind::Problem, " It lags & 5%\nmore ", Some("20 °C\n#1+2"));
        assert!(page.complete);
        assert_eq!(
            page.address,
            "https://github.com/yoyoucay/netlane/issues/new?template=problem.yml\
             &title=Problem%3A+It+lags+%26+5%25&what=It+lags+%26+5%25%0Amore\
             &report=20+%C2%B0C%0A%231%2B2"
        );
    }

    #[test]
    fn a_long_report_is_left_out_before_the_words() {
        let page = page(Kind::Problem, "short", Some(&"long ".repeat(3000)));
        assert!(!page.complete && page.address.contains("&what=short"));
        assert!(!page.address.contains("report="));
    }

    #[test]
    fn titles_fit_into_a_list() {
        let long = title(Kind::Idea, &"ü".repeat(100));
        assert_eq!(long, format!("Idea: {}...", "ü".repeat(60)));
        assert!(title(Kind::Problem, " \n").starts_with("Problem with netlane "));
        assert_eq!(title(Kind::Opinion, "Nice"), "Feedback: Nice");
    }

    #[test]
    fn the_longest_words_fit_in_every_language() {
        // Three bytes per letter, nine characters in an address.
        let words = "あ".repeat(LONGEST_WORDS / 3);
        assert!(page(Kind::Opinion, &words, None).complete);
    }

    #[test]
    fn the_forms_on_github_have_the_fields() {
        for (kind, form) in [
            (
                Kind::Problem,
                include_str!("../.github/ISSUE_TEMPLATE/problem.yml"),
            ),
            (
                Kind::Idea,
                include_str!("../.github/ISSUE_TEMPLATE/idea.yml"),
            ),
            (
                Kind::Opinion,
                include_str!("../.github/ISSUE_TEMPLATE/feedback.yml"),
            ),
        ] {
            assert!(form.contains(&format!("id: {}", kind.form().1)), "{kind:?}");
        }
        assert!(include_str!("../.github/ISSUE_TEMPLATE/problem.yml").contains("id: report"));
    }
}
