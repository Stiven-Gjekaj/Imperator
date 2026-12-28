//! A game in the window: the moves, the clocks, the offers, and the hints.

use std::fs;
use std::time::Duration;

use imperator_core::Elo;
use imperator_export::Sound;
use imperator_library::openings;
use imperator_match::{Action, Event, MatchError, Reason};
use rand::RngExt;
use shakmaty::{Color, Move, Position};
use slint::{ComponentHandle, ModelRc, SharedString, TimerMode, VecModel};

use crate::app::{App, copy, later, with};
use crate::board::{Board, ends};
use crate::board_view::{kind, update};
use crate::mind::{Answer, Question, Thought};
use crate::rating::{bot_text, level_text};
use crate::table::{Kept, Place, Seat, Table, adapted, captured, clock_text, result_text};
use crate::tree::{Cell, ROOT, Row, Tree};
use crate::words::{mark, t, tf};
use crate::{log, ui};
use imperator_link::Command;

/// The game that runs, so that a crash loses nothing.
const RUNNING: &str = "running.json";

impl App {
    pub fn connect_game(&self) {
        let data = self.window.global::<ui::GameData>();
        data.on_go(|node| {
            with(|app| app.walk(|tree| tree.go(usize::try_from(node).unwrap_or(ROOT))));
        });
        data.on_first(|| with(|app| app.walk(Tree::start)));
        data.on_back(|| with(|app| app.walk(Tree::back)));
        data.on_forward(|| with(|app| app.walk(Tree::forward)));
        data.on_last(|| with(|app| app.walk(Tree::end)));
        data.on_flip(|| with(|app| app.flip()));
        data.on_resign(|| with(|app| app.ask_to_resign()));
        data.on_draw(|| with(|app| app.offer_draw()));
        data.on_takeback(|| with(|app| app.take_back()));
        data.on_hint(|| with(|app| app.hint()));
        data.on_answer(|yes| with(|app| app.answer(yes)));
        data.on_again(|| with(|app| app.again()));
        data.on_leave(|| with(|app| app.ask_to_leave()));
        data.on_pause(|| with(|app| app.unpause()));
        data.on_copy_pgn(|| with(|app| app.copy_pgn()));
        data.on_copy_fen(|| with(|app| app.copy_fen()));
        data.on_menu(|node, action| {
            with(|app| app.menu(usize::try_from(node).unwrap_or(ROOT), &action));
        });
        data.on_typed(|text| {
            let mut used = false;
            with(|app| used = app.type_move(&text));
            used
        });
    }

    /// Puts a new game on the board.
    pub fn sit(&self, mut table: Table) {
        if table.place == Place::Here && self.mirror_runs() {
            return self.toast(t(
                "A game with a friend or on Lichess is on the board. Complete it first.",
            ));
        }
        // The game of before goes to the library first.
        self.store_table();
        self.status("");
        self.window.global::<ui::GameData>().set_score("".into());
        self.close_review();
        self.give_tastes(&mut table);
        let bottom = table.bottom();
        let quiet = table.place == Place::Lichess;
        self.table.replace(Some(table));
        self.play.paused.set(false);
        self.play.warned.set(false);
        self.turn_board(bottom == Color::Black);
        self.window.global::<ui::Shell>().set_board(true);
        self.prepare_bots();
        self.changed();
        // A game of the bot comes without a question, so the keys stay where
        // the person works.
        if !quiet {
            self.window.invoke_focus_board();
        }
    }

    /// Opens the game that a crash or a stop left.
    pub fn resume(&self) {
        let path = self.file(RUNNING);
        let Ok(text) = fs::read_to_string(&path) else {
            return;
        };
        let table = serde_json::from_str::<Kept>(&text)
            .map_err(|error| error.to_string())
            .and_then(|kept| Table::open(kept).map_err(|error| error.to_string()));
        match table {
            Ok(table) if !table.over() && !table.remote() => {
                self.sit(table);
                self.pause();
            }
            Ok(_) => {}
            Err(error) => {
                log::say(format!("{} has a fault: {error}", path.display()));
                let _ = fs::rename(&path, path.with_extension("fault"));
            }
        }
    }

    /// Stops the clocks until the person continues.
    pub fn pause(&self) {
        self.play.paused.set(true);
        self.play.turn.set(self.play.turn.get() + 1);
        self.play.wait.stop();
        self.play.thinks.set(false);
        if let Some(table) = &mut *self.table.borrow_mut() {
            table.play.pause(self.now());
        }
        self.mind.forget();
        self.show();
    }

