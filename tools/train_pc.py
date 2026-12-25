#!/usr/bin/env python3
"""Обучение пунктуации KeyboardFix на своём компьютере с видеокартой NVIDIA.

Запуск:  двойной щелчок или  python train_pc.py
Скрипт сам поставит PyTorch, скачает тексты, обучит сеть и положит рядом
два файла: kbfix-ru.bin и kbfix-en.bin.

Прервать можно в любой момент (Ctrl+C): следующий запуск продолжит с того же места.
Всё лишнее лежит в папке kbfix-train рядом со скриптом, потом её можно удалить.

  --ru 90 --en 45   сколько минут учить каждый язык (0 - пропустить)
  --cpu             разрешить обучение без видеокарты (очень долго)
"""
import argparse, bz2, io, json, math, multiprocessing as mp, os, queue, re, shutil, signal, struct
import subprocess, sys, threading, time, urllib.request, zlib
from pathlib import Path

HERE = Path(__file__).resolve().parent
WORK = HERE / "kbfix-train"

OPUS = "https://object.pouta.csc.fi/OPUS-OpenSubtitles/v2018/mono/"
NEWS = "https://data.statmt.org/news-crawl/{0}/news.{1}.{0}.shuffled.deduped.gz"
TATOEBA = "https://downloads.tatoeba.org/exports/per_language/{0}/{0}_sentences.tsv.bz2"
# имя, адрес, сколько строк брать
SOURCES = {
    "ru": [
        ("tatoeba", TATOEBA.format("rus"), 10**9),
        ("subs", OPUS + "ru.txt.gz", 45_000_000),
        ("news21", NEWS.format("ru", 2021), 5_000_000),
        ("news23", NEWS.format("ru", 2023), 5_000_000),
    ],
    "en": [
        ("tatoeba", TATOEBA.format("eng"), 10**9),
        ("subs", OPUS + "en.txt.gz", 35_000_000),
        ("news20", NEWS.format("en", 2020), 5_000_000),
    ],
}

# ---------------------------------------------------------------- разбор текста

# Знак после слова: 0 нет, 1 запятая, 2 тире, 3 точка, 4 вопрос, 5 восклицание, 6 двоеточие, 15 неясно.
SKIP, CAP, START, CAP_SKIP = 15, 16, 32, 64
MARKS = 7
WORD_BITS, TAIL_BITS = 16, 13
BAD = re.compile(r"[\[\](){}♪#<>*/|_=@\\~^]|https?:|www\.")
CORE = re.compile(r"[^\W_](?:.*[^\W_])?", re.S)
CYR, LAT = re.compile("[а-яё]", re.I), re.compile("[a-z]", re.I)


def fnv(s):
    h = 0x811C9DC5
    for b in s.encode("utf-8"):
        h = (h ^ b) * 0x01000193 & 0xFFFFFFFF
    h = (h ^ h >> 15) * 0x85EBCA6B & 0xFFFFFFFF
    return h ^ h >> 13


def features(w):
    """Четыре номера: слово двумя способами, его начало и окончание."""
    n, h = len(w), fnv(w)
    stem = fnv("^" + w[:5]) >> 32 - WORD_BITS
    tail = w if n <= 4 else w[-3:] if n > 6 else w[-2:]
    return struct.pack("<4H", h >> 16, h & 0xFFFF, stem, fnv(tail) >> 32 - TAIL_BITS)


CACHE = {}


