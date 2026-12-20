//! Challenges: which ones to accept, and how to send one.

use std::ops::RangeInclusive;
use std::time::Duration;

use imperator_match::TimeControl;
use serde::Deserialize;
use shakmaty::Color;

use crate::account::OnlineBot;
use crate::http::clean;

/// The other player.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Rival {
    pub id: String,
    pub name: String,
    pub rating: Option<u16>,
    pub bot: bool,
}

/// A challenge that another player sent.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Challenge {
    pub id: String,
    pub from: Rival,
    /// `None` is a game with no clock, or with days for each move.
    pub control: Option<TimeControl>,
    pub rated: bool,
    /// The word of Lichess, for example `standard` or `chess960`.
    pub variant: String,
}

/// Which challenges Imperator accepts.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Filter {
    /// Accept rated games also. The default is casual games only.
    pub rated: bool,
    pub people: bool,
    pub bots: bool,
    /// The ratings of the other player. `None` accepts a player with no
    /// rating also.
    pub ratings: Option<RangeInclusive<u16>>,
    /// The time at the start.
    pub start: RangeInclusive<Duration>,
    /// The time that each move adds.
    pub increment: RangeInclusive<Duration>,
    pub chess960: bool,
}

impl Default for Filter {
    fn default() -> Filter {
        let seconds = Duration::from_secs;
        Filter {
            rated: false,
            people: true,
            bots: true,
            ratings: None,
            start: seconds(60)..=seconds(1800),
            increment: seconds(0)..=seconds(60),
            chess960: false,
        }
    }
}

/// Why Imperator does not accept a challenge.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Refusal {
    /// Another game runs, or Imperator does not accept games now.
    Busy,
    Rated,
    Variant,
    /// There is no clock, or a bot must not play this time control.
    Control,
    TooFast,
    TooSlow,
    OnlyPeople,
    OnlyBots,
    Rating,
}

impl Refusal {
    /// The word that Lichess shows to the other player.
    pub(crate) fn word(self) -> &'static str {
        match self {
            Refusal::Busy => "later",
            Refusal::Rated => "casual",
            Refusal::Variant => "standard",
            Refusal::Control => "timeControl",
            Refusal::TooFast => "tooFast",
            Refusal::TooSlow => "tooSlow",
            Refusal::OnlyPeople => "noBot",
            Refusal::OnlyBots => "onlyBot",
            Refusal::Rating => "generic",
        }
    }
}

impl Filter {
    pub fn look(&self, challenge: &Challenge) -> Result<(), Refusal> {
        match challenge.variant.as_str() {
            "standard" => {}
            "chess960" if self.chess960 => {}
            _ => return Err(Refusal::Variant),
        }
        if challenge.rated && !self.rated {
            return Err(Refusal::Rated);
        }
        match (challenge.from.bot, self.people, self.bots) {
            (true, _, false) => return Err(Refusal::OnlyPeople),
            (false, false, _) => return Err(Refusal::OnlyBots),
            _ => {}
        }
        let control = challenge.control.ok_or(Refusal::Control)?;
        if !bots_can_play(control) {
            return Err(Refusal::TooFast);
        }
        for (time, range) in [
            (control.start, &self.start),
            (control.increment, &self.increment),
        ] {
            if time < *range.start() {
                return Err(Refusal::TooFast);
            }
            if time > *range.end() {
                return Err(Refusal::TooSlow);
            }
        }
        if let Some(ratings) = &self.ratings {
            let rating = challenge.from.rating.ok_or(Refusal::Rating)?;
            if !ratings.contains(&rating) {
                return Err(Refusal::Rating);
            }
        }
        Ok(())
    }
}

/// Bots must not play UltraBullet. Lichess counts 40 moves, and less than 30
/// seconds is UltraBullet.
fn bots_can_play(control: TimeControl) -> bool {
    control.start + control.increment * 40 >= Duration::from_secs(30)
}

/// A challenge that Imperator sends to another bot.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Offer {
    pub to: OnlineBot,
    pub control: TimeControl,
    pub rated: bool,
    /// The color of Imperator. `None` is a random color.
    pub color: Option<Color>,
}

