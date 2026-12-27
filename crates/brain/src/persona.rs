//! The personality of one player, its form, and what it learns.
//!
//! The human model gives the moves of a crowd: each move comes from a
//! different person. A persona is one person from that crowd. It leans to some
//! habits, and it plays the same opening move again.
//!
//! The numbers of a new persona come from the humans that `person.json`
//! describes. `scripts/people.py` and `scripts/form.py` measure them.

use std::collections::BTreeMap;
use std::sync::OnceLock;
use std::time::Duration;

use imperator_core::{Game, game::key};
use rand::rngs::StdRng;
use rand::{Rng, SeedableRng};
use rand_distr::{Distribution, StandardNormal};
use serde::{Deserialize, Serialize};
use shakmaty::{Bitboard, CastlingMode, Move, Position, Rank};

use crate::habit::{HABITS, habits};

/// What the measurement of the humans gives.
#[derive(Clone, Debug, Deserialize)]
pub struct People {
    /// The mean lean of all the humans, for each habit.
    middle: [f32; HABITS],
    /// Changes independent random numbers into leans that go together.
    factor: [[f32; HABITS]; HABITS],
    /// The spread of the logarithm of the pace.
    pace: f32,
    loyalty: Vec<Loyalty>,
    /// The change of the logarithm of the time after a loss of points.
    loss: Loss,
    /// Seconds on the clock, and the temperature of a human there.
    hurry: Vec<(f32, f32)>,
    form: Form,
}

#[derive(Clone, Copy, Debug, Deserialize)]
struct Loss {
    mean: f32,
    spread: f32,
}

/// How often a human plays its own move again, before some half move.
#[derive(Clone, Copy, Debug, Deserialize)]
struct Loyalty {
    before: usize,
    chance: f32,
}

#[derive(Clone, Copy, Debug, Deserialize)]
struct Form {
    /// The spread of the form in Elo.
    elo: f32,
    /// The part of the form that stays for the next game.
    keep: f32,
    /// The part of the form that stays after one hour without a game.
    hour: f32,
}

impl People {
    pub fn get() -> &'static People {
        static PEOPLE: OnceLock<People> = OnceLock::new();
        PEOPLE.get_or_init(|| {
            serde_json::from_str(include_str!("../person.json")).expect("a test reads this file")
        })
    }

    fn loyalty(&self, ply: usize) -> f32 {
        let found = self.loyalty.iter().find(|one| ply < one.before);
        found.map_or(0.0, |one| one.chance)
    }

    /// The temperature with this time on the clock. With a short clock, humans
    /// play more moves that the human model does not expect.
    fn hurry(&self, left: Duration) -> f32 {
        let left = left.as_secs_f32();
        let above = self.hurry.partition_point(|(seconds, _)| *seconds < left);
        let Some(high) = self.hurry.get(above) else {
            return 1.0;
        };
        let Some(low) = above.checked_sub(1).map(|place| self.hurry[place]) else {
            return high.1;
        };
        low.1 + (high.1 - low.1) * (left - low.0) / (high.0 - low.0)
    }

    /// The spread of one habit between the humans.
    fn spread(&self, habit: usize) -> f32 {
        let parts = self.factor[habit].iter().map(|part| part * part);
        parts.sum::<f32>().sqrt()
    }

    /// The half move where the leans start. The opening is a different habit.
    fn opening(&self) -> usize {
        self.loyalty.last().map_or(0, |one| one.before)
    }
}

/// One person. The document in the library has these fields.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Persona {
    /// Gives the persona its own opening moves.
    seed: u64,
    /// The leans at the birth. They never change.
    core: [f32; HABITS],
    /// The leans now.
    lean: [f32; HABITS],
    /// Multiplies the time of a human.
    pace: f32,
    /// Multiplies the time again after a loss of points. Some persons stop to
    /// think, and other persons play on.
    patience: f32,
    /// The form now, in Elo, and the time of its last change in seconds.
    form: f32,
    seen: u64,
    /// The number of games that the persona learned from.
    pub games: u32,
    /// The opening moves that the persona left behind, for each position. A
    /// new number gives the persona a new favorite move.
    turns: BTreeMap<u64, u32>,
    /// How the games with each opening position went.
    scores: BTreeMap<u64, f32>,
    /// The openings that the persona left behind, with the oldest first.
    #[serde(default)]
    pub story: Vec<Change>,
}