def parse(line, ru):
    """Слова строки: [(признаки, метка)] или None, если строка не годится."""
    line = line.strip().strip('"«»“”„ ').lstrip("-–—… .").replace("’", "'")
    if not line or len(line) > 600 or BAD.search(line):
        return None
    cyr, lat = len(CYR.findall(line)), len(LAT.findall(line))
    if (lat > 0 or cyr < 2) if ru else (cyr > 0 or lat < 2):
        return None
    if sum(map(str.isupper, line)) * 2 > cyr + lat + 2:
        return None
    words, marks, caps = [], [], []
    for t in line.split():
        m = CORE.search(t)
        if not m:
            # тире отдельно от слова; после запятой или точки оно уже не главное
            if marks and marks[-1] == 0:
                marks[-1] = 2 if t in ("-", "–", "—") else SKIP
            continue
        core, after = m.group(), t[m.end():].strip("\"»«'“”„")
        if "?" in after:
            y = 4
        elif "!" in after:
            y = 5
        elif after in (".", "..", "...", "…"):
            y = 3
        else:
            y = {"": 0, ",": 1, "—": 2, "–": 2, ":": 6}.get(after, SKIP)
        words.append(core)
        marks.append(y)
        caps.append(core[0].isupper())
    n = len(words)
    if not 1 <= n <= 60:
        return None
    # строка без знака в конце: неизвестно, конец ли это
    if marks[-1] < 3 or marks[-1] == 6:
        marks[-1] = SKIP
    out, first = [], True
    for i, w in enumerate(words):
        y = marks[i]
        # "г. Москва", "и т. д.", "Что?! спросил он" - не конец предложения
        if i + 1 < n and 3 <= y <= 5 and (not caps[i + 1] or y == 3 and len(w) <= 2):
            y = SKIP
        flag = (START if first else 0) | (CAP_SKIP if first or not w[0].isalpha() else CAP if caps[i] else 0)
        w = w.lower().replace("ё", "е")
        if not w[0].isalpha():
            w = "0"
        f = CACHE.get(w)
        if f is None:
            if len(CACHE) > 400_000:
                CACHE.clear()
            f = CACHE[w] = features(w)
        out.append((f, y | flag))
        first = 3 <= y <= 5
    return out


