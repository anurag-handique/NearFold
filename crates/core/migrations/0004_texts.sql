-- Version 4: the text inside documents, which makes the index hold more than names. Only adds things.
-- A file has a row in documents once its text was read, or could not be read. When the file changes or
-- is no longer listed, that row is deleted and takes its text with it.
CREATE TABLE documents (
    file_id  INTEGER PRIMARY KEY REFERENCES files(id) ON DELETE CASCADE,
    problem  TEXT,                          -- NULL: read. Otherwise why not, such as 'password_protected'
    partial  INTEGER NOT NULL DEFAULT 0,    -- some of the text is missing
    reader   INTEGER NOT NULL               -- version of the reader; an improved one reads again
);

-- One page, paragraph, slide, sheet row or group of lines, in reading order.
CREATE TABLE passages (
    id          INTEGER PRIMARY KEY,
    file_id     INTEGER NOT NULL REFERENCES documents(file_id) ON DELETE CASCADE,
    kind        TEXT    NOT NULL,           -- 'page', 'slide', 'sheet', 'section', 'lines', ...
    number      INTEGER,                    -- counted from 1
    label       TEXT,                       -- name of the sheet, or the heading above
    confidence  REAL,                       -- 0 to 100, only for text recognised from a picture
    text        TEXT    NOT NULL
);
CREATE INDEX passages_file ON passages(file_id);

-- Whole words, whatever their case and accents. Marks count as part of a word, because Hindi and many
-- other languages write vowels with them.
CREATE VIRTUAL TABLE passages_fts USING fts5(
    text, content='passages', content_rowid='id',
    tokenize="unicode61 remove_diacritics 2 categories 'L* N* Co M*'"
);
-- Deleted words are really taken out, not only hidden until the next tidy-up.
INSERT INTO passages_fts(passages_fts, rank) VALUES ('secure-delete', 1);

CREATE TRIGGER passages_ai AFTER INSERT ON passages BEGIN
    INSERT INTO passages_fts(rowid, text) VALUES (new.id, new.text);
END;
CREATE TRIGGER passages_ad AFTER DELETE ON passages BEGIN
    INSERT INTO passages_fts(passages_fts, rowid, text) VALUES ('delete', old.id, old.text);
END;

-- Whoever chose folders before this existed agreed to an index of names. They are asked in the app first.
INSERT OR IGNORE INTO app_settings SELECT 'search.contents', 'off' FROM scan_roots LIMIT 1;
