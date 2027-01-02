-- Neofile schema v1. docs/schema.sql holds every file in crates/core/migrations, in order;
-- a test compares them. Once released, never edit this: add a forward-only migration instead.
-- The program sets user_version, WAL mode and foreign keys itself, outside these statements.
-- All times are Unix epoch nanoseconds (UTC). Paths are stored once per directory.

CREATE TABLE scan_roots (
    id            INTEGER PRIMARY KEY,
    path          TEXT    NOT NULL UNIQUE,   -- display form
    path_raw      BLOB,                      -- only when the OS path is not valid Unicode
    volume_id     TEXT,                      -- detects a different disk on the same letter
    status        TEXT    NOT NULL DEFAULT 'ready'
                  CHECK (status IN ('ready','scanning','paused','unavailable')),
    added_ns      INTEGER NOT NULL,
    last_scan_ns  INTEGER
);

CREATE TABLE exclusions (
    id       INTEGER PRIMARY KEY,
    root_id  INTEGER REFERENCES scan_roots(id) ON DELETE CASCADE,  -- NULL = global
    kind     TEXT NOT NULL CHECK (kind IN ('path','dir_name','extension')),
    pattern  TEXT NOT NULL
);

CREATE TABLE directories (
    id         INTEGER PRIMARY KEY,
    root_id    INTEGER NOT NULL REFERENCES scan_roots(id) ON DELETE CASCADE,
    parent_id  INTEGER REFERENCES directories(id) ON DELETE CASCADE,
    rel_path   TEXT    NOT NULL,             -- '' for the root itself; '/' between names
    rel_raw    BLOB,
    seen_scan  INTEGER NOT NULL
);
CREATE UNIQUE INDEX directories_path ON directories(root_id, rel_path, ifnull(rel_raw, x''));
CREATE INDEX directories_parent ON directories(parent_id);

CREATE TABLE files (
    id            INTEGER PRIMARY KEY,
    dir_id        INTEGER NOT NULL REFERENCES directories(id) ON DELETE CASCADE,
    name          TEXT    NOT NULL,
    name_raw      BLOB,
    ext           TEXT    NOT NULL DEFAULT '',   -- lower case, no dot
    size          INTEGER NOT NULL CHECK (size >= 0),
    modified_ns   INTEGER,
    created_ns    INTEGER,
    os_attributes INTEGER NOT NULL DEFAULT 0,
    file_id       BLOB,                          -- NTFS file ID or inode, when known
    quick_hash    BLOB,                          -- first and last 64 KiB; a filter, never proof
    full_hash     BLOB,                          -- BLAKE3 of the whole file; proof of equality
    added_scan    INTEGER NOT NULL,              -- job that added the row; used to spot moves
    missing_ns    INTEGER                        -- not found by a full scan; deleted by the next one
);
CREATE UNIQUE INDEX files_name      ON files(dir_id, name, ifnull(name_raw, x''));
CREATE INDEX        files_size      ON files(size) WHERE missing_ns IS NULL;
CREATE INDEX        files_modified  ON files(modified_ns);
CREATE INDEX        files_ext       ON files(ext);
CREATE INDEX        files_full_hash ON files(full_hash) WHERE full_hash IS NOT NULL;

-- Substring search on names. Trigram needs 3+ characters; shorter queries read every name.
CREATE VIRTUAL TABLE files_fts USING fts5(
    name, content='files', content_rowid='id', tokenize='trigram remove_diacritics 1'
);
CREATE INDEX files_name_nocase ON files(name COLLATE NOCASE);

CREATE TRIGGER files_ai AFTER INSERT ON files BEGIN
    INSERT INTO files_fts(rowid, name) VALUES (new.id, new.name);
END;
CREATE TRIGGER files_ad AFTER DELETE ON files BEGIN
    INSERT INTO files_fts(files_fts, rowid, name) VALUES ('delete', old.id, old.name);
END;
CREATE TRIGGER files_au AFTER UPDATE OF name ON files BEGIN
    INSERT INTO files_fts(files_fts, rowid, name) VALUES ('delete', old.id, old.name);
    INSERT INTO files_fts(rowid, name) VALUES (new.id, new.name);
END;

CREATE TABLE scan_jobs (
    id           INTEGER PRIMARY KEY,
    root_id      INTEGER NOT NULL REFERENCES scan_roots(id) ON DELETE CASCADE,
    state        TEXT    NOT NULL
                 CHECK (state IN ('running','paused','completed','cancelled','failed','interrupted')),
    files_seen   INTEGER NOT NULL DEFAULT 0,
    bytes_seen   INTEGER NOT NULL DEFAULT 0,
    errors       INTEGER NOT NULL DEFAULT 0,     -- everything skipped, links included
    started_ns   INTEGER NOT NULL,
    finished_ns  INTEGER
);

