//! The state that follows from the record. Each program makes it from the
//! same entries, so each program has the same state.

use std::time::Duration;

use imperator_match::{Action, Ending, Event as Change, Match};
use serde::{Deserialize, Serialize};
use shakmaty::uci::UciMove;
use shakmaty::{ByColor, Color};

use crate::wire::{Act, Entry, FirstColor, Missing, Party, Settings, color_of_host};

/// The result of the match of several games, in half points.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Score {
    pub host: u16,
    pub guest: u16,
    /// The number of complete games.
    pub games: u16,
}

/// What an entry changed.
#[derive(Clone, Debug, PartialEq)]
pub(crate) enum Step {
    Started,
    Game(Change),
    NextAsked(Party),
    Chat(Party, String),
    Back(Duration),
    Nothing,
}

#[derive(Clone, Debug)]
pub(crate) struct Table {
    settings: Settings,
    /// The number of the game. Zero is before the first game.
    pub number: u16,
    pub host: Color,
    pub game: Match,
    /// The time of the clocks at the start of this turn. It contains only
    /// the time that the two programs agreed about.
    pub time: Duration,
    pub score: Score,
    pub next: Option<Party>,
    /// How often each person was away in this game.
    away: [u8; 2],
}

impl Table {
    pub fn new(settings: &Settings) -> Result<Table, &'static str> {
        settings.check()?;
        Ok(Table {
            settings: settings.clone(),
            number: 0,
            host: Color::White,
            game: new_game(settings)?,
            time: Duration::ZERO,
            score: Score::default(),
            next: None,
            away: [0; 2],
        })
    }

    pub fn side(&self, party: Party) -> Color {
        match party {
            Party::Host => self.host,
            Party::Guest => !self.host,
        }
    }

    fn party(&self, side: Color) -> Party {
        if side == self.host {
            Party::Host
        } else {
            Party::Guest
        }
    }

    /// The person who must move.
    pub fn turn(&self) -> Party {
        self.party(self.game.turn())
    }

    /// True if a game is there and has no result.
    pub fn plays(&self) -> bool {
        self.number > 0 && self.game.ending().is_none()
    }

    /// True if the time of a person gets less.
    pub fn clock_runs(&self) -> bool {
        self.plays() && self.game.game().moves().len() >= 2
    }

    /// The time that the side to move had at the start of its turn.
    pub fn budget(&self) -> Option<Duration> {
        self.clock_runs()
            .then(|| self.game.left(self.game.turn(), self.time))?
    }

    pub fn times_away(&self, party: Party) -> u8 {
        self.away[party as usize]
    }

    /// Plays one entry. After an error, the state is not valid: use a copy.
    pub fn apply(&mut self, entry: &Entry) -> Result<Vec<Step>, String> {
        if self.number == 0 && !matches!(entry, Entry::Start { .. }) {
            return Err("the game did not start".into());
        }
        match entry {
            Entry::Start { host, guest } => {
                if self.number > 0 {
                    return Err("the first game starts again".into());
                }
                self.host = match self.settings.first {
                    FirstColor::Random => color_of_host(*host, *guest),
                    FirstColor::HostIsWhite => Color::White,
                    FirstColor::HostIsBlack => Color::Black,
                };
                self.number = 1;
                Ok(vec![Step::Started])
            }
            Entry::Act {
                by,
                spent,
                act: Act::Play(text),
                ..
            } => {
                let play = text
                    .parse::<UciMove>()
                    .ok()
                    .and_then(|m| m.to_move(self.game.game().position()).ok())
                    .ok_or_else(|| format!("the move {} is not legal", safe(text)))?;
                let time = if self.clock_runs() {
                    self.time.saturating_add(span(*spent))
                } else {
                    self.time
                };
                let steps = self.act(*by, Action::Play(play), time)?;
                self.time = time;
                Ok(steps)
            }
            Entry::Act { by, act, .. } => {
                let action = match act {
                    Act::Play(_) => unreachable!("the arm before this one takes it"),
                    Act::Resign => Action::Resign,
                    Act::OfferDraw => Action::OfferDraw,
                    Act::AnswerDraw(yes) => Action::AnswerDraw(*yes),
                    Act::AskTakeback => Action::AskTakeback,
                    Act::AnswerTakeback(yes) => Action::AnswerTakeback(*yes),
                    Act::NextGame => return self.next_game(*by),
                    Act::Chat(text) => return Ok(vec![Step::Chat(*by, text.clone())]),
                };
                self.act(*by, action, self.time)
            }
            Entry::Flag => {
                let budget = self.budget().ok_or("no clock runs")?;
                let end = self.game.tick(self.time + budget);
                let end = end.ok_or("the side that must move has time")?;
                self.count(&end);
                Ok(vec![Step::Game(end)])
            }
            Entry::Back { missing, elapsed } => {
                if self.plays() {
                    let [host, guest] = &mut self.away;
                    if *missing != Missing::Guest {
                        *host = host.saturating_add(1);
                    }
                    if *missing != Missing::Host {
                        *guest = guest.saturating_add(1);
                    }
                }
                Ok(vec![Step::Back(span(*elapsed))])
            }
            Entry::Late { .. } | Entry::Hidden => Ok(vec![Step::Nothing]),
        }
    }

    /// Ends the game because a person left. This is not in the record.
    pub fn abandon(&mut self, party: Party, elapsed: Duration) -> Option<Change> {
        if !self.plays() {
            return None;
        }
        let end = self.game.abandon(self.side(party), self.time + elapsed);
        let end = end.ok()?;
        self.count(&end);
        Some(end)
    }

    fn act(&mut self, by: Party, action: Action, time: Duration) -> Result<Vec<Step>, String> {
        let changes = self
            .game
            .act(self.side(by), action, time)
            .map_err(|error| error.to_string())?;
        for change in &changes {
            self.count(change);
        }
        Ok(changes.into_iter().map(Step::Game).collect())
    }

    fn next_game(&mut self, by: Party) -> Result<Vec<Step>, String> {
        if self.plays() {
            return Err("the game is not at its end".into());
        }
        if self.next != Some(!by) {
            self.next = Some(by);
            return Ok(vec![Step::NextAsked(by)]);
        }
        self.next = None;
        self.number = self.number.checked_add(1).ok_or("too many games")?;
        self.host = !self.host;
        self.game = new_game(&self.settings)?;
        self.time = Duration::ZERO;
        self.away = [0; 2];
        Ok(vec![Step::Started])
    }

    fn count(&mut self, change: &Change) {
        let Change::Ended(Ending { winner, .. }) = change else {
            return;
        };
        let (host, guest) = match winner.map(|side| self.party(side)) {
            Some(Party::Host) => (2, 0),
            Some(Party::Guest) => (0, 2),
            None => (1, 1),
        };
        self.score.host = self.score.host.saturating_add(host);
        self.score.guest = self.score.guest.saturating_add(guest);
        self.score.games = self.score.games.saturating_add(1);
    }
}

