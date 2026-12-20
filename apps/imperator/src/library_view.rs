//! The page with all games.

use std::cell::{Cell, RefCell};
use std::path::PathBuf;

use imperator_coach::Review;
use imperator_coach::trends::{ErrorKind, Trends, trends};
use imperator_core::pgn::{self, Record, Records};
use imperator_library::{
    Document, Filter, Import, Library, LibraryError, NewGame, Page, Points, Query, Score, Sort,
    Source, Statistics, Summary, moment,
};
use shakmaty::fen::Fen;
use shakmaty::{CastlingMode, Chess, Color, KnownOutcome};
use slint::{ComponentHandle, Model, ModelRc, SharedString, VecModel};

use crate::app::{App, later, paste, with};
use crate::board_view::update;
use crate::pick;
use crate::table::{Kept, Place, Seat, Table, now_unix};
use crate::ui;
use crate::words::{t, tf};

const PGN: pick::Kind = ("PGN", &["pgn", "txt"]);
const BACKUP: pick::Kind = ("Imperator backup", &["imperator"]);
/// The games that the list reads in one step.
const STEP: usize = 200;
/// The kind of the document with the variations and the notes of a game.
const STUDY: &str = "study";
/// The openings in the statistics.
const OPENINGS: usize = 12;

#[derive(Default)]
pub struct LibraryView {
    /// A higher number makes an older answer invalid.
    turn: Cell<u64>,
    position: RefCell<Option<Chess>>,
}

impl App {
    pub fn connect_library(&self) {
        let data = self.window.global::<ui::LibraryData>();
        data.set_rows(ModelRc::from(self.lists.games.clone()));
        data.on_changed_by_person(|| with(|app| app.show_library()));
        data.on_more(|| with(|app| app.read_games(app.lists.games.row_count())));
        data.on_clear_position(|| with(|app| app.find_position(None)));
        data.on_open(|id| with(|app| app.open_game(id.into())));
        data.on_star(|id, on| {
            with(|app| {
                let work = move |library: &mut Library| library.set_favorite(id.into(), on);
                app.store.ask(work, |app, ()| app.show_library());
            });
        });
        data.on_tag(|id| with(|app| app.tag_game(id.into())));
        data.on_remove(|id| with(|app| app.remove_game(id.into())));
        data.on_share(|id| with(|app| app.share_game(id.into())));
        data.on_import_file(|| with(|app| app.pick_pgn()));
        data.on_import_clipboard(|| with(|app| app.import_clipboard()));
        data.on_import_lichess(|| with(|app| app.ask_lichess_games()));
        data.on_export_all(|| with(|app| app.export_games()));
        data.on_backup(|| {
            let (day, _) = moment(now_unix());
            let name = format!("imperator {}.imperator", day.replace('.', "-"));
            pick::save(&name, BACKUP, |app, path| {
                app.store.ask(
                    move |library| library.backup(&path),
                    |app, ()| app.toast(t("The backup is complete.")),
                );
            });
        });
        data.on_restore(|| {
            pick::open(BACKUP, |app, path| {
                app.ask(
                    &t("Restore this backup?"),
                    &t("The backup replaces all games. The program first makes a copy of them."),
                    &t("Restore"),
                    move |app| app.restore(path),
                );
            });
        });
    }

    fn restore(&self, path: PathBuf) {
        self.store.ask(
            move |library| library.restore(&path),
            |app, copy| {
                app.show_library();
                let text = t("The backup is in the library.");
                match copy {
                    Some(copy) => app.toast_undo(text, move |app| app.restore(copy)),
                    None => app.toast(text),
                }
            },
        );
    }

    /// Reads the list again from its start.
    pub fn show_library(&self) {
        self.read_games(0);
        let filter = self.filter();
        let turn = self.library.turn.get();
        self.store.ask(
            move |library| Ok((library.statistics(&filter)?, lessons(library)?)),
            move |app, (statistics, lessons)| {
                if app.library.turn.get() == turn {
                    let data = app.window.global::<ui::LibraryData>();
                    data.set_statistics(model(groups(&statistics)));
                    data.set_lessons(model(lessons.into_iter().map(SharedString::from).collect()));
                }
            },
        );
    }

