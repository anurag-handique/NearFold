# RAR files: tested in part

Feature: ARC-04. Files, then "See what is inside". Compared on Linux with another program, on small made-up files. Use copies.

- [ ] A RAR made with a current WinRAR: names, sizes and dates are the same as WinRAR shows. Names in Hindi too.
- [ ] A RAR with a password on the files: they are listed with "Needs a password".
- [ ] A RAR with encrypted names: a clear message, and no list.
- [ ] One part of a RAR in several parts: listed, with the note that it is only one part.
- [ ] A RAR of several gigabytes with thousands of files opens in a few seconds.
- [x] There is no Extract button for a RAR.

## What happened

1 January 2027, Ubuntu 24.04 in the cloud and the installed app on GitHub's Windows machine, with made-up files. A
small RAR was listed without an Extract button.
