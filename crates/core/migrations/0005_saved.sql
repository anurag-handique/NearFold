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
