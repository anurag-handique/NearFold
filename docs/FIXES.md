# Fixes

Faults that testing found, and what was done. The newest round is first. What was tried is written in
[untested](untested/README.md), in the file of each part.

## 1 January 2027: every feature used in the running app

Found by using the whole app on Linux and the installed app on GitHub's Windows machine, with made-up files and with the
real models.

| Where | What was wrong | Now |
|---|---|---|
| Knowledge, Code, "Explain" (DEV-03) | It showed nothing for real projects. Each sentence about the code was compared with the code as if that were a letter, so all were left out. | A sentence is shown when every name and number in it is in the code, and at least half of its other words. Invented names and numbers are still left out. |
| Organise, Rules, "in your own words" (ADV-04) | "The model did not make a rule" for plain requests, because the model wrote `"pdf"` where a list has to be, or chose a folder that was not approved. | The model can only answer in the right form and with approved folders. |
| The same | "By year" became a folder with the name "year". | It becomes the year of the file, and is shown before the rule is saved. |
| Ask, "Do something" (AI-06) | "Rename Budget 2027.xlsx to House budget 2027" was refused, because the new name had no ".xlsx", and because a file called "renamed …" was taken for the one meant. | The type is added, the words of the order are no longer looked for in names, and the plan shows the new name. |
| The same, and Voice | A spoken question such as "What is the monthly rent in the lease agreement?" opened a list of places and not an answer. | It is answered, with its sources. |
| Names and dates, Knowledge | Amounts were written as found, such as "$1240.5". | "$1,240.50", and "₹1,24,000.00" for rupees. |
| Files, "Names and dates" | The window had no Close button, only Esc. | It has one. |
| Knowledge, Code, settings files of a project | The same. | It has one. |
| Storage, Versions | "Not a version" was cut off at the usual window size. | The whole button is shown. |

Files of the interface that changed: `ui/src/app/app.css`, `ui/src/features/knowledge/Facts.tsx`,
`ui/src/features/knowledge/Code.tsx` and `ui/src/features/storage/Versions.tsx`.
