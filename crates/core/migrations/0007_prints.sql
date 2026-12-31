-- Version 7: how the wording of a document looks in short, to find documents like it. Only adds things.
-- It is made from the text and goes with it. Documents read before this get theirs in the next job that
-- reads text, without being opened again.
CREATE TABLE document_prints (
    file_id    INTEGER PRIMARY KEY REFERENCES documents(file_id) ON DELETE CASCADE,
    words      INTEGER NOT NULL,
    text_hash  BLOB    NOT NULL,            -- BLAKE3 of the words; equal means the same words in order
    sketch     BLOB    NOT NULL             -- the 128 smallest hashes of three words in a row, sorted
);
