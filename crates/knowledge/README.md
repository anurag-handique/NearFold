# Links between documents (KNW-04 to KNW-07, ADV-03)

`read` takes the text of one document and returns its facts: people, organisations, topics and dates, each with
its place in the text. Everything else works on the facts of many documents. It uses fixed rules and word lists.
There is no AI model, no file access and no network code. The only dependency is `nearfold-fields`.

Try it on text files: `cargo run -p nearfold-knowledge --example knowledge -- one.txt two.txt`

| Part | Feature | Gives |
|---|---|---|
| `Library::entities`, `related` | KNW-04 | Names with their files, and files with something in common, with the place in both |
| `Library::graph` | KNW-05 | Nodes and connections around one file, name, date or group. Each connection has a source |
| `timeline` | KNW-06 | Dates in order. Unclear dates and dates without a year are listed apart |
| `deadlines`, `due` | KNW-07 | Dates on which something is due, ends or renews, and which reminders to show today |
| `look`, `check` | ADV-03 | A list made by the person, compared with a set of documents |

## What the results mean

- **People** are only found after a title ("Mr.", "श्री") or a label with a colon ("Tenant:"). Other names are not
  found. After a label they are never sure.
- **Organisations** come from `nearfold-fields`, with its limits. Only the spelling is evened out: "Pvt. Ltd." is
  "Private Limited", but "Harbour Print" without a legal form is another organisation until the person joins them.
- **Two people with one name are one entry.** The person can take a file out of it with `NotInFile`.
- **Topics** are pairs of words that a document repeats and that are in two files or more, but not in more than a
  quarter of them. A rough guess, never sure.
- **The meaning of a date** ("due", "ends", "signed" and so on) is a guess from the words in the same line. Always
  show the line. Dates of birth are recognised, and left out of the timeline and the graph unless all are asked for.
- **Unclear dates**, such as 03/04/2026, are never settled here. The person picks one with a `DateCorrection`.
- **Corrections of dates** belong to the line they were made for. When that line changes, the correction is dropped
  and a reminder says that its source was not found.
- **Reminders** do not exist until the person makes one. This crate shows nothing by itself.
- **Checks** are help, not legal or financial advice, and the app must say so. A file whose name or start has the
  words counts as found; a document that only names another one is listed as "mentioned". Two copies of one file
  count as two, so give each only once.

## What is missed

- Deadlines without a date, such as "within 30 days", and a date in another line or table cell than its label.
- A name or date that is cut in two by the end of a passage.
- "not", as in "is not due on 5 March".
- Capital letters are needed for names in English. Names in Hindi can be read too long.

## For connecting it

- Store `Facts` for each file when its text is read, and build a `Library` when a screen needs it. For 50,000
  short made-up documents that took about 0.1 seconds on the cloud computer, in a release build.
- Facts hold names from the documents, so they belong in the index and are deleted with it. `Debug` leaves
  document text out, and so must the log.
- `FoundDate::key` and `Facts` change when the rules change. Read the documents again after an update of this crate.

Not checked: real documents, the Hindi word lists by a Hindi speaker, and an ordinary Windows PC.
