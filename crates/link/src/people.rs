//! The keys and the names of the people who play.

use std::fmt;
use std::str::FromStr;

use iroh::{EndpointAddr, EndpointId, SecretKey};
use serde::{Deserialize, Serialize};

use crate::LinkError;

/// The most characters in a name.
pub const NAME_LIMIT: usize = 32;

/// The secret key of this program. A friend knows the program by the public
/// part. Keep the secret part in the key store of the system.
#[derive(Clone)]
pub struct Identity(pub(crate) SecretKey);

impl Identity {
    /// Makes a new random key.
    pub fn new() -> Identity {
        Identity(SecretKey::from_bytes(&rand::random()))
    }

    pub fn from_secret(secret: &[u8; 32]) -> Identity {
        Identity(SecretKey::from_bytes(secret))
    }

    pub fn secret(&self) -> [u8; 32] {
        self.0.to_bytes()
    }

    /// The part that each friend can know.
    pub fn key(&self) -> Key {
        Key(self.0.public())
    }
}

impl Default for Identity {
    fn default() -> Identity {
        Identity::new()
    }
}

impl fmt::Debug for Identity {
    /// Does not write the secret part.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "Identity({})", self.key())
    }
}

/// The public key of a person. Its text has 64 hexadecimal digits.
#[derive(Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct Key(pub(crate) EndpointId);

impl fmt::Display for Key {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        self.0
            .as_bytes()
            .iter()
            .try_for_each(|b| write!(f, "{b:02x}"))
    }
}

impl fmt::Debug for Key {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        fmt::Display::fmt(self, f)
    }
}

impl FromStr for Key {
    type Err = LinkError;

    fn from_str(text: &str) -> Result<Key, LinkError> {
        let text = text.trim();
        if text.len() != 64 || !text.bytes().all(|b| b.is_ascii_hexdigit()) {
            return Err(LinkError::Key);
        }
        let mut bytes = [0; 32];
        for (i, byte) in bytes.iter_mut().enumerate() {
            *byte = u8::from_str_radix(&text[2 * i..2 * i + 2], 16).map_err(|_| LinkError::Key)?;
        }
        EndpointId::from_bytes(&bytes)
            .map(Key)
            .map_err(|_| LinkError::Key)
    }
}

impl Serialize for Key {
    fn serialize<S: serde::Serializer>(&self, to: S) -> Result<S::Ok, S::Error> {
        to.collect_str(self)
    }
}

impl<'de> Deserialize<'de> for Key {
    fn deserialize<D: serde::Deserializer<'de>>(from: D) -> Result<Key, D::Error> {
        let text = String::deserialize(from)?;
        text.parse().map_err(serde::de::Error::custom)
    }
}

/// A person at the other end. The name is the one that the person selected,
/// thus it proves nothing. The key is the proof.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Person {
    pub key: Key,
    pub name: String,
}

/// Where a program is. Keep it with a friend to connect with no invite.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Address(pub(crate) EndpointAddr);

impl Address {
    /// An address with a key only. The public address lookup finds the rest.
    pub fn of(key: Key) -> Address {
        Address(EndpointAddr::new(key.0))
    }

    pub fn key(&self) -> Key {
        Key(self.0.id)
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Friend {
    pub key: Key,
    /// The name that the user of this computer gives to the key.
    pub name: String,
    pub address: Option<Address>,
}

/// The friends on this computer. Serde writes it, for example as JSON.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Friends(Vec<Friend>);

impl Friends {
    pub fn all(&self) -> &[Friend] {
        &self.0
    }

    pub fn find(&self, key: Key) -> Option<&Friend> {
        self.0.iter().find(|friend| friend.key == key)
    }

    /// Adds a friend, or gives a new name to the key.
    pub fn name(&mut self, key: Key, name: &str) {
        let name = clean(name, NAME_LIMIT);
        match self.0.iter_mut().find(|friend| friend.key == key) {
            Some(friend) => friend.name = name,
            None => self.0.push(Friend {
                key,
                name,
                address: None,
            }),
        }
    }

    /// Keeps the last address of a friend. It ignores a key that has no name.
    pub fn saw(&mut self, address: &Address) {
        let key = address.key();
        if let Some(friend) = self.0.iter_mut().find(|friend| friend.key == key) {
            friend.address = Some(address.clone());
        }
    }

    pub fn remove(&mut self, key: Key) -> Option<Friend> {
        let i = self.0.iter().position(|friend| friend.key == key)?;
        Some(self.0.remove(i))
    }
}

/// Removes the characters that can damage a line of text, and limits the
/// length.
pub(crate) fn clean(text: &str, limit: usize) -> String {
    let text: String = text
        .chars()
        .map(|c| if c.is_whitespace() { ' ' } else { c })
        .filter(|c| !c.is_control() && !changes_direction(*c))
        .take(limit)
        .collect();
    text.trim().to_string()
}

/// These characters can make a text look like a different text.
fn changes_direction(c: char) -> bool {
    matches!(c, '\u{200b}'..='\u{200f}' | '\u{202a}'..='\u{202e}' | '\u{2060}'..='\u{206f}' | '\u{feff}')
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_key_goes_through_text() {
        let key = Identity::new().key();
        assert_eq!(key.to_string().parse::<Key>().unwrap(), key);
        for bad in ["", "12", &"g".repeat(64), &"\u{e9}".repeat(32)] {
            assert!(bad.parse::<Key>().is_err(), "{bad}");
        }
    }

    #[test]
    fn the_debug_text_does_not_show_the_secret() {
        let identity = Identity::from_secret(&[7; 32]);
        assert_eq!(
            format!("{identity:?}"),
            format!("Identity({})", identity.key())
        );
        assert_eq!(identity.secret(), [7; 32]);
    }

    #[test]
    fn the_friends_keep_a_local_name_for_each_key() {
        let (anna, ben) = (Identity::new().key(), Identity::new().key());
        let mut friends = Friends::default();
        friends.name(anna, "Anna");
        friends.name(ben, "Ben");
        friends.name(anna, " Anna\nfrom work ");
        friends.saw(&Address::of(anna));
        friends.saw(&Address::of(Identity::new().key()));
        assert_eq!(friends.all().len(), 2);
        assert_eq!(friends.find(anna).unwrap().name, "Anna from work");
        assert!(friends.find(anna).unwrap().address.is_some());

        let text = serde_json::to_string(&friends).unwrap();
        assert_eq!(serde_json::from_str::<Friends>(&text).unwrap(), friends);
        assert_eq!(friends.remove(ben).unwrap().name, "Ben");
        assert_eq!(friends.remove(ben), None);
    }

    #[test]
    fn a_name_cannot_hide_characters() {
        assert_eq!(clean("a\u{202e}b\u{7}c", 9), "abc");
        assert_eq!(clean(&"x".repeat(99), NAME_LIMIT).len(), NAME_LIMIT);
    }
}
