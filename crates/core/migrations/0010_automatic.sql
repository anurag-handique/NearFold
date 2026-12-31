-- Version 10: scans that start at set times, files that were opened from Nearfold, and private folders.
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
