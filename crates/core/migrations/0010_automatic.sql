-- Version 10: scans that start by themselves, where files were, files that were opened from Nearfold, and file
-- rules. Only adds things. All of it is off or empty until the person asks for it, except where files were.
ALTER TABLE scan_roots ADD COLUMN watched INTEGER NOT NULL DEFAULT 0;     -- the person wants it watched
ALTER TABLE scan_jobs ADD COLUMN origin TEXT NOT NULL DEFAULT 'person';   -- or 'watch' or 'schedule'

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

-- Files the person opened from Nearfold. Written only while "Remember files I open" is on.
CREATE TABLE opened_files (
    file_id    INTEGER PRIMARY KEY REFERENCES files(id) ON DELETE CASCADE,
    opened_ns  INTEGER NOT NULL,            -- the last time
    opens      INTEGER NOT NULL
);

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
