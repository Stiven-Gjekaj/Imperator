//! The texts of the program code in the language of the person. The window
//! takes its texts from the same files, see `lang/README.md`.

use std::collections::HashMap;
use std::fmt::Display;
use std::sync::RwLock;

// The build script writes `LANGUAGES`: the code of each language, and the
// text of its file.
include!(concat!(env!("OUT_DIR"), "/languages.rs"));

type Book = HashMap<String, String>;

/// The translations of now. English has none.
static BOOK: RwLock<Option<Book>> = RwLock::new(None);

/// Gives a text in the language of the person. A text with no translation
/// stays in English.
pub fn t(text: &str) -> String {
    let book = BOOK.read().expect("no thread stops here");
    let found = book.as_ref().and_then(|book| book.get(text));
    found.map_or_else(|| text.to_string(), Clone::clone)
}

/// The same, and each `{}` takes the next value.
pub fn tf(text: &str, values: &[&dyn Display]) -> String {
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

/// Marks a text that a later call of [`t`] shows. `scripts/texts.py` finds
/// the text through this name.
pub const fn mark(text: &'static str) -> &'static str {
    text
}

/// The code and the name of each language, and English is the first.
pub fn languages() -> Vec<(&'static str, String)> {
    let others = LANGUAGES.iter().map(|(code, file)| {
        let name = header(file, "X-Language-Name");
        (*code, name.unwrap_or_else(|| code.to_string()))
    });
    [("en", "English".to_string())]
        .into_iter()
        .chain(others)
        .collect()
}

/// Selects a language. An empty code selects the language of the system.
pub fn select(code: &str) {
    let system = if code.is_empty() {
        sys_locale::get_locale().unwrap_or_default()
    } else {
        String::new()
    };
    let wish = if code.is_empty() { &system } else { code };
    let found = find(LANGUAGES.iter().map(|(code, _)| *code), wish);
    let file = LANGUAGES.iter().find(|(code, _)| Some(*code) == found);
    *BOOK.write().expect("no thread stops here") = file.map(|(_, file)| read(file));
    if let Err(error) = slint::select_bundled_translation(found.unwrap_or("en"))
        && !LANGUAGES.is_empty()
    {
        crate::log::say(format!("the window has no language {wish}: {error}"));
    }
}

/// The language with the same code, or with the same first part: `pt` is
/// correct for `pt-BR`.
fn find<'a>(codes: impl Iterator<Item = &'a str> + Clone, wish: &str) -> Option<&'a str> {
    let plain = |code: &str| code.replace('_', "-").to_lowercase();
    let first = |code: &str| {
        plain(code)
            .split('-')
            .next()
            .unwrap_or_default()
            .to_string()
    };
    let same = codes.clone().find(|code| plain(code) == plain(wish));
    same.or_else(|| {
        let mut codes = codes;
        codes.find(|code| first(code) == first(wish))
    })
}

fn header(file: &str, name: &str) -> Option<String> {
    let all = read_all(file).remove("")?;
    let line = all.lines().find_map(|line| line.strip_prefix(name))?;
    Some(line.trim_start_matches(':').trim().to_string())
}

/// Reads a `.po` file. The forms for a number are only in the window, and the
/// window reads them itself.
fn read(file: &str) -> Book {
    let mut book = read_all(file);
    book.remove("");
    book.retain(|_, text| !text.is_empty());
    book
}

fn read_all(file: &str) -> Book {
    #[derive(PartialEq)]
    enum Part {
        Id,
        Text,
        Other,
    }
    let mut book = Book::new();
    let (mut id, mut text) = (String::new(), String::new());
    let mut part = Part::Other;
    // A translation that a program guessed waits for a person.
    let mut guess = false;
    let mut skip = false;
    for line in file.lines().map(str::trim).chain(["msgid \"\""]) {
        if line.starts_with("#,") && line.contains("fuzzy") {
            guess = true;
        }
        let rest = if let Some(rest) = line.strip_prefix("msgid ") {
            if part == Part::Text && !skip {
                book.insert(std::mem::take(&mut id), std::mem::take(&mut text));
            }
            id.clear();
            text.clear();
            skip = std::mem::take(&mut guess);
            part = Part::Id;
            rest
        } else if let Some(rest) = line.strip_prefix("msgstr ") {
            part = Part::Text;
            rest
        } else if line.starts_with('"') {
            line
        } else {
            if !line.starts_with('#') && !line.is_empty() {
                part = Part::Other;
            }
            continue;
        };
        match part {
            Part::Id => id += &plain(rest),
            Part::Text => text += &plain(rest),
            Part::Other => {}
        }
    }
    book
}

/// The text between the quotes.
fn plain(quoted: &str) -> String {
    let inner = quoted.trim().trim_start_matches('"');
    let inner = inner.strip_suffix('"').unwrap_or(inner);
    let mut text = String::with_capacity(inner.len());
    let mut letters = inner.chars();
    while let Some(letter) = letters.next() {
        text.push(match letter {
            '\\' => match letters.next() {
                Some('n') => '\n',
                Some('t') => '\t',
                Some(other) => other,
                None => '\\',
            },
            letter => letter,
        });
    }
    text
}

#[cfg(test)]
mod tests {
    use super::*;

    const FILE: &str = r#"
msgid ""
msgstr ""
"Language: xx\n"
"X-Language-Name: Test\n"

#: a.rs
msgid "Draw"
msgstr "Remis"

#, fuzzy
msgid "White"
msgstr "Guess"

msgid "One "
"\"two\""
msgstr "Eins "
"\"zwei\""

msgid "{n} game"
msgid_plural "{n} games"
msgstr[0] "{n} Spiel"
msgstr[1] "{n} Spiele"

msgid "Open"
msgstr ""

msgid "Last"
msgstr "Letzter"
"#;

    #[test]
    fn each_place_takes_the_next_value() {
        assert_eq!(tf("{} beats {}.", &[&"Ann", &1500]), "Ann beats 1500.");
        assert_eq!(tf("No place", &[&1]), "No place");
        assert_eq!(tf("{} and {}", &[&1]), "1 and ");
    }

    #[test]
    fn a_file_gives_only_complete_translations() {
        let book = read(FILE);
        let get = |text: &str| book.get(text).map(String::as_str);
        assert_eq!(get("Draw"), Some("Remis"));
        assert_eq!(get("One \"two\""), Some("Eins \"zwei\""));
        assert_eq!(get("Last"), Some("Letzter"));
        assert_eq!(book.len(), 3);
        assert_eq!(header(FILE, "X-Language-Name").as_deref(), Some("Test"));
    }

    #[test]
    fn a_language_of_a_country_finds_its_first_part() {
        let codes = ["de", "pt_BR", "pt"].into_iter();
        assert_eq!(find(codes.clone(), "pt-BR"), Some("pt_BR"));
        assert_eq!(find(codes.clone(), "de-AT"), Some("de"));
        assert_eq!(find(codes.clone(), "en-US"), None);
        assert_eq!(find(codes, ""), None);
    }
}