    /// Shows only the games with this position.
    pub fn find_position(&self, position: Option<Chess>) {
        let data = self.window.global::<ui::LibraryData>();
        data.set_position(match &position {
            Some(_) => t("Games with the position of the board").into(),
            None => "".into(),
        });
        self.library.position.replace(position);
        self.show_library();
    }

    fn filter(&self) -> Filter {
        let data = self.window.global::<ui::LibraryData>();
        let text = data.get_search().trim().to_string();
        let typed = position(&text);
        Filter {
            source: match data.get_source() {
                1 => Some(Source::Imperator),
                2 => Some(Source::Local),
                3 => Some(Source::Friend),
                4 => Some(Source::Lichess),
                5 => Some(Source::Import),
                _ => None,
            },
            points: match data.get_result() {
                1 => Some(Points::Win),
                2 => Some(Points::Draw),
                3 => Some(Points::Loss),
                _ => None,
            },
            favorite: data.get_favorites().then_some(true),
            text: if typed.is_some() { String::new() } else { text },
            position: typed.or_else(|| self.library.position.borrow().clone()),
            ..Filter::default()
        }
    }

    fn read_games(&self, offset: usize) {
        let data = self.window.global::<ui::LibraryData>();
        let turn = self.library.turn.get() + 1;
        self.library.turn.set(turn);
        data.set_busy(true);
        let query = Query {
            filter: self.filter(),
            sort: match data.get_sort() {
                1 => Sort::Level,
                2 => Sort::Opening,
                3 => Sort::Moves,
                _ => Sort::Date,
            },
            ascending: data.get_up(),
            offset,
            limit: STEP,
        };
        self.store.ask(
            move |library| library.search(&query),
            move |app, page: Page| {
                if app.library.turn.get() != turn {
                    return;
                }
                let data = app.window.global::<ui::LibraryData>();
                data.set_busy(false);
                data.set_total(page.total as i32);
                let rows = page.games.iter().map(row);
                if offset == 0 {
                    update(&app.lists.games, rows.collect());
                } else {
                    app.lists.games.extend(rows);
                }
            },
        );
    }

    /// Opens a complete game as a study. A game that did not end continues.
    pub fn open_game(&self, id: i64) {
        let work = move |library: &mut Library| {
            let game = library.summary(id)?;
            let kept = match library.setup(id)?.zip(library.saved(id)?) {
                Some((setup, saved)) if game.running => {
                    serde_json::from_str::<Kept>(&setup).ok().map(|kept| Kept {
                        play: saved,
                        id: Some(id),
                        ..kept
                    })
                }
                _ => None,
            };
            let record = record_of(library, id)?;
            let review = library.document("review", &id.to_string())?;
            Ok((kept, record, game.side, review))
        };
        self.store
            .ask(work, move |app, (kept, record, side, review)| {
                let shell = app.window.global::<ui::Shell>();
                shell.set_page(ui::Page::Play);
                if let Some(Ok(table)) = kept.map(Table::open) {
                    app.sit(table);
                    app.pause();
                    return;
                }
                app.sit(Table::study(record, Some(id), side));
                let review =
                    review.and_then(|text| serde_json::from_str::<Review>(&text.json).ok());
                if let Some(review) = review {
                    app.show_review(review);
                }
            });
    }

