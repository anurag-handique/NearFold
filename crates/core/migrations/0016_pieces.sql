-- Version 16: cleaned pieces of the text, for answers and for search by meaning. They are made from the passages and
-- go with them. Documents read before this get theirs in the next job that reads text, without being opened again.
ALTER TABLE documents ADD COLUMN pieces INTEGER NOT NULL DEFAULT 0;    -- version of the rules they were cut by. 0: not yet

CREATE TABLE pieces (
    id       INTEGER PRIMARY KEY,           -- also the number of its vector
    file_id  INTEGER NOT NULL REFERENCES documents(file_id) ON DELETE CASCADE,
    first    INTEGER NOT NULL,              -- the passages it is from, by their id
    last     INTEGER NOT NULL,
    number   INTEGER,                       -- the line, page or row it begins in
    heading  TEXT,                          -- the heading above or the name of the sheet, if the text does not say it
    text     TEXT    NOT NULL,
    meaning  INTEGER NOT NULL DEFAULT 0     -- 1: the model for search by meaning has read it
);
CREATE INDEX pieces_file ON pieces(file_id);
CREATE INDEX pieces_waiting ON pieces(file_id) WHERE meaning = 0;

CREATE VIRTUAL TABLE pieces_fts USING fts5(
    text, heading, content='pieces', content_rowid='id',
    tokenize="unicode61 remove_diacritics 2 categories 'L* N* Co M*'"
);
INSERT INTO pieces_fts(pieces_fts, rank) VALUES ('secure-delete', 1);
CREATE TRIGGER pieces_ai AFTER INSERT ON pieces BEGIN
    INSERT INTO pieces_fts(rowid, text, heading) VALUES (new.id, new.text, new.heading);
END;
CREATE TRIGGER pieces_ad AFTER DELETE ON pieces BEGIN
    INSERT INTO pieces_fts(pieces_fts, rowid, text, heading) VALUES ('delete', old.id, old.text, old.heading);
END;

-- Vectors now belong to pieces. Deleting the old parts deletes their vectors as well, so they are made again.
DELETE FROM passage_parts;
DROP TABLE passage_parts;
