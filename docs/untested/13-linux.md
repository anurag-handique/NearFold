# Linux: not tested yet

- [ ] A real desktop, other distributions, a normal AppImage start (with FUSE), and upgrades.
- [ ] A real network share that drops during a scan.
- [ ] In the AppImage, Settings, About, "Show licences" also names WebKitGTK and GTK, near the end.

## What happened

31 December 2026, Ubuntu 24.04 in a cloud container, on a virtual display and not a real desktop, so nothing above is
ticked. The DEB installed with apt, ran with only the loopback network, scanned made-up folders and was removed; the
index stayed in the home folder. No connection to another computer was attempted. The AppImage, in extract-and-run
mode, scanned a folder and read the words in a picture. Tried: a folder without permission, a folder renamed away
during a scan, 200,000 empty files, damaged documents and a damaged index. One fault was found and fixed: a folder
that could not be read showed "Up to date".
