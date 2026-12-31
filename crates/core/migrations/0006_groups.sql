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
