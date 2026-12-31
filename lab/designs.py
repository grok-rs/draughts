"""Which network design is worth building into the engine? Training only; nothing here can play yet.

    python designs.py notebook     write a notebook for a Kaggle GPU session to local-training/
    python designs.py run --hub USER/REPOSITORY --out FOLDER     what that notebook does

The engine's network has one hidden layer: accumulators, and from them directly one of six outputs. Every design here
keeps that and adds something whose last weights start at zero. So it starts equal to the plain network of its seed,
its twin, sees the same batches, and what it gains is due to the addition:

    units N     a second hidden layer of N units behind the accumulators, for each output bucket
    deeper      behind 32 units a stack of four small layers, each adding to the one before
    centre      output weights that also depend on which of seven central squares the opponent holds; costs next to no
                time
    centre+deep both, with the weights before the 32 units depending on the centre too. Nearly the network of DarkHorse
    patches     a table for each of 15 overlapping patches of 4 x 4 fields, 8 of them dark: what men stand there, 3^8
                cases. Scan's evaluation, which beat networks of the usual kind at international draughts
    patches+16  the same tables, but each entry is a vector that goes into a second layer of 16 units, as in Rapfi
    kings       other output weights depending on who has kings; costs no time
    ceiling     besides, a deep network that follows the diagonals of the board. Far too slow to play with. It shows
                how much any design could gain; if that is little, the labels are the limit and not the network

DarkHorse (github.com/CheckersGuy/DarkHorse, English checkers on the same 32 squares) has measured some of this. At equal
nodes weights chosen by the number of pieces were 19 Elo weaker than by the centre. The stack won 2.8 +- 2.2 Elo with a
loss 6.6% lower. Inputs for threatened pieces improved the numbers and lost 7 Elo, so they are not tried here.

Width 512 trains too: it had a lower loss than 256 and won no match. A design that slows the engine must clearly beat
*that* to be worth the work in `nnue.rs`, and then the match decides.

Everything else is the frozen recipe 4, fetched from the hub. The hub is only read. The networks are judged on the
holdout of the benchmark with `harness.score`, with weights rounded as an engine would have them.
"""

import argparse
import base64
import hashlib
import importlib.util
import io
import json
import math
import os
import queue
import subprocess
import sys
import tarfile
import threading
import time
from pathlib import Path

import numpy as np

import harness
from harness import BUCKETS

LAB = Path(__file__).resolve().parent
RECIPE, RECIPE_HASH = "recipes/0004.py", "1499e6afac7f"
BENCH = "bench/0002.json"
SETTINGS = {"VISITED_WEIGHT": 0.5, "POWER": 2.5}  # of r0004-b0002, the baseline
STEPS = 37_000  # as many as an experiment of the lab makes in its 300 seconds
TRIAL = 300  # steps of each kind of group before
LOADING = 0.04  # hours that a group needs besides training

PLAIN = {"width": 256, "units": 0, "stack": 0, "tables": 0, "kings": 0, "centre": 0, "board": 0}  # 256 is the width of champion 4
BASE, WIDE, CEILING = "plain", "width 512", "ceiling"
FREE = ("kings", "centre")  # cost no time worth mentioning
DESIGNS = {
    BASE: PLAIN,
    "units 8": {**PLAIN, "units": 8},
    "units 16": {**PLAIN, "units": 16},
    "units 32": {**PLAIN, "units": 32},
    WIDE: {**PLAIN, "width": 512},
    "centre": {**PLAIN, "centre": 1},
    "deeper": {**PLAIN, "units": 32, "stack": 4},
    "centre+deep": {**PLAIN, "units": 32, "stack": 4, "centre": 1},
    "patches": {**PLAIN, "tables": 1},
    "kings": {**PLAIN, "kings": 1},
    "patches+16": {**PLAIN, "units": 16, "tables": 2},
    CEILING: {**PLAIN, "board": 48},
}
# Trained together, the most important first: what does not fit into the time is left out from the end. Only the number
# of units may differ within a group. Groups with the same first seed see the same batches.
PAIRS = ((0, 1), (2, 3))
KINDS = [(BASE, "units 8", "units 16", "units 32"), (WIDE,), ("centre",), ("deeper",), ("centre+deep",), ("patches",)]
KINDS += [("kings",), (CEILING,), ("patches+16",)]

# Integers an engine would use: 7 bits for what enters a layer, 8 for the weights of the second and third, 16 for tables.
Q_IN, Q_WEIGHT, Q_LAST, Q_TABLE = 127, 64, 128, 2048
WEIGHT_LIMIT, LAST_LIMIT, TABLE_LIMIT, VECTOR_LIMIT = 127 / 64, 127 / 128, 15, 4
CENTRE_LIMIT = 0.4  # the output weights get that much less, as the engine would add both
# The engine refuses biases of the later layers beyond this, as the file has them: it clips a sum to 16 bits and then
# adds the bias, and what was clipped has to stay beyond an activation of 1 (SMALL_BIAS_LIMIT in deep.rs).
STACK_BIAS_LIMIT = 2**15 - 1 - Q_IN

BLOCKS, HEAD = 6, 64  # of the ceiling


