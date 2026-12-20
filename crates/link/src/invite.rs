//! An invite as one line of text.

use std::fmt;
use std::str::FromStr;

use base64::Engine;
use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

use crate::LinkError;
use crate::people::{Address, Key};

const PREFIX: &str = "imperator-";
const FORM: u8 = 1;
/// A longer text is not an invite.
const LIMIT: usize = 4096;

pub(crate) type Ticket = [u8; 16];

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Purpose {
    Play,
    Watch,
}

/// Tells where a program is, and permits one person to play or a few people
/// to watch. Each person who has the text can use it.
#[derive(Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Invite {
    form: u8,
    pub(crate) purpose: Purpose,
    pub(crate) ticket: Ticket,
    pub(crate) address: Address,
}

impl Invite {
    pub(crate) fn new(purpose: Purpose, ticket: Ticket, address: Address) -> Invite {
        Invite {
            form: FORM,
            purpose,
            ticket,
            address,
        }
    }

    pub fn purpose(&self) -> Purpose {
        self.purpose
    }

    /// The key of the person who made the invite.
    pub fn key(&self) -> Key {
        self.address.key()
    }
}

fn check(bytes: &[u8]) -> [u8; 4] {
    let hash = Sha256::digest(bytes);
    [hash[0], hash[1], hash[2], hash[3]]
}

impl fmt::Display for Invite {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let mut bytes = postcard::to_allocvec(self).map_err(|_| fmt::Error)?;
        bytes.extend(check(&bytes));
        write!(f, "{PREFIX}{}", URL_SAFE_NO_PAD.encode(bytes))
    }
}

impl fmt::Debug for Invite {
    /// Does not write the ticket, because the ticket is a secret.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "Invite({:?}, {})", self.purpose, self.key())
    }
}

impl FromStr for Invite {
    type Err = LinkError;

    /// Reads an invite. A mail program can put spaces and lines into it.
    fn from_str(text: &str) -> Result<Invite, LinkError> {
        if text.len() > LIMIT {
            return Err(LinkError::Invite);
        }
        let text: String = text.chars().filter(|c| !c.is_whitespace()).collect();
        let body = text.strip_prefix(PREFIX).ok_or(LinkError::Invite)?;
        let bytes = URL_SAFE_NO_PAD
            .decode(body)
            .map_err(|_| LinkError::Damaged)?;
        let (data, sum) = bytes.split_last_chunk::<4>().ok_or(LinkError::Damaged)?;
        if check(data) != *sum {
            return Err(LinkError::Damaged);
        }
        if data.first() != Some(&FORM) {
            return Err(LinkError::InviteForm);
        }
        match postcard::take_from_bytes(data) {
            Ok((invite, [])) => Ok(invite),
            _ => Err(LinkError::Damaged),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::people::Identity;
    use proptest::prelude::*;

    fn invite() -> Invite {
        let mut address = Address::of(Identity::from_secret(&[3; 32]).key());
        address.0 = address
            .0
            .with_ip_addr("192.0.2.7:4433".parse().unwrap())
            .with_relay_url("https://relay.example".parse().unwrap());
        Invite::new(Purpose::Play, [9; 16], address)
    }

    #[test]
    fn an_invite_goes_through_text_with_line_breaks() {
        let text = invite().to_string();
        assert!(text.len() < 200, "{} characters", text.len());
        assert_eq!(text.parse::<Invite>().unwrap(), invite());
        let (a, b) = text.split_at(60);
        let mail = format!("  {a}\r\n {b}\n");
        assert_eq!(mail.parse::<Invite>().unwrap(), invite());
    }

    #[test]
    fn a_damaged_invite_gives_an_error() {
        let text = invite().to_string();
        let changed = text.replacen("CQkJ", "CQkK", 1);
        assert_ne!(changed, text);
        assert!(matches!(changed.parse::<Invite>(), Err(LinkError::Damaged)));
        assert!(text[..text.len() - 5].parse::<Invite>().is_err());
        assert!(matches!("hello".parse::<Invite>(), Err(LinkError::Invite)));
        assert!("x".repeat(LIMIT + 1).parse::<Invite>().is_err());
    }

    #[test]
    fn an_invite_of_a_later_form_says_so() {
        let mut later = invite();
        later.form = 2;
        let error = later.to_string().parse::<Invite>().unwrap_err();
        assert!(matches!(error, LinkError::InviteForm));
    }

    #[test]
    fn the_debug_text_does_not_show_the_ticket() {
        assert!(!format!("{:?}", invite()).contains("9, 9"));
        assert!(format!("{:?}", invite()).starts_with("Invite(Play, "));
    }

    proptest! {
        #[test]
        fn random_bytes_never_cause_a_panic(bytes in prop::collection::vec(any::<u8>(), 0..300)) {
            // The sum is correct, so the bytes get to the parser.
            let mut bytes = [vec![FORM], bytes].concat();
            bytes.extend(check(&bytes));
            let _ = format!("{PREFIX}{}", URL_SAFE_NO_PAD.encode(bytes)).parse::<Invite>();
        }

        #[test]
        fn random_text_never_causes_a_panic(text in ".{0,200}") {
            let _ = text.parse::<Invite>();
            let _ = format!("{PREFIX}{text}").parse::<Invite>();
        }
    }
}