/// The persona stopped playing an opening move.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Change {
    /// Seconds after 1970.
    pub time: u64,
    /// The moves from the first position, and the last one is the move that
    /// the persona left.
    pub line: Vec<String>,
}

/// A game that is over, from the side of the persona.
#[derive(Clone, Copy, Debug)]
pub struct Lesson<'a> {
    pub game: &'a Game,
    /// The first half move that the persona saw. A game from the screen can
    /// start later than the first move.
    pub from: usize,
    /// The human chances and the expected points before each move of the
    /// persona, with the number of the half move.
    pub turns: &'a [Turn],
    /// The points of the persona less the points that the ratings predict.
    /// `None` is a game with no known result.
    pub surprise: Option<f32>,
    /// The time of the game, in seconds after 1970.
    pub time: u64,
}

/// One move of the persona.
#[derive(Clone, Debug)]
pub struct Turn {
    pub ply: usize,
    pub moves: Vec<(Move, f32)>,
    pub points: f32,
}

/// A change of the expected points that a person feels as a loss.
const LOSS: f32 = -0.1;
/// How far one point moves a lean. After 50 games, a person can see it.
const PACE: f32 = 0.06;
/// The part of the way to the core that a lean goes back in each game.
const PULL: f32 = 0.01;
/// The largest distance of a lean from the core, in spreads of the humans.
const REACH: f32 = 1.0;
/// A persona leaves an opening move when it lost this number of points more
/// than the ratings predict.
const PATIENCE: f32 = -2.5;
/// The part of an old opening score that stays after each game.
const MEMORY: f32 = 0.9;

impl Persona {
    /// A new person. The same seed gives the same person.
    pub fn born(seed: u64) -> Persona {
        let people = People::get();
        let mut random = StdRng::seed_from_u64(seed);
        let normal: [f32; HABITS] = std::array::from_fn(|_| StandardNormal.sample(&mut random));
        let core = std::array::from_fn(|habit| {
            let parts = people.factor[habit].iter().zip(normal);
            people.middle[habit] + parts.map(|(part, value)| part * value).sum::<f32>()
        });
        let pace: f32 = StandardNormal.sample(&mut random);
        let patience: f32 = StandardNormal.sample(&mut random);
        Persona {
            seed,
            core,
            lean: core,
            pace: (pace * people.pace).exp(),
            patience: (people.loss.mean + patience * people.loss.spread).exp(),
            form: 0.0,
            seen: 0,
            games: 0,
            turns: BTreeMap::new(),
            scores: BTreeMap::new(),
            story: Vec::new(),
        }
    }

    /// The leans now, in the order of [`crate::habit::NAMES`].
    pub fn leans(&self) -> &[f32; HABITS] {
        &self.lean
    }

    /// The distance of each lean from the mean of the humans, in spreads. A
    /// habit that is equal in all the humans gives zero.
    pub fn standing(&self) -> [f32; HABITS] {
        let people = People::get();
        std::array::from_fn(|habit| {
            let spread = people.spread(habit);
            if spread > 0.0 {
                (self.lean[habit] - people.middle[habit]) / spread
            } else {
                0.0
            }
        })
    }

    /// Multiplies the time of a human for each move.
    pub fn pace(&self) -> f32 {
        self.pace
    }

    /// Multiplies the time of a human for one move. `swing` is the change of
    /// the expected points since the last move of the persona.
    pub fn slowness(&self, swing: f32) -> f32 {
        if swing < LOSS {
            self.pace * self.patience
        } else {
            self.pace
        }
    }

    /// The temperature of the persona with this time on the clock.
    pub fn temperature(&self, left: Duration) -> f32 {
        People::get().hurry(left)
    }

    /// How much better the persona plays now, in Elo.
    pub fn form(&self) -> f32 {
        self.form
    }

    /// The person plays exactly at its level.
    pub fn rest(&mut self) {
        self.form = 0.0;
    }

