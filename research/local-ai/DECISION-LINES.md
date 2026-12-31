# Lines for docs/DECISIONS.md

D-05 and D-08 were chosen on Darsana's go-ahead of 31 December 2026. `docs/` is changed in the other project, so these
lines are to be added there. The model itself is **not** chosen: see `pc-test/`.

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
- **Not known yet:** The benchmark ran on Linux only. The answer model is not chosen: Qwen3.5 4B and Gemma 4 E2B are to be tried on a real PC first.
- **Evidence:** `research/local-ai/README.md`.
```

The first lines of DECISIONS.md and section 8 of PLAN.md list which decisions are settled, so D-05 and D-08 move there too.
The condition on trusted model files narrows D-09 (how models arrive), which stays open.