    fn unpause(&self) {
        self.play.paused.set(false);
        if let Some(table) = &mut *self.table.borrow_mut() {
            table.play.resume(self.now());
        }
        self.changed();
        self.window.invoke_focus_board();
    }

    /// Writes the game that runs. A complete game leaves no file.
    pub fn keep_table(&self) {
        match &*self.table.borrow() {
            Some(table) if !table.over() && !table.remote() => {
                let kept = table.keep(self.now());
                if let Ok(text) = serde_json::to_string(&kept) {
                    self.disk.write(self.file(RUNNING), text);
                }
            }
            _ => self.disk.remove(self.file(RUNNING)),
        }
    }

    /// The game that runs now is on a different program also.
    pub fn mirror_runs(&self) -> bool {
        let table = self.table.borrow();
        let table = table.as_ref();
        table.is_some_and(|table| table.place != Place::Here && !table.over())
    }

    /// The other program changed the game.
    pub fn mirrored(&self, longer: bool, ended: bool) {
        self.changed();
        if longer {
            self.sound_here();
        }
        if ended {
            self.sound(Sound::End);
            self.ended();
        }
    }

    /// Sends an act to the other program. Only a move is on the board before
    /// the answer.
    fn act_there(&self, place: Place, side: Color, action: Action) -> Result<(), MatchError> {
        if let Action::Play(play) = action {
            let now = self.now();
            if let Some(table) = &mut *self.table.borrow_mut() {
                if side != table.play.turn() {
                    return Err(MatchError::Turn);
                }
                table.act(side, Action::Play(play), now)?;
            }
            self.changed();
            self.sound_here();
        }
        match place {
            Place::Friend => self.tell_friend(Command::Act(action)),
            Place::Lichess => self.tell_lichess(imperator_lichess::Command::Act(action)),
            Place::Here => {}
        }
        Ok(())
    }

    /// Changes the game. Afterwards the window shows it and the next player
    /// gets the question.
    fn act(&self, side: Color, action: Action) -> Result<Vec<Event>, MatchError> {
        let place = match &*self.table.borrow() {
            Some(table) => table.place,
            None => return Ok(Vec::new()),
        };
        if place != Place::Here {
            return self.act_there(place, side, action).map(|()| Vec::new());
        }
        let now = self.now();
        let events = match &mut *self.table.borrow_mut() {
            Some(table) => table.act(side, action, now)?,
            None => return Ok(Vec::new()),
        };
        self.changed();
        for event in &events {
            match event {
                Event::Played { .. } => self.sound_here(),
                Event::Ended(_) => {
                    self.sound(Sound::End);
                    self.ended();
                }
                Event::DrawDeclined(_) => self.toast(t("The offer is declined.")),
                _ => {}
            }
        }
        Ok(events)
    }

    /// The game changed: all older questions are now without a use.
    fn changed(&self) {
        self.play.turn.set(self.play.turn.get() + 1);
        self.play.wait.stop();
        self.play.thinks.set(false);
        self.play.hint.set(None);
        self.play.hint_step.set(0);
        self.keep_table();
        self.next();
        self.show();
        self.play_wish();
        self.open_lichess();
    }

    /// Asks the bot that must move now.
    pub fn next(&self) {
        if self.play.paused.get() || !self.play.ready.get() || self.play.thinks.get() {
            return;
        }
        let question = self
            .table
            .borrow()
            .as_ref()
            .and_then(|table| table.question(self.now()));
        let Some(question) = question else {
            return;
        };
        self.play.thinks.set(true);
        let turn = self.play.turn.get();
        self.mind.think(question, move |answer| {
            later(move |app| app.thought(turn, answer));
        });
        self.show_players();
    }

    fn thought(&self, turn: u64, answer: Result<Answer, String>) {
        if turn != self.play.turn.get() {
            return;
        }
        match answer {
            Ok(Answer::Thought(thought)) => {
                let wait = thought.wait;
                self.play.wait.start(TimerMode::SingleShot, wait, move || {
                    with(|app| app.bot_acts(turn, &thought));
                });
            }
            Ok(_) => {}
            Err(error) => {
                self.play.thinks.set(false);
                self.note(&tf("The bot cannot move: {}", &[&error]));
                self.show_players();
            }
        }
    }

