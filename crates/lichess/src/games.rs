//! The public games of a user, as PGN text.

use crossbeam_channel::{Receiver, Sender, bounded};

use crate::account::is_name;
use crate::http::{Http, Lines, block};
use crate::{LichessError, Site, Token};

/// The most games of one import.
pub const GAMES_LIMIT: u32 = 10_000;
/// The longest text of one game.
const GAME_LIMIT: usize = 1 << 20;

/// Which games to read. The newest game comes first.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Games {
    pub user: String,
    /// The most games to read, from 1 to [`GAMES_LIMIT`].
    pub limit: u32,
    /// Only games after this time, in milliseconds after 1970. A second
    /// import uses it to read only the new games.
    pub since: Option<u64>,
    /// `Some(true)` is only rated games.
    pub rated: Option<bool>,
}

#[derive(Debug)]
pub enum Import {
    /// One game with its tags and its clocks.
    Game(String),
    /// The last event, with the number of games.
    Complete(u32),
    /// The last event after a fault. The games before it are good.
    Failed(LichessError),
}

/// Reads the games in its own thread. Drop the receiver to stop.
pub fn games_of(
    site: &Site,
    token: Option<&Token>,
    games: Games,
) -> Result<Receiver<Import>, LichessError> {
    if !is_name(&games.user) {
        return Err(LichessError::Name);
    }
    if !(1..=GAMES_LIMIT).contains(&games.limit) {
        return Err(LichessError::Settings("the number of games"));
    }
    // The window can be slow. Then the thread waits, and does not fill the
    // memory.
    let (sink, events) = bounded(32);
    let (site, token) = (site.clone(), token.cloned());
    std::thread::Builder::new()
        .name("imperator-lichess-games".into())
        .spawn(move || {
            let last = match block(read(&site, token.as_ref(), &games, &sink)) {
                Ok(count) => Import::Complete(count),
                Err(error) => Import::Failed(error),
            };
            let _ = sink.send(last);
        })
        .map_err(LichessError::Thread)?;
    Ok(events)
}

async fn read(
    site: &Site,
    token: Option<&Token>,
    games: &Games,
    sink: &Sender<Import>,
) -> Result<u32, LichessError> {
    let http = Http::new(site, token)?;
    let mut path = format!(
        "api/games/user/{}?max={}&clocks=true",
        games.user, games.limit
    );
    if let Some(since) = games.since {
        path += &format!("&since={since}");
    }
    if let Some(rated) = games.rated {
        path += &format!("&rated={rated}");
    }
    let lines = http.stream(&path, "application/x-chess-pgn").await?;
    let mut split = Split {
        lines,
        next: String::new(),
    };
    let mut count = 0;
    while count < games.limit {
        let Some(game) = split.game().await? else {
            break;
        };
        if sink.send(Import::Game(game)).is_err() {
            break;
        }
        count += 1;
    }
    Ok(count)
}

/// Finds the end of each game.
struct Split {
    lines: Lines,
    /// The first line of the game that comes after this one.
    next: String,
}

impl Split {
    async fn game(&mut self) -> Result<Option<String>, LichessError> {
        let mut game = std::mem::take(&mut self.next);
        // A tag after the moves is the start of the next game.
        let mut moves = false;
        while let Some(line) = self.lines.next().await? {
            let tag = line.starts_with('[');
            if tag && moves {
                self.next = line + "\n";
                return Ok(Some(finish(&game)));
            }
            moves |= !tag && !line.is_empty();
            game += &line;
            game.push('\n');
            if game.len() > GAME_LIMIT {
                return Err(LichessError::Answer);
            }
        }
        // A connection that stops in a game can give a part of it.
        let complete = moves && !game.trim().is_empty();
        Ok(complete.then(|| finish(&game)))
    }
}

fn finish(game: &str) -> String {
    format!("{}\n", game.trim())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing::{Reply, Server, token};

    fn pgn(white: &str) -> String {
        format!(
            "[Event \"casual blitz game\"]\n[White \"{white}\"]\n\n1. e4 {{ [%clk 0:05:00] }} 1-0\n"
        )
    }

    fn games(limit: u32) -> Games {
        Games {
            user: "german11".into(),
            limit,
            since: None,
            rated: None,
        }
    }

    fn all(events: &Receiver<Import>) -> (Vec<String>, Import) {
        let mut games = Vec::new();
        loop {
            match events.recv().unwrap() {
                Import::Game(game) => games.push(game),
                last => return (games, last),
            }
        }
    }

    #[test]
    fn gives_each_game_alone() {
        let server = Server::start(|_| {
            let text = ["A", "B", "C"].map(pgn).join("\n\n");
            // The parts of the network do not agree with the games.
            let (first, second) = text.split_at(130);
            Reply::lines(&[], &[first, second])
        });
        let query = Games {
            since: Some(1_700_000_000_000),
            rated: Some(true),
            ..games(5)
        };
        let (games, last) = all(&games_of(&server.site, Some(&token()), query).unwrap());
        assert_eq!(games, ["A", "B", "C"].map(pgn));
        assert!(matches!(last, Import::Complete(3)));
        let request = &server.seen()[0];
        assert_eq!(request.header("accept"), "application/x-chess-pgn");
        assert_eq!(
            request.path,
            "/api/games/user/german11?max=5&clocks=true&since=1700000000000&rated=true"
        );
    }

    #[test]
    fn stops_at_the_limit_also_if_the_server_does_not() {
        let server =
            Server::start(|_| Reply::lines(&[&["A", "B", "C"].map(pgn).join("\n\n")], &[]));
        let (games, last) = all(&games_of(&server.site, None, games(2)).unwrap());
        assert_eq!(games.len(), 2);
        assert!(matches!(last, Import::Complete(2)));
        assert_eq!(server.seen()[0].header("authorization"), "");
    }

    #[test]
    fn tells_a_user_with_no_games_and_a_user_that_is_not_there() {
        let server = Server::start(|_| Reply::lines(&[], &[]));
        let (found, last) = all(&games_of(&server.site, None, games(2)).unwrap());
        assert!(found.is_empty() && matches!(last, Import::Complete(0)));
        let server = Server::start(|_| Reply::status(404, "{}"));
        let (_, last) = all(&games_of(&server.site, None, games(2)).unwrap());
        assert!(matches!(last, Import::Failed(LichessError::NotFound)));
    }

    #[test]
    fn keeps_the_good_games_of_a_connection_that_stops() {
        let server = Server::start(|_| Reply::silent(&["A", "B"].map(pgn).join("\n\n")));
        let (games, last) = all(&games_of(&server.site, None, games(9)).unwrap());
        assert_eq!(games, [pgn("A")]);
        assert!(matches!(last, Import::Failed(LichessError::Network(_))));
    }

    #[test]
    fn the_name_and_the_limit_must_be_good() {
        let site = Site::local(1);
        let name = Games {
            user: "a/../../x?".into(),
            ..games(1)
        };
        assert!(matches!(
            games_of(&site, None, name),
            Err(LichessError::Name)
        ));
        for limit in [0, GAMES_LIMIT + 1] {
            let result = games_of(&site, None, games(limit));
            assert!(matches!(result, Err(LichessError::Settings(_))));
        }
    }
}