    /// Puts the game of the board into the library.
    pub fn store_table(&self) {
        let table = self.table.borrow();
        let Some(table) = &*table else { return };
        let slot = table.id.clone();
        let study = table.changed_text();
        if table.study.is_some() {
            if let Some(text) = study {
                self.store.tell(move |library| match slot.get() {
                    Some(id) => put_study(library, *id, text),
                    None => Ok(()),
                });
            }
            return;
        }
        if table.play.game().moves().is_empty() || (table.remote() && !table.over()) {
            return;
        }
        let kept = table.keep(self.now());
        let new = NewGame {
            source: source(table),
            white: kept.white.name().to_string(),
            black: kept.black.name().to_string(),
            side: table.person(),
            level: table
                .person()
                .and_then(|side| table.seats.get(!side).bot())
                .map(|bot| bot.elo),
            date: table.date,
            setup: serde_json::to_string(&kept).ok(),
        };
        self.store.tell(move |library| {
            let id = match slot.get() {
                Some(id) => {
                    library.save(*id, &kept.play)?;
                    *id
                }
                None => {
                    let id = library.start(&new, &kept.play)?;
                    let _ = slot.set(id);
                    id
                }
            };
            library.set_hints(id, kept.hints > 0)?;
            match study {
                Some(text) => put_study(library, id, text),
                None => Ok(()),
            }
        });
    }

    fn tag_game(&self, id: i64) {
        self.store.ask(
            move |library| Ok((library.summary(id)?.tags, library.tags()?)),
            move |app, (tags, all)| {
                let names: Vec<String> = all.into_iter().take(12).map(|(tag, _)| tag).collect();
                let help = if names.is_empty() {
                    t("Write a comma between two tags.")
                } else {
                    tf(
                        "Write a comma between two tags. Your tags: {}.",
                        &[&names.join(", ")],
                    )
                };
                app.ask_text(&t("Tags"), &help, &tags.join(", "), move |app, text| {
                    let tags: Vec<String> = text
                        .split(',')
                        .map(|tag| tag.trim().trim_start_matches('#').to_string())
                        .filter(|tag| !tag.is_empty())
                        .collect();
                    app.store.ask(
                        move |library| library.set_tags(id, &tags),
                        |app, ()| app.show_library(),
                    );
                });
            },
        );
    }

    fn remove_game(&self, id: i64) {
        self.remove_games(vec![id], t("The game is deleted."), true);
    }

    fn remove_games(&self, ids: Vec<i64>, text: String, undo: bool) {
        let gone = ids.clone();
        self.store.ask(
            move |library| library.delete(&gone, now_unix()),
            move |app, _| {
                app.show_library();
                if !undo {
                    app.toast(text);
                    return;
                }
                app.toast_undo(text, move |app| {
                    app.store.ask(
                        move |library| library.undelete(&ids),
                        |app, _| app.show_library(),
                    );
                });
            },
        );
    }

    fn share_game(&self, id: i64) {
        self.store.ask(
            move |library| record_of(library, id),
            |_, record| {
                let name = |tag| record.tag(tag).unwrap_or("?").to_string();
                let name = format!("{} - {}.pgn", name("White"), name("Black"));
                let text = record.to_string();
                pick::save(&name, PGN, move |app, path| {
                    app.write_file(path, text.into())
                });
            },
        );
    }

    fn export_games(&self) {
        let query = Query {
            filter: self.filter(),
            ascending: true,
            limit: i64::MAX as usize,
            ..Query::default()
        };
        pick::save("imperator.pgn", PGN, move |app, path| {
            app.store.ask(
                move |library| {
                    let games = library.search(&query)?.games;
                    let records: Result<Vec<Record>, LibraryError> = games
                        .iter()
                        .map(|game| record_of(library, game.id))
                        .collect();
                    Ok(pgn::write(&records?))
                },
                move |app, text| app.write_file(path, text.into()),
            );
        });
    }

    /// The names that tell the side of the person in a file.
    fn own_names(&self) -> Vec<String> {
        let prefs = self.prefs.borrow();
        let names = prefs.other_names.split(',').chain([prefs.name.as_str()]);
        names
            .map(|name| name.trim().to_string())
            .filter(|name| !name.is_empty())
            .collect()
    }

    pub fn pick_pgn(&self) {
        pick::open(PGN, |app, path| app.import_file(path));
    }

    pub fn import_file(&self, path: PathBuf) {
        let tag = path.file_stem().unwrap_or_default().to_string_lossy();
        let how = Import {
            names: self.own_names(),
            tags: vec![tag.into_owned()],
            source: None,
        };
        self.store.ask(
            move |library| {
                let file = std::fs::File::open(&path).map_err(|problem| LibraryError::File {
                    path: path.clone(),
                    problem,
                })?;
                read(library, Records::new(file), &how)
            },
            |app, (ids, bad)| app.imported(ids, bad),
        );
    }

