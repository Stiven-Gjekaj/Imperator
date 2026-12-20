CREATE TABLE games (
    -- A number never comes back, so the undo of a delete is always possible.
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    source TEXT NOT NULL,
    white TEXT NOT NULL,
    black TEXT NOT NULL,
    -- The side of the person: 0 is White, 1 is Black.
    side INTEGER,
    level INTEGER,
    -- Seconds after 1970 in UTC.
    date INTEGER,
    -- As in a PGN file. `*` has no result.
    result TEXT NOT NULL,
    reason TEXT,
    -- For the person: 2 is a win, 1 is a draw, 0 is a loss.
    points INTEGER,
    eco TEXT,
    opening TEXT,
    length INTEGER NOT NULL,
    running INTEGER NOT NULL,
    favorite INTEGER NOT NULL DEFAULT 0,
    hints INTEGER NOT NULL DEFAULT 0,
    -- The time of the delete. Such a game can come back.
    deleted INTEGER,
    -- The text for a search, in lower case.
    words TEXT NOT NULL DEFAULT '',
    -- The address of a game that a site has.
    site TEXT,
    fen TEXT NOT NULL,
    -- UCI moves with a space between them.
    moves TEXT NOT NULL,
    -- JSON of `imperator_match::Saved`, for a game that we played.
    saved TEXT,
    -- JSON of the application, to continue a game.
    setup TEXT,
    -- The full text of a game from a PGN file.
    pgn TEXT
) STRICT;
CREATE INDEX games_date ON games (date);
CREATE INDEX games_running ON games (id) WHERE running;

CREATE TABLE positions (
    key INTEGER NOT NULL,
    game INTEGER NOT NULL,
    ply INTEGER NOT NULL,
    PRIMARY KEY (key, game, ply)
) STRICT, WITHOUT ROWID;

CREATE TABLE tags (
    game INTEGER NOT NULL REFERENCES games ON DELETE CASCADE,
    tag TEXT NOT NULL,
    PRIMARY KEY (game, tag)
) STRICT, WITHOUT ROWID;
CREATE INDEX tags_tag ON tags (tag);

CREATE TABLE notes (
    game INTEGER NOT NULL REFERENCES games ON DELETE CASCADE,
    -- The number of moves before the note. 0 is the first position.
    ply INTEGER NOT NULL,
    text TEXT NOT NULL,
    PRIMARY KEY (game, ply)
) STRICT, WITHOUT ROWID;

CREATE TABLE documents (
    kind TEXT NOT NULL,
    name TEXT NOT NULL,
    version INTEGER NOT NULL,
    game INTEGER REFERENCES games ON DELETE CASCADE,
    json TEXT NOT NULL,
    PRIMARY KEY (kind, name)
) STRICT, WITHOUT ROWID;
CREATE INDEX documents_game ON documents (game) WHERE game IS NOT NULL;

CREATE TABLE cards (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    name TEXT NOT NULL UNIQUE,
    game INTEGER REFERENCES games ON DELETE CASCADE,
    version INTEGER NOT NULL,
    json TEXT NOT NULL,
    step INTEGER NOT NULL,
    -- No time means that the person knows the card.
    due INTEGER,
    correct INTEGER NOT NULL DEFAULT 0,
    errors INTEGER NOT NULL DEFAULT 0
) STRICT;
CREATE INDEX cards_due ON cards (due);
CREATE INDEX cards_game ON cards (game) WHERE game IS NOT NULL;
