-- The record of files that Nearfold moved, in a file of its own beside the index, so that rebuilding or
-- upgrading the index can never lose the way back. Paths are relative to `root` and use '/'.
CREATE TABLE changes (
    id         INTEGER PRIMARY KEY,
    kind       TEXT    NOT NULL,          -- how the files were sorted: 'type' or 'month'
    root       TEXT    NOT NULL,          -- the approved folder, as stored in the index
    volume_id  TEXT,
    folder     TEXT    NOT NULL,          -- the folder that was organised
    created_ns INTEGER NOT NULL,
    task       TEXT                       -- 'move' or 'undo' while a job has to do it, otherwise NULL
);

CREATE TABLE items (
    id          INTEGER PRIMARY KEY,
    change_id   INTEGER NOT NULL REFERENCES changes(id) ON DELETE CASCADE,
    from_path   TEXT    NOT NULL,
    to_path     TEXT    NOT NULL,
    size        INTEGER NOT NULL,
    modified_ns INTEGER,
    file_id     BLOB,
    -- waiting -> moving -> moved -> returning -> returned; 'kept' was never moved.
    -- 'moving' and 'returning' are written before the disk is touched. After a stop the disk tells which
    -- side of the move the file is on.
    state       TEXT    NOT NULL DEFAULT 'waiting',
    reason      TEXT                      -- why the last step was not done
);
CREATE INDEX items_change ON items(change_id, id);

-- Folders that Nearfold made. Undo removes them again if they are empty.
CREATE TABLE folders (
    id        INTEGER PRIMARY KEY,
    change_id INTEGER NOT NULL REFERENCES changes(id) ON DELETE CASCADE,
    path      TEXT    NOT NULL
);
