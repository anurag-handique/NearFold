# ZIP files: tested in part

Features: ARC-02, ARC-03.

- [x] Search finds words in documents inside a real ZIP file. PDFs too, since 1 January 2027: a word that
  is only in a PDF inside a ZIP, and the page it is on. ZIP files are read again once after this update.
- [ ] A scanned PDF inside a ZIP is not read, and nothing goes wrong. The same for a PDF with a password.
- [ ] A skip rule also holds inside ZIP files after the next scan.
- [x] Extracting shows a plan first, then fills a new folder. No existing file is replaced or changed.
- [ ] A ZIP with a password, a damaged one, a very large one, and one with names Windows does not allow.
- [ ] A file extracted from a downloaded ZIP still gets the Windows warning when opened.
- [x] Extracting twice to the same place replaces nothing.

How to try: search for a word that is only in a document inside a ZIP file. On a ZIP file, choose **See what is
inside**, pick some items, then **Extract**, and read the plan first.

## What happened

1 January 2027, Ubuntu 24.04 in the cloud and the installed app on GitHub's Windows machine, with made-up files. Words
were found in a Word file and in a PDF inside a ZIP. Extracting made the six files of the plan, a file that tried to
leave the folder stayed out, and a second time made a new folder.