/// The other program can send each number. A very large one must not stop this
/// program when it adds the times.
fn span(millis: u64) -> Duration {
    const YEAR: u64 = 365 * 24 * 60 * 60 * 1000;
    Duration::from_millis(millis.min(YEAR))
}

fn new_game(settings: &Settings) -> Result<Match, &'static str> {
    Ok(Match::new(
        settings.start()?,
        ByColor::new_with(|_| settings.control),
    ))
}

fn safe(text: &str) -> String {
    crate::people::clean(text, 5)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::wire::Secret;
    use imperator_match::Reason;

    pub fn act(by: Party, act: Act, spent: u64) -> Entry {
        Entry::Act {
            by,
            spent,
            act,
            request: None,
        }
    }

    fn table(control: Option<&str>) -> Table {
        let settings = Settings {
            control: control.map(|text| text.parse().unwrap()),
            first: FirstColor::HostIsWhite,
            ..Settings::default()
        };
        let mut table = Table::new(&settings).unwrap();
        let start = Entry::Start {
            host: Secret([1; 16]),
            guest: Secret([2; 16]),
        };
        assert_eq!(table.apply(&start).unwrap(), [Step::Started]);
        table
    }

    fn play(table: &mut Table, moves: &str, spent: u64) {
        for text in moves.split_whitespace() {
            let entry = act(table.turn(), Act::Play(text.into()), spent);
            table.apply(&entry).unwrap();
        }
    }

    #[test]
    fn the_clocks_use_only_the_time_in_the_record() {
        let mut table = table(Some("60+1"));
        play(&mut table, "e2e4 e7e5 g1f3", 2500);
        let left = |table: &Table, side| table.game.left(side, table.time);
        let expected = Duration::from_millis(58_500);
        assert_eq!(left(&table, Color::White), Some(expected));
        assert_eq!(table.budget(), Some(Duration::from_secs(60)));
        table.apply(&Entry::Flag).unwrap();
        assert_eq!(table.game.ending().unwrap().reason, Reason::Time);
        assert_eq!((table.score.host, table.score.guest), (2, 0));
    }

    #[test]
    fn a_very_large_time_does_not_stop_the_program() {
        let mut table = table(None);
        for _ in 0..2_000 {
            play(
                &mut table,
                "g1f3 g8f6 f3g1 f6g8 b1c3 b8c6 c3b1 c6b8",
                u64::MAX,
            );
            if table.game.ending().is_some() {
                for by in [Party::Guest, Party::Host] {
                    table.apply(&act(by, Act::NextGame, 0)).unwrap();
                }
            }
        }
        let back = Entry::Back {
            missing: Missing::Both,
            elapsed: u64::MAX,
        };
        let steps = table.apply(&back).unwrap();
        assert!(matches!(steps[..], [Step::Back(time)] if time < Duration::from_secs(1 << 40)));
    }

    #[test]
    fn an_illegal_act_gives_an_error() {
        let mut first = table(None);
        for (by, what) in [
            (Party::Host, Act::Play("e2e5".into())),
            (Party::Host, Act::Play("\u{202e}e2".into())),
            (Party::Host, Act::Play("0000".into())),
            (Party::Guest, Act::Play("e7e5".into())),
            (Party::Guest, Act::AnswerDraw(true)),
            (Party::Guest, Act::AskTakeback),
            (Party::Guest, Act::NextGame),
        ] {
            let error = first.clone().apply(&act(by, what.clone(), 0));
            assert!(error.is_err(), "{what:?}");
        }
        assert!(first.apply(&Entry::Flag).is_err());
    }

    #[test]
    fn the_next_game_changes_the_colors_and_keeps_the_score() {
        let mut table = table(None);
        table.apply(&act(Party::Guest, Act::Resign, 0)).unwrap();
        table.apply(&act(Party::Guest, Act::NextGame, 0)).unwrap();
        assert!(!table.plays());
        table.apply(&act(Party::Guest, Act::NextGame, 0)).unwrap();
        assert!(!table.plays(), "one person asked two times");
        let steps = table.apply(&act(Party::Host, Act::NextGame, 0)).unwrap();
        assert_eq!(steps, [Step::Started]);
        assert_eq!((table.number, table.host), (2, Color::Black));
        table.apply(&act(Party::Host, Act::OfferDraw, 0)).unwrap();
        let yes = act(Party::Guest, Act::AnswerDraw(true), 0);
        table.apply(&yes).unwrap();
        let score = Score {
            host: 3,
            guest: 1,
            games: 2,
        };
        assert_eq!(table.score, score);
    }
}