impl Offer {
    /// The form of Lichess, or the reason that the offer is not valid.
    pub(crate) fn form(&self) -> Result<Vec<(&'static str, String)>, &'static str> {
        let TimeControl { start, increment } = self.control;
        let whole = start.subsec_nanos() == 0 && increment.subsec_nanos() == 0;
        let (start, increment) = (start.as_secs(), increment.as_secs());
        let start_good = matches!(start, 0 | 15 | 30 | 45 | 60 | 90)
            || (start.is_multiple_of(60) && start <= 10_800);
        if !whole || !start_good || increment > 60 {
            return Err("Lichess does not have this time control");
        }
        if !bots_can_play(self.control) {
            return Err("a bot must not play UltraBullet");
        }
        let color = match self.color {
            Some(Color::White) => "white",
            Some(Color::Black) => "black",
            None => "random",
        };
        Ok(vec![
            ("clock.limit", start.to_string()),
            ("clock.increment", increment.to_string()),
            ("rated", self.rated.to_string()),
            ("color", color.to_string()),
            ("variant", "standard".to_string()),
        ])
    }
}

/// The form of a challenge on the network.
#[derive(Clone, Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct RawChallenge {
    pub id: String,
    pub challenger: Option<RawPlayer>,
    variant: RawVariant,
    #[serde(default)]
    rated: bool,
    time_control: RawControl,
    decline_reason: Option<String>,
}

#[derive(Clone, Debug, Deserialize)]
pub(crate) struct RawVariant {
    pub key: String,
}

#[derive(Clone, Debug, Deserialize)]
struct RawControl {
    limit: Option<u32>,
    increment: Option<u32>,
}

#[derive(Clone, Debug, Default, Deserialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct RawPlayer {
    #[serde(default)]
    pub id: String,
    name: Option<String>,
    title: Option<String>,
    rating: Option<u16>,
    ai_level: Option<u8>,
}

impl RawPlayer {
    pub fn rival(&self) -> Rival {
        let name = match (&self.name, self.ai_level) {
            (Some(name), _) => clean(name, 40),
            (None, Some(level)) => format!("Stockfish level {level}"),
            (None, None) => "Anonymous".to_string(),
        };
        Rival {
            id: clean(&self.id, 40),
            name,
            rating: self.rating,
            bot: self.title.as_deref() == Some("BOT") || self.ai_level.is_some(),
        }
    }
}

impl RawChallenge {
    pub fn challenge(&self) -> Challenge {
        let control = self.time_control.limit.zip(self.time_control.increment);
        Challenge {
            id: self.id.clone(),
            from: self.challenger.clone().unwrap_or_default().rival(),
            control: control.map(|(start, increment)| TimeControl {
                start: Duration::from_secs(start.into()),
                increment: Duration::from_secs(increment.into()),
            }),
            rated: self.rated,
            variant: clean(&self.variant.key, 40),
        }
    }

    /// The reason of the other player, if Lichess gives one.
    pub fn reason(&self) -> String {
        clean(self.decline_reason.as_deref().unwrap_or(""), 200)
    }
}

