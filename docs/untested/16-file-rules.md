# File rules: tested in part

Features: ORG-06. Organise, Rules. Use a folder with copies or made-up files.

- [x] Make a rule that moves PDF files to `Sorted/{year}`. "Preview matches" lists the right files. Saved, it is off.
- [x] Turn it on, add a new PDF, scan, and choose "Show suggestions". Nothing has moved before you approve it.
- [ ] Approve, then undo from Activity. The file is back and is not suggested again.
- [x] Make a rule for a new name and one that only tells you about a file. "Clear these suggestions" empties the list.
- [x] Two rules that send a file back and forth show a warning.
- [ ] A rule with "Text has one of" on documents, among them one that Nearfold has not read. That one is counted, not guessed.

## What happened

1 January 2027, Ubuntu 24.04 in the cloud and the installed app on GitHub's Windows machine, with made-up files. All
of this worked, and nothing moved before it was approved. Undoing the move brought the file back. That it is not
suggested again was not checked.
