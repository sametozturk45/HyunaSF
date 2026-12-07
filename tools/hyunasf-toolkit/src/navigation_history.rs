//! Back / forward history of the places the user visited (a page, or the detail view of a record), like a browser's.
//! Pure: the application tells it where it is and asks where "back" and "forward" lead.

/// How many places are remembered.
const HISTORY_LIMIT: usize = 200;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct History<Location> {
    entries: Vec<Location>,
    /// Position of the current place in `entries`.
    position: usize,
}

impl<Location: PartialEq + Clone> History<Location> {
    pub fn new(start: Location) -> Self {
        Self { entries: vec![start], position: 0 }
    }

    pub fn current(&self) -> &Location {
        &self.entries[self.position]
    }

    /// Records that the user is now at `location`. Being where the history already is changes nothing; going
    /// somewhere new forgets the places "forward" led to.
    pub fn visit(&mut self, location: Location) {
        if *self.current() == location {
            return;
        }
        self.entries.truncate(self.position + 1);
        self.entries.push(location);
        if self.entries.len() > HISTORY_LIMIT {
            self.entries.remove(0);
        }
        self.position = self.entries.len() - 1;
    }

    pub fn can_go_back(&self) -> bool {
        self.position > 0
    }

    pub fn can_go_forward(&self) -> bool {
        self.position + 1 < self.entries.len()
    }

    /// Steps back and returns the place to show.
    pub fn go_back(&mut self) -> Option<Location> {
        self.can_go_back().then(|| {
            self.position -= 1;
            self.current().clone()
        })
    }

    /// Steps forward and returns the place to show.
    pub fn go_forward(&mut self) -> Option<Location> {
        self.can_go_forward().then(|| {
            self.position += 1;
            self.current().clone()
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn back_and_forward_walk_the_visited_places() {
        let mut history = History::new("home");
        assert!(!history.can_go_back() && !history.can_go_forward());
        history.visit("items");
        history.visit("items");
        history.visit("item 19");
        assert_eq!(history.go_back(), Some("items"));
        assert_eq!(history.go_back(), Some("home"));
        assert_eq!(history.go_back(), None);
        assert_eq!(history.go_forward(), Some("items"));
        // A new place cuts the forward part off.
        history.visit("mobs");
        assert!(!history.can_go_forward());
        assert_eq!(history.go_back(), Some("items"));
        assert_eq!(*history.current(), "items");
    }

    #[test]
    fn the_history_is_bounded() {
        let mut history = History::new(0);
        for place in 1..=(HISTORY_LIMIT as i32 + 50) {
            history.visit(place);
        }
        let mut steps = 0;
        while history.go_back().is_some() {
            steps += 1;
        }
        assert_eq!(steps, HISTORY_LIMIT - 1);
    }
}
