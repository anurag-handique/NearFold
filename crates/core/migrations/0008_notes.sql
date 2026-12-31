-- Version 8: bookmarks and notes. Only adds things. They follow a file as its tags do.
ALTER TABLE marked_files ADD COLUMN bookmarked_ns INTEGER;  -- since when, NULL without a bookmark
ALTER TABLE marked_files ADD COLUMN note TEXT;              -- what the person wrote, never empty
ALTER TABLE marked_files ADD COLUMN noted_ns INTEGER;       -- when the note was last changed
