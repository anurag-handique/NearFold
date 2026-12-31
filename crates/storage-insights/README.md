# Storage insights

The logic behind the space map (STO-05), the storage history (STO-06) and the cleanup suggestions (STO-07).
`crates/core/src/insights.rs` connects it to the app; the screens are in `ui/src/features/storage`.

It reads the index through a connection that the app opens (read-only is enough). It opens no file of the person
and has no function that moves or deletes one.

| Part | Use | What it gives |
| --- | --- | --- |
| `map::space_map` | STO-05 | One level of the index, largest first, each with a box and the bytes unchanged for a year (the heat) |
| `treemap::layout` | STO-05 | Squarified boxes for any list of sizes |
| `history::History` | STO-06 | Measurements after completed scans, by month, and the change between two |
| `cleanup::suggestions`, `preview` | STO-07 | Downloads, extra copies, archive candidates, files without a second copy |

## How it is connected

1. Commands take numbers, never paths. The boxes carry a `Target` with the number of a folder or file:
   `space_map(&reader, Level::Types, width, height, 30, now_ns)`, then `Level::Type` or `Level::Folder` to open
   a box. `Target::Rest` cannot be opened.
2. History: open `History::open(data_folder.join("history.db"))` once. Call `record(&reader)` when a scan has
   finished and after a folder was removed. Call `clear()` from "Delete index". This file is not part of the
   index, so a rebuild keeps it. It holds paths of approved folders: mention it in the Privacy screen and in
   THREAT-MODEL.md.
3. `change_since` and `measurements` take the folder's path. The app reads the paths from the history itself.
4. Suggestions open a preview. Any action goes through the organiser, with its own plan, approval and undo.

## For the screen

- Show `items` as the table too, in the same order; arrow keys can follow that order. Colour must not be the
  only sign of heat.
- A month with `folders_measured < folders_known` leaves a folder out. Mark it; do not draw it as a fall.
- Show `Kind::Backup` with its reason: Nearfold cannot see backups outside the approved folders.

## Limits

- Sizes are the sizes files have, not the space on the disk.
- "Not changed" goes by dates. It does not mean unused; the app does not know when a file was last opened.
- The drawing shows "not opened from Nearfold" for Downloads. That is not recorded, so this uses the dates.
- "Downloads" is found by that folder name only.
- Extra copies and backups are only as new as the last check for copies.
- Each call reads the whole part of the index it needs. With 100,000 made-up files on a
  Linux cloud machine the map took about 0.1 s and the suggestions 0.3 s (release build).
- The kinds of file repeat the lists in `ui/src/shared/file-types.tsx`; change them together.
- Tested on Linux with a made-up index built from `docs/schema.sql`. Not run on Windows.
