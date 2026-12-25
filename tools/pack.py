"""Сжимает обученный kbfix-ru.bin до весов программы: python tools/pack.py kbfix-ru.bin data/ru.mark
Матрицы - по байту с масштабом на строку, остальное - f32, всё подряд в порядке слоёв."""
import json, struct, sys
import numpy as np

raw = open(sys.argv[1], "rb").read()
assert raw[:4] == b"KBF2", "это не файл обучения KeyboardFix"
size = struct.unpack("<I", raw[4:8])[0]
head, at, t = json.loads(raw[8 : 8 + size]), 8 + size, {}
shape = [head[k] for k in ("dim", "emb", "heads", "layers", "ff", "len", "word_bits", "tail_bits", "marks")]
assert shape == [256, 96, 4, 4, 768, 48, 16, 13, 7], f"другой размер сети: {shape}"
for name, dims, kind, scale in head["tensors"]:
    kind = {"i8": "i1", "f16": "<f2"}[kind]
    n = int(np.prod(dims))
    t[name] = np.frombuffer(raw, kind, n, at).reshape(dims), scale
    at += n * np.dtype(kind).itemsize
assert at == len(raw), "файл обрезан"
out = []


def plain(name):
    out.append(t[name][0].astype("<f4").tobytes())


def matrix(name):
    a = t[name + ".weight"][0].astype("f4")
    scale = np.maximum(np.abs(a).max(1), 1e-8) / 127
    out.extend([scale.astype("<f4").tobytes(), np.round(a / scale[:, None]).astype("i1").tobytes()])
    plain(name + ".bias")


def norm(name):
    plain(name + ".weight")
    plain(name + ".bias")


for name in ("word.weight", "tail.weight"):
    out.append(struct.pack("<f", t[name][1]) + t[name][0].tobytes())
matrix("inp")
plain("mark.weight")
plain("pos.weight")
for i in range(head["layers"]):
    b = f"blocks.{i}."
    norm(b + "n1")
    matrix(b + "qkv")
    matrix(b + "out")
    norm(b + "n2")
    matrix(b + "up")
    matrix(b + "down")
norm("norm")
matrix("gap")
matrix("cap")
open(sys.argv[2], "wb").write(b"".join(out))
print({k: v for k, v in head.items() if k != "tensors"})