    pub fn import_clipboard(&self) {
        let Some(text) = paste() else {
            return self.toast(t("The clipboard has no text."));
        };
        let how = Import {
            names: self.own_names(),
            ..Import::default()
        };
        self.store.ask(
            move |library| read(library, Records::new(text.as_bytes()), &how),
            |app, (ids, bad)| app.imported(ids, bad),
        );
    }

    fn imported(&self, ids: Vec<i64>, bad: usize) {
        self.show_library();
        let mut text = match ids.len() {
            0 => t("There is no game to add."),
            1 => t("One game is new in the library."),
            more => tf("{} games are new in the library.", &[&more]),
        };
        if bad > 0 {
            text += " ";
            text += &tf("{} games have a fault and are not there.", &[&bad]);
        }
        if ids.is_empty() {
            self.toast(text);
        } else {
            self.toast_undo(text, |app| {
                app.remove_games(ids, t("The new games are deleted."), false);
            });
        }
    }

    fn ask_lichess_games(&self) {
        if !self.prefs.borrow().net_import {
            return self.toast(t(
                "The import of games is off in the settings of the network.",
            ));
        }
        self.ask_text(
            &t("Games from Lichess"),
            &tf(
                "Write the name of a Lichess user. The program asks lichess.org for the newest {} public games.",
                &[&LICHESS],
            ),
            "",
            |app, name| app.import_lichess(name.trim().to_string()),
        );
    }

    fn import_lichess(&self, name: String) {
        if name.is_empty() {
            return;
        }
        self.toast(tf("The program reads the games of {}.", &[&name]));
        let wanted = imperator_lichess::Games {
            user: name.clone(),
            limit: LICHESS,
            since: None,
            rated: None,
        };
        let events = match imperator_lichess::games_of(&self.lichess, None, wanted) {
            Ok(events) => events,
            Err(error) => return self.toast(error.to_string()),
        };
        let store = self.store.clone();
        std::thread::spawn(move || {
            let mut records = Vec::new();
            let mut bad = 0;
            for event in events {
                match event {
                    imperator_lichess::Import::Game(text) => {
                        match Records::new(text.as_bytes()).next() {
                            Some(Ok(record)) => records.push(record),
                            _ => bad += 1,
                        }
                    }
                    imperator_lichess::Import::Complete(_) => {}
                    imperator_lichess::Import::Failed(error) => {
                        let text = error.to_string();
                        later(move |app| app.toast(text));
                    }
                }
            }
            if records.is_empty() && bad == 0 {
                return;
            }
            let how = Import {
                names: vec![name],
                tags: Vec::new(),
                source: Some(Source::Lichess),
            };
            store.ask(
                move |library| library.import(records, &how),
                move |app, ids| app.imported(ids, bad),
            );
        });
    }
}

/// The number of games that one import from Lichess reads.
const LICHESS: u32 = 300;

fn read<R: std::io::Read>(
    library: &mut Library,
    records: Records<R>,
    how: &Import,
) -> Result<(Vec<i64>, usize), LibraryError> {
    let mut bad = 0;
    let good = records.filter_map(|record| {
        // A text with no move and no tag is not a game.
        let record = record.map_err(|_| bad += 1).ok()?;
        (!record.game.moves().is_empty() || !record.tags.is_empty()).then_some(record)
    });
    let ids = library.import(good, how)?;
    Ok((ids, bad))
}

/// The game with the notes and the variations of the person.
pub fn record_of(library: &Library, id: i64) -> Result<Record, LibraryError> {
    let study = library.document(STUDY, &id.to_string())?;
    let text = study.and_then(|study| serde_json::from_str::<String>(&study.json).ok());
    if let Some(Ok(record)) = text.and_then(|text| Records::new(text.as_bytes()).next()) {
        return Ok(record);
    }
    library.record(id)
}

