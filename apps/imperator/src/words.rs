//! The texts of the program code. The window has its own texts.

/// Gives a text in the language of the person.
pub fn t(text: &str) -> String {
    text.to_string()
}

/// The same, and each `{}` takes the next value.
pub fn tf(text: &str, values: &[&dyn std::fmt::Display]) -> String {
    let text = t(text);
    let mut parts = text.split("{}");
    let mut full = parts.next().unwrap_or_default().to_string();
    let mut values = values.iter();
    for part in parts {
        if let Some(value) = values.next() {
            full += &value.to_string();
        }
        full += part;
    }
    full
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn each_place_takes_the_next_value() {
        assert_eq!(tf("{} beats {}.", &[&"Ann", &1500]), "Ann beats 1500.");
        assert_eq!(tf("No place", &[&1]), "No place");
        assert_eq!(tf("{} and {}", &[&1]), "1 and ");
    }
}
