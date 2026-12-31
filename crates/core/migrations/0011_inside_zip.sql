-- Version 11: text of the documents inside ZIP files.
ALTER TABLE passages ADD COLUMN inside TEXT;    -- the full name of the document inside the ZIP. NULL for any other file

-- Skip rules hold inside ZIP files too, so another rule means that they are read again after the next scan.
CREATE TRIGGER exclusions_ai AFTER INSERT ON exclusions BEGIN
    UPDATE documents SET reader = -1 WHERE file_id IN (SELECT id FROM files WHERE ext = 'zip');
END;
CREATE TRIGGER exclusions_ad AFTER DELETE ON exclusions BEGIN
    UPDATE documents SET reader = -1 WHERE file_id IN (SELECT id FROM files WHERE ext = 'zip');
END;