    fn bot_acts(&self, turn: u64, thought: &Thought) {
        if turn != self.play.turn.get() {
            return;
        }
        let (side, action) = {
            let mut table = self.table.borrow_mut();
            let Some(table) = &mut *table else { return };
            let side = table.play.turn();
            (side, table.decide(side, thought, rand::rng().random()))
        };
        // The time can be over now, and the clock then ends the game.
        let _ = self.act(side, action);
    }

    /// The person made a move on the board.
    pub fn person_plays(&self, play: Move) {
        if self.in_lesson() {
            return self.lesson_plays(play);
        }
        let side = {
            let table = self.table.borrow();
            let Some(table) = &*table else { return };
            (table.live() && !table.over()).then(|| table.play.turn())
        };
        match side {
            Some(side) => {
                if self.act(side, Action::Play(play)).is_err() {
                    self.show();
                }
            }
            None => self.walk(|tree| {
                tree.play(play);
            }),
        }
    }

    /// Plays the move that the person made before the turn.
    fn play_wish(&self) {
        if self.in_lesson() {
            return;
        }
        let mine = self
            .table
            .borrow()
            .as_ref()
            .is_some_and(|table| table.live() && *table.hands().get(table.play.turn()));
        if mine && let Some(play) = self.board.change(|board| board.take_wish()) {
            self.person_plays(play);
        }
    }

    pub fn type_move(&self, text: &str) -> bool {
        let play = self.board.look(|board| board.read(text));
        if let Some(play) = play {
            self.person_plays(play);
        }
        play.is_some()
    }

    /// Goes to a different position in the list of moves.
    pub fn walk(&self, step: impl FnOnce(&mut Tree)) {
        let next = match &mut *self.table.borrow_mut() {
            Some(table) => {
                let before = table.tree.at();
                step(&mut table.tree);
                let at = table.tree.at();
                at != before && table.tree.node(at).parent == before && at != ROOT
            }
            None => false,
        };
        self.show();
        // Only a step forward sounds as a move.
        if next {
            self.sound_here();
        }
    }

    /// The sound of the move that the board shows.
    fn sound_here(&self) {
        let sound = match &*self.table.borrow() {
            Some(table) => {
                let here = table.tree.here();
                match here.play {
                    Some(_) if here.position.is_check() => Sound::Check,
                    Some(play) if play.is_capture() => Sound::Capture,
                    Some(_) => Sound::Move,
                    None => return,
                }
            }
            None => return,
        };
        self.sound(sound);
    }

    pub fn flip(&self) {
        self.board.change(|board| board.flipped = !board.flipped);
        self.show_players();
    }

    /// The side that an action of the person is for.
    pub fn speaker(&self) -> Option<Color> {
        let table = self.table.borrow();
        let table = table.as_ref()?;
        if table.over() {
            return None;
        }
        let both = *table.hands().get(table.play.turn());
        table.person().or(both.then(|| table.play.turn()))
    }

    pub fn resign(&self) {
        if let Some(side) = self.speaker() {
            let _ = self.act(side, Action::Resign);
        }
    }

    pub fn offer_draw(&self) {
        let Some(side) = self.speaker() else { return };
        if self.act(side, Action::OfferDraw).is_err() {
            self.toast(t("You cannot offer a draw now."));
            return;
        }
        let answer = {
            let table = self.table.borrow();
            let Some(table) = &*table else { return };
            let bot = table.seats.get(!side).bot().is_some();
            if !bot {
                self.toast(t("You offered a draw."));
            }
            bot.then(|| table.accepts_draw(!side))
        };
        if let Some(answer) = answer {
            let _ = self.act(!side, Action::AnswerDraw(answer));
        }
    }

    fn answer(&self, yes: bool) {
        let side = match &*self.table.borrow() {
            Some(table) => {
                let asked = table.play.draw_offer().map(|side| (side, true));
                asked.or(table.play.takeback_offer().map(|side| (side, false)))
            }
            None => None,
        };
        if let Some((side, draw)) = side {
            let action = if draw {
                Action::AnswerDraw(yes)
            } else {
                Action::AnswerTakeback(yes)
            };
            let _ = self.act(!side, action);
        }
    }

