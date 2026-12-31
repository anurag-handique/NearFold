# Watched folders (ADV-01) and "Where did my file go?" (ADV-02)

The app uses it through `crates/core/src/automatic.rs`. Nothing is watched until the person switches it on.

## Watching

`Watcher` says when a folder has to be scanned; the ordinary scan then finds out what changed. So a report that is
wrong, late or missing cannot put anything wrong into the index.

- **After a restart or a pause** a scan is due as soon as watching has started, so nothing is missed.
- **Timing:** a scan waits for two quiet seconds, at most 30, and then for a pause of 30 seconds or ten times the last
  scan. These are starting points, not measured.
- **A scan now and then:** every 6 hours for a watched folder, every 15 minutes for one the system does not watch.
- **Pause** lets go of every folder.

The usual package, `notify`, is not used: its CC0 licence is not on our list. Windows is asked directly
(`ReadDirectoryChangesW`), and Linux through `rustix` (inotify). Both packages were already in the app.

| Limit | What happens |
|---|---|
| Network drives, removable drives (Windows), FUSE (Linux) | Scanned every 15 minutes |
| External hard disks that Windows calls fixed | Watched, and Windows may refuse to eject them until watching is paused |
| More folders than Linux allows (`fs.inotify.max_user_watches`) | Scanned every 15 minutes |
| The watched folder's parent gets a new name | Noticed at the next scan |
| A file that a program keeps open while writing (Linux) | Noticed when the program closes it |

### For the connection

- `Ignore` must hold Nearfold's own data folder and the skip rules. Without the first, each scan could cause the next.
- Loop: `due`, start a scan for each, `finished` when it ends (also when it could not start), then
  `bell().wait(next())`. Call `Bell::ring` when a scan ends.
- Call `watch` again when a skip rule changes.

## Where did my file go?

Migration 0014 of the core has the table and four triggers that fill it. A row is written when a scan
notices that a file moved, got a new name or is no longer listed. `where_is` searches the old names.

| Answer | Meaning |
|---|---|
| `Moved` | The index followed the file inside its approved folder |
| `Maybe`: `SameFile` | Same number on the same drive, same size and date: moved to another approved folder |
| `Maybe`: `SameContents` | Same full hash. Can be a copy that was always there. Only known after copies were looked for |
| `Maybe`: `SameNameSizeAndDate` | Likely moved to another drive. Not proof |
| `NotListed` | Say only that. It may be deleted, skipped or outside the approved folders |

It cannot bring a deleted file back, knows nothing from before the migration, and does not find files with similar
contents. A file on a drive that is not connected stays in the ordinary search.

**Privacy:** the trail keeps names of files that no longer exist. "Delete index" removes them, and so does removing the
folder. The app has to call `tidy` after scans (suggested: 180 days, 50,000 rows) and `forget` when a skip rule is
added, and the threat model has to say it.

## What was tested

On Linux: every test, with real folders and real scans by the core. A Windows build ran under Wine, not on Windows: all
tests passed there except four in `tests/system.rs`. Wine seems not to report changes in folders that were there before
watching began, or that the watched folder was deleted. Those four need a real Windows. Not tried: real drives being
unplugged or ejected, network drives, and what the triggers cost during a very large scan.
