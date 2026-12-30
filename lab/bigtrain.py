"""Trains the network of champion 6 on the big collection: more positions than a card can hold, in as many sessions as it takes.

    python bigtrain.py run --steps 600000 --passes 4 --seeds 0,1,2,3     the seeds are shared out to the cards of this machine
    python bigtrain.py run ... --resume                                  goes on where the session before had to stop
    python bigtrain.py pack --out run.py -- --steps ... --seeds ...      one file that does this as a Kaggle script

The design is `centre+deep` of designs.py, 512 wide, and it learns as recipe.py says. Only the source of the batches is new:
`harness.Data` holds all positions on the card, 700 million at most. Here the card holds a window of pieces of 4 million, and the
oldest is replaced by the next at an even pace, so that every piece is met PASSES times.

The files are the big-JOB-NN.zst of the collection, found anywhere below --input. A file is sorted by board, so a piece is every
n-th row of it and not a stretch. The files are shuffled once and for good, and --pieces takes the beginning of that list: a
smaller part lies inside a larger one. Nobody learns from the jobs in --held; the loss on some of their positions is reported.

When --hours are over, a session writes state-sSEEDS.pt to --out and ends; every hour it writes one, too. The next session gets that
file below --input or in --out, and the same arguments with --resume. It ends as a run that never stopped, but for the rounding,
which on a card is not twice the same.
"""

import argparse
import base64
import io
import json
import os
import queue
import subprocess
import sys
import tarfile
import threading
import time
from concurrent.futures import ThreadPoolExecutor
from pathlib import Path

import numpy as np

import designs
import harness

LAB = Path(__file__).resolve().parent
PIECE = 4_000_000  # positions; files are written in chunks of a little more than this
ROOM = 4_040_000  # rows kept for a piece
UNIT = 89.3  # score unit of champion 5 at 5,000 nodes, which plays the games: `harness.fit_unit` on 12 million positions of six jobs
NAME = "centre+deep"
FIELDS = "white", "black", "kings"
began = time.monotonic()


def say(*words):
    print(f"{(time.monotonic() - began) / 60:6.1f}", *words, flush=True)


def hours():
    return (time.monotonic() - began) / 3600


# The files.


def unpack(path):
    """The 16 bytes of the records of a file as planes, (16, rows)."""
    import zstandard

    return np.frombuffer(zstandard.ZstdDecompressor().decompress(Path(path).read_bytes()), np.uint8).reshape(16, -1)


def rows_of(path):
    """Rows of a file, from the header of its zstd frame."""
    import zstandard

    with open(path, "rb") as f:
        return zstandard.frame_content_size(f.read(18)) // 16


def shards(folder, held):
    """Files to learn from in their order for good, and those of the jobs in `held`, by number. Every file once, wherever it lies."""
    found = {p.name: p for p in sorted(Path(folder).rglob("big-*.zst"))}
    job = lambda name: int(name.split("-")[1].removesuffix(".zst"))
    if missing := sorted(set(held) - {job(n) for n in found}):
        raise SystemExit(f"no file of the jobs {', '.join(map(str, missing))}, which are to be held back, below {folder}")
    names = [n for n in sorted(found) if job(n) not in held]
    order = np.random.default_rng(1226).permutation(len(names))
    return [found[names[i]] for i in order], [p for n, p in sorted(found.items()) if n not in names]


def pieces(files):
    """[(file, stride, offset)]: which rows make up each piece."""
    found = []
    for path in files:
        stride = max(1, round(rows_of(path) / PIECE))
        found += [(path, stride, i) for i in range(stride)]
    return found


def recipe_of(path):
    return path.stem.partition("-r")[2] or "1"


def boards(white, black, kings):
    """A number for each board."""
    mixed = (white.long() & 0xFFFFFFFF | black.long() << 32) * 0x1E3779B97F4A7C15
    return (mixed ^ (mixed >> 29) ^ (kings.long() & 0xFFFFFFFF)) * 0x3F58476D1CE4E5B9


# What the network learns from.


