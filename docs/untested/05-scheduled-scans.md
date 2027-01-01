# Scheduled scans: tested in part

Features: IDX-13.

- [x] A scan starts by itself at the set time while Nearfold is open, and can be paused.
- [ ] "Only when I am away for" waits, and the scan stops when the person returns. This works on Windows only.
- [ ] Real sleep and waking, a change of the clock, and running on battery.

## What happened

1 January 2027, Ubuntu 24.04 in the cloud and the installed app on GitHub's Windows machine, with made-up files. A
scan set for one minute later started by itself after about two minutes and found a new file. Pause and resume worked.
Waiting for the person to leave, sleep and battery cannot be tried there.
