-- DUP-04: what the person said about two files being versions of one document.

CREATE TABLE version_decisions (
    one_id    INTEGER NOT NULL REFERENCES marked_files(id) ON DELETE CASCADE,
    other_id  INTEGER NOT NULL REFERENCES marked_files(id) ON DELETE CASCADE,
    together  INTEGER NOT NULL,          -- 0: never in one group
    PRIMARY KEY (one_id, other_id)
) WITHOUT ROWID;
CREATE INDEX version_decisions_other ON version_decisions(other_id);
