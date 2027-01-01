# Watched folders and former places: not tested yet

Features: ADV-01, ADV-02. Use a folder with copies or made-up files.

- [ ] Settings, Folders and scans, Manage: switch on "Watch for changes". Add, change, rename and delete a file. A scan
      starts by itself within about a minute, and search shows the change.
- [ ] Close Nearfold, change files, and open it again. The next scan finds the changes.
- [ ] Pause and resume in the same settings page. Nothing is scanned by itself while it is paused.
- [ ] Watch a folder on a USB stick and eject the stick. Windows lets it go, Nearfold does not crash, and it watches again
      once the stick is back.
- [ ] Watch a folder on a network drive, and one with many thousands of files. The PC stays quick.
- [ ] Move a file to another watched folder, scan, then Files, Recent, "Where did my file go?". The old name finds the new
      place, and the wording says how sure it is. Delete a file: it says that it is no longer listed, not where it is.

## What happened

1 January 2027, Ubuntu 24.04 in the cloud and the installed app on GitHub's Windows machine, with made-up files. With
"Watch for changes" on, a new file was found and a deleted one left the list by itself within a minute. A renamed file
was found again under "Where did my file go?". USB sticks, network drives and very many files were not tried.
