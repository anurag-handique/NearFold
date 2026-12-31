# Suggestions for names, tags and folders (AI-07, ORG-05)

Makes the question for the AI model, and turns its answer into a proposal. It opens no file, moves nothing and
has no network code. It is not connected to the app yet, and has been tested with made-up answers only.

```rust
// AI-07: one file
let question = file_question(&file)?;
let answer = runner.ask(&question, &cancel, |_| {})?; // crates/model-runner
let suggestion = read_file_answer(&file, &answer)?;   // category, tags, name, confidence
let reason = suggestion.reason(file.text);            // The text contains “INVOICE” and “12 August 2025”.

// ORG-05: the loose files of one folder
let question = folder_question("Organise my Downloads folder by type and year", &files)?;
let answer = runner.ask(&question, &cancel, |_| {})?;
let mut proposal = read_folder_answer(request, &files, &existing_folders, &answer)?;
proposal.rename(0, "Bills")?;                         // the person edits it
```

## Rules for one file

The model gives a category, a title, a date and tags. It sees the name and the first 6 KB of the text.

- **The name is built here** from the words of the title and the date. The ending never changes.
- **A date** is used only if it stands in the text. 03/04/2026 can prove the year, but not the month.
- **A number** in the title that is not in the text, or a title with mostly other words, gives no name.
- **Tags** need all their words in the text.
- Only documents, tables, slides, pictures, audio, video and archives get a new name. Programs, code, shortcuts
  and unknown types keep theirs, as in the organiser.

| Confidence | When |
| --- | --- |
| High | The text has a known sign of the category, no more signs of another one, every word of the title, and the date |
| Medium | Only the sign of the category, or only every word of a title with two or more words |
| Low | Less than that, or the text tries to give orders to an AI. Leave it unselected |

**Confidence says how much was found in the text. It is not a measured chance of being right.**

## Rules for folders

The model gives up to 12 folders with the groups of files that go in, and whether to sort by year or month. It is
told only the request and how many files each group has, so no file name or document text can influence it.

- The closest rule wins: a word of the request in the name or tags, then the category, then the type of file.
- A suggestion with low confidence is not used.
- The date in the document comes before the date of the last change, and the result says which one it was.
- Files that are in use, only in the cloud, of a type that should stay, or without a clear place are listed as left alone.
- One folder name that could be a path, or that Windows does not allow, refuses the whole answer.

## What the app must still do

- Ask only if `assistant.suggestChanges` is not "Never".
- **Send every rename and move through the organiser's planner, preview and approval.** This crate does not look at
  the disk: names that are taken, links and files that changed are the planner's work. The planner on
  `stage-2-photos` sorts by type or month only, so it needs a way in for these proposals.
- Show the reason, and leave suggestions with low confidence unselected.

## Not known yet

- No real model has answered these questions, so nothing is known about how good the suggestions are.
- llama.cpp has not been given these two JSON schemas yet.
- No Hindi speaker has checked the Hindi words in `src/kinds.rs`. Categories have signs in English and Hindi only.
- The list of sentences that count as orders to an AI is short and in English. It can miss some.
- A sign is only a word: a text about contracts has the sign of a contract. A document with several dates can get
  the wrong one of them.
- "Installers", as in the design, is not offered, because programs keep their place.