    pub fn take_back(&self) {
        if !self.window.global::<ui::GameData>().get_can_takeback() {
            return;
        }
        if self.mirror_runs() {
            if let Some(side) = self.speaker() {
                let _ = self.act(side, Action::AskTakeback);
                self.toast(t("You asked to take back your last move."));
            }
            return;
        }
        let now = self.now();
        let done = match &mut *self.table.borrow_mut() {
            Some(table) => {
                // Two people at one board take back the last move.
                let side = table.person().unwrap_or(!table.play.turn());
                table.take_back(side, now).is_some()
            }
            None => false,
        };
        if done {
            self.changed();
        }
    }

    /// Three steps: the piece, the square, and the move.
    pub fn hint(&self) {
        if !self.window.global::<ui::GameData>().get_can_hint() {
            return;
        }
        let question = {
            let mut table = self.table.borrow_mut();
            let Some(table) = &mut *table else { return };
            if self.play.hint_step.get() == 0 {
                table.hints += 1;
            }
            Question {
                game: table.play.game().clone(),
                elo: Elo::nearest(2800),
                opponent: Elo::nearest(2800),
                temperature: 1.0,
                pace: None,
                slow: 1.0,
                taste: Default::default(),
                before: None,
            }
        };
        self.keep_table();
        if self.play.hint.get().is_some() {
            self.show_hint();
            return;
        }
        let turn = self.play.turn.get();
        self.mind.think(question, move |answer| {
            later(move |app| {
                if turn != app.play.turn.get() {
                    return;
                }
                match answer {
                    Ok(Answer::Thought(thought)) => {
                        app.play.hint.set(Some(thought.play));
                        app.show_hint();
                    }
                    Ok(_) => {}
                    Err(error) => app.toast(error),
                }
            });
        });
    }

    fn show_hint(&self) {
        let Some(play) = self.play.hint.get() else {
            return;
        };
        let step = (self.play.hint_step.get() + 1).min(3);
        self.play.hint_step.set(step);
        let (from, to) = ends(play);
        let (squares, text) = match step {
            1 => (vec![from], t("Look at this piece.")),
            2 => (vec![to], t("This square is important.")),
            _ => (vec![from, to], t("This is the move.")),
        };
        self.board.change(|board| board.set_hint(squares));
        self.note(&text);
    }

    /// A line about the connection. It stays until the connection changes.
    pub fn status(&self, text: &str) {
        self.window.global::<ui::GameData>().set_status(text.into());
    }

    pub fn note(&self, text: &str) {
        self.window.global::<ui::GameData>().set_note(text.into());
    }

    /// Moves the clocks, and ends the game when a time is over.
    pub fn tick(&self) {
        let now = self.now();
        let event = match &mut *self.table.borrow_mut() {
            // The other program decides when the time is over.
            Some(table) if table.place == Place::Here => table.play.tick(now),
            Some(_) => None,
            None => None,
        };
        match event {
            Some(event) => {
                if let Some(table) = &mut *self.table.borrow_mut() {
                    table.follow(event);
                }
                self.changed();
                self.sound(Sound::End);
                self.ended();
            }
            None => {
                self.show_players();
                // One warning for each game is sufficient.
                let low = self.window.global::<ui::GameData>().get_bottom();
                if low.low && low.runs && !self.play.warned.replace(true) {
                    self.sound(Sound::LowTime);
                }
            }
        }
    }

    /// The game is over: it goes to the library, and the levels that depend on
    /// results change.
    fn ended(&self) {
        self.store_table();
        let table = self.table.borrow();
        let Some(table) = &*table else { return };
        self.learn_from_table(table);
        if let Some((drill, good)) = table.drill.zip(table.drill_done()) {
            return self.drill_ended(drill.id, good);
        }
        let Some((side, score)) = table
            .person()
            .and_then(|side| Some((side, table.score_of(side)?)))
        else {
            return;
        };
        let Some(bot) = table.seats.get(!side).bot() else {
            return;
        };
        let abandoned = table
            .play
            .ending()
            .is_some_and(|ending| ending.reason == Reason::Abandoned);
        // A game of two moves tells nothing about a level.
        if abandoned || table.play.game().moves().len() < 4 || !table.is_even() {
            return;
        }
        let data = self.window.global::<ui::SetupData>();
        if table.ladder {
            let step = self.prefs.borrow().ladder_level;
            if score == 1.0 && bot.elo >= step && step < Elo::MAX.get() {
                let next = (step + 100).min(Elo::MAX.get());
                self.choose(|prefs| prefs.ladder_level = next);
                data.set_ladder_level(next.into());
                self.toast(tf(
                    "You beat level {}. Level {} is open.",
                    &[&step, &level_text(next)],
                ));
            }
        } else if self.prefs.borrow().adaptive && bot.key.is_empty() {
            let games = self.prefs.borrow().adaptive_games;
            let level = adapted(bot.elo, score, games);
            self.choose(|prefs| {
                prefs.level = level;
                prefs.adaptive_games += 1;
            });
            data.set_level(level.into());
            self.toast(tf("The next level is {}.", &[&level_text(level)]));
        }
        self.show_level();
    }

