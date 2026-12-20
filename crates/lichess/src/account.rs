//! The token and the account.

use std::collections::HashMap;

use reqwest::Method;
use serde::Deserialize;

use crate::http::{Http, answer, block, clean};
use crate::{LichessError, Site, Token};

/// The page where the person makes the token. It selects the one permission
/// that Imperator needs.
pub const TOKEN_PAGE: &str =
    "https://lichess.org/account/oauth/token/create?scopes[]=bot:play&description=Imperator";

/// The text for the profile of the account. Lichess gives a program no way to
/// write a profile, so the person copies this text.
pub const PROFILE: &str = "This account is Imperator, a chess program. \
    It selects its moves with the engines Maia-3 and Stockfish.";

const SCOPE: &str = "bot:play";

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Account {
    pub id: String,
    pub name: String,
    /// True if Lichess shows the title BOT.
    pub bot: bool,
    /// The number of games. An account with a game cannot become a bot.
    pub games: u64,
}

/// What a token can do.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Check {
    pub account: Account,
    /// Permissions that Imperator does not need. A token with fewer
    /// permissions is safer.
    pub extra: Vec<String>,
    /// The end of the token, in milliseconds after 1970.
    pub expires: Option<u64>,
}

#[derive(Deserialize)]
struct User {
    id: String,
    username: String,
    title: Option<String>,
    #[serde(default)]
    count: Count,
    #[serde(default)]
    perfs: HashMap<String, Perf>,
}

#[derive(Default, Deserialize)]
struct Count {
    #[serde(default)]
    all: u64,
}

#[derive(Deserialize)]
struct Perf {
    rating: Option<u16>,
}

#[derive(Deserialize)]
struct Scopes {
    scopes: String,
    expires: Option<u64>,
}

pub(crate) async fn account(http: &Http) -> Result<Account, LichessError> {
    let user: User = http.get("api/account").await?;
    Ok(Account {
        id: clean(&user.id, 40),
        name: clean(&user.username, 40),
        bot: user.title.as_deref() == Some("BOT"),
        games: user.count.all,
    })
}

/// Asks Lichess what the token permits, and reads the account. This function
/// waits for the network, so do not call it in the thread of the window.
pub fn check(site: &Site, token: &Token) -> Result<Check, LichessError> {
    block(async {
        // The token is the body of this request, so no header needs it.
        let open = Http::new(site, None)?;
        let request = open.request(Method::POST, "api/token/test")?;
        let request = request
            .header("Content-Type", "text/plain")
            .body(token.secret().to_string());
        let mut all: HashMap<String, Option<Scopes>> = answer(&open.text(request).await?)?;
        let scopes = all.remove(token.secret()).flatten();
        let scopes = scopes.ok_or(LichessError::Refused)?;
        let (play, extra): (Vec<&str>, Vec<&str>) = scopes
            .scopes
            .split(',')
            .filter(|scope| !scope.is_empty())
            .partition(|scope| *scope == SCOPE);
        if play.is_empty() {
            return Err(LichessError::Permission);
        }
        Ok(Check {
            account: account(&Http::new(site, Some(token))?).await?,
            extra: extra.iter().map(|scope| clean(scope, 40)).collect(),
            expires: scopes.expires,
        })
    })
}

/// Makes the account a bot account. Nobody can undo this.
///
/// `typed_name` is the confirmation: the person reads the warning and writes
/// the name of the account. This function waits for the network.
pub fn upgrade(site: &Site, token: &Token, typed_name: &str) -> Result<Account, LichessError> {
    block(async {
        let http = Http::new(site, Some(token))?;
        let before = account(&http).await?;
        if !before.name.eq_ignore_ascii_case(typed_name.trim()) {
            return Err(LichessError::NotConfirmed);
        }
        if before.bot {
            return Ok(before);
        }
        if before.games > 0 {
            return Err(LichessError::HasGames);
        }
        http.post("api/bot/account/upgrade", &[]).await?;
        let after = account(&http).await?;
        match after.bot {
            true => Ok(after),
            false => Err(LichessError::Answer),
        }
    })
}

/// A bot that is online now. Only [`online_bots`] makes this value, so
/// Imperator cannot challenge a person.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct OnlineBot {
    pub(crate) id: String,
    name: String,
    ratings: HashMap<String, u16>,
}

impl OnlineBot {
    pub fn name(&self) -> &str {
        &self.name
    }

    /// The rating for `bullet`, `blitz`, `rapid`, or `classical`.
    pub fn rating(&self, speed: &str) -> Option<u16> {
        self.ratings.get(speed).copied()
    }
}

/// The bots that are online, 512 or less. This function waits for the
/// network.
pub fn online_bots(site: &Site, limit: u16) -> Result<Vec<OnlineBot>, LichessError> {
    block(async {
        let http = Http::new(site, None)?;
        let path = format!("api/bot/online?nb={}", limit.clamp(1, 512));
        let mut lines = http.stream(&path, "application/x-ndjson").await?;
        let mut bots = Vec::new();
        while let Some(line) = lines.next().await? {
            if line.is_empty() {
                continue;
            }
            let user: User = answer(&line)?;
            if user.title.as_deref() == Some("BOT") && is_name(&user.id) {
                let ratings = user.perfs.into_iter();
                bots.push(OnlineBot {
                    id: user.id,
                    name: clean(&user.username, 40),
                    ratings: ratings.filter_map(|(k, p)| Some((k, p.rating?))).collect(),
                });
            }
        }
        Ok(bots)
    })
}

