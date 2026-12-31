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