    fn again(&self) {
        let place = self.table.borrow().as_ref().map(|table| table.place);
        if place == Some(Place::Friend) && self.friend_is_there() {
            return self.tell_friend(Command::NextGame);
        }
        let new = {
            let table = self.table.borrow();
            let Some(table) = &*table else { return };
            let start = table.play.game().at(table.first);
            let mut seats = table.seats.clone();
            let mut controls = table.play.controls();
            // The sides change if the person asked for a random one.
            if self.prefs.borrow().side == 2 && table.person().is_some() && table.drill.is_none() {
                seats = seats.into_swapped();
                controls = controls.into_swapped();
            }
            let level = self.prefs.borrow().level;
            let adaptive = self.prefs.borrow().adaptive;
            let step = self.prefs.borrow().ladder_level;
            for seat in [&mut seats.white, &mut seats.black] {
                if let Seat::Bot(bot) = seat
                    && bot.key.is_empty()
                    && table.person().is_some()
                    && table.drill.is_none()
                {
                    if table.ladder {
                        bot.elo = step;
                    } else if adaptive {
                        bot.elo = level;
                    }
                }
            }
            let mut new = Table::new(start, seats, controls);
            new.ladder = table.ladder;
            new.drill = table.drill;
            new
        };
        self.sit(new);
    }

    /// A game with moves needs a question first.
    pub fn ask_to_leave(&self) {
        let place = self.table.borrow().as_ref().map(|table| table.place);
        if place == Some(Place::Friend) && self.friend_is_there() {
            return self.ask_to_leave_friend();
        }
        if place == Some(Place::Lichess) && self.lichess_is_there() && self.mirror_runs() {
            return self.ask_to_stop_lichess();
        }
        let runs = self
            .table
            .borrow()
            .as_ref()
            .is_some_and(|table| !table.over() && !table.play.game().moves().is_empty());
        if runs {
            self.ask(
                &t("Leave this game?"),
                &t("The game is not complete. It waits in the library, and you can continue it later."),
                &t("Leave the game"),
                |app| app.leave_game(),
            );
        } else {
            self.leave_game();
        }
    }

    pub fn leave_game(&self) {
        self.mind.forget();
        self.store_table();
        self.close_review();
        self.table.replace(None);
        self.play.paused.set(false);
        self.changed();
        self.status("");
        self.window.global::<ui::GameData>().set_score("".into());
        self.window.global::<ui::Look>().set_blind(false);
        self.window.global::<ui::Shell>().set_board(false);
        self.run_clock(false);
    }

    pub fn copy_pgn(&self) {
        let text = match &*self.table.borrow() {
            Some(table) => table.record().to_string(),
            None => return,
        };
        self.toast(if copy(&text) {
            t("The game is on the clipboard.")
        } else {
            t("The clipboard does not answer.")
        });
    }

    pub fn copy_fen(&self) {
        let fen = match &*self.table.borrow() {
            Some(table) => table.tree.game(table.tree.at()).fen(),
            None => return,
        };
        self.toast(if copy(&fen) {
            t("The position is on the clipboard.")
        } else {
            t("The clipboard does not answer.")
        });
    }

    fn menu(&self, node: usize, action: &str) {
        match action {
            "promote" => self.promote_line(node),
            "note" => self.edit_note(node),
            "export" => self.open_export(),
            "find" => self.find_here(),
            "delete" => self.delete_line(node),
            "play" => self.play_from(node),
            _ => {}
        }
    }

    /// True if a move belongs to a game that runs. Nobody changes it then.
    fn fixed(&self, node: usize) -> bool {
        let table = self.table.borrow();
        table
            .as_ref()
            .is_none_or(|table| !table.over() && table.tree.is_main(node))
    }