/// True if the text is safe as a user name in an address.
pub(crate) fn is_name(text: &str) -> bool {
    let good = |c: char| c.is_ascii_alphanumeric() || c == '_' || c == '-';
    (2..=30).contains(&text.len()) && text.chars().all(good)
}

#[cfg(test)]
pub(crate) fn test_bot(name: &str) -> OnlineBot {
    OnlineBot {
        id: name.to_lowercase(),
        name: name.to_string(),
        ratings: HashMap::new(),
    }
}

#[cfg(test)]
mod tests {
    use std::sync::atomic::{AtomicBool, Ordering};

    use super::*;
    use crate::testing::{Reply, Server, token};

    fn user(title: &str, games: u64) -> String {
        format!(
            r#"{{"id":"bot0","username":"Bot0","title":{title},"count":{{"all":{games}}},"perfs":{{}}}}"#
        )
    }

    /// A server with one account and one token.
    fn lichess(scopes: &'static str, title: &'static str, games: u64) -> Server {
        let bot = AtomicBool::new(title == "\"BOT\"");
        Server::start(move |request| match request.path.as_str() {
            "/api/token/test" => {
                let known = request.body == token().secret() && !scopes.is_empty();
                let info = format!(r#"{{"userId":"bot0","scopes":"{scopes}","expires":null}}"#);
                let info = if known { &info } else { "null" };
                Reply::json(&format!("{{\"{}\":{info}}}", request.body))
            }
            "/api/bot/account/upgrade" => {
                bot.store(true, Ordering::SeqCst);
                Reply::ok()
            }
            "/api/account" if request.header("authorization") == "Bearer lip_OnlyForATest" => {
                let bot = bot.load(Ordering::SeqCst);
                Reply::json(&user(if bot { "\"BOT\"" } else { "null" }, games))
            }
            _ => Reply::status(401, "{\"error\":\"No such token\"}"),
        })
    }

    #[test]
    fn reads_the_account_and_the_permissions() {
        let server = lichess("bot:play,email:read", "\"BOT\"", 7);
        let check = check(&server.site, &token()).unwrap();
        assert_eq!(check.account.name, "Bot0");
        assert!(check.account.bot);
        assert_eq!(check.extra, ["email:read"]);
        for request in server.seen() {
            assert!(!request.path.contains(token().secret()));
            assert_eq!(request.header("user-agent"), "imperator");
        }
    }

    #[test]
    fn refuses_a_token_that_cannot_play() {
        let server = lichess("email:read", "null", 0);
        let result = check(&server.site, &token());
        assert!(matches!(result, Err(LichessError::Permission)));
        let server = lichess("", "null", 0);
        let result = check(&server.site, &token());
        assert!(matches!(result, Err(LichessError::Refused)));
    }

    const UPGRADE: &str = "POST /api/bot/account/upgrade";

    #[test]
    fn upgrades_only_after_the_person_writes_the_name() {
        let server = lichess("bot:play", "null", 0);
        for text in ["", "yes", "Bot1"] {
            let result = upgrade(&server.site, &token(), text);
            assert!(matches!(result, Err(LichessError::NotConfirmed)));
        }
        assert!(!server.paths().contains(&UPGRADE.to_string()));
        assert!(upgrade(&server.site, &token(), " bot0 ").unwrap().bot);
        // A bot account does not change again.
        assert!(upgrade(&server.site, &token(), "Bot0").unwrap().bot);
        let paths = server.paths();
        assert_eq!(paths.iter().filter(|path| *path == UPGRADE).count(), 1);
    }

    #[test]
    fn does_not_upgrade_an_account_that_played() {
        let server = lichess("bot:play", "null", 1);
        let result = upgrade(&server.site, &token(), "Bot0");
        assert!(matches!(result, Err(LichessError::HasGames)));
        assert!(!server.paths().contains(&UPGRADE.to_string()));
    }

    #[test]
    fn lists_only_bots() {
        let server = Server::start(|_| {
            let bot = r#"{"id":"maia1","username":"maia1","title":"BOT","perfs":{"blitz":{"games":9,"rating":1500},"puzzle":{"runs":1}}}"#;
            let person = r#"{"id":"aaron","username":"Aaron"}"#;
            let trick = r#"{"id":"../x","username":"x","title":"BOT"}"#;
            Reply::lines(&[bot, person, trick, ""], &[])
        });
        let bots = online_bots(&server.site, 9999).unwrap();
        assert_eq!(bots.len(), 1);
        assert_eq!(bots[0].name(), "maia1");
        assert_eq!(bots[0].rating("blitz"), Some(1500));
        assert_eq!(bots[0].rating("puzzle"), None);
        assert_eq!(server.paths(), ["GET /api/bot/online?nb=512"]);
    }

    #[test]
    fn the_profile_names_the_engines() {
        for name in ["Imperator", "Maia-3", "Stockfish"] {
            assert!(PROFILE.contains(name));
        }
    }
}
