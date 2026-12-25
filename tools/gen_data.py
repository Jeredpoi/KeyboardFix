#!/usr/bin/env python3
"""Генерирует data/*.bin из частотных списков wordfreq.

    pip install wordfreq && python3 tools/gen_data.py

<lang>.dict - отсортированные u32 LE: 28 старших бит - FNV-1a хеш слова, 4 младших - частотность.
<lang>.pre  - то же для начал слов длиной 3-5 букв, частотность - суммарная по словам.
<lang>.tri  - по байту на триграмму: -log2(p) * 8. Индекс 0 алфавита - граница слова.
"""
import math, pathlib, struct
from collections import Counter
from wordfreq import top_n_list, zipf_frequency

OUT = pathlib.Path(__file__).resolve().parent.parent / "data"
LANGS = {"en": ("abcdefghijklmnopqrstuvwxyz", 100_000),
         "ru": ("абвгдежзийклмнопрстуфхцчшщъыьэюя", 250_000)}


def fnv(word):
    h = 0x811C9DC5
    for ch in word:
        cp = ord(ch)
        for b in (cp & 255, cp >> 8):
            h = ((h ^ b) * 0x01000193) & 0xFFFFFFFF
    return h


for lang, (abc, limit) in LANGS.items():
    words = {}
    for w in top_n_list(lang, limit * 2):
        norm = w.replace("ё", "е")
        if all(c in abc for c in norm):
            words[norm] = max(words.get(norm, 0), zipf_frequency(w, lang))
    best = sorted(words.items(), key=lambda x: -x[1])[:limit]
    hashes = {}
    for w, z in best:
        # однобуквенные "слова" в корпусах - мусор; их список задан в коде
        if len(w) > 1:
            k = fnv(w) >> 4
            hashes[k] = max(hashes.get(k, 0), min(15, max(1, round(z * 2))))
    data = b"".join(struct.pack("<I", k << 4 | v) for k, v in sorted(hashes.items()))
    (OUT / f"{lang}.dict").write_bytes(data)

    mass = Counter()
    for w, z in best:
        for n in range(3, min(5, len(w)) + 1):
            mass[w[:n]] += 10 ** z
    pre = {}
    for w, m in mass.items():
        k = fnv(w) >> 4
        pre[k] = max(pre.get(k, 0), min(15, max(1, round(math.log10(m) * 2))))
    (OUT / f"{lang}.pre").write_bytes(b"".join(struct.pack("<I", k << 4 | v) for k, v in sorted(pre.items())))

    idx = {c: i + 1 for i, c in enumerate(abc)}
    n = len(abc) + 1
    tri, bi = Counter(), Counter()
    for w, z in best:
        s = [0] + [idx[c] for c in w] + [0]
        for a, b, c in zip(s, s[1:], s[2:]):
            tri[a, b, c] += z
            bi[a, b] += z
    out = bytearray()
    for a in range(n):
        for b in range(n):
            for c in range(n):
                p = (tri[a, b, c] + 0.5) / (bi[a, b] + 0.5 * n)
                out.append(min(255, round(-math.log2(p) * 8)))
    (OUT / f"{lang}.tri").write_bytes(out)
    print(lang, len(best), "words, min zipf", best[-1][1], len(data), len(out))
