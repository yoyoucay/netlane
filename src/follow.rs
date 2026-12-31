//! Decides when to move on to another game that the player has started.

/// Reacts to games that open and close, and not to what is open. So a game that the player picked
/// by hand stays, even if it is not running and another one is.
#[derive(Default)]
pub struct Follower {
    /// Games open at the last look. `None` before the first one.
    open: Option<Vec<String>>,
    chosen_was_open: bool,
}

impl Follower {
    /// Call it when another game was chosen, by the player or because of `look`.
    pub fn chosen(&mut self) {
        self.chosen_was_open = false;
    }

    /// Returns the game to move on to, if any. `open` names all open games, preferred ones first.
    pub fn look(&mut self, chosen_is_open: bool, open: Vec<String>) -> Option<String> {
        let chosen_closed = self.chosen_was_open && !chosen_is_open;
        self.chosen_was_open = chosen_is_open;
        // The start of the program has picked a game already.
        let before = self.open.replace(open.clone())?;
        if chosen_is_open {
            return None;
        }
        let started = open.iter().find(|game| !before.contains(game));
        started.or(open.first().filter(|_| chosen_closed)).cloned()
    }
}

#[cfg(test)]
mod tests {
    use super::Follower;

    fn games(names: &[&str]) -> Vec<String> {
        names.iter().map(|&n| n.to_owned()).collect()
    }

    #[test]
    fn follows_a_game_that_starts_while_none_is_open() {
        let mut follower = Follower::default();
        assert_eq!(follower.look(false, games(&[])), None);
        assert_eq!(follower.look(false, games(&["a"])).as_deref(), Some("a"));
        follower.chosen();
        assert_eq!(follower.look(true, games(&["a"])), None);
    }

    #[test]
    fn stays_with_the_open_game_and_moves_on_when_it_closes() {
        let mut follower = Follower::default();
        follower.look(true, games(&["a"]));
        assert_eq!(follower.look(true, games(&["a", "b"])), None);
        assert_eq!(follower.look(false, games(&["b"])).as_deref(), Some("b"));
    }

    #[test]
    fn a_game_picked_by_hand_stays() {
        let mut follower = Follower::default();
        follower.look(true, games(&["a"]));
        follower.chosen();
        assert_eq!(follower.look(false, games(&["a"])), None);
        assert_eq!(follower.look(false, games(&["a"])), None);
        assert_eq!(
            follower.look(false, games(&["a", "c"])).as_deref(),
            Some("c")
        );
    }

    #[test]
    fn the_first_look_changes_nothing() {
        assert_eq!(Follower::default().look(false, games(&["a"])), None);
    }

    #[test]
    fn a_game_can_be_started_again() {
        let mut follower = Follower::default();
        follower.look(false, games(&["a"]));
        follower.look(false, games(&[]));
        assert_eq!(follower.look(false, games(&["a"])).as_deref(), Some("a"));
    }
}
