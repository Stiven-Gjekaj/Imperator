//! The secret that proves who this person is to a friend. The key store of the
//! system keeps it, and no file has it.
//!
//! The key store can ask the person a question, so do not call this in the
//! thread of the window.

use imperator_link::Identity;

const SERVICE: &str = "imperator";
const USER: &str = "friend";

/// The identity of this person. If the key store does not operate, the
/// identity is new each time, and the text has the reason.
pub fn identity() -> (Identity, Option<String>) {
    #[cfg(debug_assertions)]
    if let Some(identity) = for_a_test() {
        return (identity, None);
    }
    match kept() {
        Ok(identity) => (identity, None),
        Err(error) => (Identity::new(), Some(error.to_string())),
    }
}

fn kept() -> Result<Identity, keyring::Error> {
    let entry = keyring::Entry::new(SERVICE, USER)?;
    match entry.get_password() {
        Ok(text) => {
            if let Some(secret) = read(&text) {
                return Ok(Identity::from_secret(&secret));
            }
        }
        Err(keyring::Error::NoEntry) => {}
        Err(error) => return Err(error),
    }
    let identity = Identity::new();
    entry.set_password(&write(&identity.secret()))?;
    Ok(identity)
}

/// A test of two windows on one computer needs two identities, and it must
/// not touch the key store.
#[cfg(debug_assertions)]
fn for_a_test() -> Option<Identity> {
    std::env::var_os("IMPERATOR_LOCAL")?;
    let path = imperator_core::files::data().join("identity.test");
    let text = std::fs::read_to_string(&path).unwrap_or_default();
    let identity = match read(&text) {
        Some(secret) => Identity::from_secret(&secret),
        None => Identity::new(),
    };
    let _ = std::fs::write(path, write(&identity.secret()));
    Some(identity)
}

fn write(secret: &[u8; 32]) -> String {
    secret.iter().map(|byte| format!("{byte:02x}")).collect()
}

fn read(text: &str) -> Option<[u8; 32]> {
    let text = text.trim();
    if text.len() != 64 || !text.is_ascii() {
        return None;
    }
    let mut secret = [0; 32];
    for (place, byte) in secret.iter_mut().enumerate() {
        *byte = u8::from_str_radix(&text[place * 2..place * 2 + 2], 16).ok()?;
    }
    Some(secret)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_secret_comes_back() {
        let secret = Identity::new().secret();
        assert_eq!(read(&write(&secret)), Some(secret));
        assert_eq!(read(""), None);
        assert_eq!(read(&"g".repeat(64)), None);
        assert_eq!(read(&"a".repeat(63)), None);
    }
}
