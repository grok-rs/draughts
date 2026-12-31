"""The fixed part of training: data, the network file format and the score.

Recipes import this module and must not change it. A recipe is judged by
`score`, which runs the exported network inside the engine on positions the
recipe never sees, so a better number cannot come from the training program
grading itself.
"""

import argparse
import json
import math
import subprocess
import tempfile
import time
from pathlib import Path

import numpy as np

# The network format; must agree with shashki/src/eval/nnue.rs.
INPUTS = 128  # own men, own kings, enemy men, enemy kings on 32 squares
BUCKETS = 6
QA = 181  # scale of accumulators
QB = 128  # scale of output weights
SCALE = 200  # evaluation points per unit of output
SLOPE = SCALE / 100  # the engine's score s means sigmoid(s / 100) expected points
HIDDEN_LIMIT = 1260 / QA  # largest magnitude of hidden weights and biases
OUTPUT_LIMIT = 181 / QB  # largest magnitude of output weights

# selfplay/src/sample.rs: boards are turned so that the side to move is White.
RECORD = np.dtype(
    [("white", "<u4"), ("black", "<u4"), ("kings", "<u4"), ("score", "<i2"), ("result", "i1"), ("visited", "u1")]
)
# `visited`: 1 for a position that a search evaluated and no game reached. It has a score, but no result.


def sigmoid(x):
    # Beyond 60 the result is 0 or 1 anyway, and exp would overflow.
    return 1 / (1 + np.exp(-np.clip(x, -60, 60)))


def fit_unit(score, target):
    """The unit for which sigmoid(score / unit) predicts `target` best.

    Every generation has its own scale: the hand-written evaluation counts
    material, the networks count winning chances.
    """
    score, target = score.astype(np.float32), target.astype(np.float32)

    def loss(log_unit):
        return float(np.mean((sigmoid(score / np.float32(math.exp(log_unit))) - target) ** 2))

    grid = np.linspace(math.log(10), math.log(1000), 25)
    values = [loss(x) for x in grid]
    i = int(np.argmin(values))
    low, high = grid[max(i - 1, 0)], grid[min(i + 1, len(grid) - 1)]
    for _ in range(12):  # golden section would save evaluations, not lines
        a, b = low + (high - low) / 3, high - (high - low) / 3
        if loss(a) < loss(b):
            high = b
        else:
            low = a
    return math.exp((low + high) / 2)