    /// Removes the experience, and keeps the person.
    pub fn forget(&mut self) {
        *self = Persona::born(self.seed);
    }

    /// Changes the form before a game. `now` is in seconds. The mean of the
    /// form is zero, so the level stays correct.
    pub fn sit_down(&mut self, now: u64, random: &mut impl Rng) {
        let form = People::get().form;
        let hours = now.saturating_sub(self.seen) as f32 / 3600.0;
        let keep = form.keep * form.hour.powf(hours);
        let normal: f32 = StandardNormal.sample(random);
        self.form = keep * self.form + (1.0 - keep * keep).sqrt() * form.elo * normal;
        self.seen = now;
    }

    /// The chance that the persona plays its favorite move here.
    pub(crate) fn loyalty(&self, game: &Game) -> f32 {
        People::get().loyalty(ply(game))
    }

    /// The move that this person always prefers in a position.
    ///
    /// Each move gets a number that only depends on the person and the
    /// position. In a group of persons, the moves then have the chances of
    /// the human model. A small change of the level keeps the move.
    pub(crate) fn favorite(&self, game: &Game, moves: &[(Move, f32)]) -> Option<Move> {
        let place = key(game.position());
        let turn = self.turns.get(&place).copied().unwrap_or(0);
        let value = |(m, chance): &(Move, f32)| {
            let mut text = 0u64;
            for byte in m.to_uci(CastlingMode::Standard).to_string().bytes() {
                text = text * 256 + u64::from(byte);
            }
            let noise = mix(mix(mix(self.seed) ^ place) ^ text ^ (u64::from(turn) << 48));
            // A number between 0 and 1, but never one of the two.
            let share = ((noise >> 40) as f32 + 0.5) / (1u32 << 24) as f32;
            chance.max(f32::MIN_POSITIVE).ln() - (-share.ln()).ln()
        };
        let best = moves.iter().max_by(|a, b| value(a).total_cmp(&value(b)));
        best.map(|(m, _)| *m)
    }

    /// Changes the weights of the moves with the habits.
    pub fn bend(&self, game: &Game, moves: Vec<(Move, f32)>) -> Vec<(Move, f32)> {
        if ply(game) < People::get().opening() {
            return moves;
        }
        lean(game, moves, &self.lean)
    }

    /// Learns from a game. One game changes the persona only a little.
    ///
    /// A habit becomes stronger if the moves with this habit went better than
    /// the persona expected. The core pulls each habit back.
    pub fn learn(&mut self, lesson: &Lesson) {
        let people = People::get();
        let mut change = [0.0; HABITS];
        for pair in lesson.turns.windows(2) {
            let [turn, next] = pair else { continue };
            if turn.ply < lesson.from {
                continue;
            }
            let Some(play) = lesson.game.moves().get(turn.ply) else {
                continue;
            };
            let game = lesson.game.at(turn.ply);
            if ply(&game) < people.opening() {
                continue;
            }
            let gain = next.points - turn.points;
            let weights = lean(&game, turn.moves.clone(), &self.lean);
            let position = game.position();
            for (m, chance) in &weights {
                let part = f32::from(u8::from(m == play)) - chance;
                for (sum, value) in change.iter_mut().zip(habits(position, *m)) {
                    *sum += gain * part * value;
                }
            }
        }
        for (habit, step) in change.into_iter().enumerate() {
            // A habit that is equal in all the humans does not move.
            let reach = REACH * people.spread(habit);
            let core = self.core[habit];
            let moved = self.lean[habit] + PACE * step;
            let pulled = moved + PULL * (core - moved);
            self.lean[habit] = pulled.clamp(core - reach, core + reach);
        }
        if let Some(surprise) = lesson.surprise {
            self.judge(lesson, surprise);
        }
        self.games += 1;
    }

