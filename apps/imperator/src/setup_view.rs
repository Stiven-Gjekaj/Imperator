//! The page for a new game.

use imperator_core::Game;
use imperator_library::openings;
use rand::RngExt;
use shakmaty::Color;
use slint::{ComponentHandle, ModelRc, SharedString, VecModel};

use crate::app::{App, with};
use crate::board_view::update;
use crate::setup::{self, Odds, Plan, Players};
use crate::table::Bot;
use crate::ui;
use crate::words::t;

/// The most openings that the list shows.
const FOUND: usize = 8;

/// Tells what a level means.
pub fn level_words(level: i32) -> &'static str {
    match level {
        ..700 => "Knows the moves",
        700..1000 => "Beginner",
        1000..1300 => "Plays sometimes",
        1300..1600 => "Plays often",
        1600..1900 => "Club player",
        1900..2200 => "Strong club player",
        2200..2500 => "Master",
        2500..2800 => "Grandmaster",
        _ => "The strongest humans",
    }
}

impl App {
    pub fn connect_setup(&self) {
        let data = self.window.global::<ui::SetupData>();
        let prefs = self.prefs.borrow().clone();
        data.set_mode(prefs.mode);
        data.set_level(prefs.level.into());
        data.set_other_level(prefs.other_level.into());
        data.set_side(prefs.side);
        data.set_clock(prefs.clock);
        data.set_minutes(prefs.minutes as f32);
        data.set_increment(prefs.increment as f32);
        data.set_human_time(prefs.human_time);
        data.set_adaptive(prefs.adaptive);
        data.set_ladder_level(prefs.ladder_level.into());
        let odds = Odds::ALL.map(|(_, name)| SharedString::from(t(name)));
        data.set_odds_names(ModelRc::new(VecModel::from(odds.to_vec())));
        data.set_openings(ModelRc::from(self.lists.openings.clone()));
        data.on_level_changed(|| with(|app| app.show_level()));
        data.on_search_opening(|text| with(|app| app.find_openings(&text)));
        data.on_play(|| with(|app| app.play_from_page()));
        data.on_edit_position(|| {
            with(|app| {
                let fen = app.window.global::<ui::SetupData>().get_fen();
                app.edit_position(&fen);
            });
        });
        self.show_level();
        self.find_openings("");
    }

    pub fn show_level(&self) {
        let data = self.window.global::<ui::SetupData>();
        if data.get_ladder() {
            data.set_level(data.get_ladder_level());
            data.set_opponent(-1);
        }
        data.set_level_text(t(level_words(data.get_level())).into());
        data.set_other_level_text(t(level_words(data.get_other_level())).into());
    }

    /// Each word of the search is in the name or in the code of the opening.
    fn find_openings(&self, text: &str) {
        let words: Vec<String> = text.split_whitespace().map(str::to_lowercase).collect();
        let all = openings::all();
        let mut found: Vec<usize> = (0..all.len())
            .filter(|place| {
                let name = format!("{} {}", all[*place].eco, all[*place].name).to_lowercase();
                words.iter().all(|word| name.contains(word.as_str()))
            })
            .collect();
        // The short names come first, because they are the main lines.
        found.sort_by_key(|place| (all[*place].name.len(), *place));
        found.truncate(FOUND);
        let rows = found.iter().map(|place| {
            let one = &all[*place];
            SharedString::from(format!("{}  {}", one.name, one.moves))
        });
        update(&self.lists.openings, rows.collect());
        self.window.global::<ui::SetupData>().set_opening(-1);
        self.play.found.replace(found);
    }

    fn start_position(&self, data: &ui::SetupData) -> Result<Game, String> {
        match data.get_start() {
            1 => Game::from_fen(data.get_fen().trim()).map_err(|error| error.to_string()),
            2 => {
                let found = self.play.found.borrow();
                let place = usize::try_from(data.get_opening())
                    .ok()
                    .and_then(|row| found.get(row));
                let place = place.ok_or_else(|| t("Select an opening from the list."))?;
                Ok(openings::all()[*place].game())
            }
            3 => Ok(setup::chess960(rand::rng().random_range(0..960))),
            _ => Ok(Game::default()),
        }
    }

    fn play_from_page(&self) {
        let data = self.window.global::<ui::SetupData>();
        data.set_fen_error("".into());
        data.set_status("".into());
        let level = |level: i32| u16::try_from(level.clamp(400, 3000)).expect("a small number");
        let opponent = {
            let roster = self.roster.borrow();
            let place = usize::try_from(data.get_opponent()).ok();
            let one = place.and_then(|place| roster.list().get(place));
            one.map_or_else(String::new, |one| one.key.clone())
        };
        self.choose(|prefs| {
            prefs.mode = data.get_mode();
            prefs.opponent = opponent;
            if !data.get_ladder() {
                prefs.level = level(data.get_level());
            }
            prefs.other_level = level(data.get_other_level());
            prefs.side = data.get_side();
            prefs.clock = data.get_clock();
            prefs.minutes = data.get_minutes() as u32;
            prefs.increment = data.get_increment() as u32;
            prefs.human_time = data.get_human_time();
            prefs.adaptive = data.get_adaptive();
        });
        let start = match self.start_position(&data) {
            Ok(start) => start,
            Err(error) => {
                if data.get_start() == 1 {
                    data.set_fen_error(error.into());
                } else {
                    data.set_status(error.into());
                }
                return;
            }
        };
        let bot = |level: u16, name: String| Bot {
            name,
            elo: level,
            key: String::new(),
            human_time: data.get_human_time(),
            slow: 1.0,
        };
        let first = level(data.get_level());
        let players = match data.get_mode() {
            0 => {
                let side = match data.get_side() {
                    0 => Color::White,
                    1 => Color::Black,
                    _ => Color::from_white(rand::rng().random()),
                };
                let opponent = self.bot_of(data.get_opponent(), data.get_human_time());
                let usual = || bot(first, "Imperator".to_string());
                Players::Bot(self.name(), side, opponent.unwrap_or_else(usual))
            }
            1 => Players::People(t("White"), t("Black")),
            _ => {
                let second = level(data.get_other_level());
                let name = "Imperator".to_string();
                Players::Bots(bot(first, name.clone()), bot(second, name))
            }
        };
        let table = setup::table(Plan {
            start,
            players,
            control: setup::control(
                data.get_clock(),
                data.get_minutes() as u32,
                data.get_increment() as u32,
            ),
            odds: usize::try_from(data.get_odds())
                .ok()
                .filter(|_| data.get_mode() == 0)
                .and_then(|place| Odds::ALL.get(place))
                .map_or(Odds::Nothing, |(odds, _)| *odds),
        });
        match table {
            Ok(mut table) => {
                table.ladder = data.get_ladder() && data.get_mode() == 0;
                self.window.global::<ui::Look>().set_blind(data.get_blind());
                self.sit(table);
            }
            Err(error) => data.set_status(t(&error).into()),
        }
    }
}
