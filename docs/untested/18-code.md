# Code: tested in part

Features: DEV-01, DEV-02, DEV-03. Knowledge, Code. Use a folder with a few real projects.

- [x] Projects have the right names, languages and numbers of files. Nothing from `node_modules`, `target` or `dist` is listed.
- [ ] Search a function, a type and a constant. The line is right in an editor.
- [ ] Search words of a comment, in all code and in one project.
- [ ] A large project (over 5,000 code files): search stays quick, and the first scan is not noticeably longer.
- [ ] With a model, "Explain". The points are true, and it takes an acceptable time. No real model has done this yet.
- [ ] Switch off reading text inside documents. Nothing is found any more.

## What happened

1 January 2027, Ubuntu 24.04 in the cloud and the installed app on GitHub's Windows machine, with made-up files. Three
small projects were listed without `node_modules`. Functions and comments were found. "Explain" showed nothing at
first; that is fixed, and with Gemma 4 E2B it now gives true points for a small project in 13 seconds (Linux).
