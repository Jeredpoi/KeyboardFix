"""Обучает сеть пунктуации: python tools/train.py ru данные минут

Данные готовит `cargo run --release --example train -- dump ru данные корпус...`,
проверяет результат `... -- test ru корпус...`. Устройство сети - src/marks.rs.
"""
import math, os, struct, sys, time
import numpy as np, torch, torch.nn as nn, torch.nn.functional as F

lang, data, minutes = sys.argv[1], sys.argv[2], float(sys.argv[3])
DIM, HIDDEN, MID, TAILS = 48, 160, 64, 1 << 13
SLOTS, LEFT = 13, 8
WORDS = 1 << (16 if lang == "ru" else 15)
BLOCK = 64
torch.manual_seed(1)
rng = np.random.default_rng(1)

gap = np.memmap(data + ".gap", np.dtype([("id", "<u2", (SLOTS, 2)), ("n", "u1", 3), ("f", "<u2"), ("y", "u1")]), "r")
end = np.memmap(data + ".end", np.dtype([("id", "<u2", (28, 2)), ("n", "u1"), ("y", "u1")]), "r")


def batch(a, blocks):
    at = rng.integers(0, len(a) - BLOCK, blocks)
    return np.concatenate([a[i : i + BLOCK] for i in at])


class Net(nn.Module):
    def __init__(self):
        super().__init__()
        self.w, self.t = nn.Embedding(WORDS, DIM), nn.Embedding(TAILS, DIM)
        for e in (self.w, self.t):
            nn.init.normal_(e.weight, std=0.1)
        layers = lambda i, o: nn.Sequential(nn.Linear(i, HIDDEN), nn.ReLU(), nn.Linear(HIDDEN, MID), nn.ReLU(), nn.Linear(MID, o))
        self.gap, self.end = layers(SLOTS * DIM + 25 + LEFT, 4), layers(9 * DIM + 8, 3)

    def vec(self, ids):
        w = self.w(ids[..., 0] % WORDS)
        if self.training:  # редкое слово: сеть должна справиться по окончанию
            w = w * (torch.rand(w.shape[:-1]) > 0.04).unsqueeze(-1)
        return w + self.t(ids[..., 1])

    def on_gap(self, b):
        ids = torch.from_numpy(b["id"].astype(np.int64))
        n = F.one_hot(torch.from_numpy(b["n"].astype(np.int64)), 8).flatten(1).float()
        f = torch.from_numpy((b["f"][:, None] >> np.arange(LEFT + 1) & 1).astype(np.float32))
        return self.gap(torch.cat([self.vec(ids).flatten(1), n, f], 1))

    def on_end(self, b):
        ids = torch.from_numpy(b["id"].astype(np.int64))
        n = torch.from_numpy(b["n"].astype(np.int64))
        v = self.vec(ids)
        mask = (torch.arange(24)[None] < n[:, None]).float()
        mean = (v[:, :24] * mask[..., None]).sum(1) / mask.sum(1, keepdim=True)
        return self.end(torch.cat([v[:, :4].flatten(1), v[:, 24:].flatten(1), mean, F.one_hot(n.clamp(max=7), 8).float()], 1))


net = Net()
opt = torch.optim.Adam(net.parameters(), lr=3e-3)
spent, step, seen = 0.0, 0, [0.0, 0.0]
# обучение можно прервать и продолжить той же командой
save = data + ".ckpt"
if os.path.exists(save):
    old = torch.load(save, weights_only=False)
    net.load_state_dict(old["net"])
    opt.load_state_dict(old["opt"])
    spent, step, seen = old["at"]
    rng = np.random.default_rng(step)
    print(f"продолжаю с шага {step}", flush=True)
start, saved = time.time() - spent, time.time()
while (done := (time.time() - start) / 60 / minutes) < 1:
    for g in opt.param_groups:
        g["lr"] = 3e-3 * min(1, step / 200) * (0.02 + 0.98 * (1 + math.cos(math.pi * done)) / 2)
    b, e = batch(gap, 128), batch(end, 32)
    lg = F.cross_entropy(net.on_gap(b), torch.from_numpy(b["y"].astype(np.int64)))
    le = F.cross_entropy(net.on_end(e), torch.from_numpy(e["y"].astype(np.int64)))
    opt.zero_grad()
    (lg + 0.3 * le).backward()
    opt.step()
    step += 1
    seen = [0.998 * s + 0.002 * x.item() for s, x in zip(seen, (lg, le))]
    if time.time() - saved > 60:
        saved = time.time()
        torch.save({"net": net.state_dict(), "opt": opt.state_dict(), "at": (saved - start, step, seen)}, save + ".new")
        os.replace(save + ".new", save)
    if step % 2000 == 0:
        k = 1 - 0.998**step
        print(f"{done:.0%} шаг {step} промежутки {seen[0] / k:.4f} концы {seen[1] / k:.4f}", flush=True)

net.eval()
tables = [net.w.weight.detach().numpy(), net.t.weight.detach().numpy()]
scale = max(np.quantile(np.abs(t), 0.9999) for t in tables) / 127
with open(f"data/{lang}.net", "wb") as f:
    f.write(struct.pack("<fI", scale, WORDS))
    for t in tables:
        f.write(np.clip(np.rint(t / scale), -127, 127).astype(np.int8).tobytes())
    for seq in (net.gap, net.end):
        for layer in seq:
            if isinstance(layer, nn.Linear):
                f.write(layer.weight.detach().numpy().astype("<f4").tobytes() + layer.bias.detach().numpy().astype("<f4").tobytes())
print("примеров", step * 128 * BLOCK, "из", len(gap))
