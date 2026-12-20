//! The messages between two programs.
//!
//! A message is JSON text with a length before it. Data from the other
//! program is not trusted. The parser refuses a message that is too long,
//! has a field that it does not know, or has a value that is out of limits.

use std::time::Duration;

use imperator_core::Game;
use imperator_match::TimeControl;
use serde::{Deserialize, Serialize};
use shakmaty::Color;

use crate::invite::Ticket;
use crate::people::{NAME_LIMIT, clean};

/// The version of the messages. Change it with each change of their form.
pub const VERSION: u32 = 1;
/// The most bytes in one message.
pub const FRAME_LIMIT: usize = 4096;
/// The most characters in one chat text.
pub const CHAT_LIMIT: usize = 200;
/// The most characters in a reason that the other program tells.
const REASON_LIMIT: usize = 200;
const FEN_LIMIT: usize = 120;
const DAY: Duration = Duration::from_secs(24 * 60 * 60);

/// Who selects the color of the first game.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum FirstColor {
    /// Each program gives a secret number. Thus no person selects the color.
    #[default]
    Random,
    HostIsWhite,
    HostIsBlack,
}

/// The settings of a game. The host makes them, and the guest agrees.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Settings {
    /// `None` is a game with no clock.
    pub control: Option<TimeControl>,
    pub first: FirstColor,
    /// The first position. `None` is the usual one.
    pub fen: Option<String>,
    /// The number of games in the match, from 1 to 99.
    pub games: u8,
    /// Other people can watch with this delay. `None` permits nobody.
    pub watch: Option<Duration>,
}

impl Default for Settings {
    fn default() -> Settings {
        Settings {
            control: None,
            first: FirstColor::Random,
            fen: None,
            games: 1,
            watch: None,
        }
    }
}