    /// Remembers how each opening position went, and leaves a bad move.
    fn judge(&mut self, lesson: &Lesson, surprise: f32) {
        let end = People::get().opening();
        let mut path = Vec::new();
        for turn in lesson.turns {
            let game = lesson.game.at(turn.ply);
            if turn.ply < lesson.from || ply(&game) >= end {
                continue;
            }
            let played = lesson.game.moves().get(turn.ply).copied();
            // Only a favorite move can go away.
            if self.favorite(&game, &turn.moves) == played {
                path.push((turn.ply, key(game.position())));
            }
        }
        for (_, place) in &path {
            let score = self.scores.entry(*place).or_default();
            *score = *score * MEMORY + surprise;
        }
        // The last bad position is the one to change. A person leaves a
        // variation before it leaves the opening.
        let bad = path
            .iter()
            .rfind(|(_, place)| self.scores[place] <= PATIENCE)
            .copied();
        if let Some((ply, place)) = bad {
            *self.turns.entry(place).or_default() += 1;
            let moves = lesson.game.moves()[..=ply].iter();
            let mode = lesson.game.mode();
            self.story.push(Change {
                time: lesson.time,
                line: moves.map(|m| m.to_uci(mode).to_string()).collect(),
            });
            // The new variation gets a fair chance from the start.
            for (_, place) in &path {
                self.scores.remove(place);
            }
        }
    }
}

/// The number of half moves before this position, also for a game that starts
/// from a different position.
///
/// A position from a picture has no move number. It is not an opening, and
/// the persona plays it as the middle of a game.
fn ply(game: &Game) -> usize {
    let first = &game.positions()[0];
    let ranks = Bitboard::from_rank(Rank::Second) | Bitboard::from_rank(Rank::Seventh);
    let full = first.board().occupied().count() == 32 && ranks.is_subset(first.board().pawns());
    if first.fullmoves().get() == 1 && !full {
        return People::get().opening() + game.moves().len();
    }
    let position = game.position();
    let full = position.fullmoves().get() as usize;
    2 * (full - 1) + usize::from(position.turn().is_black())
}

fn lean(game: &Game, moves: Vec<(Move, f32)>, lean: &[f32; HABITS]) -> Vec<(Move, f32)> {
    let position = game.position();
    let mut bent: Vec<(Move, f32)> = moves
        .into_iter()
        .map(|(m, weight)| {
            let facts = habits(position, m);
            let sum: f32 = facts.iter().zip(lean).map(|(fact, lean)| fact * lean).sum();
            (m, weight * sum.exp())
        })
        .collect();
    let sum: f32 = bent.iter().map(|(_, weight)| weight).sum();
    for (_, weight) in &mut bent {
        *weight /= sum;
    }
    bent
}

