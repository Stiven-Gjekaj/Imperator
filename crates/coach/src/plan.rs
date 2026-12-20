//! A plan of ten minutes for each day.

use serde::{Deserialize, Serialize};

use crate::endgame::ENDGAMES;

/// What a person can train today.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Available {
    /// The own puzzles that are due, by [`crate::puzzle::Puzzle::id`]. The
    /// oldest one is first.
    pub own: Vec<String>,
    /// The person has the puzzle database of Lichess.
    pub lichess: bool,
    /// The openings that the person wants to learn, by name.
    pub openings: Vec<String>,
}

/// One part of the plan.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Task {
    /// The own errors.
    Own {
        puzzles: Vec<String>,
    },
    /// New puzzles from Lichess.
    Lichess {
        count: u32,
    },
    Opening {
        name: String,
    },
    /// The place in [`ENDGAMES`].
    Endgame {
        index: usize,
    },
}

/// The task and its usual time.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Item {
    pub task: Task,
    pub seconds: u32,
}

/// The time of a plan, in seconds.
pub const TIME: u32 = 600;
const PUZZLE: u32 = 40;
const OPENING: u32 = 120;
const ENDGAME: u32 = 180;
/// More errors than this fill the plan, and the person learns nothing new.
const OWN: usize = 6;

/// The plan of one day. The same day always has the same plan. The endgame
/// and the opening change each day.
///
/// The plan never needs more than ten minutes. It is shorter if there is
/// nothing more to do.
pub fn plan(day: u32, available: &Available) -> Vec<Item> {
    let mut items = Vec::new();
    let mut left = TIME;
    let mut add = |task, seconds| {
        left -= seconds;
        items.push(Item { task, seconds });
        left
    };
    let turn = |count: usize| (day as usize).checked_rem(count);
    // The own errors are the most useful part.
    let own: Vec<String> = available.own.iter().take(OWN).cloned().collect();
    if !own.is_empty() {
        let seconds = own.len() as u32 * PUZZLE;
        add(Task::Own { puzzles: own }, seconds);
    }
    if let Some(index) = turn(available.openings.len()) {
        let name = available.openings[index].clone();
        add(Task::Opening { name }, OPENING);
    }
    let index = turn(ENDGAMES.len()).unwrap_or_default();
    let rest = add(Task::Endgame { index }, ENDGAME);
    if available.lichess {
        let count = rest / PUZZLE;
        if count > 0 {
            add(Task::Lichess { count }, count * PUZZLE);
        }
    } else if rest >= ENDGAME {
        // Without the database, a second endgame fills the time.
        let index = (index + ENDGAMES.len() / 2) % ENDGAMES.len();
        add(Task::Endgame { index }, ENDGAME);
    }
    items
}

#[cfg(test)]
mod tests {
    use super::*;

    fn all(own: usize) -> Available {
        Available {
            own: (0..own).map(|index| index.to_string()).collect(),
            lichess: true,
            openings: vec!["Italian Game".into(), "Caro-Kann Defense".into()],
        }
    }

    fn time(items: &[Item]) -> u32 {
        items.iter().map(|item| item.seconds).sum()
    }

    #[test]
    fn a_plan_never_needs_more_than_ten_minutes() {
        for day in 0..60 {
            for own in 0..40 {
                for lichess in [false, true] {
                    let available = Available {
                        lichess,
                        ..all(own)
                    };
                    let time = time(&plan(day, &available));
                    assert!((300..=TIME).contains(&time), "{time}");
                }
            }
        }
    }

    #[test]
    fn a_full_plan_has_each_part() {
        let items = plan(0, &all(3));
        let own = vec!["0".to_string(), "1".into(), "2".into()];
        assert_eq!(items[0].task, Task::Own { puzzles: own });
        assert!(matches!(items[1].task, Task::Opening { .. }));
        assert!(matches!(items[2].task, Task::Endgame { .. }));
        assert_eq!(items[3].task, Task::Lichess { count: 4 });
        assert_eq!(time(&items), 580);
    }

    #[test]
    fn the_opening_and_the_endgame_change_each_day() {
        let tasks = |day| plan(day, &all(0));
        assert_ne!(tasks(0)[0], tasks(1)[0]);
        assert_ne!(tasks(0)[1], tasks(1)[1]);
        assert_eq!(tasks(5), tasks(5));
    }

    #[test]
    fn a_person_with_nothing_still_has_endgames() {
        let items = plan(3, &Available::default());
        assert_eq!(items.len(), 2);
        assert_ne!(items[0].task, items[1].task);
    }
}
