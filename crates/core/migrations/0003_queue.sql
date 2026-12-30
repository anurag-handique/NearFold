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
