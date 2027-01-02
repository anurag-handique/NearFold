# Plan: fast, and about your files only

Written 2 January 2027 at Darsana's request. Times marked "target" are goals to be measured, not results.

**Built since:** step 1, most of steps 2 and 3 (D-33, D-34). **Not built:** totals without a model, a streaming speech
model. **Changed:** the second try of a held-back answer stays, because it gives more right answers. The closest lines
are shown while the model writes instead. What comes next is in [AI-PIPELINE-PLAN.md](AI-PIPELINE-PLAN.md).

## What is asked

Neofile's AI should answer about the person's files and do the few jobs Neofile does, and nothing else. Typing,
talking, transcribing and reading aloud should all be as fast as this PC allows, with nothing sent off it.

## Where we are

- Models: Gemma 4 E2B (the fast one) and Qwen3.5 4B (the careful one), run by llama.cpp on the processor.
- Measured on an i7-9850H laptop: about 8 s an answer with Gemma, about 31 s with Qwen (DECISIONS.md, D-08).
- A first question also has to load the model. A held-back answer can be tried again, which doubles or triples the wait.
- An answer is shown only after it was checked against the documents, so it cannot appear while it is written.

## About fine-tuning

Fine-tuning changes **what** a model says, not how fast. Speed comes from the model's size, how much text it reads
and writes, and the hardware. It also needs thousands of checked examples and a strong graphics card (this PC has
none that can be used), and every new model version needs it again.

So: get the behaviour with rules and short instructions first, and measure. Fine-tune Gemma later only if a
measured fault remains that rules cannot fix. It would be trained elsewhere on made-up documents only, never on
a person's files.

## Step 1. Files only

| The person asks | What happens |
|---|---|
| To find, open or list files | Answered from the index. No model |
| A date, amount or name in documents | Answered from passages, with the source |
| To summarise a file or folder | The model, as now |
| To rename or move | A plan to approve, as now |
| What Neofile can do | A fixed answer, as now |
| Anything else | One fixed line: "I can help with your files only." No model |

- Remove the general-knowledge answers (added recently, so this needs your yes).
- Show ready questions only for the jobs above.
- Keep answers short: one or two sentences and the source. No greetings, no advice, no repeating the question.

## Step 2. Fast answers

| Change | Why | Target |
|---|---|---|
| Common lookups without the model: latest invoice, next payment, expiry dates, totals | The index and the dates and amounts already found can answer | under 1 s |
| Load the model when Ask is opened, keep it while the app is used | Removes the first wait | no load wait |
| Reuse the fixed part of the instructions between questions | It is read again every time now | measure |
| Send fewer, shorter passages; shorter answer limit | Less to read and write | about 5 s with Gemma |
| No second try when the first answer is held back; show the passages instead | Avoids two or three times the wait | never over one try |

Gemma stays the default. Qwen is the "careful" choice and is said to be slow. A smaller model (about 1B) is tried
only if the targets are missed, and kept only if it passes the test set as well as Gemma.

## Step 3. Fast voice

- **Hearing:** start loading the speech model when the key goes down (done), transcribe while the person speaks
  (done), and stop by itself after about one second of silence instead of waiting for a press.
- **Words as you speak:** try a streaming speech model. Whisper works on whole pieces, so words come in steps.
- **Neofile's words:** teach the text step file words such as the person's folder names, "PDF" and "invoice",
  by correcting what was heard against the index. No training.
- **Speaking:** reading already starts with the first sentence. Read short answers only, never the sources.
- Each new speech model is a download that needs your yes, with its size and licence.

## How we know it works

- Extend the test set in `crates/answer-eval`: questions about files, and questions that must be refused.
- Time every step on this PC: load, search, model, check, transcribe, first sound.
- Keep a change only if it is faster **and** no less correct.

## Order of work

1. Measure today's times for each step.
2. Files only.
3. Lookups without the model.
4. Model speed.
5. Voice speed.
6. Decide about fine-tuning, from the measured faults.

## What cannot be promised

Cloud assistants answer faster because they run on large graphics cards. On this processor a model answer may stay
above 5 s. Lookups and search can feel instant.