def chunk(job):
    """Кусок строк -> (обучение, проверка), в каждом признаки и метки подряд."""
    lines, start, ru = job
    out = ([], []), ([], [])
    for i, line in enumerate(lines):
        for f, y in parse(line, ru) or ():
            # каждая 50-я тысяча строк - только для проверки
            part = out[(start + i) // 1000 % 50 == 0]
            part[0].append(f)
            part[1].append(y)
    return len(lines), [(b"".join(f), bytes(y)) for f, y in out]


def quiet():
    signal.signal(signal.SIGINT, signal.SIG_IGN)


# ---------------------------------------------------------------- тексты


def stream(url):
    """Куски файла по сети; после обрыва продолжает с того же места."""
    at, fails = 0, 0
    while True:
        try:
            head = {"User-Agent": "Mozilla/5.0", **({"Range": f"bytes={at}-"} if at else {})}
            with urllib.request.urlopen(urllib.request.Request(url, headers=head), timeout=60) as r:
                # сервер не умеет продолжать: пропускаем уже полученное
                skip = at if at and r.status != 206 else 0
                whole = (r.length + at - skip) if r.length is not None else None
                while part := r.read(1 << 20):
                    if skip:
                        cut = min(skip, len(part))
                        skip -= cut
                        part = part[cut:]
                    if part:
                        at += len(part)
                        fails = 0
                        yield part
                if whole is None or at >= whole:
                    return
                raise OSError("соединение оборвалось")
        except OSError as e:
            fails += 1
            if fails > 8:
                raise
            print(f"\n  сеть: {e}; повтор через {5 * fails} с", flush=True)
            time.sleep(5 * fails)


def lines_of(url, limit):
    """Пачки по 20 тысяч строк."""
    gz = not url.endswith("bz2")
    unzip = zlib.decompressobj(31) if gz else bz2.BZ2Decompressor()
    rest, out, total = b"", [], 0
    for part in stream(url):
        data = b""
        while part:
            data += unzip.decompress(part)
            part = unzip.unused_data if unzip.eof else b""
            if unzip.eof:
                unzip = zlib.decompressobj(31) if gz else bz2.BZ2Decompressor()
        rest += data
        *full, rest = rest.split(b"\n")
        for x in full:
            x = x.decode("utf-8", "ignore")
            out.append(x if gz else x.rsplit("\t", 1)[-1])
        while len(out) >= 20_000:
            yield out[:20_000]
            total += 20_000
            out = out[20_000:]
            if total >= limit:
                return
    if out:
        yield out


def prepare(lang, limit):
    """Скачивает и разбирает тексты. Готовое второй раз не качает."""
    out = WORK / lang
    out.mkdir(parents=True, exist_ok=True)
    cores = max(1, min(12, (os.cpu_count() or 2) - 1))
    for name, url, most in SOURCES[lang]:
        done = out / f"{name}.ok"
        if done.exists():
            continue
        most, t0, seen, sent = min(most, limit), time.time(), 0, 0
        kinds = ["train", "val"]
        files = [[open(out / f"{name}.{k}.{x}", "wb") for x in ("f", "y")] for k in kinds]
        room, halt = threading.Semaphore(cores * 4), threading.Event()

        def jobs():
            n = 0
            for part in lines_of(url, most):
                while not room.acquire(timeout=1):
                    if halt.is_set():
                        return
                if halt.is_set():
                    return
                yield part, n, lang == "ru"
                n += len(part)

        with mp.Pool(cores, quiet) as pool:
            shown = 0
            try:
                for n, parts in pool.imap(chunk, jobs()):
                    room.release()
                    seen += n
                    for (f, y), (ff, fy) in zip(parts, files):
                        ff.write(f)
                        fy.write(y)
                        sent += len(y)
                    if time.time() - shown > 1 or n < 20_000:
                        shown = time.time()
                        print(f"\r  {lang} {name}: {seen / 1e6:.1f} млн строк, {sent / 1e6:.0f} млн слов, "
                              f"{shown - t0:.0f} с ", end="", flush=True)
            finally:
                halt.set()  # иначе пул ждал бы поток, который качает
        for pair in files:
            for f in pair:
                f.close()
        done.write_text(str(sent))
        print(flush=True)


# ---------------------------------------------------------------- сеть

LEN = 48  # 47 слов и отметка "дальше ещё не набрано" или "фраза закончена"
DIM, EMB, HEADS, LAYERS, FF = 256, 96, 4, 4, 768


def build():
    import torch
    from torch import nn
    import torch.nn.functional as F

    class Block(nn.Module):
        def __init__(self):
            super().__init__()
            self.n1, self.n2 = nn.LayerNorm(DIM), nn.LayerNorm(DIM)
            self.qkv, self.out = nn.Linear(DIM, DIM * 3), nn.Linear(DIM, DIM)
            self.up, self.down = nn.Linear(DIM, FF), nn.Linear(FF, DIM)

        def forward(self, x, mask):
            b, n, _ = x.shape
            q, k, v = self.qkv(self.n1(x)).view(b, n, 3, HEADS, -1).permute(2, 0, 3, 1, 4)
            a = F.scaled_dot_product_attention(q, k, v, attn_mask=mask)
            x = x + self.out(a.transpose(1, 2).reshape(b, n, DIM))
            return x + self.down(F.relu(self.up(self.n2(x))))

    class Net(nn.Module):
        def __init__(self):
            super().__init__()
            self.word = nn.Embedding(1 << WORD_BITS, EMB)
            self.tail = nn.Embedding(1 << TAIL_BITS, EMB)
            self.inp = nn.Linear(EMB, DIM)
            # знак после слова: 0 неизвестен, 1..7 известен; 8 и 9 - отметки в конце
            self.mark = nn.Embedding(10, DIM)
            self.pos = nn.Embedding(LEN, DIM)
            self.blocks = nn.ModuleList(Block() for _ in range(LAYERS))
            self.norm = nn.LayerNorm(DIM)
            self.gap = nn.Linear(DIM, MARKS)
            self.cap = nn.Linear(DIM, 1)
            for e in (self.word, self.tail, self.mark, self.pos):
                nn.init.normal_(e.weight, std=0.05)
            for b in self.blocks:
                for w in (b.out.weight, b.down.weight):
                    nn.init.normal_(w, std=0.02 / math.sqrt(2 * LAYERS))

        def forward(self, ids, mark, mask, drop=0.0):
            e = self.word(ids[..., :3]).sum(2) + self.tail(ids[..., 3])
            # у отметки в конце слова нет
            e = e * (mark < 8).unsqueeze(-1)
            if drop:
                e = e * (torch.rand(e.shape[:2], device=e.device) > drop).unsqueeze(-1)
            x = self.inp(e) + self.mark(mark) + self.pos.weight[: ids.shape[1]]
            for b in self.blocks:
                x = b(x, mask[:, None, None, :])
            x = self.norm(x)
            return self.gap(x), self.cap(x).squeeze(-1)

    return Net()


def load(lang, kind):
    import numpy as np
    paths = [WORK / lang / f"{name}.{kind}" for name, _, _ in SOURCES[lang]]
    sizes = [os.path.getsize(f"{p}.y") for p in paths]
    # сразу на место: копии таких массивов не поместились бы в память
    f, y, at = np.empty((sum(sizes), 4), "<u2"), np.empty(sum(sizes), "u1"), 0
    for p, n in zip(paths, sizes):
        for x, part in (("f", f), ("y", y)):
            with open(f"{p}.{x}", "rb") as src:
                view = memoryview(part[at : at + n]).cast("B") if n else b""
                got = 0
                while got < len(view):
                    k = src.readinto(view[got : got + (1 << 26)])
                    if not k:
                        sys.exit(f"Файл {p}.{x} испорчен. Удалите {p.parent} и запустите ещё раз.")
                    got += k
        at += n
    return f, y, np.flatnonzero(y & START)


def batch(data, size, rng):
    """Случайные куски текста: где-то фраза уже закончена, где-то ещё печатается."""
    import numpy as np
    f, y, starts = data
    most = LEN - 1
    at = np.where(rng.random(size) < 0.85, starts[rng.integers(0, len(starts), size)], rng.integers(0, len(y), size))
    at = np.minimum(at, len(y) - most - 1)
    n = np.where(rng.random(size) < 0.4, most, rng.integers(1, most + 1, size))
    idx = at[:, None] + np.arange(LEN)
    ids, lab = f[idx].astype("int32"), y[idx].astype("int64")
    m = lab & 15
    col = np.arange(LEN)[None]
    end = (m >= 3) & (m <= 5)
    # половину обрываем ровно на конце предложения
    last = np.where((end & (col < n[:, None])), col, -1).max(1)
    n = np.where((rng.random(size) < 0.5) & (last >= 0), last + 1, n)
    done = end[np.arange(size), n - 1] & (rng.random(size) < 0.7)
    word = col < n[:, None]
    # начало фразы часто уже размечено; у некоторых людей - без запятых
    seen = np.where(rng.random(size) < 0.6, (rng.random(size) * n).astype("int64"), 0)
    known = (col < seen[:, None]) & (m != SKIP)
    lazy = (rng.random(size) < 0.25)[:, None] & (m >= 1) & (m <= 2)
    mark = np.where(known, np.where(lazy, 0, m) + 1, 0)
    mark[np.arange(size), n] = np.where(done, 9, 8)
    goal = np.where(word & ~(col < seen[:, None]) & (m != SKIP), m, -1)
    cap = np.where(word & (lab & CAP_SKIP == 0), (lab & CAP) // CAP, -1)
    ids[~word] = 0
    return ids, mark, col <= n[:, None], goal, cap


def check(net, sets, dev, amp):
    """Точность и полнота запятых, когда справа видно ещё хотя бы два слова."""
    import torch
    net.eval()
    hit = said = true = right = total = 0
    with torch.no_grad(), amp():
        for part in sets:
            ids, mark, mask, goal, _ = (torch.from_numpy(x).to(dev) for x in part)
            p = net(ids, mark, mask)[0].float().softmax(-1)
            far = torch.zeros_like(mask)
            far[:, :-3] = mask[:, 3:]
            use = (goal >= 0) & far
            c, g = p[..., 1][use] > 0.6, goal[use]
            hit, said, true = hit + (c & (g == 1)).sum(), said + c.sum(), true + (g == 1).sum()
            right, total = right + (p.argmax(-1)[use] == g).sum(), total + g.numel()
    net.train()
    return [100 * float(a) / max(1, float(b)) for a, b in ((hit, said), (hit, true), (right, total))]


def export(net, lang, info):
    """Файл для программы: заголовок JSON и веса. Таблицы слов - по байту, остальное - float16."""
    import numpy as np
    head, body = {"kind": "kbfix-2", "lang": lang, "dim": DIM, "emb": EMB, "heads": HEADS, "layers": LAYERS,
                  "ff": FF, "len": LEN, "word_bits": WORD_BITS, "tail_bits": TAIL_BITS, "marks": MARKS, **info}, []
    head["tensors"] = []
    for name, t in net.state_dict().items():
        a = t.detach().float().cpu().numpy()
        if name in ("word.weight", "tail.weight"):
            scale = float(np.abs(a).max()) / 127
            # редкие выбросы не должны портить точность остальных
            scale = min(scale, float(np.quantile(np.abs(a[:: 7]), 0.9999)) * 1.2 / 127)
            data = np.clip(np.round(a / scale), -127, 127).astype("i1").tobytes()
            head["tensors"].append([name, list(a.shape), "i8", scale])
        else:
            data = a.astype("<f2").tobytes()
            head["tensors"].append([name, list(a.shape), "f16", 1.0])
        body.append(data)
    text = json.dumps(head).encode()
    path = HERE / f"kbfix-{lang}.bin"
    new = path.with_suffix(".new")
    new.write_bytes(b"KBF2" + struct.pack("<I", len(text)) + text + b"".join(body))
    os.replace(new, path)
    return path


def train(lang, minutes, args):
    import contextlib
    import numpy as np
    import torch
    import torch.nn.functional as F

    gpu = torch.cuda.is_available()
    dev = torch.device("cuda" if gpu else "cpu")
    if gpu:
        torch.backends.cuda.matmul.allow_tf32 = True
    bf16 = gpu and torch.cuda.is_bf16_supported(including_emulation=False)
    amp = (lambda: torch.autocast("cuda", dtype=torch.bfloat16)) if bf16 else contextlib.nullcontext

    save = WORK / f"{lang}.ckpt"
    old = torch.load(save, map_location="cpu", weights_only=True) if save.exists() else None
    if old and old["spent"] >= minutes * 60:
        print(f"{lang}: уже обучено, учить дольше: --{lang} {minutes * 2:.0f}")
        minutes = old["spent"] / 60
    net = build().to(dev)
    tables = [p for n, p in net.named_parameters() if "word" in n or "tail" in n or p.ndim < 2 or "pos" in n or "mark" in n]
    ids = {id(p) for p in tables}
    opt = torch.optim.AdamW([{"params": [p for p in net.parameters() if id(p) not in ids], "weight_decay": 0.02},
                             {"params": tables, "weight_decay": 0.0}], lr=1e-3, betas=(0.9, 0.98), fused=gpu)
    spent, step, size = 0.0, 0, args.batch
    if old:
        net.load_state_dict(old["net"])
        opt.load_state_dict(old["opt"])
        spent, step, size = old["spent"], old["step"], old["size"]
        print(f"{lang}: продолжаю с {spent / 60:.0f}-й минуты")

    if spent < minutes * 60:
        print(f"{lang}: загружаю тексты в память...", flush=True)
        data = load(lang, "train")
        print(f"{lang}: {len(data[1]) / 1e6:.0f} млн слов, обучение {minutes - spent / 60:.0f} мин", flush=True)
    val = load(lang, "val")
    vr = np.random.default_rng(1)
    sets = [batch(val, 512, vr) for _ in range(4 if args.limit < 10**9 else 24)]

    ready, stop, boxes = queue.Queue(12), threading.Event(), []

    def feed(seed):
        rng = np.random.default_rng([seed, step])
        while not stop.is_set():
            try:
                b = [torch.from_numpy(x) for x in batch(data, size, rng)]
                b = [x.pin_memory() for x in b] if gpu else b
            except Exception as e:  # иначе обучение молча ждало бы вечно
                boxes.append(e)
                return
            while not stop.is_set():
                try:
                    ready.put(b, timeout=1)
                    break
                except queue.Full:
                    pass

    def keep():
        new = save.with_suffix(".new")
        torch.save({"net": net.state_dict(), "opt": opt.state_dict(), "spent": spent, "step": step, "size": size}, new)
        os.replace(new, save)

    feeders = []
    if spent < minutes * 60:
        feeders = [threading.Thread(target=feed, args=(i,), daemon=True) for i in range(3)]
        for t in feeders:
            t.start()
    tick, saved, shown, words, loss_sum, count = time.time(), time.time(), time.time(), 0, 0.0, 0
    stopped = False
    try:
        while spent < minutes * 60:
            if boxes:
                raise boxes[0]
            try:
                b = ready.get(timeout=5)
            except queue.Empty:
                continue
            ids_, mark, mask, goal, cap = (x.to(dev, non_blocking=True) for x in b)
            done = spent / (minutes * 60)
            rate = 1e-3 * min(1, max((step + 1) / 1000, done / 0.03)) * (0.02 + 0.98 * 0.5 * (1 + math.cos(math.pi * min(1, done))))
            for g in opt.param_groups:
                g["lr"] = rate
            with amp():
                p, c = net(ids_, mark, mask, 0.03)
            loss = F.cross_entropy(p.float().flatten(0, 1), goal.flatten(), ignore_index=-1)
            known = cap >= 0
            whole = loss + 0.2 * (F.binary_cross_entropy_with_logits(c.float(), cap.clamp(min=0).float(), reduction="none")
                                  * known).sum() / known.sum().clamp(min=1)
            opt.zero_grad(set_to_none=True)
            whole.backward()
            torch.nn.utils.clip_grad_norm_(net.parameters(), 1.0)
            opt.step()
            step += 1
            words += size * LEN
            if step % 20 == 0:
                loss_sum, count = loss_sum + float(loss.detach()), count + 1
            now = time.time()
            spent, tick = spent + now - tick, now
            if now - shown > args.show:
                hit, found, right = check(net, sets, dev, amp)
                left = max(0, minutes - spent / 60)
                print(f"{lang} {100 * min(1, spent / minutes / 60):3.0f}%  осталось {left:.0f} мин  "
                      f"запятые: верных {hit:.1f}%, найдено {found:.1f}%  всего верно {right:.2f}%  "
                      f"ошибка {loss_sum / max(1, count):.4f}  {words / (now - shown) / 1e6:.2f} млн слов/с", flush=True)
                shown, words, loss_sum, count = time.time(), 0, 0.0, 0
                tick = shown
            if now - saved > 120:
                keep()
                saved = tick = time.time()
        keep()
    except KeyboardInterrupt:
        stopped = True
        keep()
        print("\nОстановлено, прогресс сохранён. Запустите ещё раз, чтобы продолжить.")
    finally:
        stop.set()
        for t in feeders:
            t.join()
    hit, found, right = check(net, sets, dev, amp)
    path = export(net, lang, {"step": step, "minutes": round(spent / 60, 1), "comma": [round(hit, 2), round(found, 2)],
                              "right": round(right, 3)})
    print(f"{lang}: запятые верны в {hit:.1f}% случаев, найдено {found:.1f}%. Файл: {path}", flush=True)
    return not stopped


# ---------------------------------------------------------------- подготовка компьютера


def gpu_info():
    """(название, драйвер, поколение) видеокарты NVIDIA или None."""
    tool = shutil.which("nvidia-smi") or r"C:\Windows\System32\nvidia-smi.exe"
    try:
        text = subprocess.run([tool, "--query-gpu=name,driver_version,compute_cap", "--format=csv,noheader"],
                              capture_output=True, text=True, timeout=30).stdout
        name, driver, cap = (x.strip() for x in text.strip().splitlines()[0].rsplit(",", 2))
        return name, float(".".join(driver.split(".")[:2])), float(cap)
    except (OSError, ValueError, IndexError, subprocess.SubprocessError):
        return None


def setup(args):
    """Ставит PyTorch в отдельную папку и перезапускается из неё."""
    if not (3, 10) <= sys.version_info[:2] <= (3, 14) or sys.maxsize < 2**32:
        sys.exit("Нужен 64-битный Python от 3.10 до 3.14: https://www.python.org/downloads/")
    gpu = gpu_info()
    if gpu:
        name, driver, cap = gpu
        print(f"Видеокарта: {name}, драйвер {driver}")
        # старым картам и драйверам нужна сборка с CUDA 12.6
        kind = "cu126" if cap < 7.5 or driver < 580 else "cu130"
        if kind == "cu126" and cap >= 12:
            sys.exit("Для этой видеокарты нужен драйвер новее (580+): https://www.nvidia.com/drivers")
    elif args.cpu:
        kind = "cpu"
    else:
        sys.exit("Видеокарта NVIDIA не найдена. Обновите драйвер, а если карта другая - напишите, какая.\n"
                 "Запустить на процессоре (очень долго): python train_pc.py --cpu")
    free = shutil.disk_usage(HERE).free / 2**30
    if free < 25 and not (WORK / "ru.ckpt").exists():
        sys.exit(f"На диске свободно {free:.0f} ГБ, нужно хотя бы 25. Перенесите скрипт на другой диск.")
    env = WORK / "venv"
    py = env / ("Scripts/python.exe" if os.name == "nt" else "bin/python")
    ok = env / f"{kind}.ok"
    if not ok.exists():
        print("Ставлю PyTorch, это 2-3 ГБ...", flush=True)
        subprocess.run([sys.executable, "-m", "venv", "--clear", str(env)], check=True)
        pip = [str(py), "-m", "pip", "install", "--disable-pip-version-check"]
        subprocess.run([*pip, "numpy"], check=True)
        subprocess.run([*pip, "torch", "--index-url", f"https://download.pytorch.org/whl/{kind}"], check=True)
        ok.write_text("")
    child = subprocess.Popen([str(py), str(Path(__file__).resolve()), "--ready", *sys.argv[1:]])
    while True:
        try:
            sys.exit(child.wait())
        except KeyboardInterrupt:
            pass  # дочерний процесс сохранится сам


def main():
    if hasattr(sys.stdout, "reconfigure"):
        sys.stdout.reconfigure(encoding="utf-8", errors="replace")
    a = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    a.add_argument("--ru", type=float, default=90)
    a.add_argument("--en", type=float, default=45)
    a.add_argument("--cpu", action="store_true")
    a.add_argument("--batch", type=int, default=1536)
    a.add_argument("--show", type=float, default=60, help=argparse.SUPPRESS)
    a.add_argument("--limit", type=int, default=10**9, help=argparse.SUPPRESS)
    a.add_argument("--ready", action="store_true", help=argparse.SUPPRESS)
    args = a.parse_args()
    WORK.mkdir(exist_ok=True)
    if not args.ready:
        setup(args)
    import torch
    if not torch.cuda.is_available() and not args.cpu:
        sys.exit("PyTorch не видит видеокарту. Обновите драйвер NVIDIA и запустите ещё раз.")
    if os.name == "nt":
        import ctypes
        ctypes.windll.kernel32.SetThreadExecutionState(0x80000001)  # не засыпать
    done = []
    try:
        for lang, minutes in (("ru", args.ru), ("en", args.en)):
            if minutes > 0:
                print(f"\n=== {lang}: тексты ===", flush=True)
                prepare(lang, args.limit)
                if not train(lang, minutes, args):
                    return
                done.append(f"kbfix-{lang}.bin")
    except KeyboardInterrupt:
        print("\nОстановлено. Скачанное целиком повторно качаться не будет.")
        return
    print("\nГотово! Пришлите файлы: " + ", ".join(done))


if __name__ == "__main__":
    try:
        main()
    except SystemExit as e:
        if isinstance(e.code, str):
            print("\n" + e.code)
            e.code = 1
        raise
    except subprocess.CalledProcessError:
        print("\nНе получилось поставить PyTorch. Проверьте интернет и запустите ещё раз.")
        sys.exit(1)
    finally:
        # при запуске двойным щелчком окно не должно закрыться сразу
        if os.name == "nt" and "--ready" not in sys.argv and sys.stdin and sys.stdin.isatty():
            try:
                input("\nНажмите Enter, чтобы закрыть окно")
            except (EOFError, KeyboardInterrupt):
                pass
