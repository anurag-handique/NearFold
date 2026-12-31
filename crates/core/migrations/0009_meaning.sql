-- Version 9: what the vectors for search by meaning belong to. Only adds things, and stays empty until the
-- person switches that search on. The vectors themselves are in tables that sqlite-vec makes then.
-- A part is a run of neighbouring short passages of one document, or a piece of one long passage. It is
-- made from the text and goes with it, and its vector goes with the part.
CREATE TABLE passage_parts (
    id       INTEGER PRIMARY KEY,           -- also the number of its vector
    file_id  INTEGER NOT NULL REFERENCES documents(file_id) ON DELETE CASCADE,
    first    INTEGER NOT NULL,              -- the passages it covers, by their id
    last     INTEGER NOT NULL,
    start    INTEGER NOT NULL,              -- where the piece begins in a long passage, in bytes
    length   INTEGER NOT NULL               -- 0: all of the text of its passages
);
CREATE INDEX passage_parts_file ON passage_parts(file_id, last);