    fn promote_line(&self, node: usize) {
        let fixed = match &*self.table.borrow() {
            // The last move of the game must stay the last one.
            Some(table) => !table.over(),
            None => return,
        };
        if fixed {
            return self.toast(t("You can change this after the game."));
        }
        self.walk(|tree| tree.promote(node));
        self.store_table();
    }

    fn delete_line(&self, node: usize) {
        if node == ROOT {
            return;
        }
        if self.fixed(node) {
            return self.toast(t("You can change this after the game."));
        }
        let mut gone = None;
        self.walk(|tree| gone = tree.remove(node));
        let Some(place) = gone else { return };
        self.store_table();
        let turn = self.play.turn.get();
        self.toast_undo(t("The moves are deleted."), move |app| {
            // A different game has different moves.
            if app.play.turn.get() == turn {
                app.walk(|tree| tree.put_back(node, place));
                app.store_table();
            }
        });
    }

    fn play_from(&self, node: usize) {
        let fen = match &*self.table.borrow() {
            Some(table) => table.tree.game(node).fen(),
            None => return,
        };
        let setup = self.window.global::<ui::SetupData>();
        setup.set_fen(fen.into());
        setup.set_start(1);
        setup.set_more(true);
        self.ask_to_leave();
    }

    /// Does an action of the list of moves for the move on the board.
    pub fn menu_here(&self, action: &str) {
        let here = match &*self.table.borrow() {
            Some(table) => table.tree.at(),
            None => return,
        };
        self.menu(here, action);
    }

    /// Draws an arrow or a circle with the keyboard.
    pub fn draw_here(&self) {
        match self.board.change(Board::draw_here) {
            Some(true) => self.toast(t(
                "Go to the last square of the arrow, and press the key again.",
            )),
            Some(false) => {}
            None => self.toast(t("Go to the board with the Tab key first.")),
        }
    }

    /// Shows all of the game.
    pub fn show(&self) {
        let table = self.table.borrow();
        let Some(table) = &*table else {
            self.lists.rows.set_vec(Vec::new());
            return;
        };
        let live = table.live();
        let over = table.over();
        let here = table.tree.here();
        // A person moves in the game, and after the game on all positions.
        let hands = if over {
            shakmaty::ByColor::new_with(|_| true)
        } else if live && !self.play.paused.get() && !self.play.offline.get() {
            table.hands()
        } else {
            shakmaty::ByColor::new_with(|_| false)
        };
        // The board belongs to the lesson while the person trains.
        let change = |board: &mut Board| {
            board.hands = hands;
            if *board.position() != here.position || board.men().is_empty() {
                board.show(here.position.clone(), here.play);
                board.set_hint(Vec::new());
            }
        };
        if !self.in_lesson() {
            self.board.change(change);
        }
        let data = self.window.global::<ui::GameData>();
        let list = table.tree.rows();
        let at = table.tree.at();
        let place = list.iter().position(|row| match row {
            Row::Moves { cells, .. } => cells.iter().any(|cell| cell.node == at),
            Row::Side { cells, .. } => cells.iter().any(|cell| cell.node == at),
            Row::Comment(_) => false,
        });
        update(&self.lists.rows, rows(list));
        // The first position has no move, and the list then shows its start.
        data.set_here_row(if at == ROOT {
            0
        } else {
            place.map_or(0, |row| row as i32)
        });
        data.set_here(table.tree.at() as i32);
        data.set_running(!over);
        data.set_over(over);
        data.set_paused(self.play.paused.get());
        let person = table.person().is_some() || table.hands().white;
        let moves = table.play.game().moves().len();
        data.set_can_ask(person && !over);
        data.set_can_review(over && moves > 0);
        let alone = person && !over && !table.ladder && !table.remote();
        let mine = table.person();
        let moved = match mine {
            Some(side) => table.play.before_last_move_of(side).is_some(),
            None => moves > 0,
        };
        let friend = table.place == Place::Friend && mine.is_some() && !over;
        data.set_can_takeback((alone || friend) && moved);
        data.set_can_again(!table.remote() || self.friend_is_there());
        data.set_friend(table.place == Place::Friend && self.friend_is_there());
        let turn = table.play.turn();
        data.set_can_hint(alone && live && *table.hands().get(turn));
        let (title, reason) = table.play.ending().map_or(("", ""), result_text);
        let title = match table.drill_done() {
            Some(true) => mark("You did it"),
            Some(false) => mark("Not this time"),
            None => title,
        };
        data.set_result(t(title).into());
        data.set_reason(t(reason).into());
        // The bot answers immediately, so this is for a person. A friend
        // answers on the other computer.
        let asks = |side: Option<Color>| side.is_some_and(|side| table.hands().get(!side) == &true);
        data.set_offer(if asks(table.play.draw_offer()) {
            "draw".into()
        } else if asks(table.play.takeback_offer()) {
            "takeback".into()
        } else {
            "".into()
        });
        if self.play.hint_step.get() == 0 {
            data.set_note(if live || over {
                let idea = table.drill.filter(|_| !over).map(|drill| t(drill.idea));
                idea.unwrap_or_default().into()
            } else {
                t("You see an older position. The game continues at the last move.").into()
            });
        }
        let opening = openings::of(&table.tree.game(table.tree.at()));
        data.set_opening(opening.map_or_else(SharedString::new, |one| {
            format!("{}  {}", one.eco, one.name).into()
        }));
        self.players(table);
        self.show_move_review(table);
    }

