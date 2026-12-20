//! The token of the account, and the place that keeps it.

use std::fmt;
use std::sync::Mutex;

use crate::LichessError;

/// The secret that lets Imperator play for an account. `Debug` hides it.
#[derive(Clone, PartialEq, Eq)]
pub struct Token(String);

impl Token {
    /// Reads the text that a person copied.
    pub fn new(text: &str) -> Result<Token, LichessError> {
        let text = text.trim();
        let good = |c: char| c.is_ascii_alphanumeric() || c == '_';
        if text.is_empty() || text.len() > 512 || !text.chars().all(good) {
            return Err(LichessError::TokenForm);
        }
        Ok(Token(text.to_string()))
    }

    pub(crate) fn secret(&self) -> &str {
        &self.0
    }
}

impl fmt::Debug for Token {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("Token(hidden)")
    }
}

/// A place that keeps one token.
pub trait TokenStore: Send + Sync {
    fn load(&self) -> Result<Option<Token>, LichessError>;
    fn save(&self, token: &Token) -> Result<(), LichessError>;
    /// Removes the token. It is not an error if there is none.
    fn remove(&self) -> Result<(), LichessError>;
}

/// The key store of the system: the keychain of macOS, the credential manager
/// of Windows, or the secret service of Linux.
#[derive(Clone, Debug)]
pub struct SystemStore {
    service: &'static str,
}

impl Default for SystemStore {
    fn default() -> SystemStore {
        SystemStore {
            service: "imperator",
        }
    }
}

impl SystemStore {
    fn entry(&self) -> Result<keyring::Entry, LichessError> {
        keyring::Entry::new(self.service, "lichess").map_err(store_error)
    }
}

/// Some errors of the key store hold the secret. Their text stays here.
fn store_error(error: keyring::Error) -> LichessError {
    LichessError::Store(match error {
        keyring::Error::BadEncoding(_) => "the token in it is damaged".into(),
        error => error.to_string(),
    })
}

impl TokenStore for SystemStore {
    fn load(&self) -> Result<Option<Token>, LichessError> {
        match self.entry()?.get_password() {
            Ok(text) => Token::new(&text).map(Some),
            Err(keyring::Error::NoEntry) => Ok(None),
            Err(error) => Err(store_error(error)),
        }
    }

    fn save(&self, token: &Token) -> Result<(), LichessError> {
        let entry = self.entry()?;
        entry.set_password(token.secret()).map_err(store_error)
    }

    fn remove(&self) -> Result<(), LichessError> {
        match self.entry()?.delete_credential() {
            Ok(()) | Err(keyring::Error::NoEntry) => Ok(()),
            Err(error) => Err(store_error(error)),
        }
    }
}

/// Keeps the token only while the program runs. It is for tests, and for a
/// person who does not want to save the token.
#[derive(Debug, Default)]
pub struct MemoryStore(Mutex<Option<Token>>);

impl TokenStore for MemoryStore {
    fn load(&self) -> Result<Option<Token>, LichessError> {
        Ok(self.0.lock().expect("no thread stops here").clone())
    }

    fn save(&self, token: &Token) -> Result<(), LichessError> {
        *self.0.lock().expect("no thread stops here") = Some(token.clone());
        Ok(())
    }

    fn remove(&self) -> Result<(), LichessError> {
        *self.0.lock().expect("no thread stops here") = None;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn keeps_a_token(store: &dyn TokenStore) {
        store.remove().unwrap();
        assert_eq!(store.load().unwrap(), None);
        let token = Token::new("test_token").unwrap();
        store.save(&token).unwrap();
        assert_eq!(store.load().unwrap(), Some(token));
        store.remove().unwrap();
        store.remove().unwrap();
        assert_eq!(store.load().unwrap(), None);
    }

    #[test]
    fn the_memory_keeps_a_token() {
        keeps_a_token(&MemoryStore::default());
    }

    #[test]
    #[ignore = "it writes into the key store of this computer"]
    fn the_system_keeps_a_token() {
        keeps_a_token(&SystemStore {
            service: "imperator-test",
        });
    }

    #[test]
    fn debug_hides_the_token() {
        let store = MemoryStore::default();
        store.save(&Token::new(" lip_Secret1\n").unwrap()).unwrap();
        assert_eq!(store.load().unwrap().unwrap().secret(), "lip_Secret1");
        assert!(!format!("{store:?}").contains("Secret1"));
        let damaged = store_error(keyring::Error::BadEncoding(b"Secret1".to_vec()));
        assert!(!format!("{damaged:?} {damaged}").contains("Secret1"));
    }

    #[test]
    fn refuses_a_text_that_is_not_a_token() {
        let long = "a".repeat(513);
        for text in ["", "  ", "two words", "a\r\nHost: b", "a,b", &long] {
            assert!(matches!(Token::new(text), Err(LichessError::TokenForm)));
        }
    }
}
