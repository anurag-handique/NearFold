# Plan: from a folder to a fast, right answer

Written on 2 January 2027 at Darsana's request. It follows a file from the first scan to the answer that is shown or
read aloud. **Built** is in the app now. **Next** is not built. A target is a goal to be measured, not a result.

The idea behind all of it: do the slow work once, before anybody asks, and give the model as little as possible to
read and write. That is what makes a small model such as Gemma 4 E2B both fast and right.

## Where the time goes

Measured with Gemma on the i7-9850H test laptop, without a graphics card:

| Part of an answer | Speed | In a usual answer |
|---|---|---|
| Search in the index | | well under 0.1 s |
| Reading the instructions and passages | about 150 tokens a second | 2 to 4 s |
| Writing the answer | about 10 tokens a second | 4 to 6 s |
| Checking the answer against the documents | | not noticeable |

So three things help: no model where rules are enough, fewer words to read, fewer words to write.

One real index, counted without looking at names or text: 1,538 files, 991 documents and 12,130 passages. A passage
has about 2,600 letters on average. 2,535 are shorter than 60 letters, and about a third repeat the text of another.
Nothing is prepared for search by meaning. Steps 3 to 5 come from these numbers. After steps 3 and 4 it has 37,549
pieces, 216 of them shorter than 60 letters.

## Step 1. Scan the folders

- **Built:** names, sizes and dates only, without opening a file. Later scans look only at what changed. Links are not
  followed and cloud-only files are not read.
- **Next:** nothing. This is fast enough.

## Step 2. Read each document

- **Built:** PDF, Word, Excel, PowerPoint, text, code, scanned pages and photos, in a separate locked-down process.
  Each passage keeps its page, sheet, slide or line. Newest files are read first.
- **Next:** read files that the person opens or asks about before the others.
- **Why:** an answer can only come from text that was read.

## Step 3. Clean the text

- **Built:** control and hidden characters are taken out, and sentences that give orders to an AI are left out of what
  the model reads. Since 2 January 2027 also (`crates/pieces`):
  1. Words that were split at the end of a line are joined, when the document has the whole word or both halves are none.
  2. Joined letters, wide letters and odd spaces are written in one way, so that equal words are equal.
  3. Headers and footers on most pages are kept once, and page numbers are left out.
  4. A text that is there several times takes one place of those that go to the model.
  5. Clear text goes before scanned text when both say the same.
- **Why:** each repeated line takes a place from a passage that could hold the answer, and costs reading time.
- **Rule:** the original text is kept, so a source still opens at its place and the preview shows everything.

## Step 4. Cut it into good pieces

- **Built:** pieces of at most 900 bytes that end at a sentence, and repeat the last sentence when a paragraph goes on.
  Each keeps its heading. Table rows keep the names of their columns ("Rent: 1,200" and not "1,200").
- **Why:** a piece that makes sense alone is found more easily and needs fewer words around it.
- **Result:** see D-36 in `DECISIONS.md`. The answers were about as good as before, not better. What it gives now is
  search, and it is what steps 5 and 7 build on.

## Step 5. Prepare the answers in advance

This is the largest gain. It runs in the background, while the PC is not busy, and stops when the person works.

| What is prepared | Status | What it answers without a model |
|---|---|---|
| Dates, amounts and organisations, each with its line | Built | "What is due this week?" |
| The kind of a document, from its name | Built | "My latest invoice" |
| The kind of a document, from its text | Next | The same, when the file is called `scan0012.pdf` |
| Labelled values: total, due date, number, expiry, sender | Next | "How much is the electricity bill?" |
| Numbers for search by meaning | Built, off until the person adds its model | Questions in other words than the document |
| A summary of two lines for each document | Next, optional | "What is this file about?" |

Values come from fixed rules first. Gemma may fill in what rules leave open, but a value is kept only if it stands in
the document word for word.

## Step 6. Understand the question

- **Built:** spoken marks and numbers are written properly, spelling and sound are compared, and clear requests go to
  the right place without a model.
- **Next:** the same rules for Hindi; words that mean the same ("bill" and "invoice", "rent" and "lease"); and dates in
  words ("last month") as a filter on the search.
