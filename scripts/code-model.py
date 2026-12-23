"""Builds crates/wisply-code/src/model.bin from minishlab/potion-code-16M-v2 (MIT): python scripts/code-model.py <folder>

The folder holds its model.safetensors and tokenizer.json. The table keeps the tokens in plain ASCII and the 64
directions that say most (PCA), one byte each. Layout: u32 tokens, u32 dims, u32 bytes of text, the tokens joined by
line breaks, then per token its scale as f32 and its bytes.
"""
import json
import pathlib
import struct
import sys

import numpy as np

DIMS = 64
src = pathlib.Path(sys.argv[1])
raw = (src / "model.safetensors").read_bytes()
size = struct.unpack("<Q", raw[:8])[0]
shape = json.loads(raw[8 : 8 + size])["embeddings"]["shape"]
table = np.frombuffer(raw[8 + size :], np.float16).reshape(shape).astype(np.float32)
_, axes = np.linalg.eigh(table.T @ table)
small = table @ axes[:, ::-1][:, :DIMS]
vocab = json.loads((src / "tokenizer.json").read_text(encoding="utf-8"))["model"]["vocab"]
kept = sorted((word, at) for word, at in vocab.items() if word.isascii() and word not in ("[PAD]", "[UNK]"))
words = "\n".join(word for word, _ in kept).encode()
rows = small[[at for _, at in kept]]
scale = np.maximum(np.abs(rows).max(axis=1), 1e-9) / 127
cells = np.round(rows / scale[:, None]).astype(np.int8)
out = struct.pack("<III", len(kept), DIMS, len(words)) + words
out += b"".join(struct.pack("<f", s) + c.tobytes() for s, c in zip(scale, cells))
target = pathlib.Path(__file__).parent.parent / "crates/wisply-code/src/model.bin"
target.write_bytes(out)
print(f"{len(kept)} tokens, {len(out)} bytes")
