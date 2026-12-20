//! Asks for the number of the newest version. The person downloads it.

use std::time::Duration;

use serde::Deserialize;

const NEWEST: &str = "https://api.github.com/repos/Stiven-Gjekaj/Imperator/releases/latest";
pub const PAGE: &str = "https://github.com/Stiven-Gjekaj/Imperator/releases/latest";
const LIMIT: u64 = 1 << 20;

#[derive(Deserialize)]
struct Release {
    tag_name: String,
}

/// The newest version, if it is newer than this one.
pub fn search() -> Result<Option<String>, String> {
    let agent: ureq::Agent = ureq::Agent::config_builder()
        .timeout_global(Some(Duration::from_secs(20)))
        .user_agent("Imperator")
        .build()
        .into();
    let text = agent
        .get(NEWEST)
        .call()
        .map_err(|error| error.to_string())?
        .body_mut()
        .with_config()
        .limit(LIMIT)
        .read_to_string()
        .map_err(|error| error.to_string())?;
    let release: Release = serde_json::from_str(&text).map_err(|error| error.to_string())?;
    Ok(newer(&release.tag_name, env!("CARGO_PKG_VERSION")))
}

/// Gives the clean number, because the text comes from the network.
fn newer(tag: &str, here: &str) -> Option<String> {
    let (new, old) = (number(tag)?, number(here)?);
    (new > old).then(|| format!("{}.{}.{}", new[0], new[1], new[2]))
}

fn number(text: &str) -> Option<[u32; 3]> {
    let text = text.trim_start_matches('v');
    // A version such as 2.0.0-beta.1 is before 2.0.0, and nobody gets it here.
    let mut parts = text.split('.').map(|part| part.parse().ok());
    let number = [parts.next()??, parts.next()??, parts.next()??];
    parts.next().is_none().then_some(number)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_a_newer_version_is_an_answer() {
        assert_eq!(newer("v2.1.0", "2.0.9"), Some("2.1.0".to_string()));
        assert_eq!(newer("v2.0.10", "2.0.9"), Some("2.0.10".to_string()));
        assert_eq!(newer("v2.0.0", "2.0.0"), None);
        assert_eq!(newer("v1.9.9", "2.0.0"), None);
        assert_eq!(newer("v3.0.0-beta.1", "2.0.0"), None);
        assert_eq!(newer("<b>9</b>", "2.0.0"), None);
    }
}