/// Changes a number into one that looks random (SplitMix64).
fn mix(value: u64) -> u64 {
    let mut z = value.wrapping_add(0x9e37_79b9_7f4a_7c15);
    z = (z ^ (z >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
    z = (z ^ (z >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
    z ^ (z >> 31)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::habit::NAMES;

    /// The legal moves with equal chances.
    fn equal(game: &Game) -> Vec<(Move, f32)> {
        let legal = game.position().legal_moves();
        let chance = 1.0 / legal.len() as f32;
        legal.iter().map(|m| (*m, chance)).collect()
    }

    fn play(moves: &[&str]) -> Game {
        let mut game = Game::default();
        for text in moves {
            game.play_uci(text).unwrap();
        }
        game
    }

    const MIDDLE: &str = "r2q1rk1/ppp2ppp/2np1n2/2b1p1B1/2B1P1b1/2NP1N2/PPP2PPP/R2Q1RK1 w - - 0 12";

    #[test]
    fn the_same_seed_is_the_same_person() {
        assert_eq!(Persona::born(5), Persona::born(5));
        let (a, b) = (Persona::born(5), Persona::born(6));
        assert_ne!(a.lean, b.lean);
        assert_ne!(a.pace, b.pace);
    }

    #[test]
    fn a_group_of_persons_has_the_spread_of_the_humans() {
        let people = People::get();
        let group: Vec<Persona> = (0..4000).map(Persona::born).collect();
        for (habit, name) in NAMES.iter().enumerate() {
            let values = group.iter().map(|one| one.core[habit]);
            let mean = values.clone().sum::<f32>() / group.len() as f32;
            let spread = values.map(|v| (v - mean).powi(2)).sum::<f32>() / group.len() as f32;
            let wanted: f32 = people.factor[habit].iter().map(|part| part * part).sum();
            assert!((mean - people.middle[habit]).abs() < 0.02, "{name}: {mean}");
            assert!((spread - wanted).abs() < 0.1 * wanted + 1e-6, "{name}");
        }
    }

    #[test]
    fn a_group_of_persons_has_the_chances_of_the_model() {
        let game = Game::default();
        let mut moves = equal(&game);
        moves.truncate(3);
        for (one, chance) in moves.iter_mut().zip([0.6, 0.3, 0.1]) {
            one.1 = chance;
        }
        let mut count = [0i32; 3];
        for seed in 0..4000 {
            let favorite = Persona::born(seed).favorite(&game, &moves).unwrap();
            count[moves.iter().position(|(m, _)| *m == favorite).unwrap()] += 1;
        }
        for (count, wanted) in count.iter().zip([2400i32, 1200, 400]) {
            assert!((*count - wanted).abs() < 130, "{count} {wanted}");
        }
    }

    #[test]
    fn a_small_change_of_the_level_keeps_the_favorite_move() {
        let game = Game::default();
        let before = equal(&game);
        let after: Vec<_> = before
            .iter()
            .enumerate()
            .map(|(place, (m, chance))| (*m, chance * (1.0 + 0.05 * (place % 3) as f32)))
            .collect();
        let same = (0..500)
            .map(Persona::born)
            .filter(|one| one.favorite(&game, &before) == one.favorite(&game, &after));
        assert!(same.count() > 450);
    }

    #[test]
    fn a_lean_makes_its_moves_more_probable() {
        let game = Game::from_fen(MIDDLE).unwrap();
        let mut person = Persona::born(1);
        person.lean = [0.0; HABITS];
        let share = |person: &Persona| -> f32 {
            let moves = person.bend(&game, equal(&game));
            assert!((moves.iter().map(|(_, w)| w).sum::<f32>() - 1.0).abs() < 1e-4);
            let captures = moves.iter().filter(|(m, _)| m.is_capture());
            captures.map(|(_, weight)| weight).sum()
        };
        let before = share(&person);
        person.lean[NAMES.iter().position(|name| *name == "capture").unwrap()] = 0.5;
        assert!(share(&person) > before * 1.2);
    }

    #[test]
    fn the_leans_do_not_change_the_opening() {
        let game = Game::default();
        let person = Persona::born(1);
        assert_eq!(person.bend(&game, equal(&game)), equal(&game));
    }

    #[test]
    fn the_standing_compares_a_person_with_the_humans() {
        let people = People::get();
        let mut person = Persona::born(1);
        person.lean = people.middle;
        assert_eq!(person.standing(), [0.0; HABITS]);
        let real = (0..HABITS).find(|habit| people.spread(*habit) > 0.0);
        let real = real.unwrap();
        person.lean[real] += 2.0 * people.spread(real);
        assert!((person.standing()[real] - 2.0).abs() < 1e-3);
    }

    #[test]
    fn a_position_from_a_picture_is_not_an_opening() {
        let picture = Game::from_fen(&MIDDLE.replace(" 0 12", " 0 1")).unwrap();
        let end = People::get().opening();
        assert_eq!(ply(&picture), end);
        assert_eq!(ply(&Game::from_fen(MIDDLE).unwrap()), 22);
        assert_eq!(ply(&play(&["e2e4", "e7e5", "g1f3"])), 3);
        assert_eq!(Persona::born(1).loyalty(&picture), 0.0);
    }

    #[test]
    fn the_form_has_no_effect_on_the_mean_and_goes_away() {
        let mut random = StdRng::seed_from_u64(3);
        let mut person = Persona::born(1);
        let mut forms = Vec::new();
        for game in 0..20_000u64 {
            person.sit_down(game * 600, &mut random);
            forms.push(person.form());
        }
        let mean = forms.iter().sum::<f32>() / forms.len() as f32;
        let spread = (forms.iter().map(|f| f * f).sum::<f32>() / forms.len() as f32).sqrt();
        let wanted = People::get().form.elo;
        assert!(mean.abs() < 3.0, "{mean}");
        assert!((spread - wanted).abs() < 3.0, "{spread}");
        // One day later, nothing of a very good form is there.
        let later = |hours: u64| {
            let mut random = StdRng::seed_from_u64(4);
            let mut one = Persona::born(1);
            one.sit_down(0, &mut random);
            one.form = 300.0;
            one.sit_down(hours * 3600, &mut random);
            one.form
        };
        assert!(later(0) > 180.0);
        assert!(later(24).abs() < 120.0);
    }

    #[test]
    fn a_short_clock_makes_the_moves_vary() {
        let person = Persona::born(1);
        let at = |seconds| person.temperature(Duration::from_secs(seconds));
        assert!(at(0) >= at(10));
        assert!(at(10) > at(40));
        assert_eq!(at(300), 1.0);
    }

    #[test]
    fn a_loss_changes_the_pace() {
        let mut person = Persona::born(1);
        (person.pace, person.patience) = (2.0, 1.5);
        assert_eq!(person.slowness(0.0), 2.0);
        assert_eq!(person.slowness(-0.3), 3.0);
        assert_eq!(person.slowness(0.3), 2.0);
    }

    /// A lesson where each capture of the persona gains or loses points.
    fn captures(person: &mut Persona, gain: f32) {
        let mut game = Game::from_fen(MIDDLE).unwrap();
        let mut turns = Vec::new();
        for (ply, text) in ["g5f6", "d8f6", "c3d5", "f6d8"].into_iter().enumerate() {
            if ply % 2 == 0 {
                turns.push(Turn {
                    ply,
                    moves: equal(&game),
                    points: 0.5 + gain * (ply / 2) as f32,
                });
            }
            game.play_uci(text).unwrap();
        }
        person.learn(&Lesson {
            game: &game,
            from: 0,
            turns: &turns,
            surprise: None,
            time: 0,
        });
    }

    #[test]
    fn a_habit_that_goes_well_grows_but_the_core_holds_it() {
        let habit = NAMES.iter().position(|name| *name == "capture").unwrap();
        let mut good = Persona::born(1);
        let mut bad = good.clone();
        captures(&mut good, 0.1);
        captures(&mut bad, -0.1);
        assert!(good.lean[habit] > good.core[habit]);
        assert!(bad.lean[habit] < bad.core[habit]);
        let one = good.lean[habit] - good.core[habit];
        for _ in 0..5000 {
            captures(&mut good, 0.4);
        }
        let all = good.lean[habit] - good.core[habit];
        let spread: f32 = People::get().factor[habit].iter().map(|p| p * p).sum();
        assert!(one < 0.2 * spread.sqrt(), "one game is too much: {one}");
        assert!(all <= REACH * spread.sqrt() + 1e-4, "{all}");
        assert_eq!(good.core, bad.core);
        assert_eq!(good.games, 5001);
        good.forget();
        assert_eq!(good, Persona::born(1));
    }

    #[test]
    fn a_person_leaves_an_opening_that_loses() {
        let mut person = Persona::born(1);
        let start = Game::default();
        let first = person.favorite(&start, &equal(&start)).unwrap();
        let text = first.to_uci(CastlingMode::Standard).to_string();
        let game = play(&[&text]);
        let turns = [Turn {
            ply: 0,
            moves: equal(&start),
            points: 0.5,
        }];
        let mut games = |surprise: f32, count: usize| {
            for _ in 0..count {
                person.learn(&Lesson {
                    game: &game,
                    from: 0,
                    turns: &turns,
                    surprise: Some(surprise),
                    time: 7,
                });
            }
            person.favorite(&start, &equal(&start)).unwrap() == first
        };
        assert!(games(0.5, 20), "a good opening stays");
        assert!(games(-0.5, 3), "some losses are not a reason");
        assert!(!games(-0.5, 20), "many losses are one");
        assert_eq!(person.story[0].line, [text]);
        assert_eq!(person.story[0].time, 7);
    }

    #[test]
    fn json_keeps_a_person() {
        let mut person = Persona::born(9);
        person.turns.insert(u64::MAX, 2);
        person.scores.insert(3, -0.5);
        let text = serde_json::to_string(&person).unwrap();
        assert_eq!(serde_json::from_str::<Persona>(&text).unwrap(), person);
    }
}
