//! The language of all texts for players. English is in the code, and is the key for the other
//! languages in `locales`. Rules for the texts are in `docs/ui-text.md`.

use std::{
    cell::Cell,
    collections::HashMap,
    sync::{
        OnceLock,
        atomic::{AtomicBool, Ordering},
    },
};

use serde::{Deserialize, Serialize};

use crate::sys;

pub use crate::tr;

const INDONESIAN: &str = include_str!("../locales/id.toml");

/// Used by all threads. The command line never changes it, so it stays English.
static IS_INDONESIAN: AtomicBool = AtomicBool::new(false);

thread_local! {
    static FORCED: Cell<Option<Language>> = const { Cell::new(None) };
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Language {
    English,
    Indonesian,
}

impl Language {
    pub const ALL: [Self; 2] = [Self::English, Self::Indonesian];

    /// The language of this PC, or English if netlane does not speak it.
    pub fn of_system() -> Self {
        if sys::speaks_indonesian() {
            Self::Indonesian
        } else {
            Self::English
        }
    }

    pub fn current() -> Self {
        FORCED.get().unwrap_or_else(|| {
            if IS_INDONESIAN.load(Ordering::Relaxed) {
                Self::Indonesian
            } else {
                Self::English
            }
        })
    }

    /// For the whole program.
    pub fn select(self) {
        IS_INDONESIAN.store(self == Self::Indonesian, Ordering::Relaxed);
    }

    /// Only for what `work` does on this thread, such as a report that the team has to read.
    pub fn during<T>(self, work: impl FnOnce() -> T) -> T {
        let before = FORCED.replace(Some(self));
        let result = work();
        FORCED.set(before);
        result
    }

    /// In the language itself, so that everybody finds their own.
    pub fn name(self) -> &'static str {
        match self {
            Self::English => "English",
            Self::Indonesian => "Bahasa Indonesia",
        }
    }
}

fn indonesian() -> &'static HashMap<String, String> {
    static TEXTS: OnceLock<HashMap<String, String>> = OnceLock::new();
    // A test makes sure that the file can be read.
    TEXTS.get_or_init(|| toml::from_str(INDONESIAN).unwrap_or_default())
}

/// The text in the language of the player, or unchanged if it is not known.
pub fn tr(english: &str) -> &str {
    match Language::current() {
        Language::English => english,
        Language::Indonesian => indonesian().get(english).map_or(english, String::as_str),
    }
}

/// Puts the values in place of their names in braces. Values are never searched for names.
pub fn fill(text: &str, values: &[(&str, String)]) -> String {
    let mut result = String::with_capacity(text.len() + 16);
    let mut rest = text;
    while let Some((before, after)) = rest.split_once('{') {
        result.push_str(before);
        let Some((name, after)) = after.split_once('}') else {
            result.push('{');
            rest = after;
            continue;
        };
        if let Some((_, value)) = values.iter().find(|(known, _)| *known == name) {
            result.push_str(value);
        }
        rest = after;
    }
    result + rest
}

/// A translated text with values: `tr!("{game} is open", game = name)`.
#[macro_export]
macro_rules! tr {
    ($english:literal, $($name:ident = $value:expr),+ $(,)?) => {
        $crate::i18n::fill(
            $crate::i18n::tr($english),
            &[$((stringify!($name), ($value).to_string())),+],
        )
    };
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use std::{
        collections::{BTreeMap, BTreeSet},
        fs,
        path::Path,
    };

    use super::*;

    /// Every literal text that the code passes to `tr`.
    fn used(folder: &Path, texts: &mut BTreeSet<String>) {
        for entry in fs::read_dir(folder).unwrap() {
            let path = entry.unwrap().path();
            if path.is_dir() {
                used(&path, texts);
            } else if path.extension().is_some_and(|e| e == "rs") && !path.ends_with("i18n.rs") {
                let code = fs::read_to_string(&path).unwrap();
                for call in ["tr(", "tr!("] {
                    for (at, _) in code.match_indices(call) {
                        let is_name = |c: char| c.is_alphanumeric() || c == '_';
                        let literal = code[at + call.len()..].trim_start();
                        if !code[..at].ends_with(is_name) && literal.starts_with('"') {
                            texts.insert(unquoted(literal));
                        }
                    }
                }
            }
        }
    }

    fn unquoted(literal: &str) -> String {
        let mut text = String::new();
        let mut chars = literal.chars().skip(1);
        while let Some(c) = chars.next() {
            match c {
                '"' => break,
                '\\' => match chars.next().unwrap() {
                    'n' => text.push('\n'),
                    other => text.push(other),
                },
                _ => text.push(c),
            }
        }
        text
    }

    fn names(text: &str) -> BTreeSet<&str> {
        text.split('{')
            .skip(1)
            .filter_map(|part| part.split_once('}').map(|(name, _)| name))
            .collect()
    }

    #[test]
    fn every_text_is_translated_and_nothing_else() {
        let known: BTreeMap<String, String> = toml::from_str(INDONESIAN).unwrap();
        let known: BTreeSet<String> = known.into_keys().collect();
        let mut needed = BTreeSet::new();
        used(
            &Path::new(env!("CARGO_MANIFEST_DIR")).join("src"),
            &mut needed,
        );
        let games = crate::profile::load(None).unwrap();
        needed.extend(games.into_iter().filter_map(|game| game.server_setting));
        assert!(needed.len() > 300, "the search for texts is broken");
        let missing: Vec<_> = needed.difference(&known).collect();
        let unused: Vec<_> = known.difference(&needed).collect();
        assert!(missing.is_empty(), "not in locales/id.toml: {missing:#?}");
        assert!(unused.is_empty(), "no longer used: {unused:#?}");
    }

    #[test]
    fn texts_follow_the_rules() {
        for (english, translated) in indonesian() {
            assert_eq!(names(english), names(translated), "{english}");
            for text in [english, translated] {
                assert!(!text.contains('!'), "exclamation mark: {text}");
                assert!(
                    !text.replace("netlane-", "").contains("netlane"),
                    "Netlane is a name: {text}"
                );
                let words = text.split(|c: char| !c.is_alphanumeric() && c != '\'');
                for word in words {
                    let word = word.to_lowercase();
                    assert!(
                        !["i", "i'm", "kita", "kamu", "please", "ok"].contains(&word.as_str()),
                        "'{word}' in: {text}"
                    );
                }
            }
        }
    }

    #[test]
    fn values_are_filled_in_but_not_searched() {
        let text = fill(
            "{a} and {b}, {a}",
            &[("a", "{b}".into()), ("b", "2".into())],
        );
        assert_eq!(text, "{b} and 2, {b}");
        assert_eq!(fill("open { brace", &[]), "open { brace");
    }

    #[test]
    fn the_language_can_be_chosen_for_a_part() {
        Language::Indonesian.during(|| {
            assert_eq!(tr("Open Test"), "Buka Tes");
            assert_eq!(tr("unknown text"), "unknown text");
            Language::English.during(|| assert_eq!(tr("Open Test"), "Open Test"));
            assert_eq!(tr!("{n} times", n = 3), "3 kali");
        });
        assert_eq!(tr("Open Test"), "Open Test");
    }
}
