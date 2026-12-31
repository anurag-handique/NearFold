-- Version 2: exact copies and types found by content. Only adds things, so nothing stored is lost.

-- 'copies' compares the files of every folder. root_id cannot be empty in version 1, so such a job
-- names the first folder there; the program ignores it.
ALTER TABLE scan_jobs ADD COLUMN kind TEXT NOT NULL DEFAULT 'scan' CHECK (kind IN ('scan','copies'));

-- NULL: not looked at yet. Empty: looked at, not recognised. Otherwise a usual extension, such as 'pdf'.
ALTER TABLE files ADD COLUMN content_type TEXT;

CREATE INDEX files_quick_hash ON files(size, quick_hash) WHERE quick_hash IS NOT NULL;
