-- DEV-01, DEV-02: definitions and comments in code files. Only adds things. They are made from the text and go
-- with it. Files read before this get theirs in the next job that reads text, without being opened again.
CREATE TABLE code_outlines (
    file_id  INTEGER PRIMARY KEY REFERENCES documents(file_id) ON DELETE CASCADE,
    problem  TEXT,                          -- why there are none, such as 'timed_out'
    partial  INTEGER NOT NULL DEFAULT 0     -- there were more than are kept
);
CREATE TABLE code_definitions (
    id       INTEGER PRIMARY KEY,
    file_id  INTEGER NOT NULL REFERENCES code_outlines(file_id) ON DELETE CASCADE,
    kind     TEXT    NOT NULL,              -- 'function', 'method', 'struct', ...
    name     TEXT    NOT NULL,
    inside   TEXT,                          -- the type, module or function around it
    line     INTEGER NOT NULL               -- counted from 1
);
CREATE INDEX code_definitions_file ON code_definitions(file_id);
CREATE VIRTUAL TABLE code_definitions_fts USING fts5(
    name, content='code_definitions', content_rowid='id', tokenize='trigram remove_diacritics 1'
);
INSERT INTO code_definitions_fts(code_definitions_fts, rank) VALUES ('secure-delete', 1);
CREATE TRIGGER code_definitions_ai AFTER INSERT ON code_definitions BEGIN
    INSERT INTO code_definitions_fts(rowid, name) VALUES (new.id, new.name);
END;
CREATE TRIGGER code_definitions_ad AFTER DELETE ON code_definitions BEGIN
    INSERT INTO code_definitions_fts(code_definitions_fts, rowid, name) VALUES ('delete', old.id, old.name);
END;

CREATE TABLE code_comments (
    id       INTEGER PRIMARY KEY,
    file_id  INTEGER NOT NULL REFERENCES code_outlines(file_id) ON DELETE CASCADE,
    line     INTEGER NOT NULL,
    text     TEXT    NOT NULL
);
CREATE INDEX code_comments_file ON code_comments(file_id);
CREATE VIRTUAL TABLE code_comments_fts USING fts5(
    text, content='code_comments', content_rowid='id',
    tokenize="unicode61 remove_diacritics 2 categories 'L* N* Co M*'"
);
INSERT INTO code_comments_fts(code_comments_fts, rank) VALUES ('secure-delete', 1);
CREATE TRIGGER code_comments_ai AFTER INSERT ON code_comments BEGIN
    INSERT INTO code_comments_fts(rowid, text) VALUES (new.id, new.text);
END;
CREATE TRIGGER code_comments_ad AFTER DELETE ON code_comments BEGIN
    INSERT INTO code_comments_fts(code_comments_fts, rowid, text) VALUES ('delete', old.id, old.text);
END;
