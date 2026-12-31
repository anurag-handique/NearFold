# Licences

Read on 30 December 2026. This is not legal advice. "File" means the licence stated inside the model
file or shipped next to it; "maker" means the maker's own page.

## Models that write answers

| Model | Licence | Where read | Note |
|---|---|---|---|
| Qwen3.5 0.8B, 2B, 4B | Apache-2.0 | File; [maker, 2B](https://huggingface.co/Qwen/Qwen3.5-2B) | The maker calls the 2B model suited to prototyping and research. "201 languages"; Hindi is not named on the page |
| Qwen3 1.7B | Apache-2.0 | Licence text shipped with the original weights | The GGUF file itself names no licence |
| Gemma 4 E2B | Apache-2.0 | [Google](https://opensource.googleblog.com/2026/03/gemma-4-expanding-the-gemmaverse-with-apache-20.html) | The label inside the GGUF file still says `gemma`. See "Gemma 4" below |
| Granite 4.1 3B, 4.2 3B | Apache-2.0 | File; [maker, 4.2](https://huggingface.co/ibm-granite/granite-4.2-3b) | Hindi is not among the 12 languages IBM tested for 4.2 |
| Ministral 3 3B | Apache-2.0 | File, with full text | |
| Llama 3.2 3B | Llama 3.2 Community License | File, with full text | Not an open-source licence: naming and use rules, and a separate licence above 700 million monthly users |
| LFM2.5, LFM3 (not tested) | LFM Open License 1.0 | [Maker](https://docs.liquid.ai/lfm/help/model-license) | Left out: commercial use is free only below 10 million US dollars yearly revenue |

### Gemma 4

Checked again on 31 December 2026. Every source that states the licence of Gemma 4 says Apache-2.0:

- [Google's announcement](https://opensource.googleblog.com/2026/03/gemma-4-expanding-the-gemmaverse-with-apache-20.html)
  calls Gemma 4 the first Gemma under Apache-2.0.
- [Google's older Gemma terms](https://ai.google.dev/gemma/terms) do not list Gemma 4 and send the reader to a separate
  [Gemma 4 licence](https://ai.google.dev/gemma/apache_2), which is Apache License 2.0.
- [Google's own GGUF of this model](https://huggingface.co/google/gemma-4-E2B-it-qat-q4_0-gguf) is marked `apache-2.0`.
- Docker's record of the file we tested names [unsloth/gemma-4-E2B-it-qat-GGUF](https://huggingface.co/unsloth/gemma-4-e2b-it-qat-GGUF)
  as its source, and that page is marked `apache-2.0` too.

So the `gemma` label inside the file looks like a leftover, not a different licence. That is our reading; nobody at Unsloth
or Google was asked. If Gemma is shipped, include the Apache-2.0 text and record these sources. A different file, such as
Google's own, would need its own speed and answer test.

### The two chosen models

Both allow Nearfold's use, including passing the files on, by their makers' own pages. Read on 31 December 2026; not legal advice.

| | Gemma 4 E2B | Qwen3.5 4B |
|---|---|---|
| Maker's licence | [Google](https://huggingface.co/google/gemma-4-E2B-it): `apache-2.0`, linked to the [Gemma 4 licence](https://ai.google.dev/gemma/docs/gemma_4_license) | [Qwen](https://huggingface.co/Qwen/Qwen3.5-4B): `apache-2.0`, with the [licence text](https://huggingface.co/Qwen/Qwen3.5-4B/blob/main/LICENSE), copyright 2026 Alibaba Cloud |
| Extra rules on use | None on those pages | None on those pages |
| File tested, made by Unsloth | [`apache-2.0`](https://huggingface.co/unsloth/gemma-4-e2b-it-qat-GGUF); label inside the file: `gemma` | [`apache-2.0`](https://huggingface.co/unsloth/Qwen3.5-4B-GGUF); label inside the file: `apache-2.0` |

If Nearfold passes a model file on, Apache-2.0 asks it to include the licence text, keep existing notices and say that the
file was changed from the original (Unsloth made it smaller). It gives no right to use the makers' trademarks beyond naming
where the model comes from. If people download the file themselves, show them its licence and source first.

## Models for search by meaning

| Model | Licence | Where read | Note |
|---|---|---|---|
| nomic-embed-text-v2-moe | Apache-2.0 | File; [maker](https://huggingface.co/nomic-ai/nomic-embed-text-v2-moe) | Reads at most 512 tokens per passage |
| Qwen3-Embedding 0.6B | Apache-2.0 | File | |
| Granite Embedding 278M multilingual | Apache-2.0 | File, with full text | Reads at most 512 tokens per passage |
| EmbeddingGemma 300M | Gemma Terms of Use | File; [Google](https://ai.google.dev/gemma/terms) | Not an open-source licence. Anyone passing it on must pass on Google's use restrictions, and Google may end the licence for a breach |

## Software

| Component | Version tested | Licence | Note |
|---|---|---|---|
| llama.cpp | commit f5e6915, from llama-cpp-python 0.3.38 | MIT | Bundles third-party code with its own notices, in its `licenses` folder |
| ONNX Runtime | 1.32.0 | MIT | |
| ONNX Runtime GenAI | 0.20.0 | MIT | Needed for chat models |
| ort, Rust binding (not tested) | 2.0.0-rc.15 | MIT OR Apache-2.0 | Still a release candidate |
| sqlite-vec | 0.1.9 | MIT OR Apache-2.0 | |
| vec1, from the SQLite project | as shipped in APSW 3.55.0.0 | Public domain | Taken from the [licence page](https://sqlite.org/copyright.html) that the vec1 documentation links to; the header of the source file was not read |
| sqliteai sqlite-vector | 1.2.0 | Apache-2.0 | |
| USearch | 2.26.6 | Apache-2.0 | |

## Test material

- Passages and questions: written by Claude for this test, about invented people and places.
- Vector speed test: help text taken from the PyTorch, Transformers and NumPy packages, which are under
  open-source licences (mainly BSD-3-Clause and Apache-2.0). The text is not copied into this repository.