impl Settings {
    /// Looks at the limits. The text of an error is a sentence for a person.
    pub fn check(&self) -> Result<(), &'static str> {
        if let Some(control) = self.control {
            let start = Duration::from_secs(1)..=DAY;
            if !start.contains(&control.start) || control.increment > DAY / 24 {
                return Err("the clock is out of limits");
            }
            if control.start.subsec_nanos() % 1_000_000 != 0
                || control.increment.subsec_nanos() % 1_000_000 != 0
            {
                return Err("the clock has parts of a millisecond");
            }
        }
        if !(1..=99).contains(&self.games) {
            return Err("a match has 1 to 99 games");
        }
        if self.watch.is_some_and(|delay| delay > DAY / 24) {
            return Err("the delay for a person who watches is too long");
        }
        let game = self.start()?;
        if game.outcome().is_some() {
            return Err("the first position is the end of a game");
        }
        Ok(())
    }

    pub(crate) fn start(&self) -> Result<Game, &'static str> {
        match &self.fen {
            None => Ok(Game::default()),
            Some(fen) if fen.len() > FEN_LIMIT => Err("the first position is too long"),
            Some(fen) => Game::from_fen(fen).map_err(|_| "the first position is not valid"),
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Party {
    Host,
    Guest,
}

impl std::ops::Not for Party {
    type Output = Party;

    fn not(self) -> Party {
        match self {
            Party::Host => Party::Guest,
            Party::Guest => Party::Host,
        }
    }
}

/// What a person does.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case", deny_unknown_fields)]
pub(crate) enum Act {
    /// A move in UCI notation.
    Play(String),
    Resign,
    OfferDraw,
    AnswerDraw(bool),
    AskTakeback,
    AnswerTakeback(bool),
    /// Asks for the next game, or agrees to it.
    NextGame,
    Chat(String),
}

/// One line of the record. The host puts all acts in one order, and each
/// program plays them in this order. Thus the two records are the same.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case", deny_unknown_fields)]
pub(crate) enum Entry {
    /// The first game starts. The two secrets select the color.
    Start { host: Secret, guest: Secret },
    Act {
        by: Party,
        /// The time to think for a move, in milliseconds.
        spent: u64,
        act: Act,
        /// The number of the request of the guest.
        request: Option<u32>,
    },
    /// The side that must move has no more time.
    Flag,
    /// The connection is there again.
    Back {
        /// The persons who were away.
        missing: Missing,
        /// The time to think for this move until now, in milliseconds.
        elapsed: u64,
    },
    /// A request came too late, because the game was different then.
    Late { request: u32 },
    /// An entry that a person who watches does not see.
    Hidden,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub(crate) enum Missing {
    Host,
    Guest,
    Both,
}

/// A number from one program for the choice of the color.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(transparent)]
pub(crate) struct Secret(pub [u8; 16]);

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case", deny_unknown_fields)]
pub(crate) enum Wish {
    /// Play for the first time. A friend needs no ticket.
    Play(Option<Ticket>),
    /// Continue the link with this number.
    Continue([u8; 16]),
    Watch(Ticket),
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "is", rename_all = "snake_case", deny_unknown_fields)]
pub(crate) enum Message {
    /// The first message of the guest and of a person who watches.
    Hello {
        version: u32,
        name: String,
        wish: Wish,
        /// The number of entries that this program has.
        have: u32,
        /// The time to think for this move until now, in milliseconds.
        elapsed: u64,
        /// The program started again since the last connection.
        restarted: bool,
    },
    /// The answer of the host to a hello.
    Welcome {
        version: u32,
        name: String,
        link: [u8; 16],
        settings: Settings,
        /// The hash of the secret of the host.
        commit: [u8; 32],
        /// The number of requests that the host received.
        done: u32,
        elapsed: u64,
        restarted: bool,
    },
    /// The guest agrees to the settings, and gives its secret.
    Ready {
        secret: Secret,
    },
    Entry {
        n: u32,
        entry: Entry,
    },
    Request {
        n: u32,
        /// The number of entries that the guest had at this time.
        seen: u32,
        /// The time to think for a move, in milliseconds.
        spent: u64,
        act: Act,
    },
    /// Shows that the program is there. `count` is the number of entries or
    /// of requests until now. `have` is the number of entries or of requests
    /// that the program received.
    Ping {
        count: u32,
        have: u32,
        watchers: u8,
    },
    /// Asks for the entries or the requests from this number again.
    Again {
        from: u32,
    },
    Bye {
        why: Bye,
    },
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case", deny_unknown_fields)]
pub(crate) enum Bye {
    Left,
    /// The program has a different version of the messages.
    Version(u32),
    /// The ticket or the key is not correct, or a different person plays.
    Refused,
    /// The other person was away for too long.
    Abandoned,
    /// The other program did something that is not permitted.
    Fault(String),
}

impl Message {
    pub fn to_bytes(&self) -> Vec<u8> {
        serde_json::to_vec(self).expect("a message has only simple values")
    }

    /// Reads a message. The text of the error is for a person.
    pub fn parse(bytes: &[u8]) -> Result<Message, String> {
        if bytes.len() > FRAME_LIMIT {
            return Err("a message is too long".into());
        }
        let mut message: Message = match serde_json::from_slice(bytes) {
            Ok(message) => message,
            Err(_) => {
                return Err(match other_version(bytes) {
                    Some(version) => version_text(version),
                    None => "a message has a wrong form".into(),
                });
            }
        };
        message.check()?;
        Ok(message)
    }

    /// Looks at the limits, and makes each text safe to show.
    fn check(&mut self) -> Result<(), String> {
        match self {
            Message::Hello { name, .. } => *name = clean(name, NAME_LIMIT),
            Message::Welcome { name, settings, .. } => {
                *name = clean(name, NAME_LIMIT);
                settings.check()?;
            }
            Message::Entry {
                entry: Entry::Act { act, .. },
                ..
            }
            | Message::Request { act, .. } => act.check()?,
            Message::Bye {
                why: Bye::Fault(text),
            } => *text = clean(text, REASON_LIMIT),
            _ => {}
        }
        Ok(())
    }
}

impl Act {
    fn check(&mut self) -> Result<(), String> {
        match self {
            Act::Play(text) if !(4..=5).contains(&text.len()) => {
                Err("a move has a wrong form".into())
            }
            Act::Chat(text) if text.chars().count() > CHAT_LIMIT => {
                Err("a chat text is too long".into())
            }
            Act::Chat(text) => {
                *text = clean(text, CHAT_LIMIT);
                Ok(())
            }
            _ => Ok(()),
        }
    }
}

/// A later version can have a different form, but it keeps this number.
pub(crate) fn other_version(bytes: &[u8]) -> Option<u32> {
    #[derive(Deserialize)]
    struct Only {
        version: u32,
    }
    let only: Only = serde_json::from_slice(bytes).ok()?;
    (only.version != VERSION).then_some(only.version)
}

pub(crate) fn version_text(theirs: u32) -> String {
    format!(
        "the programs have different versions of the link ({VERSION} here, {theirs} there); \
         install the same Imperator on the two computers"
    )
}

/// The color of the host from the two secrets.
pub(crate) fn color_of_host(host: Secret, guest: Secret) -> Color {
    let hash = hash(b"color", &[host.0, guest.0].concat());
    Color::from_white(hash[0] & 1 == 0)
}

/// The host shows this number before it knows the secret of the guest.
pub(crate) fn commit(secret: Secret) -> [u8; 32] {
    hash(b"commit", &secret.0)
}

fn hash(purpose: &[u8], data: &[u8]) -> [u8; 32] {
    use sha2::{Digest, Sha256};
    let mut hash = Sha256::new();
    hash.update(b"imperator-link ");
    hash.update(purpose);
    hash.update(data);
    hash.finalize().into()
}

#[cfg(test)]
mod tests {
    use super::*;
    use proptest::prelude::*;

    fn play(text: &str) -> Message {
        Message::Request {
            n: 1,
            seen: 1,
            spent: 1200,
            act: Act::Play(text.into()),
        }
    }

    fn welcome(settings: Settings) -> Message {
        Message::Welcome {
            version: VERSION,
            name: "Anna".into(),
            link: [1; 16],
            settings,
            commit: commit(Secret([2; 16])),
            done: 0,
            elapsed: 0,
            restarted: false,
        }
    }

    fn samples() -> Vec<Message> {
        vec![
            Message::Hello {
                version: VERSION,
                name: "Ben".into(),
                wish: Wish::Play(Some([5; 16])),
                have: 0,
                elapsed: 0,
                restarted: false,
            },
            welcome(Settings {
                control: Some("300+3".parse().unwrap()),
                ..Settings::default()
            }),
            Message::Ready {
                secret: Secret([3; 16]),
            },
            play("e7e8q"),
            Message::Entry {
                n: 7,
                entry: Entry::Back {
                    missing: Missing::Both,
                    elapsed: 12,
                },
            },
            Message::Bye {
                why: Bye::Fault("no".into()),
            },
        ]
    }

    #[test]
    fn each_message_goes_through_bytes() {
        for message in samples() {
            let bytes = message.to_bytes();
            assert!(bytes.len() < FRAME_LIMIT);
            assert_eq!(Message::parse(&bytes).unwrap(), message);
        }
    }

    #[test]
    fn the_longest_texts_fit_in_one_message() {
        let chat = Message::Request {
            n: u32::MAX,
            seen: u32::MAX,
            spent: u64::MAX,
            act: Act::Chat("\u{10348}".repeat(CHAT_LIMIT)),
        };
        assert!(Message::parse(&chat.to_bytes()).is_ok());
    }

    #[test]
    fn the_parser_refuses_what_is_out_of_limits() {
        let mut long = play("e2e4").to_bytes();
        long.resize(FRAME_LIMIT + 1, b' ');
        assert!(Message::parse(&long).unwrap_err().contains("too long"));
        assert!(Message::parse(&play("e2e4e5").to_bytes()).is_err());
        let chat = |n| Message::Request {
            n: 1,
            seen: 1,
            spent: 0,
            act: Act::Chat("x".repeat(n)),
        };
        assert!(Message::parse(&chat(CHAT_LIMIT).to_bytes()).is_ok());
        assert!(Message::parse(&chat(CHAT_LIMIT + 1).to_bytes()).is_err());
        let good = r#"{"is":"ping","count":1,"have":0,"watchers":0}"#;
        assert!(Message::parse(good.as_bytes()).is_ok());
        for text in [
            r#"{"is":"ping","count":1,"have":0,"watchers":0,"more":1}"#,
            r#"{"is":"ping","count":-1,"have":0,"watchers":0}"#,
            r#"{"is":"ping","count":1,"have":0}"#,
            r#"{"is":"ping","count":1,"have":0,"watchers":0} {}"#,
            r#"{"is":"dance"}"#,
        ] {
            assert!(Message::parse(text.as_bytes()).is_err(), "{text}");
        }
    }

    #[test]
    fn the_settings_have_limits() {
        let good = Settings::default();
        let control = |start, increment| {
            Some(TimeControl {
                start: Duration::from_secs(start),
                increment: Duration::from_secs(increment),
            })
        };
        assert_eq!(good.check(), Ok(()));
        for bad in [
            Settings {
                control: control(0, 1),
                ..good.clone()
            },
            Settings {
                control: control(u64::MAX, 0),
                ..good.clone()
            },
            Settings {
                control: control(60, u64::MAX),
                ..good.clone()
            },
            Settings {
                games: 0,
                ..good.clone()
            },
            Settings {
                watch: Some(Duration::MAX),
                ..good.clone()
            },
            Settings {
                fen: Some("8/8/8/8/8/8/8/8 w - - 0 1".into()),
                ..good.clone()
            },
            // This is checkmate.
            Settings {
                fen: Some("R6k/8/6K1/8/8/8/8/8 b - - 0 1".into()),
                ..good.clone()
            },
        ] {
            assert!(bad.check().is_err(), "{bad:?}");
            assert!(Message::parse(&welcome(bad).to_bytes()).is_err());
        }
    }

    #[test]
    fn a_different_version_gives_a_clear_text() {
        let later = br#"{"is":"hello","version":7,"colour":"red"}"#;
        let error = Message::parse(later).unwrap_err();
        assert!(error.contains("1 here, 7 there"), "{error}");
    }

    #[test]
    fn the_two_secrets_select_the_color() {
        let white = (0..=255u8)
            .filter(|i| color_of_host(Secret([*i; 16]), Secret([7; 16])).is_white())
            .count();
        assert!((90..166).contains(&white), "{white} of 256");
        assert_ne!(commit(Secret([1; 16])), commit(Secret([2; 16])));
    }

    proptest! {
        #![proptest_config(ProptestConfig::with_cases(2000))]

        #[test]
        fn random_bytes_never_cause_a_panic(bytes in prop::collection::vec(any::<u8>(), 0..600)) {
            let _ = Message::parse(&bytes);
        }

        #[test]
        fn a_changed_message_never_causes_a_panic(
            which in 0usize..6,
            changes in prop::collection::vec((any::<prop::sample::Index>(), any::<u8>()), 1..8),
        ) {
            let mut bytes = samples()[which].to_bytes();
            for (at, value) in changes {
                let at = at.index(bytes.len());
                bytes[at] = value;
            }
            if let Ok(message) = Message::parse(&bytes) {
                // What the parser permits has a form that it permits again.
                prop_assert_eq!(Message::parse(&message.to_bytes()), Ok(message));
            }
        }
    }
}
