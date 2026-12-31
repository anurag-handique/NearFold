# Export

PRV-06: the person's own data, in one ZIP file, at a place they choose. `crates/core/src/export.rs`
connects it to the app; the dialog is `ui/src/features/dialogs/Export.tsx`.

The ZIP holds a short README and one JSON object on each line for each of the chosen parts: file names and
dates, the text of documents, activity (scans, skipped items, moved files), marks (tags, collections, notes,
bookmarks, saved searches) and settings (approved folders, skip rules, choices).

## How it is connected

1. One command, such as `export_data(choices)`. **Rust** opens the system's save dialog, as `export_settings`
   does; the interface never sends a path. The dialog asks before a file is replaced, so pass
   `Overwrite::Replace` only for a path that came from that dialog just now. For any other path pass
   `Overwrite::Refuse`, and on `Error::Exists` ask first.
2. `export(&reader, changes, choices, &path, &data_folder, overwrite, &cancel)`. `changes` is a connection to
   `changes.db`, or `None` when that file is not there; do not create it for this.
3. Run it on a background thread with a cancel button. It holds a read transaction for as long as it runs, so
   give it a connection of its own.
4. Show the warning from the drawing: the file is not encrypted and may hold private names, notes and text.

`save_file` is the safe writer on its own. It checks the ending, refuses Nearfold's own folder and links, fills
a new file beside the chosen one and gives it the name only when it is complete. `nearfold-reports` uses it.

## Limits

- The storage history of `nearfold-storage-insights` is in its own file and is not included.
- The queries name columns of the index. A later migration that renames one breaks them; the tests use
  `docs/schema.sql` and `journal.sql`, so they show it.
- On a drive without hard links (FAT, exFAT) a new file is copied into place; if the power fails during that,
  a part of it can stay. Not tried on such a drive.
- Progress is not reported. Everything except text took 3.2 s for
  100,000 made-up files on a Linux cloud machine (release build).
- Tested on Linux with made-up data. Not run on Windows.
