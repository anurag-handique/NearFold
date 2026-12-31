# Export

PRV-06: the person's own data, in one ZIP file, at a place they choose. It is not connected to the app.

The ZIP holds a short README and one JSON object on each line for each of the chosen parts: file names and
dates, the text of documents, activity (scans, skipped items, moved files), marks (tags, collections, notes,
bookmarks, saved searches) and settings (approved folders, skip rules, choices).

## Connecting it

1. Add `nearfold-export = { path = "../crates/export" }` to `src-tauri/Cargo.toml`.
2. One command, such as `export_data(choices)`. **Rust** opens the system's save dialog, as `export_settings`
   does; the interface never sends a path. The dialog asks before a file is replaced, so pass
   `Overwrite::Replace` only for a path that came from that dialog just now. For any other path pass
   `Overwrite::Refuse`, and on `Error::Exists` ask first.
3. `export(&reader, changes, choices, &path, &data_folder, overwrite, &cancel)`. `changes` is a connection to
   `changes.db`, or `None` when that file is not there; do not create it for this.
4. Run it on a background thread with a cancel button. It holds a read transaction for as long as it runs, so
   give it a connection of its own.
5. Show the warning from the drawing: the file is not encrypted and may hold private names, notes and text.

`save_file` is the safe writer on its own. It checks the ending, refuses Nearfold's own folder and links, fills
a new file beside the chosen one and gives it the name only when it is complete. `nearfold-reports` uses it.

## Limits

- The storage history of `nearfold-storage-insights` is in its own file and is not included.
- The queries name columns of the index. A later migration that renames one breaks them; the tests use
  `docs/schema.sql` and `journal.sql`, so they show it.
- On a drive without hard links (FAT, exFAT) a new file is copied into place; if the power fails during that,
  a part of it can stay. Not tried on such a drive.
- Progress is not reported. The time for a large index was not measured.
- Tested on Linux with made-up data. Not run on Windows.
