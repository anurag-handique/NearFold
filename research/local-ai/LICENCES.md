# Licences

Read on 30 December 2026. This is not legal advice. "File" means the licence stated inside the model
file or shipped next to it; "maker" means the maker's own page.

## Models that write answers

| Model | Licence | Where read | Note |
|---|---|---|---|
| Qwen3.5 0.8B, 2B, 4B | Apache-2.0 | File; [maker, 2B](https://huggingface.co/Qwen/Qwen3.5-2B) | The maker calls the 2B model suited to prototyping and research. "201 languages"; Hindi is not named on the page |
| Qwen3 1.7B | Apache-2.0 | Licence text shipped with the original weights | The GGUF file itself names no licence |
| Gemma 4 E2B | Apache-2.0 | [Google](https://opensource.googleblog.com/2026/03/gemma-4-expanding-the-gemmaverse-with-apache-20.html) | **Mismatch:** the GGUF file tested still says `gemma`. Google's page and Docker's catalogue say Apache-2.0. Use a file with the right label before shipping |
| Granite 4.1 3B, 4.2 3B | Apache-2.0 | File; [maker, 4.2](https://huggingface.co/ibm-granite/granite-4.2-3b) | Hindi is not among the 12 languages IBM tested for 4.2 |
| Ministral 3 3B | Apache-2.0 | File, with full text | |
| Llama 3.2 3B | Llama 3.2 Community License | File, with full text | Not an open-source licence: naming and use rules, and a separate licence above 700 million monthly users |
| LFM2.5, LFM3 (not tested) | LFM Open License 1.0 | [Maker](https://docs.liquid.ai/lfm/help/model-license) | Left out: commercial use is free only below 10 million US dollars yearly revenue |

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
