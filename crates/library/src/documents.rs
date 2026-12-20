//! Reviews, puzzles, opponents, and settings as JSON text.

use rusqlite::{OptionalExtension, Row, params};

use crate::{Library, LibraryError, games};

/// A JSON text of a different part of the program. The library does not know
/// its fields.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Document {
    /// For example `review`, `opponent`, or `settings`.
    pub kind: String,
    /// One kind has each name only one time. A review can use the number of
    /// its game.
    pub name: String,
    /// The version of the fields, from the part that owns them.
    pub version: u32,
    /// The document goes away with this game.
    pub game: Option<i64>,
    pub json: String,
}

const COLUMNS: &str = "d.kind, d.name, d.version, d.game, d.json";
/// A document of a deleted game is also away.
const VISIBLE: &str = "documents d LEFT JOIN games g ON g.id = d.game WHERE g.deleted IS NULL";

fn read(row: &Row<'_>) -> rusqlite::Result<Document> {
    Ok(Document {
        kind: row.get(0)?,
        name: row.get(1)?,
        version: row.get(2)?,
        game: row.get(3)?,
        json: row.get(4)?,
    })
}

impl Library {
    /// Adds a document, or replaces the one with the same kind and name.
    pub fn put_document(&mut self, document: &Document) -> Result<(), LibraryError> {
        serde_json::from_str::<serde_json::Value>(&document.json)?;
        if let Some(game) = document.game {
            games::exists(&self.db, game)?;
        }
        self.db.execute(
            "INSERT OR REPLACE INTO documents (kind, name, version, game, json)
             VALUES (?1, ?2, ?3, ?4, ?5)",
            params![
                document.kind,
                document.name,
                document.version,
                document.game,
                document.json
            ],
        )?;
        Ok(())
    }

    pub fn document(&self, kind: &str, name: &str) -> Result<Option<Document>, LibraryError> {
        let sql = format!("SELECT {COLUMNS} FROM {VISIBLE} AND d.kind = ?1 AND d.name = ?2");
        Ok(self.db.query_row(&sql, [kind, name], read).optional()?)
    }

    /// All documents of a kind, in the order of their names.
    pub fn documents(&self, kind: &str) -> Result<Vec<Document>, LibraryError> {
        let sql = format!("SELECT {COLUMNS} FROM {VISIBLE} AND d.kind = ?1 ORDER BY d.name");
        let mut query = self.db.prepare(&sql)?;
        Ok(query.query_map([kind], read)?.collect::<Result<_, _>>()?)
    }

    /// Removes a document and gives it back. Put it again for an undo.
    pub fn remove_document(
        &mut self,
        kind: &str,
        name: &str,
    ) -> Result<Option<Document>, LibraryError> {
        let sql = "DELETE FROM documents AS d WHERE kind = ?1 AND name = ?2
                   RETURNING kind, name, version, game, json";
        Ok(self.db.query_row(sql, [kind, name], read).optional()?)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing::{library, running};

    fn document(kind: &str, name: &str, json: &str) -> Document {
        Document {
            kind: kind.into(),
            name: name.into(),
            version: 3,
            game: None,
            json: json.into(),
        }
    }

    #[test]
    fn keeps_one_document_for_each_kind_and_name() {
        let mut library = library();
        let settings = document("settings", "app", r#"{"sound": true, "new": [1]}"#);
        library
            .put_document(&document("settings", "app", "{}"))
            .unwrap();
        library.put_document(&settings).unwrap();
        library
            .put_document(&document("opponent", "b", "1"))
            .unwrap();
        library
            .put_document(&document("opponent", "a", "2"))
            .unwrap();
        assert_eq!(library.document("settings", "app").unwrap(), Some(settings));
        assert_eq!(library.document("settings", "other").unwrap(), None);
        let opponents = library.documents("opponent").unwrap();
        let names: Vec<_> = opponents.iter().map(|one| one.name.as_str()).collect();
        assert_eq!(names, ["a", "b"]);
    }

    #[test]
    fn refuses_text_that_is_not_json() {
        let mut library = library();
        let result = library.put_document(&document("settings", "app", "{"));
        assert!(matches!(result, Err(LibraryError::Json(_))));
        assert_eq!(library.document("settings", "app").unwrap(), None);
    }

    #[test]
    fn a_remove_has_an_undo() {
        let mut library = library();
        let opponent = document("opponent", "a", "{}");
        library.put_document(&opponent).unwrap();
        let removed = library.remove_document("opponent", "a").unwrap().unwrap();
        assert_eq!(library.documents("opponent").unwrap(), []);
        assert_eq!(library.remove_document("opponent", "a").unwrap(), None);
        library.put_document(&removed).unwrap();
        assert_eq!(library.documents("opponent").unwrap(), [opponent]);
    }

    #[test]
    fn a_review_goes_away_and_comes_back_with_its_game() {
        let mut library = library();
        let id = running(&mut library, "e2e4");
        let review = Document {
            game: Some(id),
            ..document("review", &id.to_string(), "{}")
        };
        library.put_document(&review).unwrap();
        library.delete(&[id], 10).unwrap();
        assert_eq!(library.documents("review").unwrap(), []);
        library.undelete(&[id]).unwrap();
        assert_eq!(library.documents("review").unwrap()[0], review);
        library.delete(&[id], 10).unwrap();
        library.purge(11).unwrap();
        let count: i64 = library
            .db
            .query_row("SELECT count(*) FROM documents", [], |row| row.get(0))
            .unwrap();
        assert_eq!(count, 0);
        let result = library.put_document(&review);
        assert!(matches!(result, Err(LibraryError::NoGame(_))));
    }
}
