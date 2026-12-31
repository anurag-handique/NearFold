# Lines for docs/DECISIONS.md

D-05, D-08 and the first answer models were chosen by Darsana on 31 December 2026. `docs/` is changed in the other project, so these
lines are to be added there.

Under **D-05 Vector search**:

```
- **Decided:** sqlite-vec with exact search, next to FTS5, on Darsana's go-ahead of 31 December 2026, after a benchmark.
- **Why:** For reworded English searches it put the right passage in the first three 21 times out of 21, against 7 to 10 for FTS5. It missed none of the closest matches.
- **Cost:** It was the slowest engine tested: 54 ms for 100,000 passages and 211 ms for 500,000, which is over the 50 ms target. Keep it behind one small interface, and refuse "not a number" values before they reach it.
- **Not known yet:** The benchmark ran on Linux only. The Windows build, speed and memory are unmeasured. The model that turns text into numbers is not chosen.
- **Evidence:** `research/local-ai/README.md`.
```

Under **D-08 Model runtime and format**:

```
- **Decided:** llama.cpp with GGUF, run as a separate process, on Darsana's go-ahead of 31 December 2026, after a benchmark.
- **Conditions:** Ship build b13368 (version 1.2.0) or later, never an older one, and update it regularly. Open only model files whose SHA-256 is on a list we ship. Give the process no network and no access to the user's folders, and set an access key on its local connection.
- **Why:** With the same two models it took about 10 seconds an answer, against 22 to 23 for ONNX Runtime, and used less memory.
- **Cost:** Nine security holes were published on 10 December 2026, mostly in how it opens model files, so it needs regular updates.
- **Not known yet:** The comparison with ONNX Runtime ran on Linux only. On Windows, llama.cpp has been tried on one PC.
- **Evidence:** `research/local-ai/README.md`.
```

Also under **D-08**, for the models:

```
- **First models, decided:** Gemma 4 E2B as the default, and Qwen3.5 4B as an optional "slower, more careful" choice, by Darsana on 31 December 2026. This is a first choice, because the test on a real PC had only 18 questions.
- **Required before any answer is shown:** The app checks that a cited passage supports the answer. If not, it says that there is not enough evidence.
- **Why:** On an i7-9850H laptop with Windows 11, Gemma took about 8 seconds an answer and 2.7 GiB of memory, and Qwen about 31 seconds and 4.2 GiB. In the 52-question cloud test Gemma got 47 right and 5 wrong, Qwen 49 right and 2 wrong.
- **Cost:** Gemma answered 4 of 12 questions that the passages do not answer, Qwen 1 of 12. The check above has to catch this.
- **Licence:** Both are Apache-2.0 according to their makers. Details are in `research/local-ai/LICENCES.md`.
- **Limit:** No model is downloaded or bundled without asking first.
- **Not known yet:** The check is not built, and how many bad answers it catches is unmeasured. The Hindi test questions have not been checked by a Hindi speaker.
```

The first lines of DECISIONS.md and section 8 of PLAN.md list which decisions are settled, so D-05 and D-08 move there too.
The condition on trusted model files narrows D-09 (how models arrive), which stays open.