fn put_study(library: &mut Library, id: i64, text: String) -> Result<(), LibraryError> {
    // The search looks at the notes of the game.
    if let Some(Ok(record)) = Records::new(text.as_bytes()).next() {
        for (ply, note) in record.notes.iter().enumerate() {
            if !note.comment.is_empty() {
                library.set_note(id, ply + 1, &note.comment)?;
            }
        }
    }
    library.put_document(&Document {
        kind: STUDY.to_string(),
        name: id.to_string(),
        version: 1,
        game: Some(id),
        json: serde_json::to_string(&text)?,
    })
}

fn source(table: &Table) -> Source {
    match (&table.seats.white, &table.seats.black) {
        _ if table.place == Place::Lichess => Source::Lichess,
        (Seat::Bot(_), Seat::Bot(_)) => Source::Watch,
        (Seat::Person(_), Seat::Person(_)) => Source::Local,
        (Seat::Remote(_), _) | (_, Seat::Remote(_)) => Source::Friend,
        _ => Source::Imperator,
    }
}

/// Reads a FEN that the person typed into the search.
fn position(text: &str) -> Option<Chess> {
    if text.matches('/').count() != 7 {
        return None;
    }
    let setup = text.parse::<Fen>().ok()?.into_setup();
    let mode = CastlingMode::detect(&setup);
    setup.position(mode).ok()
}

pub fn model<T: Clone + 'static>(rows: Vec<T>) -> ModelRc<T> {
    ModelRc::new(VecModel::from(rows))
}

fn row(game: &Summary) -> ui::GameRow {
    let day = game.date.map(|date| moment(date).0.replace('.', "-"));
    let moves = match game.moves.div_ceil(2) {
        1 => t("1 move"),
        moves => tf("{} moves", &[&moves]),
    };
    let info = [day, Some(moves)];
    let name = |name: &str, side| match game.level {
        Some(level) if game.side == Some(side) => format!("{name} ({level})"),
        _ => name.to_string(),
    };
    ui::GameRow {
        id: game.id as i32,
        title: tf(
            "{} against {}",
            &[
                &name(&game.white, Color::Black),
                &name(&game.black, Color::White),
            ],
        )
        .into(),
        result: match game.result {
            Some(KnownOutcome::Draw) => "½-½",
            Some(KnownOutcome::Decisive {
                winner: Color::White,
            }) => "1-0",
            Some(_) => "0-1",
            None => "*",
        }
        .into(),
        points: match game.points {
            Some(Points::Win) => 1,
            Some(Points::Draw) => 0,
            Some(Points::Loss) => -1,
            None => 2,
        },
        opening: game.opening.as_deref().unwrap_or_default().into(),
        info: info
            .into_iter()
            .flatten()
            .collect::<Vec<_>>()
            .join("\n")
            .into(),
        tags: game.tags.join(" #").into(),
        favorite: game.favorite,
        hints: game.hints,
        running: game.running,
    }
}

fn groups(all: &Statistics) -> Vec<ui::StatGroup> {
    if all.total.games() == 0 {
        return Vec::new();
    }
    let line = |name: String, score: &Score| ui::StatRow {
        name: name.into(),
        games: score.games() as i32,
        wins: score.wins as i32,
        draws: score.draws as i32,
        losses: score.losses as i32,
        rate: score.rate().map_or_else(SharedString::new, |rate| {
            format!("{:.0}%", rate * 100.0).into()
        }),
    };
    let colors = vec![
        line(t("All games"), &all.total),
        line(t("White"), &all.white),
        line(t("Black"), &all.black),
    ];
    let levels = all.levels.iter();
    let levels = levels.map(|(level, score)| line(level.to_string(), score));
    let openings = all
        .openings
        .iter()
        .take(OPENINGS)
        .map(|(name, score)| line(name.clone().unwrap_or_else(|| t("No name")), score));
    let group = |title: &str, rows: Vec<ui::StatRow>| ui::StatGroup {
        title: t(title).into(),
        rows: model(rows),
    };
    [
        group("Color", colors),
        group("Level of Imperator", levels.collect()),
        group("Opening", openings.collect()),
    ]
    .into_iter()
    .filter(|group| group.rows.row_count() > 0)
    .collect()
}