def square(file, rank):
    """Number of a dark square, as in the engine's bitboard.rs."""
    return ((file + rank) // 2 + 7 * ((rank + 8 - file) // 2)) % 32


def patches():
    """Squares of the 15 patches, (15, 8): four ranks, and of each two neighbouring dark squares."""
    dark = [[square(2 * c + rank % 2, rank) for c in range(4)] for rank in range(8)]
    return [[dark[r][c + i] for r in range(low, low + 4) for i in (0, 1)] for low in range(5) for c in range(3)]


def neighbours():
    """For each square itself and the four diagonal neighbours, 32 for those off the board."""
    table = [None] * 32
    for rank in range(8):
        for file in range(rank % 2, 8, 2):
            around = [(file, rank)] + [(file + x, rank + y) for x in (-1, 1) for y in (-1, 1)]
            table[square(file, rank)] = [square(f, r) if 0 <= f < 8 and 0 <= r < 8 else 32 for f, r in around]
    return table


PATCHES, CASES, NEIGHBOURS = patches(), 3**8, neighbours()
# d4, f4, c5, e5, d6, f6, e7, seen by the side to move: those of DarkHorse.
CENTRE = [square(f, r) for f, r in ((3, 3), (5, 3), (2, 4), (4, 4), (3, 5), (5, 5), (4, 6))]
HELD = 2 ** len(CENTRE)


def extras(plan, seed):
    """Initial weights of what a design adds: {name: (a, b)}. The ones that start at zero come last in each part."""
    import torch

    units, stack, filters, found = plan["units"], plan["stack"], plan["board"], {}

    def uniform(name, low, high, *shape):
        # A generator for each: no weight depends on what else there is.
        random = torch.Generator().manual_seed(int(hashlib.sha256(f"{name} {seed}".encode()).hexdigest()[:15], 16))
        return torch.empty(shape).uniform_(low, high, generator=random)

    if units:
        # The first units are the same for every number of them.
        before = uniform("before", -0.15, 0.15, units, BUCKETS, 2 * plan["width"])
        found["before"] = before.permute(2, 1, 0).flatten(1).contiguous()
        found["before bias"] = uniform("before bias", 0.2, 0.4, units, BUCKETS).T.flatten()[None].contiguous()
        found["after"] = torch.zeros(1, BUCKETS * units)
    for i in range(1, stack):
        found[f"stack {i}"] = uniform(f"stack {i}", -0.25, 0.25, BUCKETS * 2 * units, units)
    if stack:
        found["stack bias"] = torch.zeros(1, stack * BUCKETS * 2 * units)
        found["end"] = torch.zeros(1, stack * BUCKETS * 2 * units)
    if plan["centre"]:
        found["centre"] = torch.zeros(2 * plan["width"], HELD)
        found["centre bias"] = torch.zeros(1, HELD)
        if units:
            found["before centre"] = torch.zeros(2 * plan["width"], HELD * units)
    if plan["tables"]:
        size = (BUCKETS, 1) if plan["tables"] == 1 else (1, units)
        found["tables"] = torch.zeros(len(PATCHES) * CASES * size[0], size[1])
    if filters:
        bound = lambda inputs: math.sqrt(6 / inputs)  # He
        found["stem"] = uniform("stem", -0.5, 0.5, 5 * 4, filters)
        found["places"] = uniform("places", -0.1, 0.1, 1, 32 * filters)
        for i in range(BLOCKS):
            found[f"across {i}"] = uniform(f"across {i}", -bound(5 * filters), bound(5 * filters), 5 * filters, filters)
            found[f"across bias {i}"] = torch.zeros(1, filters)
            # Small, so that the sum of the blocks does not explode.
            found[f"inside {i}"] = uniform(f"inside {i}", -0.02, 0.02, filters, filters)
        found["gather"] = uniform("gather", -0.03, 0.03, 32 * filters, HEAD)
        found["gather bias"] = torch.zeros(1, HEAD)
        found["head"] = torch.zeros(HEAD, BUCKETS)
    return found


def by_case(hidden, weights, cases, held, rows):
    """`hidden`, (members, batch, inputs), times the weights of the case `held` of each position, which is one of `cases`:
    (members, batch, units), for each of the list `weights`.

    The product with the weights of all cases and a choice afterwards is the same and throws nearly all of it away: nine
    tenths of the multiplications of a network. So positions of one case are put together in chunks of `rows`, and each chunk
    is multiplied by the weights of its case only. The number of chunks is always the same, as `torch.compile` wants it. Few
    rows leave few places empty, many need fewer copies of the weights: best is about the root of batch * units / cases.
    """
    import torch

    members, batch, inputs = hidden.shape
    order = held.argsort()
    case = held[order]
    count = torch.zeros(cases, dtype=torch.long, device=held.device).index_add(0, held, torch.ones_like(held))
    chunks = (count + rows - 1) // rows  # of each case; the last one of a case is not full
    rank = torch.arange(batch, device=held.device) - (count.cumsum(0) - count)[case]  # within its case
    slot = ((chunks.cumsum(0) - chunks)[case] + rank // rows) * rows + rank % rows
    most = batch // rows + cases
    of = torch.zeros(most, dtype=torch.long, device=held.device).index_copy(0, slot // rows, case)
    # An empty place gets a copy of the first position. Nobody reads what comes of it, so it adds nothing to a gradient.
    source = torch.zeros(most * rows, dtype=torch.long, device=held.device).index_copy(0, slot, order)
    place = torch.empty_like(order).index_copy(0, order, slot)
    packed = hidden[:, source].reshape(members, most, rows, inputs)
    chosen = (w.reshape(members, inputs, cases, -1)[:, :, of].transpose(1, 2) for w in weights)
    return [(packed @ w).flatten(1, 2)[:, place] for w in chosen]


def forward(plan, weights, views, k, rounded=False):
    """Outputs of all members, (members, batch), for `views`, (2 * batch, INPUTS), own views first.

    `rounded`: with the integers of the engine, for the designs it can play to the last one. The gradient passes as if there
    were none, so a network can learn with them. The ceiling is never rounded. One thing is missing: the engine cuts the sum of
    a weight of the bucket and one of the centre off at 8 bits. In champion 6 that happens to 382 sums and moves the value by
    0.2 points on average and 16 at most, in 12,000 positions; `ends.py` keeps its weights within the limit.
    """
    import torch

    through = lambda x, whole: whole.detach() + (x - x.detach())  # the value of `whole`, the gradient of `x`
    step = (lambda x, q: through(x, (x * q).round() / q)) if rounded else (lambda x, q: x)
    down = (lambda x, q: through(x, (x * q + 1e-3).floor() / q)) if rounded else (lambda x, q: x)

    def byte(x):
        """`byte` of deep.rs: what enters the first layer behind the accumulators."""
        return through(x, (((x * harness.QA**2).round() + 7) * 254 / 2**16).floor() / Q_IN) if rounded else x

    def squared(x):
        """The first half of `activate` in deep.rs. The squares need more digits than a float has."""
        t = (x.double() * (4 * Q_IN * Q_WEIGHT)).round()
        return through(x**2, ((((t * t / 2**16).floor() + 1) * (129 * 4)) / 2**16).floor().float() / Q_IN) if rounded else x**2

    names = ["columns", "bias", "output", "output bias", *extras_names(plan)]
    w = dict(zip(names, weights, strict=True))
    own = views[: len(views) // 2]
    choice = k
    if plan["kings"]:
        choice = k + BUCKETS * (own[:, 32:64].amax(1) + 2 * own[:, 96:128].amax(1)).long()
    hidden = (views @ step(w["columns"], harness.QA) + step(w["bias"], harness.QA)).clamp(0, 1) ** 2
    hidden = torch.cat(hidden.chunk(2, 1), 2)  # (members, batch, 2 * width)
    outputs = (hidden @ step(w["output"], harness.QB) + step(w["output bias"], harness.QA * harness.QB)).float()
    result = outputs.gather(2, choice[None, :, None].expand(len(outputs), -1, 1))[..., 0]
    members, batch = result.shape

    if plan["centre"]:
        enemy = own[:, 64:96] + own[:, 96:128]
        held = (enemy[:, CENTRE].long() * torch.tensor([2**i for i in range(len(CENTRE))], device=views.device)).sum(1)
        cases = [step(w[n], q) for n, q in (("centre", harness.QB), ("before centre", Q_WEIGHT)) if n in w]
        more, *before_centre = by_case(hidden, cases[:1] if rounded else cases, HELD, held, 64)
        if rounded:
            before_centre = by_case(byte(hidden), cases[1:], HELD, held, 64)
        result = result + (more[..., 0].float() + step(w["centre bias"], harness.QA * harness.QB)[:, 0, held])

    if plan["tables"]:
        # Numbers below 6561 need more than 16 bits, so no matrix product here.
        places = torch.tensor(PATCHES, device=views.device)
        powers = torch.tensor([3**i for i in range(8)], device=views.device)
        standing = own[:, :32].long() + 2 * own[:, 64:96].long()
        case = (standing[:, places] * powers).sum(2) + CASES * torch.arange(len(PATCHES), device=views.device)
        if plan["tables"] == 1:
            entry = (case * BUCKETS + k[:, None]).flatten()
            found = step(w["tables"], Q_TABLE)[:, entry, 0]
            result = result + found.reshape(members, batch, -1).sum(2)
        else:
            vectors = step(w["tables"], Q_IN * Q_WEIGHT)[:, case.flatten()]
            vectors = vectors.reshape(members, batch, len(PATCHES), -1).sum(2)

    if plan["units"]:
        units = byte(hidden) @ step(w["before"], Q_WEIGHT) + step(w["before bias"], Q_IN * Q_WEIGHT)
        units = units.float().unflatten(2, (BUCKETS, -1))
        if plan["tables"] == 2:
            units = units + vectors[:, :, None]
        size = units.shape[3]
        sums = units.gather(2, k[None, :, None, None].expand(members, -1, 1, size))[:, :, 0]  # (members, batch, units)
        if plan["centre"]:
            sums = sums + before_centre[0].float()
        units = down(sums.clamp(0, 1), Q_IN)
        # The weights behind them are few: one row for each position is cheap.
        after = step(w["after"], Q_LAST).reshape(members, BUCKETS, -1)[:, k]
        result = result + (units * after).sum(2)
        for i in range(plan["stack"]):
            # What goes on is the mean of the sums so far and of what the layer makes of them.
            if i:
                layer = step(w[f"stack {i}"], Q_WEIGHT).reshape(members, BUCKETS, 2 * size, size)
                every = torch.einsum("mbu,mkut->mbkt", active, layer).float()  # noqa: F821 (made in the turn before)
                added = every.gather(2, k[None, :, None, None].expand(members, -1, 1, size))[:, :, 0]
                sums = down((sums + added) / 2, Q_IN)
            at = slice(i * BUCKETS * 2 * size, (i + 1) * BUCKETS * 2 * size)
            bias = step(w["stack bias"][:, :, at], Q_IN).reshape(members, BUCKETS, 2 * size)[:, k]
            square_of, line = (torch.cat([sums, sums], 2) + bias).chunk(2, 2)
            active = torch.cat([squared(square_of.clamp(-1, 1)), down(line.clamp(0, 1), Q_IN)], 2)
            end = step(w["end"][:, :, at], Q_LAST).reshape(members, BUCKETS, 2 * size)[:, k]
            result = result + (active * end).sum(2)

    if plan["board"]:
        filters, around = plan["board"], torch.tensor(NEIGHBOURS, device=views.device)

        def near(x):
            """(members, batch, 32, n) to (members, batch * 32, 5 * n): every square with its neighbours."""
            x = torch.cat([x, torch.zeros_like(x[:, :, :1])], 2)
            return x[:, :, around].reshape(len(x), batch * 32, -1)

        pieces = own.reshape(batch, 4, 32).transpose(1, 2)[None]
        x = near(pieces) @ w["stem"]
        x = x.reshape(members, batch, 32, filters) + w["places"].reshape(members, 1, 32, filters)
        for i in range(BLOCKS):
            y = torch.relu(near(x) @ w[f"across {i}"] + w[f"across bias {i}"]) @ w[f"inside {i}"]
            x = x + y.reshape(members, batch, 32, filters)
        x = torch.relu(x.reshape(members, batch, 32 * filters) @ w["gather"] + w["gather bias"]) @ w["head"]
        result = result + x.float().gather(2, k[None, :, None].expand(members, -1, 1))[..., 0]
    return result


def extras_names(plan):
    names = []
    if plan["units"]:
        names += ["before", "before bias", "after"]
    if plan["stack"]:
        names += [*(f"stack {i}" for i in range(1, plan["stack"])), "stack bias", "end"]
    if plan["centre"]:
        names += ["centre", "centre bias", *(["before centre"] if plan["units"] else [])]
    if plan["tables"]:
        names += ["tables"]
    if plan["board"]:
        names += ["stem", "places"]
        for i in range(BLOCKS):
            names += [f"across {i}", f"across bias {i}", f"inside {i}"]
        names += ["gather", "gather bias", "head"]
    return names


LIMITS = {"before": WEIGHT_LIMIT, "after": LAST_LIMIT, "end": LAST_LIMIT, "centre": CENTRE_LIMIT}
LIMITS |= {f"stack {i}": WEIGHT_LIMIT for i in range(1, 9)}


def fit_first(names, weights, buckets=BUCKETS):
    """Keeps what the engine adds up in 8 bits within them: a weight `before` of a number of pieces and one `before centre`. The
    second gives way. Without this the sums grow with the steps, and the engine plays another network than was trained: after
    600,000 steps it lost 3.5 to 4% more than the trained weights. `weights` are those of `names`; only the first `buckets` count."""
    w = dict(zip(names, weights, strict=True))
    if "before centre" not in w:
        return
    before = w["before"].detach().unflatten(2, (BUCKETS, -1))[:, :, :buckets]
    low, high = -WEIGHT_LIMIT - before.amin(2, keepdim=True), WEIGHT_LIMIT - before.amax(2, keepdim=True)
    centre = w["before centre"].detach().unflatten(2, (HELD, -1))
    centre.copy_(centre.maximum(low).minimum(high))


def adamw(weights, means, squares, batch, rate, decays, steps):
    """The step of the recipe's Group in one pass over the memory instead of a dozen. `rate`, on the device, and `decays`, a
    list as torch wants it, have a number for each member. Torch counts the steps in tensors: they are made anew from `steps`
    each time, so that a group is still nothing but its weights, moments and `steps`."""
    import torch
    from torch.optim.adamw import adamw

    size = torch.full((), float(batch), device=rate.device)  # torch divides the gradients by it
    for i, (lr, decay) in enumerate(zip(rate.flatten(), decays, strict=True)):
        of = lambda tensors: [t[i] for t in tensors]
        before = list(torch.full((len(weights),), steps - 1.0, device=rate.device))  # torch adds the step that it makes
        adamw(of(weights), of([w.grad for w in weights]), of(means), of(squares), [], before, lr=lr, weight_decay=decay,
              beta1=0.9, beta2=0.999, eps=1e-8, amsgrad=False, maximize=False, fused=True, grad_scale=size)
    for w in weights:
        w.grad = None


def load_recipe(path, plans):
    """Recipe 4 for the designs of one group, `plans` by name, and with a clock that counts steps."""
    import torch

    spec = importlib.util.spec_from_file_location("recipe4", path)
    recipe = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(recipe)
    recipe.SETTINGS["DESIGN"] = None
    plan = {key: max(p[key] for p in plans.values()) for key in PLAIN}
    if any({**p, "units": 0} != {**plan, "units": 0} for p in plans.values()):
        raise ValueError("designs of a group may differ in the number of units only")

    def value(weights, rounding, views, k):
        """Like that of the recipe. `rounding` is not used: ROUND is 0 for all."""
        return forward(plan, weights, views, k)

    class Group(recipe.Group):
        def __init__(self, members, device):
            super().__init__(members, device)
            self.designs = [plans[c["DESIGN"]] for _, c in members]
            single = [extras(plan, seed) for seed, _ in members]
            self.names = list(single[0])
            self.first_buckets = BUCKETS  # for `fit_first`; a network for endings alone needs less
            assert self.names == extras_names(plan)
            extra = [torch.stack([s[n] for s in single]).to(device).requires_grad_() for n in self.names]
            self.weights += extra
            for moments in (self.mean, self.square):
                moments += [torch.zeros_like(w) for w in extra]
            self.average += [w.detach().clone() for w in extra]
            self.decays = [float(c["WEIGHT_DECAY"]) for _, c in members]
            # Units that a smaller member does not have never leave zero.
            sizes = torch.tensor([d["units"] for d in self.designs], device=device)
            self.on = (torch.arange(plan["units"], device=device) < sizes[:, None]).repeat(1, BUCKETS)[:, None].float()

        def initial(self, seed):
            columns, bias, output, output_bias = super().initial(seed)
            copies = 4 if plan["kings"] else 1  # nobody has kings, we, the opponent, both
            return columns, bias, output.repeat(1, copies), output_bias.repeat(1, copies)

        @torch.no_grad()
        def step(self, progress, batch):
            everything = self.weights
            self.weights = everything[:4]
            super().step(progress, batch)  # zips, so it leaves the other moments alone
            self.weights = everything
            if plan["centre"]:
                limit = harness.OUTPUT_LIMIT - CENTRE_LIMIT
                everything[2].clamp_(-limit, limit)
            rate = self.lr * (self.lr_end / self.lr) ** progress
            if plan["board"]:
                rate = rate / 2  # it is deep and has nothing that keeps its numbers in order
            adamw(self.weights[4:], self.mean[4:], self.square[4:], batch, rate, self.decays, self.steps)
            for name, w in zip(self.names, self.weights[4:]):
                if name in LIMITS:
                    w.clamp_(-LIMITS[name], LIMITS[name])
                if name == "tables":
                    limit = TABLE_LIMIT if plan["tables"] == 1 else VECTOR_LIMIT
                    w.clamp_(-limit, limit)
                if name == "after":
                    w.mul_(self.on)
            fit_first(self.names, self.weights[4:], self.first_buckets)

        def export(self, paths):
            """Weights in floats; for a plain network also the engine's file."""
            weights = [w.detach().cpu().numpy() for w in self.average]
            for i, (path, design) in enumerate(zip(paths, self.designs)):
                w = dict(zip(["columns", "bias", "output", "output bias", *self.names], (x[i] for x in weights)))
                if design["units"] < plan["units"]:
                    keep = np.tile(np.arange(plan["units"]) < design["units"], BUCKETS)
                    w = {n: x[:, keep] if n in ("before", "before bias", "after") else x for n, x in w.items()}
                w = [x for n, x in w.items() if n not in self.names or n in extras_names(design)]
                np.savez(Path(path).with_suffix(".design.npz"), *w, plan=json.dumps(design))
            plain = [i for i, d in enumerate(self.designs) if d == {**PLAIN, "width": d["width"]}]
            if plain:
                whole, self.average = self.average, [w[plain] for w in self.average[:4]]
                super().export([paths[i] for i in plain])
                self.average = whole

    class Steps:
        """In place of `harness.Clock`: progress by steps, so that all networks get equally many."""

        def __init__(self, steps):
            self.steps, self.done, self.start = steps, -20, time.monotonic()

        def progress(self):
            self.done += 20  # the recipe asks once for every 20
            if self.done >= self.steps:
                print(f"speed {self.done / (time.monotonic() - self.start):.2f} steps per second", flush=True)
            return min(self.done / self.steps, 1.0)

    recipe.value, recipe.Group, harness.Clock = value, Group, Steps
    return recipe


def read_exact(path):
    """The plan and the weights of a .design.npz of `export`, as `read_engine_file` gives those of an engine file."""
    with np.load(path) as f:
        return json.loads(str(f["plan"])), [f[f"arr_{i}"] for i in range(len(f.files) - 1)]


def values(path, records, rounded=True, chunk=8192):
    """Evaluation of a network of `export`, in the engine's points, for every record."""
    import torch

    plan, weights = read_exact(path)
    weights = [torch.from_numpy(w.astype(np.float32))[None] for w in weights]
    if not all(torch.isfinite(w).all() for w in weights):
        raise ValueError("weights are not finite")
    found = []
    for at in range(0, len(records), chunk):
        part = records[at : at + chunk]
        k = np.minimum((harness.piece_counts(part) - 1) // 4, BUCKETS - 1)
        views = torch.from_numpy(np.concatenate(list(harness.features(part))))
        with torch.no_grad():
            found.append(forward(plan, weights, views, torch.from_numpy(k), rounded)[0].numpy() * harness.SCALE)
    return np.trunc(np.concatenate(found))


def engine_file(path, out):
    """Turns a network of `export` into a file for the engine, see shashki/src/eval/deep.rs. For the designs it can play:
    `deeper`, with or without `centre`."""
    with np.load(path) as f:
        plan = json.loads(str(f["plan"]))
        names = ["columns", "bias", "output", "output bias", *extras_names(plan)]
        w = {n: f[f"arr_{i}"].astype(np.float64) for i, n in enumerate(names)}
    if plan not in ({**DESIGNS["deeper"], "width": plan["width"], "centre": c} for c in (0, 1)):
        raise ValueError(f"the engine cannot play {plan}")
    if not all(np.isfinite(x).all() for x in w.values()):
        raise ValueError("weights are not finite")
    units, stack, centre, inputs = plan["units"], plan["stack"], plan["centre"], 2 * plan["width"]
    cases = HELD if centre else 1
    # The engine numbers the cases by the squares in ascending order.
    order = np.argsort(CENTRE)
    case = sum((np.arange(HELD) >> int(i) & 1) << bit for bit, i in enumerate(order))  # ours -> the engine's
    ours = np.argsort(case)

    def whole(values, scale, kind):
        values = np.rint(values * scale)
        limits = np.iinfo(kind)
        if values.min() < limits.min or values.max() > limits.max:
            raise ValueError(f"a weight does not fit {kind}")
        return values.astype(kind)

    q = harness.QA * harness.QB
    parts = [whole(w["columns"], harness.QA, "<i2"), whole(w["bias"], harness.QA, "<i2")]
    parts += [whole(w["output"].T, harness.QB, "<i2")]  # by bucket, then by view and accumulator
    if centre:
        parts += [whole(w["centre"].T[ours], harness.QB, "<i2")]
    parts += [whole(w["output bias"], q, "<i4")]
    if centre:
        parts += [whole(w["centre bias"][0, ours], q, "<i4")]
    by_set = lambda x: x.reshape(inputs, -1, units).transpose(1, 0, 2)
    before = np.rint(by_set(w["before"]) * Q_WEIGHT)
    if centre:
        # `fit_first` keeps their sums within 8 bits, but networks from before it have larger ones. The engine only uses the sums:
        # what is too much for one goes to the other, as far as that has room, and what fits neither is clipped, as the engine would.
        more = np.rint(by_set(w["before centre"])[ours] * Q_WEIGHT)
        moved = np.maximum(more.max(0) - 127, 0) + np.minimum(more.min(0) + 128, 0)
        moved = np.clip(moved, np.minimum(-128 - before.min(0), 0), np.maximum(127 - before.max(0), 0))
        wanted = before[:, None] + more
        before, more = np.clip(before + moved, -128, 127), np.clip(more - moved, -128, 127)
        if changed := int((np.clip(before[:, None] + more, -128, 127) != wanted).sum()):
            print(f"{Path(out).name}: {changed} of {wanted.size} sums of first weights clipped to 8 bits", flush=True)
            if changed > wanted.size / 10_000:
                print("WARNING: the engine will play another network than was trained. The .design.npz beside it has the real weights.", flush=True)
    parts += [whole(before, 1, "i1")]
    if centre:
        parts += [whole(more, 1, "i1")]
    parts += [whole(w["before bias"], Q_IN * Q_WEIGHT, "<i4"), whole(w["after"], Q_LAST, "i1")]
    parts += [whole(w[f"stack {i}"], Q_WEIGHT, "i1") for i in range(1, stack)]
    stack_bias = whole(w["stack bias"], Q_IN, "<i2")
    if np.abs(stack_bias.astype(np.int32)).max() > STACK_BIAS_LIMIT:
        raise ValueError(f"a bias of the later layers is beyond the engine's limit of ±{STACK_BIAS_LIMIT / Q_IN:.1f}")
    parts += [stack_bias, whole(w["end"], Q_LAST, "i1")]
    header = b"SHNN0002" + np.array([harness.INPUTS, plan["width"], BUCKETS, cases], "<u4").tobytes()
    Path(out).write_bytes(header.ljust(64, b"\0") + b"".join(x.tobytes() for x in parts))


def read_engine_file(path):
    """The inverse of `engine_file`: the plan and the weights, in floats and in the order of `export`, of an engine file
    of a deep network (SHNN0002). Writing them again with `engine_file` gives the same bytes."""
    raw = Path(path).read_bytes()
    if raw[:8] != b"SHNN0002":
        raise ValueError(f"{path} is not a deep network")
    inputs, width, buckets, cases = (int(x) for x in np.frombuffer(raw, "<u4", 4, 8))
    if inputs != harness.INPUTS or buckets != BUCKETS or cases not in (1, HELD):
        raise ValueError(f"{path}: unexpected header {inputs, width, buckets, cases}")
    centre = int(cases == HELD)
    plan = {**DESIGNS["deeper"], "width": width, "centre": centre}
    units, stack, both = plan["units"], plan["stack"], 2 * width
    at = 64

    def take(kind, shape, scale):
        nonlocal at
        count = int(np.prod(shape))
        values = np.frombuffer(raw, kind, count, at).reshape(shape)
        at += values.nbytes
        return values.astype(np.float64) / scale

    order = np.argsort(CENTRE)
    case = sum((np.arange(HELD) >> int(i) & 1) << bit for bit, i in enumerate(order))  # ours -> the engine's
    q = harness.QA * harness.QB
    w = {"columns": take("<i2", (inputs, width), harness.QA), "bias": take("<i2", (1, width), harness.QA)}
    w["output"] = take("<i2", (BUCKETS, both), harness.QB).T
    if centre:
        w["centre"] = take("<i2", (HELD, both), harness.QB)[case].T
    w["output bias"] = take("<i4", (1, BUCKETS), q)
    if centre:
        w["centre bias"] = take("<i4", (HELD,), q)[case][None]
    # `by_set` turned (2 * width, sets * units) into (sets, 2 * width, units).
    from_sets = lambda x: x.transpose(1, 0, 2).reshape(both, -1)
    w["before"] = from_sets(take("i1", (BUCKETS, both, units), Q_WEIGHT))
    if centre:
        w["before centre"] = from_sets(take("i1", (HELD, both, units), Q_WEIGHT)[case])
    w["before bias"] = take("<i4", (1, BUCKETS * units), Q_IN * Q_WEIGHT)
    w["after"] = take("i1", (1, BUCKETS * units), Q_LAST)
    for i in range(1, stack):
        w[f"stack {i}"] = take("i1", (BUCKETS * 2 * units, units), Q_WEIGHT)
    w["stack bias"] = take("<i2", (1, stack * BUCKETS * 2 * units), Q_IN)
    w["end"] = take("i1", (1, stack * BUCKETS * 2 * units), Q_LAST)
    if at != len(raw):
        raise ValueError(f"{path}: {len(raw) - at} bytes left over")
    names = ["columns", "bias", "output", "output bias", *extras_names(plan)]
    return plan, [w[n] for n in names]


def from_engine_file(path, out):
    """`read_engine_file` saved as `export` saves a network, for `engine_file` or to train on."""
    plan, weights = read_engine_file(path)
    np.savez(out, *weights, plan=json.dumps(plan))
    return plan


def judge(path, holdout):
    """Losses as the lab counts them, for rounded weights, and the loss without rounding."""
    records = np.fromfile(holdout, harness.RECORD)
    result, exact = (score(values(path, records, rounded=r), holdout) for r in (True, False))
    return {**result, "unrounded_loss": exact["loss"]}


LOCK = threading.Lock()


def score(points, holdout):
    """`harness.score` for evaluations that are known already."""
    with LOCK:  # networks of two GPUs may be ready at the same time
        original = harness.evaluations
        try:
            harness.evaluations = lambda *_: points
            return harness.score(None, None, holdout)
        finally:
            harness.evaluations = original


def jobs():
    """Groups to train, lists of (design, seed), the most important first."""
    seeds = lambda kind, pair: pair[:1] if kind == (CEILING,) else pair
    return [[(name, seed) for name in kind for seed in seeds(kind, pair)] for kind in KINDS for pair in PAIRS]


def kind(members):
    return tuple(dict.fromkeys(name for name, _ in members))


def train(recipe, manifest, members, steps, folder, device, limit):
    """One group in a process of its own. Returns the network files and the output."""
    folder.mkdir(parents=True, exist_ok=True)
    outs = [folder / f"{name.replace(' ', '-')}-s{seed}.bin" for name, seed in members]
    listed = [
        {"seed": seed, "set": {**SETTINGS, "HIDDEN": DESIGNS[name]["width"], "DESIGN": name}, "out": str(out)}
        for (name, seed), out in zip(members, outs)
    ]
    (folder / "members.json").write_text(json.dumps(listed))
    (folder / "designs.json").write_text(json.dumps({name: DESIGNS[name] for name, _ in members}))
    command = [sys.executable, str(LAB / "designs.py"), "train", str(recipe), str(folder / "designs.json")]
    command += ["--data", str(manifest), "--members", str(folder / "members.json")]
    command += ["--seconds", str(steps), "--device", device.split(":")[0]]
    environment = {**os.environ, "PYTHONPATH": os.pathsep.join(filter(None, [str(LAB), os.environ.get("PYTHONPATH")]))}
    environment.pop("HF_TOKEN", None)
    if ":" in device:
        environment |= {"CUDA_VISIBLE_DEVICES": device.split(":")[1], "OMP_NUM_THREADS": "1"}
    log = folder / "log.txt"
    with open(log, "w") as output:
        status = subprocess.run(command, stdout=output, stderr=subprocess.STDOUT, env=environment, timeout=limit).returncode
    text = log.read_text()
    if status:
        raise RuntimeError(f"training ended with status {status}:\n{text[-3000:]}")
    return [out.with_suffix(".design.npz") for out in outs], text


def interval(x):
    """Mean and half of its 95% interval (Student's t)."""
    x, t = np.asarray(x, float), {2: 12.71, 3: 4.30, 4: 3.18, 5: 2.78, 6: 2.57, 7: 2.45, 8: 2.36}
    return float(x.mean()), float(t.get(len(x), 1.96) * x.std(ddof=1) / math.sqrt(len(x))) if len(x) > 1 else math.inf


def verdict(results):
    """`results`: {(design, seed): scores}. Returns lines to print and the designs worth building."""

    def gains(name, part):
        """Percent by which the loss is below that of the twin, {seed: gain}."""
        seeds = [s for n, s in results if n == name and (BASE, s) in results]
        return {s: 100 * (1 - results[name, s][part] / results[BASE, s][part]) for s in seeds}

    lines = [f"Loss below the plain network (width {PLAIN['width']}), in percent, with 95% intervals", ""]
    lines.append(f"{'design':<12}{'seeds':>6}{'all':>16}{'games':>16}{'searches':>16}{'not rounded':>16}")
    good = []
    for name in DESIGNS:
        if name == BASE or not gains(name, "loss"):
            continue
        cells = [interval([*gains(name, p).values()]) for p in ("loss", "game_loss", "visited_loss", "unrounded_loss")]
        shown = "".join(f"{f'{m:+.1f}' + (f' ± {e:.1f}' if e < 10 else ''):>16}" for m, e in cells)
        lines.append(f"{name:<12}{len(gains(name, 'loss')):>6}{shown}")
        if name in (WIDE, CEILING):
            continue
        # In searches too: that is what a network is asked about in a game.
        margins = []
        for part in ("loss", "visited_loss"):
            mine, bar = gains(name, part), gains(BASE if name in FREE else WIDE, part)
            margins.append(interval([g - bar[s] for s, g in mine.items() if s in bar]))
        if all(mean > error for mean, error in margins):
            good.append(name)
    lines.append("")
    if good:
        lines.append(f"GO: {', '.join(good)}. Build the best into the engine, measure its speed, then play matches.")
        lines.append(f"({' and '.join(FREE)} cost no time and only had to beat the plain network; the others had to beat {WIDE}.)")
    else:
        lines.append(f"STOP: no design clearly beats {WIDE}, which won no match. Leave the engine as it is.")
    if found := gains(CEILING, "loss"):
        lines.append(f"The ceiling is {np.mean([*found.values()]):+.1f}%: about what a far larger network gets from these labels.")
    return lines, good


def choose(todo, hours, devices, limit):
    """The first groups of `todo` that fit into `limit` hours, and how long they take. `hours` by kind of group."""
    chosen = [m for m in todo if kind(m) in hours]
    while chosen:
        ends = [0.0] * devices
        for h in sorted((hours[kind(m)] for m in chosen), reverse=True):
            ends[ends.index(min(ends))] += h
        if max(ends) <= limit:
            return chosen, max(ends)
        # A design without all of its seeds would say little, so its groups go together.
        last = kind(chosen[-1])
        chosen = [m for m in chosen if kind(m) != last]
    return [], 0.0


def each(tasks, devices, action):
    """Runs `action(task, device)` for all tasks, one at a time on each device."""
    waiting = queue.Queue()
    for task in tasks:
        waiting.put(task)

    def work(device):
        while True:
            try:
                task = waiting.get_nowait()
            except queue.Empty:
                return
            try:
                action(task, device)
            except Exception as e:  # a design that fails must not cost the others
                print(f"FAILED on {device}: {task}\n{e}", flush=True)

    threads = [threading.Thread(target=work, args=(d,)) for d in devices]
    [t.start() for t in threads]
    [t.join() for t in threads]


def run(a):
    import torch
    from hub import open_hub

    began, out, hub = time.monotonic(), Path(a.out), open_hub(a.hub, "/tmp/designs-hub")
    out.mkdir(parents=True, exist_ok=True)
    devices = a.devices or [f"cuda:{i}" for i in range(torch.cuda.device_count())]
    if not devices:
        raise SystemExit("no GPU: choose the accelerator GPU T4 x2")
    recipe, bench = hub.fetch(RECIPE), hub.fixed_json(BENCH)
    if hashlib.sha256(Path(recipe).read_bytes()).hexdigest()[:12] != RECIPE_HASH:
        raise SystemExit("not the recipe 4 that this was written for")
    files = {g: [str(hub.fetch(p)) for p in paths] for g, paths in bench["train"].items()}
    holdout, manifest = hub.fetch(bench["holdout"]), out / "manifest.json"
    manifest.write_text(json.dumps(files))
    print(f"{sum(map(len, files.values()))} files of training data, {len(devices)} GPUs", flush=True)

    # Each kind of group for a moment: numbers of 16 bits could overflow, and how long will it all take?
    small, hours = out / "small.json", {}
    small.write_text(json.dumps({g: paths[-1:] for g, paths in list(files.items())[-1:]}))

    def attempt(members, device):
        name = "-".join(kind(members)).replace(" ", "")
        nets, text = train(recipe, small, members, TRIAL, out / "trial" / name, device, 1800)
        losses = [judge(net, holdout)["loss"] for net in nets]
        speed = float(text.split("speed ")[1].split()[0])
        hours[kind(members)] = STEPS / speed / 3600 + LOADING
        print(f"trial of {', '.join(kind(members))}: {speed:.0f} steps per second, losses {np.round(losses, 4)}", flush=True)

    each({kind(m): m for m in jobs()}.values(), devices, attempt)
    left = a.hours - (time.monotonic() - began) / 3600
    chosen, total = choose(jobs(), hours, len(devices), left)
    names = list(dict.fromkeys(n for m in chosen for n in kind(m)))
    if BASE not in names or WIDE not in names:
        raise SystemExit(f"not even the first groups fit into {left:.1f} hours, or their trial failed")
    print(f"training {', '.join(names)} in about {total:.1f} hours", flush=True)
    if missing := [n for n in DESIGNS if n not in names]:
        print(f"LEFT OUT, failed or no time: {', '.join(missing)}", flush=True)

    results = {}

    def work(members, device):
        folder = out / "-".join([*kind(members), f"s{members[0][1]}"]).replace(" ", "")
        nets, text = train(recipe, manifest, members, STEPS, folder, device, 3600 * a.hours)
        for member, net in zip(members, nets):
            results[member] = judge(net, holdout)
        print(f"{', '.join(kind(members))} on {device}, {(time.monotonic() - began) / 60:.0f} minutes\n{text}", flush=True)
        with LOCK:
            listed = [{"design": n, "seed": s, **r} for (n, s), r in sorted(dict(results).items())]
            (out / "results.json").write_text(json.dumps({"steps": STEPS, "designs": DESIGNS, "results": listed}, indent=1))

    each(sorted(chosen, key=lambda m: -hours[kind(m)]), devices, work)
    if missing := [m for group in chosen for m in group if m not in results]:
        print(f"WITHOUT RESULT: {missing}", flush=True)
    lines, _ = verdict(results)
    (out / "verdict.txt").write_text("\n".join(lines) + "\n")
    print("\n".join(lines), flush=True)


def notebook(a):
    """A notebook that holds these sources. It names the hub, so it stays out of the repository."""
    packed = io.BytesIO()
    with tarfile.open(fileobj=packed, mode="w:gz") as tar:
        for name in ("designs.py", "harness.py", "hub.py"):
            tar.add(LAB / name, name)
    name = json.loads((LAB / ".lab.json").read_text())["hub"]
    about = (
        "# Shashki: which network design is worth building?\n\nTraining only. Reads the lab's data, writes nothing to the hub.\n\n"
        "Before the run: **Internet** on, accelerator **GPU T4 x2**, and the secret `HF_TOKEN` attached under Add-ons, "
        "Secrets. Then **Save Version, Save & Run All**. The last lines say GO or STOP."
    )
    code = f"""HUB = {name!r}
SOURCES = {base64.b64encode(packed.getvalue()).decode()!r}

import base64, io, os, subprocess, sys, tarfile
from kaggle_secrets import UserSecretsClient

os.environ["HF_TOKEN"] = UserSecretsClient().get_secret("HF_TOKEN")
packages, source = "/tmp/lab-packages", "/tmp/designs"
subprocess.run([sys.executable, "-m", "pip", "install", "-q", "--no-warn-conflicts", "--target", packages, "huggingface_hub>=2.7,<3"], check=True)
os.environ["PYTHONPATH"] = os.pathsep.join(filter(None, [packages, os.environ.get("PYTHONPATH")]))
os.makedirs(source, exist_ok=True)
with tarfile.open(fileobj=io.BytesIO(base64.b64decode(SOURCES))) as tar:
    tar.extractall(source, filter="data")
job = subprocess.Popen(
    [sys.executable, "-u", source + "/designs.py", "run", "--hub", HUB, "--out", "/kaggle/working"],
    stdout=subprocess.PIPE, stderr=subprocess.STDOUT, text=True,
)
for line in job.stdout:
    print(line, end="", flush=True)
assert job.wait() == 0, "failed, see above"
"""
    cells = [
        {"cell_type": "markdown", "id": "about", "metadata": {}, "source": about.splitlines(True)},
        {"cell_type": "code", "id": "run", "metadata": {}, "source": code.splitlines(True), "outputs": [], "execution_count": None},
    ]
    kernel = {"kernelspec": {"display_name": "Python 3", "language": "python", "name": "python3"}}
    out = Path(a.out)
    out.parent.mkdir(parents=True, exist_ok=True)
    out.write_text(json.dumps({"cells": cells, "metadata": kernel, "nbformat": 4, "nbformat_minor": 5}, indent=1))
    print(out)


if __name__ == "__main__":
    if sys.argv[1:2] == ["train"]:  # the rest is the command line of a recipe
        path, plans = sys.argv[2], json.loads(Path(sys.argv[3]).read_text())
        del sys.argv[1:4]
        load_recipe(path, plans).main()
    else:
        parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
        commands = parser.add_subparsers(dest="command", required=True)
        p = commands.add_parser("run")
        p.add_argument("--hub", required=True)
        p.add_argument("--out", required=True)
        p.add_argument("--devices", nargs="*", help="all GPUs if not given")
        p.add_argument("--hours", type=float, default=5, help="designs that do not fit into this are left out")
        p = commands.add_parser("notebook")
        p.add_argument("--out", default=str(LAB.parent / "local-training" / "designs.ipynb"))
        args = parser.parse_args()
        globals()[args.command](args)
