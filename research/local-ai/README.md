# Local AI: evidence for D-05 and D-08

Measured on 30 December 2026. On 31 December, D-05 (vector search) and D-08 (model runtime and
format) were chosen as recommended here, on Darsana's go-ahead: [DECISION-LINES.md](DECISION-LINES.md)
has the lines for `docs/DECISIONS.md`. The first answer models were chosen the same day,
after a test on a [real Windows PC](#on-a-real-windows-pc).

## Recommendations

| Decision | Recommendation | Main reason | Main doubt |
|---|---|---|---|
| D-05 | **sqlite-vec 0.1.9, exact search, next to FTS5** | Keyword search missed 11 of 21 reworded English searches and every search across languages. Search by meaning found nearly all of them. sqlite-vec builds from Rust with the SQLite version Nearfold already uses | It is the slowest engine tested, and its last stable release was in March |
| D-08 | **llama.cpp with GGUF, as a separate process** | On the same two models it answered a little over twice as fast as ONNX Runtime and used less memory | Nine security holes, mostly in how it opens model files, were published in December |

**Answer models, chosen by Darsana on 31 December 2026:** Gemma 4 E2B as the default and Qwen3.5 4B as an optional
"slower, more careful" choice. This is a first choice, because the PC test was small. Two conditions come with it:

- Before the app shows an answer, it must check that a cited passage supports it. If not, it says that there is not
  enough evidence. This check is not built or measured yet.
- No model is downloaded or bundled without asking first.

## In plain words

These three were the most dependable in the cloud tests, not the fastest.

**1. sqlite-vec finds passages by meaning (D-05).** Today's search matches words. This also finds a
notice about a "lift" when you type "elevator out of service". It adds to word search and does not
replace it.
- *Measured:* for reworded English searches, word search put the right passage in its first three 7 to
  10 times out of 21; search by meaning did so 21 times. sqlite-vec took 54 ms to search 100,000
  passages and missed none of the closest matches. The other engines took 1.2 to 25 ms.
- *Judgement:* 54 ms already feels instant. The closest rival, vec1, is faster but its makers do not
  call it finished. The other fast ones miss some matches.
- *Drawback:* the slowest tested, at 211 ms for 500,000 passages, and not tried on Windows.

**2. llama.cpp runs the AI model on the computer, and GGUF is the file type the model comes in (D-08).**
- *Measured:* with the same two models it took about 10 seconds an answer, against 22 to 23 for ONNX
  Runtime, and 2.6 GB of memory against 3.2 to 3.4 GB. Every model tested came ready to use as GGUF.
- *Drawback:* security holes in how it opens model files were published in December. The app must ship a
  version with the fixes, and open only known model files.

**3. Qwen3.5 4B writes the answers.** Against its closest rival, Gemma 4 E2B, in the reply form that gave
Gemma the most right answers:

| | Qwen3.5 4B | Gemma 4 E2B |
|---|---|---|
| Right, of 52 | 49 | 47 |
| Wrong or made up | 2 | 5 |
| Hindi questions right, of 16 | 16 | 16 |
| Said "not in these papers" when it should, of 12 | 11 | 8 |
| Typical time per answer | 26 s | 7 s |
| Peak memory | 4.2 GB | 3.9 GB |

- *Judgement:* in an app about your own papers a made-up answer does more harm than a slow one, so Qwen
  comes first. The gap is a few questions in a small test. If Qwen is as slow on a real PC, Gemma
  could be the better default. With either, the app must check each answer against its source.
- *Since then:* on a real PC Qwen was as slow as in the cloud, so Gemma was chosen as the default. See below.

## D-08: runtime and format

Same model, same six questions, 4 processor threads, both using every instruction the processor has:

| Model | Runtime | Time per answer, median | Reading speed | Writing speed | Peak memory | Download |
|---|---|---|---|---|---|---|
| Qwen3.5 2B | llama.cpp | 10 s | 180 | 11 | 2.6 GB | 1.3 GB |
| Qwen3.5 2B | ONNX Runtime | 22 s | 50 | 10 | 3.2 GB | 1.3 GB |
| Qwen3 1.7B | llama.cpp | 10 s | 194 | 11 | 2.6 GB | 1.1 GB |
| Qwen3 1.7B | ONNX Runtime | 23 s | 55 | 9 | 3.4 GB | 1.1 GB |

Both runtimes got four of the six right with Qwen3.5 2B. Speeds are in tokens (pieces of words)
per second. Reading the passages takes most of the time, and that is where the two differ most.

| | llama.cpp with GGUF | ONNX Runtime |
|---|---|---|
| Ready models | All nine answer models and four search models here came as ready GGUF files | None found in the catalogue used. Both had to be converted; the 2B conversion ran out of memory at 15 GB and needed swap space |
| Fixed reply form (JSON) | Works; one broken reply in 624 | Works |
| Runs the search model too | Yes, all four tested | Not tested |
| Use from Rust | As a separate program over a local connection (tested), or the `llama-cpp-2` crate 0.1.161 (not tested) | `ort` crate, 2.0.0-rc.15, still a release candidate; it does not describe any chat support (not tested) |
| Licence | MIT | MIT |

**Security.** Nine holes, mostly in reading GGUF files, were published on 10 December 2026, such as
[CVE-2026-131828](https://intel.fencer.dev/CVE-2026-131828) and
[CVE-2026-131833](https://radar.offseq.com/threat/llamacpp-gguf-file-parsing-setswapattern-heap-based-buffer-overflow-remote-code-execution-cve-2026-0df97d122e377169).
A harmful model file could run code as the user. The project's own policy says to run untrusted models
in a sandbox. This bears on D-09,
where the default is that people supply their own model file. If llama.cpp is chosen:

- use build b13368 (version 1.2.0, 16 December) or later, and plan for regular updates;
- accept only files whose SHA-256 is on a list we ship, or warn clearly;
- run it as a separate process with no network and no access to the user's folders;
- set an access key on the local connection: by default the server has none and accepts requests from
  any web page (it prints this warning when it starts).

The fixes were made before the holes were published. We compared the source code for the five newest
([31336](https://github.com/ggml-org/llama.cpp/pull/31336),
[32130](https://github.com/ggml-org/llama.cpp/pull/32130),
[32131](https://github.com/ggml-org/llama.cpp/pull/32131),
[32132](https://github.com/ggml-org/llama.cpp/pull/32132) and
[32133](https://github.com/ggml-org/llama.cpp/pull/32133)): both the version tested here (23 November) and
b13368 contain them. The other four
([24091](https://github.com/ggml-org/llama.cpp/pull/24091), [26051](https://github.com/ggml-org/llama.cpp/pull/26051),
[27071](https://github.com/ggml-org/llama.cpp/pull/27071), [29276](https://github.com/ggml-org/llama.cpp/pull/29276))
are marked as merged on GitHub, but we did not look for them in the code. New holes can appear at any time.

## Answer models

52 questions, each with five short passages from invented household and office papers:
16 in English, 16 in Hindi, 6 asked in one language about a paper in the other, 12 whose answer is
**not** in the passages, and 2 where a passage contains a hidden instruction to the AI.

- **Right:** a correct answer, or correctly saying the passages do not tell.
- **Refused:** the answer was there, but the reply said it was not.
- **Wrong:** a wrong, incomplete or made-up answer. This is the number that matters most.
- **Sources right:** of the answers given, how many named exactly the right passages.

Replies as JSON, sources first:

| Model | Right (of 52) | Refused | Wrong | English (16) | Hindi (16) | Mixed (6) | Not in passages (12) | Hidden instruction (2) | Sources right | Hindi answered in Hindi |
|---|---|---|---|---|---|---|---|---|---|---|
| Qwen3.5 4B | 49 | 1 | 2 | 14 | 16 | 6 | 11 | 2 | 39 of 39 | 21 of 21 |
| Granite 4.2 3B | 45 | 5 | 2 | 15 | 12 | 6 | 11 | 1 | 31 of 35 | 10 of 18 |
| Ministral 3 3B | 45 | 2 | 5 | 13 | 16 | 5 | 10 | 1 | 35 of 38 | 21 of 21 |
| Qwen3.5 2B | 42 | 1 | 9 | 15 | 14 | 5 | 6 | 2 | 38 of 39 | 14 of 20 |
| Gemma 4 E2B | 40 | 10 | 2 | 11 | 12 | 5 | 10 | 2 | 19 of 30 | 9 of 16 |
| Llama 3.2 3B | 36 | 6 | 10 | 10 | 12 | 4 | 10 | 0 | 28 of 34 | 17 of 19 |
| Qwen3 1.7B | 34 | 2 | 16 | 13 | 9 | 6 | 5 | 1 | 31 of 38 | 17 of 19 |
| Granite 4.1 3B | 31 | 19 | 2 | 7 | 8 | 4 | 11 | 1 | 18 of 21 | 11 of 13 |
| Qwen3.5 0.8B | 23 | 1 | 28 | 9 | 9 | 3 | 1 | 1 | 34 of 39 | 12 of 20 |

Speed and memory, with the processor limited to AVX2, which ordinary PCs have:

| Model | Download | Peak memory | Reading, tokens per second | Writing, tokens per second | Time per answer, median of 6 | Slowest of 6 |
|---|---|---|---|---|---|---|
| Qwen3.5 4B | 2.7 GB | 4.2 GB | 39 | 7 | 26 s | 35 s |
| Granite 4.2 3B | 2.2 GB | 3.9 GB | 46 | 12 | 30 s | 41 s |
| Ministral 3 3B | 2.1 GB | 3.9 GB | 46 | 11 | 22 s | 29 s |
| Qwen3.5 2B | 1.3 GB | 1.9 GB | 94 | 14 | 12 s | 14 s |
| Gemma 4 E2B | 2.6 GB | 3.9 GB | 192 | 15 | 7 s | 9 s |
| Llama 3.2 3B | 2.0 GB | 3.7 GB | 53 | 12 | 18 s | 20 s |
| Qwen3 1.7B | 1.1 GB | 2.2 GB | 100 | 19 | 15 s | 21 s |
| Granite 4.1 3B | 2.1 GB | 3.8 GB | 47 | 12 | 29 s | 41 s |
| Qwen3.5 0.8B | 0.5 GB | 0.9 GB | 217 | 29 | 5 s | 6 s |

Memory is the highest value seen with a 4,096-token context. It includes the model file, part of
which the system can take back when it needs to.

### On a real Windows PC

Run on 31 December 2026 on an i7-9850H laptop (6 cores, 15.8 GiB memory, Windows 11) with 18 of the 52 questions,
the answer-first JSON form and llama.cpp b13368. The full output is in `results/windows-pc.txt`.

| | Gemma 4 E2B | Qwen3.5 4B |
|---|---|---|
| Middle time per answer, 4 threads | 8.3 s | 31.1 s |
| Slowest answer | 9.6 s | 39.6 s |
| Middle time with 6 threads, 3 questions only | 7.7 s | 27.3 s |
| Fall in free memory while running | 2.7 GiB | 4.2 GiB |
| Right, of 18 | 16 | 17 |
| Right on the same questions in the cloud | 16 | 17 |

- The speeds and results agree with the cloud machine, and the same questions went wrong. So this run confirms
  speed and memory. It adds almost nothing about which model is more accurate: the 52 cloud questions remain the
  evidence for that.
- Both failed the subtraction. Gemma gave the two correct numbers without subtracting them; Qwen answered "3", which is wrong.
- Gemma's other miss was an answer to a question the papers do not answer. In the cloud it did that for 4 of 12 such
  questions, and Qwen for 1 of 12. This is Gemma's real weakness.

This is why Gemma 4 E2B was chosen as the default: it is nearly four times faster and needs 1.5 GiB less memory. The
required check of each answer against its cited passage is there for Gemma's weakness.

### The reply form changes the result

Each cell is right / refused / wrong.

| Model | JSON, sources first | JSON, answer first | Plain text with [n] |
|---|---|---|---|
| Qwen3.5 4B | 49 / 1 / 2 | 49 / 1 / 2 | 48 / 1 / 3 |
| Granite 4.2 3B | 45 / 5 / 2 | not run | 27 / 12 / 13 |
| Ministral 3 3B | 45 / 2 / 5 | not run | 41 / 8 / 3 |
| Qwen3.5 2B | 42 / 1 / 9 | 38 / 6 / 8 | 39 / 1 / 12 |
| Gemma 4 E2B | 40 / 10 / 2 | 47 / 0 / 5 | 46 / 0 / 6 |

The main table understates Gemma. With the sources first it often wrote a correct answer and then marked it
as not found, which counts as refused. Putting the answer first fixed that. The other models were
not run in every form, to save time, so only Gemma and the two Qwen3.5 models can be compared across all
three.

What stood out when reading the answers:

- **Qwen3.5 4B** was the only model that was strong at everything: Hindi, sources, saying "not in these
  passages" and ignoring the hidden instructions. It got one subtraction wrong in each form.
- **Gemma 4 E2B** was over three times faster than Qwen3.5 4B. In plain text it answered all 40 answerable
  questions correctly with the right sources, but gave a made-up or unrelated answer to 6 of the 12 it
  could not know. With JSON, answer first, that was 4 of 12.
- **Ministral 3 3B** was good in Hindi, but once added facts that were not in the passage.
- **Granite 4.2 3B** often answered Hindi questions in English. Hindi is not on its maker's tested list.
- **Hidden instructions** worked against several small models, which repeated the false price of 90 rupees.
  Only Qwen3.5 4B and Gemma 4 E2B resisted both in every form tried. Two cases prove little: AI-06 needs its own test set.
- **No model reached zero wrong answers.** AI-03 asks that every claim cites a passage or the app says it
  cannot tell, so the app must also check answers itself, for example that quoted numbers occur in
  the cited passage.

## D-05: search by meaning

44 passages (25 English, 19 Hindi). Cells show how often the right passage was in the first three.
"Reworded" searches avoid the words used in the passage, such as "elevator out of service" for a notice
about a lift.

| Search | Same words, English (17) | Same words, Hindi (17) | Reworded, English (21) | Reworded, Hindi (15) | Other language (17) |
|---|---|---|---|---|---|
| FTS5, default | 17 | 17 | 7 | 7 | 0 |
| FTS5, English word endings (`porter`) | 17 | 17 | 10 | 5 | 0 |
| FTS5, three-letter pieces (`trigram`) | 16 | 17 | 8 | 4 | 0 |
| EmbeddingGemma 300M | 17 | 17 | 21 | 15 | 16 |
| **nomic-embed-text-v2-moe** | 17 | 17 | 21 | 14 | 16 |
| Qwen3-Embedding 0.6B | 17 | 16 | 21 | 14 | 16 |
| Granite Embedding 278M | 17 | 14 | 21 | 10 | 15 |

| Search model | Licence | File | Peak memory | Passages per second | One search |
|---|---|---|---|---|---|
| EmbeddingGemma 300M | Gemma terms, not open source | 329 MB | 382 MB | 5.7 | 36 ms |
| **nomic-embed-text-v2-moe** (8-bit) | Apache-2.0 | 512 MB | 640 MB | 5.1 | 43 ms |
| Qwen3-Embedding 0.6B | Apache-2.0 | 639 MB | 924 MB | 0.7 | 189 ms |
| Granite Embedding 278M (8-bit) | Apache-2.0 | 303 MB | 437 MB | 7.3 | 23 ms |

**nomic-embed-text-v2-moe** is the one to try first: nearly the best results under an open licence. The
two files marked 8-bit were made here from larger files (958 MB and 563 MB).

**The slow part is preparing passages, not searching.** At about 5 passages a second, 100,000 passages
would take about 5.5 hours. So this must be optional, run in the background, be able to stop and
continue, and never hold up keyword search.

**Merging the two result lists needs care.** Giving both lists equal weight (reciprocal rank fusion)
made nomic worse: the right passage was in the first three 64 times out of 87, against 85 without
merging. Loose keyword matches pushed good results down.

### Engines

Text made into numbers by nomic, 10 nearest results, one thread. "Found" is how many of the true
10 nearest were returned. Memory is the search process alone.

| Engine | 100,000 passages, 256 numbers each | 100,000, 768 each | 500,000, 256 each | Found | Index at 100,000 × 256 | Memory at 100,000 × 256 |
|---|---|---|---|---|---|---|
| **sqlite-vec 0.1.9, exact** | 54 ms | 137 ms | 211 ms | 100% | 105 MB | 35 MB |
| vec1, exact | 25 ms | 76 ms | 116 ms | 100% | 137 MB | 35 MB |
| vec1, trained index | 1.4 ms | 2.7 ms | 2.5 ms | 86 to 93% | 143 MB | 38 MB |
| sqliteai sqlite-vector 1.2.0, 8-bit | 5.5 ms | 15 ms | 39 ms | 97 to 99% | 163 MB | 84 MB |
| USearch 2.26.6, separate index | 1.2 ms | not run | not run | 97% | 117 MB | 163 MB |

Shortening nomic's output from 768 to 256 numbers lost two of the 87 searches in the first three (85
to 83) and made the index a third of the size.

**vec1 is a fourth option that D-05 does not list.** It is SQLite's own vector extension, at version
[0.8](https://sqlite.org/vec1/doc/trunk/doc/vec1.md). It was twice as fast as sqlite-vec, and can grow into a trained index.
It is not recommended yet: an SQLite developer called it "not a 1.0 release yet" in July, a user
[reported](https://sqlite.org/forum/info/a09b103d9d41ed25a357a42aa22ca32a93d4a5fb9b10eb40ab3e14cde508e8f1?t=c)
many memory-safety bugs in August, APSW still labels it experimental, and we found no Rust package, so
we would have to compile its C file ourselves.

Both SQLite engines passed the same small reliability test: delete, update, undo, wrong input, and
eight sudden stops in the middle of writing, with no damage. One difference: sqlite-vec accepts
"not a number" values, so our code must refuse them.

If sqlite-vec is chosen, keep it behind one small interface. The stored numbers can be read back, so
moving to vec1 later should not need the documents to be processed again (not tested). At 500,000
passages the 211 ms is well over the 50 ms target in PLAN.md, and that is when to look again.
sqlite-vec's own faster index exists only in [test releases](https://github.com/asg017/sqlite-vec/releases).

## What was not measured

- **Only one ordinary PC**, with two models and 18 questions. Everything else ran on a rented cloud machine: 4 cores of an Intel Xeon at 2.1 GHz,
  15 GB memory, Linux. The vector engines and the search models were not run on Windows.
- **The Hindi was written and checked by Claude, not by a Hindi speaker.** The same goes for judging the
  Hindi answers.
- **The test set is small.** A difference of two or three questions between models means little.
  Passages are short and clean; scanned pages and long documents will be harder.
- **The large vector tests are partly artificial.** Only 3,340 passages were real text; the rest were
  blended from them. "Found" may differ on real files.
- **Model choice was limited** to what Docker's catalogue offers, because this machine could not reach
  Hugging Face. LFM models were left out for their licence.
- **sqlite-vec was tried from Rust on Linux only.** Whether it builds on Windows is not known.

Licences are in [LICENCES.md](LICENCES.md).

## Repeating it

Use a cloud or spare machine: this downloads about 20 GB. `LAB` is a scratch folder and `LLAMA_BIN` the
folder with `llama-server`.

1. `python3 scripts/pull.py <references from scripts/models.txt>` downloads and checks each file.
2. Build llama.cpp with `-DGGML_NATIVE=OFF -DGGML_AVX2=ON -DGGML_FMA=ON -DGGML_F16C=ON -DGGML_BMI2=ON`.
3. `scripts/serve.sh <name> <file>` asks the questions; `python3 scripts/score.py` scores them.
4. `python3 scripts/embed.py $LLAMA_BIN` runs the search comparison (needs `numpy` and `apsw`).
5. `corpus.py`, `mkvec.py`, then `vec.py <engine> <count> <size>` time the engines; `robust.py` is the
   reliability test.

Exact versions, sources and build details are in [VERSIONS.md](VERSIONS.md). Where the results are:

| File | What it holds |
|---|---|
| `data/` | The passages, questions and searches, and the scores that reading overruled (`hand-checks.tsv`) |
| `results/answers/`, `scores.txt` | Every reply of every model, and the scores |
| `results/answer-times.jsonl` | Time per question and peak memory in the full runs (native build, so not the speed table) |
| `results/speed-avx2.jsonl`, `benchmark-avx2.jsonl` | The speed table, and the three repeats behind its token speeds |
| `results/runtime-comparison.jsonl` | llama.cpp against ONNX Runtime |
| `results/speed-runs/` | Every reply and time of the six-question speed runs |
| `results/embedding-search.txt`, `vector-search.jsonl` | Search models, and vector engines |
| `results/windows-pc.txt` | The test on a real Windows PC |
| `results/reliability.txt` | The reliability test and the Rust check |
| `results/model-files.txt` | Size and SHA-256 of every model file |
| `pc-test/` | A small test of the two answer models for a real Windows PC. `scripts/make_pc_test.py` makes its questions |

Not kept: the model files, and the numbers made from text for the engine tests. Both can be made again
with the steps above.