- **Why:** the most common reason for no answer is that the question uses other words than the document.

## Step 7. Find the right passages

- **Built:** search by words and by meaning, taken in turn, so that neither pushes the other out. Words that no document
  has are replaced by what was probably meant. At most five passages go to the model.
- **Next:**
  1. Join the two lists by their places in both, so that a passage found both ways comes first.
  2. Count the name of the file and its folder, and prefer newer files when the question says "latest".
  3. At most two passages from one document, unless the question names that document.
  4. Try a small model that puts the best twenty in order. Keep it only if it takes under half a second here.
  5. Find a document whose words lie in different places. Words in neighbouring lines and rows are found since step 4,
     but "invoice" on page 1 and "Acme" on page 2 are still missed together.
  6. Show "3 more places mention this" under an answer, so that nothing found is hidden.
- **Why:** Gemma answers from what it gets. When the right passage is missing, no model can be right.

## Step 8. Write the answer

- **Built:** the model is opened when Ask opens and stays open, its instructions are kept between questions, answers are
  short, and the closest lines are shown while it writes.
- **Next:**
  1. Stop writing as soon as the answer is complete.
  2. Let it name the number of a sentence and not write it out.
  3. Try writing ahead with a smaller helper model. It changes the speed and not the words.
  4. Use a graphics card where there is one.
- **Passage length, built:** the model gets at most 900 letters of each passage and 3,200 in all, before 2,400 and
  7,500. With 31 questions over pages of 2,600 letters, that took 336 s in place of 467 s, and 10 answers were right in
  place of 9. English filler was put around Hindi documents by mistake, so right Hindi answers were held back in both
  runs. With Hindi filler, 7 of the 11 Hindi questions that have an answer were right and none was wrong, at 8 s each.

## Step 9. Check it

- **Built:** every value and name must stand in the passage that is named. Otherwise the answer is held back, tried once
  more, and then the closest lines are shown. The second try stays, because it gives more right answers.
- **Next:** accept more right answers that are held back today, above all a question in one language about a document in
  another. 10 of 45 questions that have an answer get none today, and 6 of those 10 are of this kind.

## Step 10. Voice

- **Built:** words are written while the person speaks, it ends by itself after 1.2 s of silence, the voice is opened
  early, and reading starts with the first sentence.
- **Next:** try a model that writes word by word; prefer names that are in the index when two words sound alike; and
  learn from corrections, kept on this PC only.

## Fine-tuning Gemma

Last, and only if the steps above leave a fault that can be measured. It changes what the model says and not how fast.
It needs thousands of checked examples, made-up documents only, and a rented graphics card. The most useful targets
would be short answers and refusing what the documents do not say.

## Targets

| | Now | Target |
|---|---|---|
| Find a file by a spoken or misspelt name | at most 6 ms for 1,330 names | under 50 ms for 100,000 |
| Common lookups (latest, due, total) | no model for latest and due | under 0.5 s for all three |
| Answer from Gemma on this laptop | 6 s over short texts, 11 s over full pages | about 5 s |
| Right answers, of the 45 that have one | 35 | 40 |
| Made-up answers, of the 16 that have none | 2 | 0 |
| Words after speaking ends | 0.3 to 0.4 s, 2 s the first time | under 0.5 s every time |

## Order of work

1. **Done:** cleaning (step 3) and better pieces (step 4).
2. Labelled values and the kind of a document (step 5). Most everyday questions then need no model.
3. Joining the two searches and words that mean the same (steps 6 and 7).
4. Hold back fewer right answers (step 9).
5. Write less, then a helper model (step 8).
6. Word-by-word transcription (step 10).
7. Decide about fine-tuning.

After each one the 61 questions of `crates/answer-eval` are asked again. A change stays only if it is faster or more
right, and not worse in the other. The set is small and some rules were made with its help, so it needs new questions
before step 2 as well.

## What cannot be promised

No system like this is right every time, and a small model on a processor will not answer as fast as a cloud service.
What can be promised is that an answer shows its source, and that lookups and search feel instant.