CREATE TABLE scan_errors (
    id      INTEGER PRIMARY KEY,
    job_id  INTEGER NOT NULL REFERENCES scan_jobs(id) ON DELETE CASCADE,
    path    TEXT    NOT NULL,
    reason  TEXT    NOT NULL   -- 'permission_denied', 'in_use', 'cloud_only', 'link_skipped', ...
);
CREATE INDEX scan_errors_job ON scan_errors(job_id);

CREATE TABLE app_settings (
    key    TEXT PRIMARY KEY,
    value  TEXT NOT NULL
);

-- Later migrations (not created until the feature exists):
--   extracted_documents, document_parts (page/sheet/slide), content_fts, extraction_status
--   embeddings, model_registry, operation_history, tags, collections, user_rules
--   entities, file_entities, file_relationships

-- Version 2: exact copies and types found by content. Only adds things, so nothing stored is lost.

-- 'copies' compares the files of every folder. root_id cannot be empty in version 1, so such a job
-- names the first folder there; the program ignores it.
ALTER TABLE scan_jobs ADD COLUMN kind TEXT NOT NULL DEFAULT 'scan' CHECK (kind IN ('scan','copies'));

-- NULL: not looked at yet. Empty: looked at, not recognised. Otherwise a usual extension, such as 'pdf'.
ALTER TABLE files ADD COLUMN content_type TEXT;

CREATE INDEX files_quick_hash ON files(size, quick_hash) WHERE quick_hash IS NOT NULL;

-- Version 3: jobs can wait for their turn. A job is 'queued' until it starts. The two columns lose their
-- lists of allowed words, so that a new kind of job needs no migration; the program checks the words.
-- Copying a column is the only way to change its rule. Every job keeps its number and its skipped items.
ALTER TABLE scan_jobs ADD COLUMN new_state TEXT NOT NULL DEFAULT 'queued';
ALTER TABLE scan_jobs ADD COLUMN new_kind TEXT NOT NULL DEFAULT 'scan';
UPDATE scan_jobs SET new_state = state, new_kind = kind;
ALTER TABLE scan_jobs DROP COLUMN state;
ALTER TABLE scan_jobs DROP COLUMN kind;
ALTER TABLE scan_jobs RENAME COLUMN new_state TO state;
ALTER TABLE scan_jobs RENAME COLUMN new_kind TO kind;
CREATE INDEX scan_jobs_waiting ON scan_jobs(id) WHERE state IN ('queued', 'paused');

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

-- Version 5: searches the person saved. Only adds things.
-- What was chosen, not what was found: "Past 7 days" is kept as those words, so that a saved search always
-- gives current results.
CREATE TABLE saved_searches (
    id         INTEGER PRIMARY KEY,
    name       TEXT    NOT NULL COLLATE NOCASE UNIQUE,
    search     TEXT    NOT NULL,              -- JSON, checked by the program when it is read
    in_folder  INTEGER NOT NULL,              -- it was limited to one folder
    -- NULL with in_folder set: that folder was removed. Searching everywhere instead would be wrong.
    root_id    INTEGER REFERENCES scan_roots(id) ON DELETE SET NULL
);

-- Version 6: tags and collections. Only adds things.
CREATE TABLE file_groups (
    id    INTEGER PRIMARY KEY,
    kind  TEXT    NOT NULL,                 -- 'tag' or 'collection'
    name  TEXT    NOT NULL COLLATE NOCASE,
    UNIQUE (kind, name)
);

-- A file that is in a group. Its entry in files can be lost: the file was moved to another folder, was
-- away for two scans, or the index was rebuilt. What is kept here finds it again.
CREATE TABLE marked_files (
    id           INTEGER PRIMARY KEY,
    file_id      INTEGER UNIQUE REFERENCES files(id) ON DELETE SET NULL,
    root_path    TEXT    NOT NULL,          -- its place at the last scan
    rel_path     TEXT    NOT NULL,
    name         TEXT    NOT NULL,
    os_id        BLOB,                      -- as files.file_id
    size         INTEGER NOT NULL,
    modified_ns  INTEGER,
    created_ns   INTEGER,
    lost_ns      INTEGER                    -- not found since then; forgotten after 90 days
);

CREATE TABLE group_files (
    group_id   INTEGER NOT NULL REFERENCES file_groups(id) ON DELETE CASCADE,
    marked_id  INTEGER NOT NULL REFERENCES marked_files(id) ON DELETE CASCADE,
    added_ns   INTEGER NOT NULL,
    PRIMARY KEY (group_id, marked_id)
) WITHOUT ROWID;
CREATE INDEX group_files_marked ON group_files(marked_id);

