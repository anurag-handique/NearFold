# Reports

The parts of KNW-08 that need no AI model: a report on a tag, a collection or chosen files, saved as Markdown
or Word. `crates/core/src/export.rs` connects it to the app for tags and
collections; the dialog is `ui/src/features/dialogs/Export.tsx`.

A report can hold the file list, the person's notes on those files, and a summary. This crate writes no summary:
whoever has one hands in its points, each with the numbers of the passages it rests on. The report then quotes
and names each source. A point without a source, or with a source that is gone, stops the report.

## How it is connected

1. A command such as `export_report(groupId, includeFiles, includeNotes, format)`. Rust opens the system's save
   dialog; the interface never sends a path.
2. `from_group(&reader, group, &include, now_ns)` or `from_files(...)`, then
   `save(&report, format, &path, &data_folder, overwrite)`. Overwrite works as for `nearfold-export`.
3. When AI-05 is connected, turn each key point of `nearfold-assistant` into a `Point` with the passage numbers
   it came from, and leave `points` empty until then. The dialog must not offer "Summary with sources" before
   there is one.

## Limits

- **No PDF.** The drawing offers it. A PDF needs embedded fonts and text shaping for scripts such as Hindi,
  which would mean new packages; that is not built. The dialog should offer Word and Markdown only.
- There are no notes on a collection itself, because the index has none; the notes are those on its files.
- A quote is at most 300 signs from the start of the passage, not the exact sentence behind a point.
- A file of a tag that is not found is counted as left out, not named.
- The words in a report are English.
- A sample Word file was read with python-docx and opened in LibreOffice on Linux. It was not opened in
  Microsoft Word. Not run on Windows.
