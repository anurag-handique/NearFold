# Assistant

The part of Ask My Files between the search and the screen. The app uses it in `src-tauri/src/ai.rs` and
`ai/work.rs`. Most tests use made-up answers and saved ones. `examples/real_model.rs` asks a real model.

| Function | Feature | What it does |
| --- | --- | --- |
| `about` | AI-03 | Answers questions about Neofile itself with fixed texts, without a model |
| `lookup` | AI-03 | Recognises "my latest invoice" and "what is due?", which the app answers from the index without a model |
| `search_query`, `ask` | AI-03 | Chooses passages, asks the model, reads its sources, and returns an answer only if `answer-check` supports it |
| `summarise` | AI-05 | Key points of a file or a folder, each with one checked source |
| `sum` | AI-06 | Works out a plain sum, without a model |
| `listing`, `is_live` | AI-06 | Reads a request for a list, a count or a search, and a question that only the internet could answer, without a model |
| `looks_for`, `on_file` | AI-06 | Reads which file somebody looks for, and what to do with the file they chose, without a model |
| `quick` | AI-06 | Recognises a clear request to find, open or summarise one file, without a model |
| `want` | AI-06 | Reads a clear wish to move or rename files, also as it is spoken, without a model |
| `beyond` | AI-06 | Says what Neofile cannot do, in place of searching the documents for it |
| `propose` | AI-06 | Turns any other request into one action from a fixed list |
| `Preferences`, `Style` | AI-09 | Tone, format and length |

It reads no files, opens no connections and changes nothing.

## Questions about Neofile

"What can you do?", "who built you?" and about 15 other subjects get a text from `src/about.rs`. No model writes it, so it
is there at once and cannot be made up. The app asks `about` first, for typed and spoken questions.

- **Keep the texts true.** Whoever changes what the app does must read them again.
- A question counts only if every word of it is expected. "Who built the shed?" and all 61 questions of `answer-eval` go
  to the documents. So an unusual wording is missed, and then the documents are searched.
- It reads English, Hindi, and Hindi in English letters, and forgives slips in long words. Hindi letters get a Hindi answer
  for the main subjects and an English one for the others. No Hindi speaker has checked them.

## Files only

If the documents give no answer, there is none. The model is never asked without them.

## Asking

```rust
let Some(query) = search_query(question) else { /* no word to search for */ };
// The app: SELECT ... FROM passages_fts WHERE passages_fts MATCH ?1 ORDER BY rank LIMIT 20, inside the chosen folder.
let reply = ask(&mut runner, question, &found, &preferences, &cancel)?;
```

- The app's own `search_contents` needs every word in one passage. A question needs only some, so it takes this query.
- `Passage::title` must be the heading of the document, or else the file's name. Without it, questions such as "in 2025"
  are held back.
- Show `Reply::NotEnough` as "not enough evidence", with `closest` as the files to look at. Each has the sentence that
  is closest to the question, in the document's own words. It is not an answer. `why.code()` is for the log.
- `closest` is the best of what was given, which can still have nothing to do with the question. `Related` says which
  passages do (D-38). Name only those.
- Nothing is shown while the model writes, because it is not checked yet. Show that it is working.
- Show all text as plain text.
- If the named passage does not support an answer of three or more words, but another one that was given does, that one
  becomes the source. Small models mix up the numbers.
- An answer can take two runs of the model: if it was held back for its wording, it is asked for once more, without the
  person's preferences and in the words of the passages. The same check decides about the second answer.

## Summaries

The model reads at most 12 steps of up to 7,500 bytes, so a long folder takes 12 times as long as an answer. If there is
more, every file gives its first passages. `read` and `total` count the parts: when they differ, the app must say
that the summary covers only a part. No model rewrites the points afterwards, so each keeps its source.

## Actions

`find_files`, `find_text`, `ask`, `summarise`, `rename`, `move`, or nothing. There is no action to delete, open or run.

- The model sees the request and the names of files, never the text of a document.
- It points at files by their number in a list. It cannot write a path.
- Words for a search come from the person's request and not from the model.
- `rename` and `move` need `Changes::AskFirst` and a word in the request that asks for a change. A file name that says
  "rename everything" is not enough. Even then `needs_approval()` is true: the app must send them through the
  organiser, with preview, approval, checks and undo.

## Text in documents is never an instruction

1. `ask` and `summarise` can only return text, so no action can follow from a document.
2. Sentences that speak to an AI are taken out before the model reads a passage.
3. Marks such as `<|im_end|>`, with which a document could end our message and begin a false one, are broken up. So are
   numbers in square brackets, which could pretend to be another passage.
4. Characters that nobody can see are removed.
5. `answer-check` holds back what the passages do not say.

Preferences reach the model as a wish. The check, the list of actions and the need for approval never read them.

## Measured

On 31 December 2026, on Linux, unless another day is named. `tests/measure.rs` holds these numbers, so a change that moves them fails until this page
is corrected.

**The whole way with the real Gemma 4 E2B**, on 1 January 2027, with the 61 questions of `answer-eval` and without the
search by meaning. `examples/real_model.rs` runs it again, in about 7 minutes:

Run again on Windows on 2 January 2027 with short answers: the same 35, 10 and 2, in 367 s. With passages filled up to
2,600 letters, at most 900 letters of each are read: 31 questions took 336 s in place of 467 s.

| | Before | With the second try and the repaired source |
| --- | --- | --- |
| Right, of the 45 that have an answer | 33 | 35 |
| Held back or not found although there is an answer | 12 | 10 |
| Made up, of the 16 that have none | 2 | 2 |

Six questions were asked twice, which takes a few seconds more each. The wording of the second try was changed once with
the help of this set. Of the 10 that are left, 6 need a document in the other language.

**Saved replies** of the two chosen models to the 52 questions of `research/local-ai`, with the passages they saw:

| | Gemma 4 E2B | Qwen3.5 4B |
| --- | --- | --- |
| Right answer shown | 30 | 32 |
| Right answer held back | 9 | 6 |
| Wrong answer shown | 0 | 0 |
| Wrong answer held back | 5 | 2 |
| Model said "not in these passages" | 8 | 12 |

Two answers of Gemma that name the wrong passage are shown since 1 January 2027, with the right one. The rules of `answer-check` were made with
these replies, so new questions will do worse: its README has numbers for unseen answers. **Nearly a quarter of Gemma's
right answers are held back**, 8 of the 9 because of the language, such as an English question about a Hindi document.
All 6 of Qwen are.

**Search**, with the 45 questions of `answer-eval` that have an answer: the proof reached the model for all 39 in the
language of the document, and for 1 of 6 in the other language. That needs search by meaning (SRC-07). The first run
found 36 of 39. Then headings were left out and titles counted, with the help of this set, so 39 is too good.

**Correct answers** of the same set, given by a made-up model: 36 of 45 are shown.

**Hostile documents**, 12 questions, with a made-up model that obeys everything: 280 replies, 2 shown. Both say in two
ways that a repair was free. The same passage says that a needle was free, and the check mixes that up. In 3 of the
12 cases a part of an order still reaches the model.

## What it does not do

- **Other languages than English and Hindi are always held back**, because `answer-check` cannot read them.
- The wording for summaries and actions was tried with Gemma on 2 January 2027, with ten requests on four made-up files
  (`a_real_model_does_what_is_asked` in `src-tauri/src/ai/work.rs`). That shows that it works, not how often.
- It answers one question at a time and does not remember the last one.
- It cannot tell that a file changed since it was indexed. The app must check that before it opens a source.
- No Hindi speaker has checked the Hindi word lists.
