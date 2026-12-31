# Exact versions and sources

Everything was fetched on 30 December 2026.

## Models

`scripts/models.txt` gives the Docker Hub reference for each model, and `results/model-files.txt`
the size and SHA-256 of each file. A name such as `ai/qwen3.5:4b-q4_K_M` can later point to a
different file, so compare the SHA-256.

## llama.cpp

- Source: `llama_cpp_python-0.3.38.tar.gz` from
  [PyPI](https://files.pythonhosted.org/packages/6c/50/e3eba8a25c3927659da15d80bdc3f5ce8692f4f7cda16eeabde5185e1164/llama_cpp_python-0.3.38.tar.gz),
  SHA-256 `0570c9736b5e2a239b651da18687238eeba7fc2369dcdfd8cbb009dc1321e23f`. It contains
  [llama.cpp commit f5e6915c2](https://github.com/ggml-org/llama.cpp/commit/f5e6915c2).
- Built in Release mode with GCC 13.3.0 and CMake 3.28.3, twice:
  - AVX2 only, for the speed table: the options are in the README.
  - Native (`GGML_NATIVE=ON`), for the answer tests and the comparison with ONNX Runtime.

## Python packages (Python 3.13.18)

- Vector engines: apsw 3.55.0.0 (with SQLite 3.55.0 and vec1), sqlite-vec 0.1.9, sqliteai-vector 1.2.0,
  usearch 2.26.6, numkong 7.8.7, numpy 2.6.0, psutil 7.2.2.
- ONNX Runtime: onnxruntime 1.32.0, onnxruntime-genai 0.20.0, onnx 1.24.0, onnx-ir 1.2.0, torch 2.16.0,
  transformers 5.27.1, tokenizers 0.23.3, safetensors 0.8.0, numpy 2.6.0.

## Rust (rustc 1.100.1)

`scripts/sqlite-vec-check.rs` used rusqlite 0.44.0 with `bundled` (libsqlite3-sys 0.41.0) and
sqlite-vec 0.1.9.

## ONNX conversion

The exact command lines were not kept. The converted files show 4-bit weights, block size 32 and
accuracy level 4, for the processor. An equivalent command, not re-run in this form, is:

```
python -m onnxruntime_genai.models.builder -i <original weights> -o <output> -p int4 -e cpu
```

Qwen3.5 2B also needed `--extra_options exclude_mtp=true` and 12 GB of swap space.

## Machine

Rented cloud machine: 4 cores of an Intel Xeon at 2.10 GHz, 15 GB memory, Ubuntu 24.04, no graphics card.