-- Version 7: how the wording of a document looks in short, to find documents like it. Only adds things.
-- It is made from the text and goes with it. Documents read before this get theirs in the next job that
-- reads text, without being opened again.
CREATE TABLE document_prints (
    file_id    INTEGER PRIMARY KEY REFERENCES documents(file_id) ON DELETE CASCADE,
    words      INTEGER NOT NULL,
    text_hash  BLOB    NOT NULL,            -- BLAKE3 of the words; equal means the same words in order
    sketch     BLOB    NOT NULL             -- the 128 smallest hashes of three words in a row, sorted
);

-- Version 8: bookmarks and notes. Only adds things. They follow a file as its tags do.
ALTER TABLE marked_files ADD COLUMN bookmarked_ns INTEGER;  -- since when, NULL without a bookmark
ALTER TABLE marked_files ADD COLUMN note TEXT;              -- what the person wrote, never empty
ALTER TABLE marked_files ADD COLUMN noted_ns INTEGER;       -- when the note was last changed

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

-- Version 10: scans that start at set times, files that were opened from Neofile, and private folders.
ALTER TABLE scan_jobs ADD COLUMN origin TEXT NOT NULL DEFAULT 'person';   -- or 'schedule'

-- Written only while "Remember files I open" is on. Switching that off empties it.
CREATE TABLE opened_files (
    file_id    INTEGER PRIMARY KEY REFERENCES files(id) ON DELETE CASCADE,
    opened_ns  INTEGER NOT NULL,            -- the last time
    opens      INTEGER NOT NULL
);

-- Folders that recent files leaves out. Search still finds what is in them.
CREATE TABLE private_folders (
    id    INTEGER PRIMARY KEY,
    path  TEXT    NOT NULL UNIQUE           -- the full path
);

-- Version 11: text of the documents inside ZIP files.
ALTER TABLE passages ADD COLUMN inside TEXT;    -- the full name of the document inside the ZIP. NULL for any other file

-- Skip rules hold inside ZIP files too, so another rule means that they are read again after the next scan.
CREATE TRIGGER exclusions_ai AFTER INSERT ON exclusions BEGIN
    UPDATE documents SET reader = -1 WHERE file_id IN (SELECT id FROM files WHERE ext = 'zip');
END;
CREATE TRIGGER exclusions_ad AFTER DELETE ON exclusions BEGIN
    UPDATE documents SET reader = -1 WHERE file_id IN (SELECT id FROM files WHERE ext = 'zip');
END;

-- DUP-04: what the person said about two files being versions of one document.

CREATE TABLE version_decisions (
    one_id    INTEGER NOT NULL REFERENCES marked_files(id) ON DELETE CASCADE,
    other_id  INTEGER NOT NULL REFERENCES marked_files(id) ON DELETE CASCADE,
    together  INTEGER NOT NULL,          -- 0: never in one group
    PRIMARY KEY (one_id, other_id)
) WITHOUT ROWID;
CREATE INDEX version_decisions_other ON version_decisions(other_id);

-- KNW-06, KNW-07: what the person said about a date found in a document, and the reminders they made.
-- `key` finds the date again after the document was read again; it changes when its line changes.

CREATE TABLE date_corrections (
    marked_id  INTEGER NOT NULL REFERENCES marked_files(id) ON DELETE CASCADE,
    key        INTEGER NOT NULL,
    day        TEXT,                      -- 'YYYY-MM-DD'; NULL: it is no date
    PRIMARY KEY (marked_id, key)
) WITHOUT ROWID;

CREATE TABLE reminders (
    marked_id    INTEGER NOT NULL REFERENCES marked_files(id) ON DELETE CASCADE,
    key          INTEGER NOT NULL,
    day          TEXT    NOT NULL,        -- the deadline when the reminder was made
    days_before  INTEGER NOT NULL,
    PRIMARY KEY (marked_id, key)
) WITHOUT ROWID;

-- ADV-01, ADV-02, ORG-06: watched folders, where files were, and file rules. Only adds things. All of it is off
-- or empty until the person asks for it, except where files were.

ALTER TABLE scan_roots ADD COLUMN watched INTEGER NOT NULL DEFAULT 0;     -- the person wants it watched

