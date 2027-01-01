# Search by meaning: storing and searching vectors

SRC-07, with sqlite-vec 0.1.9 as chosen in D-05. This crate runs no AI model and reads no file or text. It
keeps a list of numbers (a vector) for each passage and finds the closest ones by comparing them all. The
interface is `register` and `Vectors`, described in `src/lib.rs`. It is not connected to the app yet.

## Connecting it

- Call `register` on **every** connection that searches vectors, changes them, or deletes passages.
- Delete a passage and its vector in one transaction. SQLite can reuse a passage's number, and a vector left
  behind would then belong to the wrong text. A trigger on `passages` that runs
  `DELETE FROM passage_vectors WHERE rowid = old.id` does this; a test shows it, also for `ON DELETE CASCADE`.
  With that trigger, a connection without `register` can no longer delete passages.
- `Vectors::create` makes the tables only when search by meaning is switched on. They are not a migration.
- Give `put` a few hundred vectors at a time. `contains` tells what is still to do after a stop.
- Call `tidy` now and then, when nothing else is running. sqlite-vec reuses the space of deleted vectors only
  in its newest block, so an index of files that change often would otherwise keep growing.
- The `sqlite-vec` package has no licence file inside, so `scripts/notices.mjs` needs its licence text.

## Speed and memory

Made-up vectors, 10 results, one thread, release build, 31 December 2026. Middle time of 30 searches, file
already in the system's memory. The first search after a restart was not measured.

| Vectors | Numbers in each | File | Linux | Windows | Windows, file mapped |
|---|---|---|---|---|---|
| 10,000 | 256 | 10 MB | 2 ms | 7 ms | not run |
| 10,000 | 512 | 21 MB | 5 ms | 14 ms | not run |
| 10,000 | 768 | 31 MB | 10 ms | 23 ms | not run |
| 100,000 | 256 | 105 MB | 28 ms | 52 to 70 ms | 17 ms |
| 100,000 | 512 | 208 MB | 60 ms | 137 to 166 ms | 50 ms |
| 100,000 | 768 | 310 MB | 88 ms | 221 to 224 ms | not run |
| 500,000 | 256 | 525 MB | 146 ms | 253 to 349 ms | 84 to 85 ms |
| 500,000 | 512 | 1.0 GB | 291 ms | 665 to 667 ms | 246 ms |
| 500,000 | 768 | 1.6 GB | 444 ms | 1.1 s | not run |

- **Machines:** Linux is a cloud machine (Intel Xeon, 2.3 GHz, 4 cores). Windows is GitHub's test machine
  (Windows Server 2025, AMD EPYC; two different processors, hence the ranges). No ordinary PC was measured.
- **Memory of the whole program:** 6 to 19 MB while searching and at most 46 MB while storing, on both systems.
- **Storing** 100,000 vectors took 1 to 2 s on Linux and 1.5 to 5.4 s on Windows. Making them with a model takes
  hours (below), so this hardly counts.
- **Replacing or deleting** 1,000 took 0.02 to 0.4 s on Linux and 0.06 to 0.9 s on Windows.
- **Cancelling** a search took at most 3 ms.

**The 50 ms target** of PLAN.md is met at 100,000 passages of 256 numbers on Linux, and on Windows only with the
file mapped. SQLite otherwise fetches the vectors in 4 KB pieces, about 25,000 for each such search, and that
is slow on Windows. `PRAGMA mmap_size = 2147418112` on the searching connection lets it read them in place. This is
a choice for whoever connects the crate, because it has a price: if the disk fails while mapped data is read,
the program can crash instead of getting an error, and the system counts the mapped file as the program's
memory (530 MB for 500,000 vectors on Linux), though it can take that back.

Repeat it with `examples/measure_vectors.rs`.

## Which model makes the vectors: a recommendation

Not chosen yet. These are the four models already tested in `research/local-ai`; no new test was run and nothing
was downloaded. Each cell counts the searches that had the right passage in the first three.

| | nomic-embed-text-v2-moe | EmbeddingGemma 300M | Qwen3-Embedding 0.6B | Granite Embedding 278M |
|---|---|---|---|---|
| Licence | Apache-2.0 | Gemma terms, not open source | Apache-2.0 | Apache-2.0 |
| File | 512 MB | 329 MB | 639 MB | 303 MB |
| Peak memory | 640 MB | 382 MB | 924 MB | 437 MB |
| English, same words (17) | 17 | 17 | 17 | 17 |
| English, reworded (21) | 21 | 21 | 21 | 21 |
| Hindi, same words (17) | 17 | 17 | 16 | 14 |
| Hindi, reworded (15) | 14 | 15 | 14 | 10 |
| Search in the other language (17) | 16 | 16 | 16 | 15 |
| Right passage first, of all 87 | 74 | 82 | 75 | 63 |
| Passages prepared per second | 5.1 | 5.7 | 0.7 | 7.3 |
| Time to prepare one search | 43 ms | 36 ms | 189 ms | 23 ms |
| Numbers in each vector | 768 | 768 | 1,024 | 768 |

**Recommended: nomic-embed-text-v2-moe, shortened to 256 numbers.**

- It has nearly the best results under an open licence. EmbeddingGemma is a little better and smaller, but
  whoever passes it on must also pass on Google's rules of use, and Google may end the licence for a breach.
- Shortened to 256 numbers it found 83 of 87 instead of 85 (reworded Hindi: 13 of 15 instead of 14). In return the
  index is a third of the size and a search about three times as fast. With 512 numbers it found 86, at
  about twice the time and size of 256. Differences this small could be chance.
- Preparing the search text takes about as long as searching 100,000 passages, so the 50 ms target covers only
  part of the wait.

**Limits:** 44 short passages and 87 searches, on Linux only. The Hindi was written by Claude and not checked by
a Hindi speaker. The nomic file was made smaller by us (8-bit), so the app would need that same file or a new
test. At about 5 passages a second, 100,000 passages take about 5.5 hours, so preparing has to be optional, run
in the background and continue after a stop. nomic reads at most 512 tokens of a passage.
