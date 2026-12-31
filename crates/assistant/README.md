# Assistant

The part of Ask My Files between the search and the screen. The app uses it in `src-tauri/src/ai.rs` and
`ai/work.rs`. Only the answers have run with a real model: the other tests use made-up answers and saved ones.

| Function | Feature | What it does |
| --- | --- | --- |
| `search_query`, `ask` | AI-03 | Chooses passages, asks the model, reads its sources, and returns an answer only if `answer-check` supports it |
| `summarise` | AI-05 | Key points of a file or a folder, each with one checked source |
| `propose` | AI-06 | Turns a request into one action from a fixed list |
| `Preferences`, `Style` | AI-09 | Tone, format and length |

It reads no files, opens no connections and changes nothing.

## Asking

```rust
let Some(query) = search_query(question) else { /* no word to search for */ };
// The app: SELECT ... FROM passages_fts WHERE passages_fts MATCH ?1 ORDER BY rank LIMIT 20, inside the chosen folder.
let reply = ask(&mut runner, question, &found, &preferences, &cancel)?;
```

- The app's own `search_contents` needs every word in one passage. A question needs only some, so it takes this query.
- `Passage::title` must be the heading of the document, or else the file's name. Without it, questions such as "in 2025"
  are held back.
- Show `Reply::NotEnough` as "not enough evidence", with `closest` as the files to look at. `why.code()` is for the log.
- Nothing is shown while the model writes, because it is not checked yet. Show that it is working.
- Show all text as plain text.
- An answer can take two runs of the model: if it was held back and the person's preferences may be the cause, it
  is asked once more without them.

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

On 31 December 2026, on Linux. `tests/measure.rs` holds these numbers, so a change that moves them fails until this page
is corrected.

**Saved replies** of the two chosen models to the 52 questions of `research/local-ai`, with the passages they saw:

| | Gemma 4 E2B | Qwen3.5 4B |
| --- | --- | --- |
| Right answer shown | 28 | 32 |
| Right answer held back | 11 | 6 |
| Wrong answer shown | 0 | 0 |
| Wrong answer held back | 5 | 2 |
| Model said "not in these passages" | 8 | 12 |

"Right" includes two answers of Gemma that name other sources than expected; both are held back. The rules of `answer-check` were made with
these replies, so new questions will do worse: its README has numbers for unseen answers. **More than a quarter of Gemma's
right answers are held back**, 8 of the 11 because of the language, such as an English question about a Hindi document.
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
- The wording for summaries and actions has never been tried with a real model. The one for answers is the
  measured one, and a test compares the two.
- It answers one question at a time and does not remember the last one.
- It cannot tell that a file changed since it was indexed. The app must check that before it opens a source.
- No Hindi speaker has checked the Hindi word lists.