/// True if the text is safe as an identifier in an address.
pub(crate) fn is_id(text: &str) -> bool {
    (4..=16).contains(&text.len()) && text.chars().all(|c| c.is_ascii_alphanumeric())
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    /// The answer of Lichess in its documentation, with a clock.
    pub(crate) fn raw(id: &str, from: &str, rated: bool) -> String {
        format!(
            r#"{{"id":"{id}","url":"https://lichess.org/{id}","status":"created","challenger":{{"name":"{from}","flair":"symbols.input-symbols","id":"{}","rating":737}},"destUser":{{"name":"Bot0","id":"bot0","title":"BOT","rating":1532,"online":true}},"variant":{{"key":"standard","name":"Standard","short":"Std"}},"rated":{rated},"speed":"blitz","timeControl":{{"type":"clock","limit":300,"increment":3,"show":"5+3"}},"color":"random","finalColor":"white","perf":{{"icon":"","name":"Blitz"}}}}"#,
            from.to_lowercase()
        )
    }

    fn usual() -> Challenge {
        let raw: RawChallenge = serde_json::from_str(&raw("cMB4MrbB", "Adriana", false)).unwrap();
        raw.challenge()
    }

    #[test]
    fn reads_a_challenge_and_accepts_it() {
        let challenge = usual();
        assert_eq!(challenge.from.name, "Adriana");
        assert_eq!(challenge.from.rating, Some(737));
        assert!(!challenge.from.bot);
        assert_eq!(challenge.control.unwrap().to_string(), "300+3");
        assert_eq!(Filter::default().look(&challenge), Ok(()));
    }

    #[test]
    fn a_challenge_with_no_clock_is_refused() {
        let text = raw("cMB4MrbB", "Adriana", false).replace(
            r#"{"type":"clock","limit":300,"increment":3,"show":"5+3"}"#,
            r#"{"type":"unlimited"}"#,
        );
        let raw: RawChallenge = serde_json::from_str(&text).unwrap();
        let result = Filter::default().look(&raw.challenge());
        assert_eq!(result, Err(Refusal::Control));
    }

    fn refusal(filter: Filter, change: impl Fn(&mut Challenge)) -> Option<Refusal> {
        let mut challenge = usual();
        assert_eq!(
            Filter {
                people: true,
                ratings: None,
                ..filter.clone()
            }
            .look(&challenge),
            Ok(())
        );
        change(&mut challenge);
        filter.look(&challenge).err()
    }

    fn control(text: &str) -> Option<TimeControl> {
        let (start, increment) = text.split_once('+').unwrap();
        let seconds = |text: &str| Duration::from_secs(text.parse().unwrap());
        Some(TimeControl {
            start: seconds(start),
            increment: seconds(increment),
        })
    }

    #[test]
    fn each_filter_refuses() {
        let usual = Filter::default;
        assert_eq!(refusal(usual(), |c| c.rated = true), Some(Refusal::Rated));
        let rated = Filter {
            rated: true,
            ..usual()
        };
        assert_eq!(refusal(rated, |c| c.rated = true), None);

        let chess960 = |c: &mut Challenge| c.variant = "chess960".into();
        assert_eq!(refusal(usual(), chess960), Some(Refusal::Variant));
        let with_chess960 = Filter {
            chess960: true,
            ..usual()
        };
        assert_eq!(refusal(with_chess960, chess960), None);
        let from_position = |c: &mut Challenge| c.variant = "fromPosition".into();
        assert_eq!(refusal(usual(), from_position), Some(Refusal::Variant));

        let no_bots = Filter {
            bots: false,
            ..usual()
        };
        let bot = |c: &mut Challenge| c.from.bot = true;
        assert_eq!(refusal(no_bots, bot), Some(Refusal::OnlyPeople));
        let no_people = Filter {
            people: false,
            ..usual()
        };
        assert_eq!(refusal(no_people.clone(), |_| {}), Some(Refusal::OnlyBots));
        assert_eq!(refusal(no_people, bot), None);

        assert_eq!(
            refusal(usual(), |c| c.control = control("30+0")),
            Some(Refusal::TooFast)
        );
        assert_eq!(
            refusal(usual(), |c| c.control = control("3600+0")),
            Some(Refusal::TooSlow)
        );
        assert_eq!(
            refusal(usual(), |c| c.control = control("60+61")),
            Some(Refusal::TooSlow)
        );

        let ratings = Filter {
            ratings: Some(700..=800),
            ..usual()
        };
        assert_eq!(refusal(ratings.clone(), |_| {}), None);
        assert_eq!(
            refusal(ratings.clone(), |c| c.from.rating = Some(801)),
            Some(Refusal::Rating)
        );
        assert_eq!(
            refusal(ratings, |c| c.from.rating = None),
            Some(Refusal::Rating)
        );
    }

    #[test]
    fn no_filter_permits_ultra_bullet() {
        let all = Filter {
            start: Duration::ZERO..=Duration::MAX,
            ..Filter::default()
        };
        assert_eq!(
            refusal(all.clone(), |c| c.control = control("15+0")),
            Some(Refusal::TooFast)
        );
        assert_eq!(refusal(all.clone(), |c| c.control = control("0+1")), None);
        assert_eq!(refusal(all, |c| c.control = control("30+0")), None);
    }

    #[test]
    fn an_identifier_cannot_change_an_address() {
        assert!(is_id("cMB4MrbB") && is_id("iCy8DD3KxNmI"));
        for text in ["", "a/b/c/d/e", "../../..", "cMB4?rbB", "cMB4MrbBcMB4MrbB1"] {
            assert!(!is_id(text));
        }
    }
}
