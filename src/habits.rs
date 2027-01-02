//! Remembers which programs the player closed for a game, to offer the same the next time.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

use crate::{
    apps::{App, Kind},
    i18n::tr,
    sys::Program,
};

/// File names of programs, by game.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(transparent)]
pub struct Habits(BTreeMap<String, Vec<String>>);

impl Habits {
    pub fn closed(&mut self, game: &str, exe: &str) {
        let programs = self.0.entry(game.into()).or_default();
        if !programs.iter().any(|known| known.eq_ignore_ascii_case(exe)) {
            programs.push(exe.into());
        }
    }

    pub fn forget(&mut self, game: &str, exe: &str) {
        if let Some(programs) = self.0.get_mut(game) {
            programs.retain(|known| !known.eq_ignore_ascii_case(exe));
            if programs.is_empty() {
                self.0.remove(game);
            }
        }
    }

    /// What was closed for this game, by file name.
    pub fn programs(&self, game: &str) -> &[String] {
        self.0.get(game).map_or(&[], Vec::as_slice)
    }

    /// Programs that were closed for this game before and are open again. `games` are the program
    /// names of games netlane knows, which are never offered for closing.
    pub fn open_again(&self, game: &str, open: &[Program], games: &[String]) -> Vec<App> {
        let Some(programs) = self.0.get(game) else {
            return Vec::new();
        };
        open.iter()
            .filter(|program| {
                let is = |name: &String| name.eq_ignore_ascii_case(&program.exe);
                programs.iter().any(is) && !program.is_game && !games.iter().any(is)
            })
            .map(|program| App {
                exe: program.exe.clone(),
                title: Some(program.name.clone()),
                kind: Kind::Open,
                cpu: 0.0,
                memory: 0,
                gpu: None,
            })
            .collect()
    }
}

/// "Browser", "Browser and Discord", or "Browser, Discord and 2 more".
pub fn in_words(names: &[&str]) -> String {
    match names {
        [] => String::new(),
        [one] => (*one).into(),
        [first, second] => tr!("{first} and {second}", first = first, second = second),
        [first, second, rest @ ..] => tr!(
            "{first}, {second} and {count} more",
            first = first,
            second = second,
            count = rest.len()
        ),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn program(exe: &str, is_game: bool) -> Program {
        Program {
            exe: exe.into(),
            name: format!("Name of {exe}"),
            is_game,
        }
    }

    fn names(apps: &[App]) -> Vec<&str> {
        apps.iter().map(App::name).collect()
    }

    #[test]
    fn offers_only_what_was_closed_for_this_game_and_is_open() {
        let mut habits = Habits::default();
        for exe in ["chrome.exe", "Chrome.exe", "music.exe"] {
            habits.closed("poe2", exe);
        }
        habits.closed("cs2", "editor.exe");
        let open = [program("CHROME.exe", false), program("editor.exe", false)];
        assert_eq!(
            names(&habits.open_again("poe2", &open, &[])),
            ["Name of CHROME.exe"]
        );
        assert_eq!(
            names(&habits.open_again("cs2", &open, &[])),
            ["Name of editor.exe"]
        );
        assert!(habits.open_again("dota2", &open, &[]).is_empty());

        habits.forget("poe2", "chrome.EXE");
        assert!(habits.open_again("poe2", &open, &[]).is_empty());
    }

    #[test]
    fn games_are_never_offered() {
        let mut habits = Habits::default();
        habits.closed("poe2", "other.exe");
        habits.closed("poe2", "known.exe");
        let open = [program("other.exe", true), program("known.exe", false)];
        let games = ["Known.exe".to_owned()];
        assert!(habits.open_again("poe2", &open, &games).is_empty());
    }

    #[test]
    fn names_are_put_into_a_sentence() {
        assert_eq!(in_words(&["A"]), "A");
        assert_eq!(in_words(&["A", "B"]), "A and B");
        assert_eq!(in_words(&["A", "B", "C", "D"]), "A, B and 2 more");
    }
}