class Stream:
    """Pieces on the card. In each, positions of games come first and those from searches behind them."""

    def __init__(self, parts, device, window, loads, loaded=0, unseen=None):
        """`loads`: how many more pieces come in while training, beside those that fill the window. `loaded`: how many had come
        when a session before this one ended. The same ones are then in the same places again. `unseen`: positions as `held_back`
        gives them; `met` says which of them have been on the card, as many boards are in several jobs."""
        import torch

        self.wanted, self.back = boards(*unseen[:3]).unique(return_inverse=True) if unseen else (None, None)
        self.known = torch.zeros(len(self.wanted), dtype=torch.bool, device=device) if unseen else None
        self.torch, self.device, self.parts = torch, device, parts
        self.slots = min(window, len(parts))
        self.columns = {n: torch.zeros(self.slots, ROOM, dtype=torch.int32, device=device) for n in FIELDS}
        self.score = torch.zeros(self.slots, ROOM, dtype=torch.int16, device=device)
        self.result = torch.zeros(self.slots, ROOM, dtype=torch.int8, device=device)
        self.games = torch.zeros(self.slots, dtype=torch.int64, device=device)
        self.searches = torch.zeros(self.slots, dtype=torch.int64, device=device)
        self.loads = loads if len(parts) > self.slots else 0
        self.loaded = max(0, loaded - self.slots)
        self.waited = 0.0
        self.waiting = queue.Queue(maxsize=12)
        threading.Thread(target=self.read, args=(self.loaded, self.slots + self.loads), daemon=True).start()
        while self.loaded < max(self.slots, loaded):
            self.load()

    def read(self, first, end):
        """In a thread: unpacks pieces in their order, again and again."""
        try:
            path = planes = None
            for n in range(first, end):
                file, stride, offset = self.parts[n % len(self.parts)]
                if file != path:
                    path, planes = file, None  # room for the next
                    planes = unpack(file)
                self.waiting.put(np.array(planes[:, offset::stride]))
        except BaseException as e:  # the trainer must hear of it
            self.waiting.put(e)

    def load(self):
        """Puts the next piece in the place of the oldest one."""
        torch, begin = self.torch, time.monotonic()
        piece = self.waiting.get()
        self.waited += time.monotonic() - begin
        if isinstance(piece, BaseException):
            raise piece
        if piece.shape[1] > ROOM:
            raise ValueError(f"a piece of {piece.shape[1]} rows")
        planes = torch.from_numpy(piece).to(self.device)
        whole = lambda at: sum(planes[at + i].int() << 8 * i for i in range(4))
        visited = planes[15] != 0
        order = torch.cat([(~visited).nonzero()[:, 0], visited.nonzero()[:, 0]])
        slot, rows = self.loaded % self.slots, len(order)
        for i, name in enumerate(FIELDS):
            self.columns[name][slot, :rows] = whole(4 * i)[order]
        self.score[slot, :rows] = (planes[12].short() | planes[13].short() << 8)[order]
        self.result[slot, :rows] = planes[14].to(torch.int8)[order]
        self.searches[slot] = int(visited.sum())
        self.games[slot] = rows - self.searches[slot]
        self.loaded += 1
        if self.wanted is not None:
            shown = boards(*(self.columns[n][slot, :rows] for n in FIELDS))
            at = torch.searchsorted(self.wanted, shown).clamp(max=len(self.wanted) - 1)
            self.known[at[self.wanted[at] == shown]] = True

    def met(self):
        return self.known[self.back]

    def keep_up(self, progress):
        """Loads what is due when `progress` of the training is over."""
        while self.loaded < self.slots + int(self.loads * progress):
            self.load()

    def draw(self, count, random):
        """Places of `count` positions of games and then as many from searches: a piece, and a row of it."""
        torch, found = self.torch, []
        for first, many in ((torch.zeros_like(self.games), self.games), (self.games, self.searches)):
            slot = torch.randint(self.slots, (count,), device=self.device, generator=random)
            share = torch.rand(count, device=self.device, generator=random)
            row = (share * many[slot]).long().minimum(many[slot] - 1)
            found.append(slot * ROOM + first[slot] + row)
        return torch.cat(found)

    def batch(self, places):
        """What `inputs` of the recipe takes."""
        fields = [self.columns[n].view(-1)[places] for n in FIELDS]
        return fields_of(self.torch, *fields, self.score.view(-1)[places], self.result.view(-1)[places], len(places) // 2)


def fields_of(torch, white, black, kings, score, result, games):
    """If the first `games` positions are from games. The last field says how often each position is in the data: nobody counted."""
    chance = torch.sigmoid(score.float() / UNIT)
    visited = torch.arange(len(score), device=score.device) >= games
    return white, black, kings, chance, torch.where(visited, chance, (result.float() + 1) / 2), visited, torch.ones_like(chance)


def held_back(files, count, device):
    """At most `count` positions of games from these files and as many from searches, as `Stream.batch` gives them."""
    import torch

    found = np.concatenate([np.array(unpack(f)[:, ::16]) for f in files], 1).T.copy().view(harness.RECORD).reshape(-1)
    kinds = [np.flatnonzero(found["visited"] == 0), np.flatnonzero(found["visited"])]
    count, random = min(count, *map(len, kinds)), np.random.default_rng(5)
    part = found[np.concatenate([random.choice(kind, count, replace=False) for kind in kinds])]
    column = lambda name: torch.from_numpy(part[name].astype(np.int32)).to(device)
    return fields_of(torch, *map(column, (*FIELDS, "score", "result")), count)


# The training.


def train(a):
    """As `main` of the recipe, with batches of a Stream and a clock that counts steps."""
    import torch

    plan, seeds, out = {**designs.DESIGNS[NAME], "width": a.width}, a.seeds, Path(a.out)
    recipe = designs.load_recipe(LAB / "recipe.py", {NAME: plan})
    common = {**recipe.SETTINGS, **designs.SETTINGS, "HIDDEN": a.width, "DESIGN": NAME}
    if recipe.VISITED_SHARE != 0.5 or common["REPEATS"] or common["FACTORS"] or a.steps % 20:
        raise SystemExit("a batch is half from searches, all positions count the same, and steps come in twenties: not so here")
    device = torch.device("cuda" if torch.cuda.is_available() else "cpu")
    fast = device.type == "cuda"
    files, held = shards(a.input, a.held)
    if not files or not held:
        raise SystemExit(f"{len(files)} files to learn from and {len(held)} held back below {a.input}")
    parts = pieces(files)
    if a.pieces > len(parts):
        raise SystemExit(f"only {len(parts)} pieces")
    parts = parts[: a.pieces or None]
    loads = max(0, round(a.passes * len(parts)) - min(a.window, len(parts)))
    # What has to be the same when it goes on: with other files, or in another order, it would be another training.
    same = dict(seeds=seeds, steps=a.steps, passes=a.passes, window=a.window, width=a.width, batch=a.batch,
                pieces=[f"{path.name} {rows_of(path)} {stride} {offset}" for path, stride, offset in parts])
    name = "s" + "-".join(map(str, seeds))
    state = resumed(torch, a, name, same, device)

    exams = {kind: held_back([p for p in held if recipe_of(p) == kind], 262_144, device) for kind in sorted(set(map(recipe_of, held)))}
    data = Stream(parts, device, a.window, loads, state["loaded"] if state else 0, [torch.cat(x) for x in zip(*exams.values())])
    if state:
        data.known |= state["known"].to(device)
    by_recipe = {}
    for path in {p[0] for p in parts}:
        by_recipe[recipe_of(path)] = by_recipe.get(recipe_of(path), 0) + rows_of(path)
    say(f"{len(parts)} pieces of {len({p[0] for p in parts})} files,", ", ".join(f"{n / 1e6:.0f} million rows of recipe {k}" for k, n in sorted(by_recipe.items())))
    say(f"{data.slots} pieces on the card, {data.loads} more while training; held back: {', '.join(p.name for p in held)}")
    half = a.batch // 2

    group = recipe.Group([(seed, common) for seed in seeds], device)
    loss_of = torch.compile(recipe.losses) if fast else recipe.losses
    random = torch.Generator(device).manual_seed(seeds[0])

    def learn():
        with torch.autocast("cuda", torch.float16, enabled=fast and bool(common["HALF"])):
            loss = loss_of(group.weights, *group.about, *recipe.inputs(data.batch(data.draw(half, random))))
        loss.sum().backward()
        return loss.detach()

    @torch.no_grad()
    def loss_on(fields, some=None, weights=None):
        """Loss of the averaged weights, or of `weights`; every part has the mixture of a batch. `some`: only these positions."""
        middle, places = len(fields[0]) // 2, torch.arange(len(fields[0]), device=device)
        kinds = [part if some is None else part[some[part]] for part in (places[:middle], places[middle:])]
        check, sums = min(map(len, kinds)), 0
        if not check:
            return None
        for at in range(0, check, half):
            rows = torch.cat([kind[at : min(at + half, check)] for kind in kinds])
            sums = sums + recipe.losses(weights or group.average, *group.about, *recipe.inputs([f[rows] for f in fields]))
        return (sums / (2 * check)).tolist()

    def on_held(weights=None):
        """For each recipe the loss on all positions held back, and on those whose boards were in no piece so far. Only the second
        says how it is on boards that it does not know. `new`: how many of the positions from games and from searches these are."""
        found, at = {}, 0
        for kind, fields in exams.items():
            new = ~data.met()[at : at + len(fields[0])]
            at += len(new)
            share = [round(x.float().mean().item(), 3) for x in new.chunk(2)]
            found[kind] = dict(all=loss_on(fields, None, weights), unknown=loss_on(fields, new, weights), new=share)
        return found

    def told(found):
        line = lambda x: recipe.line(x) if x else "none"
        return "; ".join(f"recipe {k}: held {line(x['all'])}, unknown boards ({x['new'][0]:.0%} of games, {x['new'][1]:.0%} of searches) {line(x['unknown'])}" for k, x in found.items())

    def report(progress, mean):
        known = loss_on(data.batch(data.draw(max(len(f[0]) // 2 for f in exams.values()), torch.Generator(device).manual_seed(7))))
        row = dict(step=group.steps, loss=mean, trained=known, held=on_held(), waited=round(data.waited, 1), loaded=data.loaded)
        history.append(row)
        say(f"{progress:4.0%} step {group.steps} loss {recipe.line(mean)} trained {recipe.line(known)} waited {data.waited:.0f} s | {told(row['held'])}")
        (out / f"history-{name}.json").write_text(json.dumps({**same, "history": history}))

    tensors = lambda: dict(weights=group.weights, mean=group.mean, square=group.square, average=group.average)
    out.mkdir(parents=True, exist_ok=True)
    learn()  # compiles, which takes a while
    for w in group.weights:
        w.grad = None
    first, history, averaged = 0, [], 0.0
    random.manual_seed(seeds[0])
    if state:
        with torch.no_grad():
            for kind, own in tensors().items():
                for w, saved in zip(own, state[kind], strict=True):
                    w.copy_(saved)
        group.steps = first = state["steps"]
        history, averaged = state["history"], state["averaged"]
        random.set_state(state["random"].cpu())
        say(f"goes on after step {first} of {a.steps}")
        del state

    def save():
        """In one stroke, so that a session that is ended here leaves the state before."""
        path = out / f"state-{name}.pt"
        torch.save({**{k: [w.detach().cpu() for w in own] for k, own in tensors().items()}, "same": same, "steps": group.steps,
                    "loaded": data.loaded, "averaged": averaged, "history": history, "known": data.known.cpu(), "random": random.get_state()}, path.with_suffix(".part"))
        path.with_suffix(".part").replace(path)

    start, saved, reported = time.monotonic(), hours(), len(history)
    speed = lambda: (group.steps - first) / (time.monotonic() - start)
    for done in range(first, a.steps, 20):
        progress = done / a.steps
        # The next session may need the state, and a session that breaks loses an hour at most.
        if done > first and (hours() > a.hours or hours() - saved > 1 or done == a.stop):
            save()
            saved = hours()
            if hours() > a.hours or done == a.stop:
                say(f"stopped after step {done} of {a.steps}, {speed():.2f} steps a second. Go on with --resume")
                return
        data.keep_up(progress)
        total = 0
        for _ in range(20):
            total = total + learn()
            group.step(progress, a.batch)
        group.average_over(progress - averaged)
        averaged = progress
        mean = (total / 20 / a.batch).tolist()
        if progress * 10 >= reported:
            report(progress, mean)
            reported += 1
        if done == first + 1000:
            say(f"{speed():.2f} steps a second: {(a.steps - done) / speed() / 3600:.2f} hours to go")
    group.average_over(1 - averaged)
    report(1, mean)
    say(f"{speed():.2f} steps a second")
    nets = [out / f"p{len(parts)}-k{a.steps // 1000}-s{seed}.bin" for seed in seeds]
    group.export(nets)
    for net in nets:
        designs.engine_file(net.with_suffix(".design.npz"), net)
    # What will play is the file, with weights and values in integers.
    files = [designs.read_engine_file(net)[1] for net in nets]
    exact, recipe.value = recipe.value, lambda w, _, views, k: designs.forward(plan, w, views, k, rounded=True)
    row = on_held([torch.from_numpy(np.stack(w).astype(np.float32)).to(device) for w in zip(*files, strict=True)])
    recipe.value = exact
    history.append(dict(step=group.steps, files=row))
    (out / f"history-{name}.json").write_text(json.dumps({**same, "history": history}))
    say("the files for the engine |", told(row))
    (out / f"state-{name}.pt").unlink(missing_ok=True)
    say("saved", *(n.name for n in nets))


def resumed(torch, a, name, same, device):
    """The state with the most steps, or None at the beginning. What was not asked for is an error, and so is a state that is missing."""
    found = [torch.load(p, map_location=device, weights_only=True) for top in {a.input, a.out} for p in Path(top).rglob(f"state-{name}.pt")]
    if bool(found) != a.resume:
        raise SystemExit(f"there is a state-{name}.pt: --resume goes on with it" if found else f"no state-{name}.pt below {a.input} or {a.out}")
    if not found:
        return None
    state = max(found, key=lambda x: x["steps"])
    if other := [k for k in same if state["same"][k] != same[k]]:
        raise SystemExit(f"the session before had other {', '.join(other)}")
    return state


def run(a):
    """A process for each card, with its share of the seeds."""
    import torch

    cards = max(1, min(torch.cuda.device_count(), len(a.seeds)))
    if cards == 1:
        return train(a)

    def one(card):
        seeds = ",".join(map(str, a.seeds[card::cards]))
        # The later one of two --seeds counts.
        job = subprocess.Popen([sys.executable, "-u", __file__, *sys.argv[1:], "--seeds", seeds], text=True, stdout=subprocess.PIPE,
                               stderr=subprocess.STDOUT, env={**os.environ, "CUDA_VISIBLE_DEVICES": str(card), "OMP_NUM_THREADS": "1"})
        for text in job.stdout:
            say(f"seeds {seeds} |", text.rstrip())
        return job.wait()

    with ThreadPoolExecutor(cards) as pool:
        codes = list(pool.map(one, range(cards)))
    if any(codes):
        raise SystemExit(f"codes {codes}")


SCRIPT = '''
import base64, io, subprocess, sys, tarfile
tarfile.open(fileobj=io.BytesIO(base64.b64decode(SOURCES))).extractall("/tmp/lab", filter="data")
try: import zstandard
except ImportError: subprocess.run([sys.executable, "-m", "pip", "install", "-q", "zstandard"], check=True)
subprocess.run([sys.executable, "-u", "/tmp/lab/bigtrain.py", "run", *ARGUMENTS], check=True)
'''


def pack(out, given):
    """Everything in one file. Start it on Kaggle with a GPU T4 x2 and the datasets of the collection."""
    arguments(["run", *given])  # says at once what is wrong with them
    packed = io.BytesIO()
    with tarfile.open(fileobj=packed, mode="w:gz") as tar:
        for name in ("bigtrain.py", "designs.py", "harness.py", "recipe.py"):
            tar.add(LAB / name, name, filter=lambda t: t.replace(uid=0, gid=0, uname="", gname="", deep=False))
    about = f'"""A training on the big collection, by lab/bigtrain.py. Arguments: {" ".join(given)}"""\n'
    Path(out).write_text(about + f"SOURCES = {base64.b64encode(packed.getvalue()).decode()!r}\nARGUMENTS = {given!r}" + SCRIPT)


def arguments(given=None):
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    commands = parser.add_subparsers(dest="command", required=True)
    p = commands.add_parser("pack")
    p.add_argument("--out", required=True)
    p.add_argument("given", nargs="+")
    p = commands.add_parser("run")
    numbers = lambda text: [int(x) for x in text.split(",")]
    p.add_argument("--steps", type=int, required=True)
    p.add_argument("--passes", type=float, required=True, help="how often each position is met on average, if a batch took all of a piece")
    p.add_argument("--seeds", type=numbers, required=True)
    p.add_argument("--pieces", type=int, default=0, help="only so many pieces of 4 million; 0 is all")
    p.add_argument("--held", type=numbers, default=[50111, 50112], help="jobs that nobody learns from, best one or two of each recipe")
    p.add_argument("--window", type=int, default=128, help="pieces on the card, 15 bytes a position: 7.8 GB")
    p.add_argument("--hours", type=float, default=11, help="a session stops after them")
    p.add_argument("--resume", action="store_true")
    p.add_argument("--input", default="/kaggle/input")
    p.add_argument("--out", default="/kaggle/working")
    p.add_argument("--width", type=int, default=512)
    p.add_argument("--batch", type=int, default=16384)
    p.add_argument("--stop", type=int, help="stop after this step, for tests")
    return parser.parse_args(given)


if __name__ == "__main__":
    a = arguments()
    pack(a.out, a.given) if a.command == "pack" else run(a)