-- A row is written when a file moves or gets a new name, and when it is no longer listed. "Delete index"
-- removes all of it, and removing a folder removes the rows of that folder.
CREATE TABLE trail (
    id          INTEGER PRIMARY KEY AUTOINCREMENT,
    root_id     INTEGER NOT NULL REFERENCES scan_roots(id) ON DELETE CASCADE,
    file        INTEGER,                    -- its row in files, while it has one
    gone        INTEGER NOT NULL,           -- 1: no longer listed. 0: it moved away from here
    lost        INTEGER,                    -- once it has no row in files: the row here with gone = 1
    folder      TEXT    NOT NULL,           -- as in directories.rel_path
    name        TEXT    NOT NULL,
    size        INTEGER NOT NULL,
    modified_ns INTEGER,
    file_id     BLOB,
    full_hash   BLOB,
    noticed_ns  INTEGER NOT NULL            -- the scan that noticed it; it happened before that
);
CREATE INDEX trail_file ON trail(file) WHERE file IS NOT NULL;
CREATE INDEX trail_lost ON trail(lost) WHERE lost IS NOT NULL;
CREATE INDEX trail_root ON trail(root_id);

CREATE TRIGGER trail_moved AFTER UPDATE OF dir_id, name ON files
WHEN old.dir_id <> new.dir_id OR old.name <> new.name BEGIN
    INSERT INTO trail (root_id, file, gone, folder, name, size, modified_ns, file_id, full_hash, noticed_ns)
    SELECT d.root_id, old.id, 0, d.rel_path, old.name, old.size, old.modified_ns, old.file_id, old.full_hash,
           CAST(unixepoch('subsec') * 1000 AS INTEGER) * 1000000
    FROM directories d WHERE d.id = old.dir_id;
END;
CREATE TRIGGER trail_gone AFTER UPDATE OF missing_ns ON files
WHEN old.missing_ns IS NULL AND new.missing_ns IS NOT NULL BEGIN
    INSERT INTO trail (root_id, file, gone, folder, name, size, modified_ns, file_id, full_hash, noticed_ns)
    SELECT d.root_id, old.id, 1, d.rel_path, old.name, old.size, old.modified_ns, old.file_id, old.full_hash,
           new.missing_ns
    FROM directories d WHERE d.id = old.dir_id;
END;
CREATE TRIGGER trail_back AFTER UPDATE OF missing_ns ON files
WHEN old.missing_ns IS NOT NULL AND new.missing_ns IS NULL BEGIN
    DELETE FROM trail WHERE file = old.id AND gone = 1;
END;
-- The number of a deleted row can be given to another file.
CREATE TRIGGER trail_deleted AFTER DELETE ON files BEGIN
    DELETE FROM trail WHERE file = old.id
        AND NOT EXISTS (SELECT 1 FROM trail WHERE file = old.id AND gone = 1);
    UPDATE trail SET lost = (SELECT max(id) FROM trail WHERE file = old.id AND gone = 1) WHERE file = old.id;
    UPDATE trail SET file = NULL WHERE file = old.id;
END;

-- The approved folders that a file rule looks in while it is on. Without any, nothing below is written.
CREATE TABLE rule_roots (
    root_id  INTEGER PRIMARY KEY REFERENCES scan_roots(id) ON DELETE CASCADE
);
-- New and changed files in those folders, until the person has dealt with what the rules suggest.
CREATE TABLE rule_news (
    file_id     INTEGER PRIMARY KEY REFERENCES files(id) ON DELETE CASCADE,
    is_new      INTEGER NOT NULL,           -- 0: it only changed
    noticed_ns  INTEGER NOT NULL
);

CREATE TRIGGER rule_news_added AFTER INSERT ON files WHEN EXISTS (SELECT 1 FROM rule_roots) BEGIN
    INSERT INTO rule_news (file_id, is_new, noticed_ns)
    SELECT new.id, 1, CAST(unixepoch('subsec') * 1000 AS INTEGER) * 1000000
    FROM directories d JOIN rule_roots r ON r.root_id = d.root_id WHERE d.id = new.dir_id
    ON CONFLICT (file_id) DO NOTHING;
END;
-- A file that moved to another folder, or was away, is new there.
CREATE TRIGGER rule_news_changed AFTER UPDATE OF dir_id, name, size, modified_ns, missing_ns ON files
WHEN EXISTS (SELECT 1 FROM rule_roots) AND new.missing_ns IS NULL
    AND (old.dir_id <> new.dir_id OR old.name <> new.name OR old.size <> new.size
        OR old.modified_ns IS NOT new.modified_ns OR old.missing_ns IS NOT NULL) BEGIN
    INSERT INTO rule_news (file_id, is_new, noticed_ns)
    SELECT new.id, old.dir_id <> new.dir_id OR old.missing_ns IS NOT NULL,
           CAST(unixepoch('subsec') * 1000 AS INTEGER) * 1000000
    FROM directories d JOIN rule_roots r ON r.root_id = d.root_id WHERE d.id = new.dir_id
    ON CONFLICT (file_id) DO UPDATE SET is_new = max(is_new, excluded.is_new), noticed_ns = excluded.noticed_ns;
END;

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
