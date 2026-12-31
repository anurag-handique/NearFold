# Recent files (SRC-08)

Not connected to the app yet. It reads no file and no database: the app passes what the index holds and shows what
comes back. No new data is needed for "changed" and "added".

## What it shows

- `recent`: the latest thing that happened to each file in the past 30 days, grouped into today, yesterday, the past
  week and earlier. After a folder is copied, 5 of its files show and the rest are counted.
- `often`: files opened from Nearfold at least twice, the most opened first.

A file counts as **added** when the system says it was made after it was last written, as after a copy or a
download, and otherwise as **changed**. Dates before 1980 or in the future are not used. The system's "last read"
date is never used.

## Ignored and private

`Rules` takes the skip rules from `exclusions`, so a new rule applies at once, before the next scan. It also takes
**private** folders or files. The app has no such setting yet: see the choices below.

## For the connection

1. Run `CANDIDATES_SQL` with the oldest time to show, now, and a limit such as 5,000, and pass the rows as `File`.
   If one copy of more than that many files is the newest thing, older files drop out of the list. The query reads
   every file; its speed on a large index has not been measured.
2. Build `Rules` with `ignore` for each row of `exclusions` (`path`, `dir_name`, `extension`), with its `root_id`.
3. Leave out offline folders if `search.includeOffline` is off.
4. Commands return file IDs. Opening goes through the core's usual checks.

**"Opened" needs the app to record it**, which it does not do today: a new migration with the file, the time and a
count, written when `open_file` succeeds. Until then leave `opened_ns` empty and do not show `often`. Such a record
says what the person looked at, so it needs a line in the threat model, a switch, a "clear" button, and it must go
with "Delete index", with a removed folder and with a new skip rule or private folder.

## Choices for the owner

1. Should Nearfold remember which files are opened from it? (The design shows "Recently used files".)
2. Is a "private folders" list wanted, separate from skipped folders: found by search, but not in these lists?
3. Show changed and added files, or only opened ones as in the design?

## Limits

Times are grouped with today's difference from UTC, so around a change of daylight saving time a file written near
midnight can sit in the neighbouring day. Tested with made-up data on Linux only.
