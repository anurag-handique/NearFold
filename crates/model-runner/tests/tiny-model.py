"""Makes a tiny AI model of random numbers, to test the real llama-server without a download.

usage: python3 tiny-model.py <new file>        (about 700 KB, the same bytes every time)
Its answers mean nothing. Needs only Python.
"""
import random
import struct
import sys

WIDTH, HEADS, LAYERS, HIDDEN = 64, 4, 2, 128
U32, F32, STRING, ARRAY, I32 = 4, 6, 8, 9, 5

random.seed(1)
# The byte tokens, and the printable characters, which are found first.
tokens = ["<unk>", "<s>", "</s>"] + [f"<0x{b:02X}>" for b in range(256)] + ["\u2581"] + [chr(c) for c in range(33, 127)]
kinds = [2, 3, 3] + [6] * 256 + [1] * 95
scores = [0.0] * 259 + [-1.0 - n for n in range(95)]


def string(text):
    data = text.encode()
    return struct.pack("<Q", len(data)) + data


def value(kind, data):
    if kind == STRING:
        return string(data)
    if kind == ARRAY:
        of, items = data
        return struct.pack("<IQ", of, len(items)) + b"".join(value(of, item) for item in items)
    return struct.pack({U32: "<I", F32: "<f", I32: "<i"}[kind], data)


about = [
    ("general.architecture", STRING, "llama"),
    ("general.name", STRING, "tiny random test model"),
    ("llama.context_length", U32, 4096),
    ("llama.embedding_length", U32, WIDTH),
    ("llama.block_count", U32, LAYERS),
    ("llama.feed_forward_length", U32, HIDDEN),
    ("llama.attention.head_count", U32, HEADS),
    ("llama.attention.layer_norm_rms_epsilon", F32, 1e-5),
    ("llama.rope.dimension_count", U32, WIDTH // HEADS),
    ("tokenizer.ggml.model", STRING, "llama"),
    ("tokenizer.ggml.tokens", ARRAY, (STRING, tokens)),
    ("tokenizer.ggml.scores", ARRAY, (F32, scores)),
    ("tokenizer.ggml.token_type", ARRAY, (I32, kinds)),
    ("tokenizer.ggml.bos_token_id", U32, 1),
    ("tokenizer.ggml.eos_token_id", U32, 2),
    ("tokenizer.chat_template", STRING, "{% for message in messages %}{{ message.content }}\n{% endfor %}"),
]
tensors = [("token_embd.weight", [WIDTH, len(tokens)]), ("output_norm.weight", [WIDTH]), ("output.weight", [WIDTH, len(tokens)])]
for layer in range(LAYERS):
    for name, shape in [
        ("attn_norm", [WIDTH]), ("ffn_norm", [WIDTH]),
        ("attn_q", [WIDTH, WIDTH]), ("attn_k", [WIDTH, WIDTH]), ("attn_v", [WIDTH, WIDTH]), ("attn_output", [WIDTH, WIDTH]),
        ("ffn_gate", [WIDTH, HIDDEN]), ("ffn_up", [WIDTH, HIDDEN]), ("ffn_down", [HIDDEN, WIDTH]),
    ]:
        tensors.append((f"blk.{layer}.{name}.weight", shape))

head = b"GGUF" + struct.pack("<IQQ", 3, len(tensors), len(about))
for name, kind, data in about:
    head += string(name) + struct.pack("<I", kind) + value(kind, data)
body = b""
for name, shape in tensors:
    count = shape[0] * (shape[1] if len(shape) > 1 else 1)
    head += string(name) + struct.pack("<I", len(shape)) + b"".join(struct.pack("<Q", size) for size in shape)
    head += struct.pack("<IQ", 0, len(body))  # 0 is 32-bit numbers
    body += struct.pack(f"<{count}f", *(random.gauss(0, 0.3) if len(shape) > 1 else 1.0 for _ in range(count)))
    body += bytes(-len(body) % 32)
head += bytes(-len(head) % 32)
with open(sys.argv[1], "xb") as file:
    file.write(head + body)