    /// Shows only the names, the clocks, and the captured pieces.
    pub fn show_players(&self) {
        if let Some(table) = &*self.table.borrow() {
            self.players(table);
        }
    }

    fn players(&self, table: &Table) {
        let now = self.now();
        let (lost, ahead) = captured(
            table.play.game().at(0).position(),
            &table.tree.here().position,
        );
        let over = table.over();
        let player = |side: Color| {
            let seat = table.seats.get(side);
            let left = table.play.left(side, now);
            let start = (*table.play.controls().get(side)).map(|control| control.start);
            let runs = !over && !self.play.paused.get() && table.play.turn() == side;
            let men: Vec<i32> = lost
                .get(!side)
                .iter()
                .map(|role| kind(role.of(!side)))
                .collect();
            let points = side.fold_wb(ahead, -ahead);
            ui::Player {
                name: seat.name().into(),
                level: seat
                    .bot()
                    .map_or_else(SharedString::new, |bot| bot_text(bot).into()),
                clock: left.map_or_else(SharedString::new, |left| clock_text(left).into()),
                runs: runs && left.is_some(),
                low: !over
                    && left
                        .zip(start)
                        .is_some_and(|(left, start)| left < Duration::from_secs(20).min(start / 5)),
                captured: ModelRc::new(VecModel::from(men)),
                ahead: if points > 0 {
                    format!("+{points}").into()
                } else {
                    SharedString::new()
                },
                thinks: runs && seat.bot().is_some() && self.play.thinks.get(),
                portrait: seat
                    .bot()
                    .map_or_else(Default::default, |bot| self.face(&bot.key)),
            }
        };
        let bottom = self.side_at_bottom();
        let data = self.window.global::<ui::GameData>();
        data.set_bottom(player(bottom));
        data.set_top(player(!bottom));
        let clock = table.play.left(table.play.turn(), now).is_some();
        self.run_clock(clock && !over && !self.play.paused.get());
    }
}

fn rows(rows: Vec<Row>) -> Vec<ui::MoveRow> {
    let cells = |cells: &[Cell]| {
        let cells: Vec<ui::MoveCell> = cells.iter().map(cell).collect();
        ModelRc::new(VecModel::from(cells))
    };
    rows.into_iter()
        .map(|row| match row {
            Row::Moves { number, cells: two } => ui::MoveRow {
                number: format!("{number}.").into(),
                cells: cells(&two),
                ..Default::default()
            },
            Row::Side { level, cells: line } => ui::MoveRow {
                cells: cells(&line),
                level: level as i32,
                ..Default::default()
            },
            Row::Comment(text) => ui::MoveRow {
                comment: text.into(),
                ..Default::default()
            },
        })
        .collect()
}

/// The symbol and the tone of a move, from its PGN glyph.
fn cell(cell: &Cell) -> ui::MoveCell {
    let (mark, tone) = match cell.glyphs.iter().find(|glyph| (1..=6).contains(*glyph)) {
        Some(1) => ("!", 1),
        Some(2) => ("?", 3),
        Some(3) => ("!!", 1),
        Some(4) => ("??", 3),
        Some(5) => ("!?", 0),
        Some(6) => ("?!", 2),
        _ => ("", 0),
    };
    ui::MoveCell {
        node: cell.node as i32,
        text: cell.san.as_str().into(),
        mark: mark.into(),
        tone,
    }
}