class Data:
    """Training positions, kept on the device that trains.

    `white`, `black`, `kings`: int32 bitboards of N positions, White to move.
    `chance`: what the search thought of the position, as expected points.
    `points`: how the game ended, 1, 0.5 or 0.
    `visited`: which of them come from searches, not from games. They have no
    result; `points` repeats `chance`, so that any blend of the two is right.
    Only a recipe that asks for them gets them: the others, written before
    there were any, would take them for games.
    The last 1% of every file is `validation`, a slice of the same fields.
    """

    FIELDS = ("white", "black", "kings", "chance", "points")

    def __init__(self, manifest, device, searches=False):
        import torch

        groups = json.loads(Path(manifest).read_text())  # {generation: [files]}
        names = (*self.FIELDS, "visited")
        train, held = {f: [] for f in names}, {f: [] for f in names}
        for generation, files in groups.items():
            records = [np.fromfile(f, dtype=RECORD) for f in files]
            if not searches:
                records = [r[r["visited"] == 0] for r in records]
            sample = np.concatenate([r[:: max(1, len(files) * len(r) // 1_000_000)] for r in records])
            sample = sample[sample["visited"] == 0]
            unit = fit_unit(sample["score"], (sample["result"] + 1) / 2)
            counts = sum(map(len, records)), sum(int(np.count_nonzero(r["visited"])) for r in records)
            print(f"generation {generation}: {counts[0]} positions, {counts[1]} from searches, score unit {unit:.0f}", flush=True)
            for r in records:
                chance = sigmoid(r["score"].astype(np.float32) / unit).astype(np.float32)
                visited = r["visited"] != 0
                columns = {
                    "white": r["white"].astype(np.int32),
                    "black": r["black"].astype(np.int32),
                    "kings": r["kings"].astype(np.int32),
                    "chance": chance,
                    "points": np.where(visited, chance, (r["result"].astype(np.float32) + 1) / 2),
                    "visited": visited,
                }
                cut = len(r) - len(r) // 100
                for name, column in columns.items():
                    column = torch.from_numpy(column)
                    train[name].append(column[:cut].to(device))
                    held[name].append(column[cut:].to(device))
        for name in names:
            setattr(self, name, torch.cat(train.pop(name)))
        self.validation = {name: torch.cat(held[name]) for name in names}
        self.size = len(self.white)

    def batch(self, index):
        """The five fields at `index`, a tensor of positions or a slice."""
        return tuple(getattr(self, name)[index] for name in self.FIELDS)


def export(path, columns, bias, output, output_bias):
    """Writes a network file from float arrays.

    columns: (INPUTS, width), bias: (width,), output: (BUCKETS, 2, width) with
    the own view first, output_bias: (BUCKETS,). The width is a multiple of 64,
    at most 1024. Evaluation, in floats:

        hidden[view] = clamp(bias + sum of columns of the inputs that are on, 0, 1) ** 2
        value = SCALE * (sum(hidden * output[bucket]) + output_bias[bucket])
    """
    columns, bias, output, output_bias = (np.asarray(a, np.float64) for a in (columns, bias, output, output_bias))
    width = len(bias)
    if columns.shape != (INPUTS, width) or output.shape != (BUCKETS, 2, width) or output_bias.shape != (BUCKETS,):
        raise ValueError("wrong shapes")
    if width % 64 or not 64 <= width <= 1024:
        raise ValueError(f"the engine cannot use width {width}")
    if not all(np.isfinite(a).all() for a in (columns, bias, output, output_bias)):
        raise ValueError("weights are not finite")
    if max(np.abs(columns).max(), np.abs(bias).max()) > HIDDEN_LIMIT + 1e-6 or np.abs(output).max() > OUTPUT_LIMIT + 1e-6:
        raise ValueError("weights exceed HIDDEN_LIMIT or OUTPUT_LIMIT; clip them while training")
    weights = [np.rint(a).astype("<i2") for a in (columns * QA, bias * QA, output * QB)]
    if (np.abs(weights[2].astype(np.int64)).sum(axis=(1, 2)) * QA * QA).max() > 2**31 - 1:
        raise ValueError("output weights are so large in sum that the engine could overflow")
    biases = np.zeros(16, "<i4")
    biases[:BUCKETS] = np.rint(output_bias * QA * QB)
    header = b"SHNN0001" + np.array([INPUTS, width, BUCKETS], "<u4").tobytes()
    Path(path).write_bytes(header.ljust(64, b"\0") + b"".join(w.tobytes() for w in [*weights, biases]))
    # For `study`: what rounding costs.
    np.savez(Path(path).with_suffix(".npz"), columns=columns, bias=bias, output=output, output_bias=output_bias)


def arguments():
    """The command line every recipe is started with.

    `members` lists the networks to train, with a seed, settings and a file
    each. A recipe that only trains one uses `seed`, `settings` and `out`.
    """
    p = argparse.ArgumentParser()
    p.add_argument("--data", required=True, help="manifest of training files")
    p.add_argument("--out", help="network file to write")
    p.add_argument("--members", help="file with a list of {seed, set, out} instead of --seed, --set and --out")
    p.add_argument("--seconds", type=float, required=True, help="training time, without loading the data")
    p.add_argument("--seed", type=int, default=0)
    p.add_argument("--device", default="cuda")
    p.add_argument("--set", action="append", default=[], metavar="K=V", help="override a setting of the recipe")
    a = p.parse_args()
    if not a.members and not a.out:
        p.error("--out or --members is needed")
    a.settings = {k: json.loads(v) for k, v in (s.split("=", 1) for s in a.set)}
    one = [{"seed": a.seed, "set": a.settings, "out": a.out}]
    a.members = json.loads(Path(a.members).read_text()) if a.members else one
    return a


class Clock:
    """Progress through the time budget, from 0 to 1. Starts when created."""

    def __init__(self, seconds):
        self.start, self.seconds = time.monotonic(), seconds

    def progress(self):
        return min((time.monotonic() - self.start) / self.seconds, 1.0)


def evaluations(selfplay, network, data):
    """What the engine's static evaluation says about a file of positions."""
    with tempfile.TemporaryDirectory() as folder:
        out = Path(folder) / "values"
        command = [str(selfplay), "evaluate", "--data", str(data), "--out", str(out)]
        subprocess.run(command + (["--network", str(network)] if network else []), check=True)
        return np.fromfile(out, "<i2")


def score(selfplay, network, holdout):
    """How well a network predicts the holdout. Lower is better.

    The target is the mean of the game result and the verdict of a search ten
    times deeper than in the training data. The scale of the evaluation is
    fitted first, so only the order and the proportions of the values count.

    Positions from searches are compared with the deep search alone. They have
    the same weight as those from games, however many there are: in a match a
    network is asked about nothing but the former, and `game_loss` alone has
    gone down while the networks got weaker.

    Boards of up to six pieces do not count: in matches the tables play them, and a network of the big collection has never
    seen one. They made such networks look worse than those that they beat. Their error is `small_loss`.
    """
    records = np.fromfile(holdout, dtype=RECORD)
    visited = records["visited"] != 0
    values = evaluations(selfplay, network, holdout).astype(np.float32)
    points = (records["result"] + 1) / 2
    counts = piece_counts(records) > 6
    games = counts & ~visited
    if not games.any():
        raise ValueError(f"{holdout} has no position of a game with more than six pieces")
    deep = sigmoid(records["score"] / fit_unit(records["score"][games], points[games]))
    points = np.where(visited, deep, points)
    target = (points + deep) / 2
    unit = fit_unit(values[counts], target[counts])
    chance = sigmoid(values / unit)
    error = (chance - target) ** 2
    parts = {name: float(error[part].mean()) for name, part in (("game", games), ("visited", counts & visited)) if part.any()}
    return {
        "study": study(network, records, values, chance, target, points),
        "loss": sum(parts.values()) / len(parts),
        "game_loss": parts["game"],
        "visited_loss": parts.get("visited"),
        "small_loss": float(error[~counts].mean()) if not counts.all() else None,
        "result_loss": float(np.mean((chance - points)[games] ** 2)),
        "search_loss": float(np.mean((chance - deep)[games] ** 2)),
        "unit": unit,
    }


def read_network(path):
    """Weights of a network file as floats: columns, bias, output, output_bias."""
    raw = Path(path).read_bytes()
    width = int(np.frombuffer(raw, "<u4", 1, 12)[0])
    shapes = [(INPUTS, width), (width,), (BUCKETS, 2, width)]
    arrays, at = [], 64
    for shape, scale in zip(shapes, (QA, QA, QB)):
        count = int(np.prod(shape))
        arrays.append(np.frombuffer(raw, "<i2", count, at).reshape(shape) / scale)
        at += 2 * count
    return [*arrays, np.frombuffer(raw, "<i4", BUCKETS, at) / (QA * QB)]


def bits(boards):
    return np.unpackbits(np.ascontiguousarray(boards).view(np.uint8).reshape(-1, 4), axis=1).sum(1).astype(int)


def piece_counts(records):
    return bits(records["white"] | records["black"])


def piece_balance(records):
    """Men ahead, with a king as three."""
    return sum(
        sign * (bits(records[side]) + 2 * bits(records[side] & records["kings"]))
        for sign, side in ((1, "white"), (-1, "black"))
    )


def mixture(records):
    """In words: how uneven positions from games and from searches are."""
    parts = []
    for name, part in (("games", records[records["visited"] == 0]), ("searches", records[records["visited"] != 0])):
        if len(part):
            uneven, kings = (np.abs(piece_balance(part)) >= 2).mean(), (part["kings"] != 0).mean()
            parts.append(f"{name}: {len(part)}, {uneven:.0%} uneven, {kings:.0%} with kings")
    return "; ".join(parts)


def features(records):
    """Inputs that are on, for the side to move and for the opponent: (2, N, INPUTS)."""
    w, b, k = (records[f].astype(np.int64) for f in ("white", "black", "kings"))
    kinds = np.stack([w & ~k, w & k, b & ~k, b & k], 1)
    own = ((kinds[:, :, None] >> np.arange(32)) & 1).astype(np.float32)
    other = own[:, [2, 3, 0, 1]][:, :, ::-1]
    return np.stack([own.reshape(len(records), INPUTS), other.reshape(len(records), INPUTS)])


def study(network, records, values, chance, target, points, sample=20_000):
    """Where a network is wrong and how well it uses its weights.

    For understanding, not for judging: the judge is the match.
    """
    error = (chance - target) ** 2
    count = piece_counts(records)
    kings = records["kings"] != 0
    balanced = np.abs(target - 0.5) < 0.2
    groups = {f"{a}-{b} pieces": (count >= a) & (count <= b) for a, b in ((2, 6), (7, 12), (13, 18), (19, 24))}
    visited = records["visited"] != 0
    if visited.any():
        uneven = np.abs(piece_balance(records)) >= 2
        groups |= {"games": ~visited, "searches": visited, "searches, uneven": visited & uneven}
    groups |= {"with kings": kings, "men only": ~kings, "balanced": balanced, "decided": ~balanced}
    found = {
        "loss e-6": {name: float(1e6 * error[g].mean()) for name, g in groups.items() if g.any()},
        "share": {name: float(g.mean()) for name, g in groups.items()},
    }
    # When it expects 70% of the points, does it get them?
    chance, points = chance[~visited], points[~visited]
    bins = np.minimum((chance * 10).astype(int), 9)
    gaps = {i: (float(chance[bins == i].mean() - points[bins == i].mean()), (bins == i).mean()) for i in np.unique(bins)}
    found["too optimistic by"] = {f"at {10 * i}-{10 * i + 10}%": gap for i, (gap, _) in gaps.items()}
    found["calibration error"] = float(sum(abs(gap) * share for gap, share in gaps.values()))
    if network is None:
        return found
    some = records[:: max(1, len(records) // sample)]
    inputs = features(some)
    columns, bias, output, output_bias = read_network(network)
    sums = inputs @ columns.astype(np.float32) + bias.astype(np.float32)
    found["hidden units"] = {
        "never on": float((sums.max((0, 1)) <= 0).mean()),
        "always full": float((sums.min((0, 1)) >= 1).mean()),
        "on": float((sums > 0).mean()),
        "full": float((sums >= 1).mean()),
    }
    found["weights at the limit"] = {
        "hidden": float((np.abs(columns) > 0.995 * HIDDEN_LIMIT).mean()),
        "output": float((np.abs(output) > 0.995 * OUTPUT_LIMIT).mean()),
    }
    exact = Path(network).with_suffix(".npz")
    if exact.is_file():
        bucket = np.minimum((piece_counts(some) - 1) // 4, BUCKETS - 1)

        def run(columns, bias, output, output_bias):
            hidden = np.clip(inputs @ columns.astype(np.float32) + bias.astype(np.float32), 0, 1) ** 2
            return SCALE * (np.einsum("vnw,nvw->n", hidden, output[bucket]) + output_bias[bucket])

        with np.load(exact) as f:
            rounded = run(columns, bias, output, output_bias)
            full = run(*(f[k] for k in ("columns", "bias", "output", "output_bias")))
        found["rounding, points"] = float(np.abs(rounded - full).mean())
    return found