/// The trends of the reviews, see C12 of the specification.
fn lessons(library: &Library) -> Result<Vec<String>, LibraryError> {
    let mut reviews = Vec::new();
    for text in library.documents("review")? {
        let side = match text.game {
            Some(id) => library.summary(id).ok().and_then(|game| game.side),
            None => None,
        };
        let review = serde_json::from_str::<Review>(&text.json).ok();
        if let Some((side, review)) = side.zip(review) {
            reviews.push((review, side.into()));
        }
    }
    let all = trends(reviews.iter().map(|(review, side)| (review, *side)));
    Ok(words(&all))
}

fn words(all: &Trends) -> Vec<String> {
    use imperator_coach::phase::Phase;
    if all.games == 0 {
        return Vec::new();
    }
    let least = imperator_coach::trends::GAMES;
    if all.games < least {
        return vec![tf(
            "The coach needs {} reviewed games to find a pattern. It has {}.",
            &[&least, &all.games],
        )];
    }
    let phase = |phase| match phase {
        Phase::Opening => t("the opening"),
        Phase::Middle => t("the middle of the game"),
        Phase::End => t("the endgame"),
    };
    let mut list = Vec::new();
    if let Some(weakest) = all.weakest {
        list.push(tf("You make the most errors in {}.", &[&phase(weakest)]));
    }
    for one in &all.phases {
        list.push(tf(
            "{} mistakes and blunders in 100 moves: {}.",
            &[&format!("{:.1}", one.errors), &phase(one.phase)],
        ));
    }
    if let Some(usual) = all.usual_error {
        list.push(t(match usual {
            ErrorKind::Mate => "Your usual error: you do not see a checkmate.",
            ErrorKind::Undefended => "Your usual error: a piece has no defender.",
            ErrorKind::Tactic => "Your usual error: a fork or a pin.",
            ErrorKind::Material => "Your usual error: an exchange that loses material.",
            ErrorKind::Missed => "Your usual error: you do not take what the opponent gives.",
            ErrorKind::Position => "Your usual error: a move that makes the position worse slowly.",
        }));
    }
    for one in all.openings.iter().take(3) {
        if let Some(accuracy) = one.accuracy {
            list.push(tf(
                "{}: {} games, {}% accuracy in the opening.",
                &[&one.name, &one.games, &format!("{accuracy:.0}")],
            ));
        }
    }
    list
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_typed_position_is_not_a_name() {
        assert!(position("Ana").is_none());
        assert!(position("a/b/c/d/e/f/g/h").is_none());
        let fen = "r1bqkbnr/pppp1ppp/2n5/4p3/4P3/5N2/PPPP1PPP/RNBQKB1R w KQkq - 2 3";
        assert!(position(fen).is_some());
        assert!(position(fen.split(' ').next().unwrap()).is_some());
    }

    #[test]
    fn the_variations_of_a_study_return() {
        let mut library = Library::in_memory().unwrap();
        let text = "[White \"Ana\"]\n[Black \"Bo\"]\n\n1. e4 e5 *\n";
        let (ids, bad) = read(
            &mut library,
            Records::new(text.as_bytes()),
            &Import::default(),
        )
        .unwrap();
        assert_eq!((ids.len(), bad), (1, 0));
        let own = "[White \"Ana\"]\n[Black \"Bo\"]\n\n1. e4 { sharp } e5 (1... c5) *\n";
        put_study(&mut library, ids[0], own.to_string()).unwrap();
        let record = record_of(&library, ids[0]).unwrap();
        assert_eq!(record.variations.len(), 1);
        assert_eq!(record.notes[0].comment, "sharp");
        let query = Query {
            filter: Filter {
                text: "sharp".to_string(),
                ..Filter::default()
            },
            ..Query::default()
        };
        assert_eq!(library.search(&query).unwrap().total, 1);
    }
}
