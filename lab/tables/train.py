"""Trains the network of bigtrain.py on solved tables, on self-play, or on both.

    python tables/train.py run --steps 300000 --seeds 0 --passes 3 --tables DIR --stream FILE \\
        --arms "only: --only-tables; mix: --share-tables 0.5 --min-pieces 10"          an arm on each card
    python tables/train.py run --arm mix ... --resume                                  goes on where the session before had to stop
    python tables/train.py pack --out run.py -- ...                                    one file that does it on Kaggle, see jobs.py

Without the switches from here, a training has the batches of bigtrain.py, bit for bit, and ends with the same network.

A position of the tables is met once, or --reuse times at most if the processors cannot keep up: a program (the crate stream/)
draws new ones without end. A pool of some chunks of a million lies on the card. A batch takes equally many rows from each, in
an order made on the card, and a chunk that is used up gives its place to the next.

A batch by halves, as the recipe wants it, with SHARE of solved rows:
    first half    rows of our games, then half of the solved rows
    second half   rows of our searches, then the other half of the solved rows
So both halves are equally long, the recipe gives every row the weight 1, and the solved rows make up SHARE of the loss.

Labels of solved rows: what the teacher, a network, expects of the position, held inside a fence by the exact value. Lost: at
most 0.1. Won: at least 0.9. Drawn: a quarter of the way from 0.5, within 0.05. "Draw or win": at least 0.45. "Loss or draw": at most
0.55. With --marks our own rows whose value is known are held inside the same fence around the target that they have today.

With --never nobody learns from the boards of a truth set: they are left out of the solved rows and of our own, where they came from
other jobs. A session that ends before the training does leaves its state and the networks as they are then, NAME-unfinished-sSEED.

What a stop changes: nothing but the rounding, which on a card is not twice the same. The number of a chunk says what is in it, so the
next session puts the same ones into the same places. Only with --reuse above 1 it depends on the clock how often a row is used.
"""

import argparse
import hashlib
import json
import math
import os
import queue
import re
import shlex
import subprocess
import sys
import tempfile
import threading
import time
from concurrent.futures import ThreadPoolExecutor
from pathlib import Path

import numpy as np

HERE = Path(__file__).resolve().parent
sys.path.insert(0, str(HERE.parent))

import bigtrain
import designs
import harness
from bigtrain import FIELDS, NAME, hours, say

CHUNK = 1 << 20  # rows
TURN = 20  # steps between two looks at the pool, as in bigtrain.py
CODES = "nothing", "lost", "drawn", "won", "draw or win", "loss or draw"
LOW = 0.0, 0.0, 0.45, 0.9, 0.45, 0.0  # by code: the target stays inside
HIGH = 1.0, 0.1, 0.55, 1.0, 1.0, 0.55
BARE = 0.5, 0.0, 0.5, 1.0, 0.75, 0.25  # without a teacher; of a bound the middle of what it leaves open
EXAM, EXAM_SEED = 262_144, 10**15  # solved rows that nobody learns from, the same for every arm that draws in the same way
PIECES = {"7-9": (0, 9), "10-14": (10, 14), "15-24": (15, 24)}


def fenced(torch, target, code):
    """`target`, moved only as far as the exact value demands."""
    low, high = (torch.tensor(x, device=target.device)[code.long()] for x in (LOW, HIGH))
    inside = torch.where(code == 2, 0.5 + (target - 0.5) / 4, target)
    return torch.where(code > 0, inside.maximum(low).minimum(high), target)


def pieces_of(planes):
    """Pieces on the board for each row of a chunk of planes, on the processor."""
    ones = np.unpackbits(np.arange(256, dtype=np.uint8)[:, None], axis=1).sum(1).astype(np.uint8)
    return sum(ones[planes[i] | planes[4 + i]] for i in range(4))


# Our own rows.


class Own(bigtrain.Stream):
    """Those of bigtrain.py, on request only the ones with many pieces, or with exact values where the tables have them."""

    def __init__(self, *given, least=0, mark=None, result_weight=0.4, never=None, **more):
        """`mark`: gives a byte for each row of the planes, a code. It travels in the byte of the result, as result + 3 * code.
        `never`: numbers of boards, sorted, whose rows are left out."""
        self.least, self.mark, self.result_weight, self.never, self.left_out = least, mark, result_weight, never, 0
        super().__init__(*given, **more)

    def read(self, first, end):
        if not (self.least or self.mark):
            return super().read(first, end)
        try:
            path = planes = codes = None
            for n in range(first, end):
                file, stride, offset = self.parts[n % len(self.parts)]
                if file != path:
                    path, planes = file, None  # room for the next
                    planes = bigtrain.unpack(file)
                    codes = self.mark(planes) if self.mark else None
                piece = np.array(planes[:, offset::stride])
                if self.mark:
                    piece[14] += 3 * codes[offset::stride]
                self.waiting.put(piece[:, pieces_of(piece) >= self.least])
        except BaseException as e:  # the trainer must hear of it
            self.waiting.put(e)

    def load(self):
        super().load()
        slot = (self.loaded - 1) % self.slots
        if self.never is not None:
            self.leave_out(slot)
        if self.least and not (self.games[slot] and self.searches[slot]):
            raise ValueError(f"a piece without rows of games or of searches that have {self.least} pieces or more")

    def leave_out(self, slot):
        """Many boards are in several jobs, so those of the truth set are in the files of others, too."""
        games, rows = int(self.games[slot]), int(self.games[slot] + self.searches[slot])
        keep = ~among(self.torch, bigtrain.boards(*(self.columns[n][slot, :rows] for n in FIELDS)), self.never)
        kept = int(keep.sum())
        if kept < rows:
            for column in (*self.columns.values(), self.score, self.result):
                column[slot, :kept] = column[slot, :rows][keep]
            self.games[slot] = keep[:games].sum()
            self.searches[slot] = kept - self.games[slot]
            self.left_out += rows - kept

    def batch(self, places):
        fields = super().batch(places)
        if not self.mark:
            return fields
        stored = self.result.view(-1)[places]
        code = (stored + 1).div(3, rounding_mode="floor")
        white, black, kings, chance, _, visited, ones = fields
        points = self.torch.where(visited, chance, ((stored - 3 * code).float() + 1) / 2)
        inside = fenced(self.torch, self.result_weight * points + (1 - self.result_weight) * chance, code)
        chance, points = (self.torch.where(code > 0, inside, x) for x in (chance, points))  # any blend of two equal numbers is right
        return white, black, kings, chance, points, visited, ones


def marker(a):
    """What `stream mark` says about planes."""

    def mark(planes):
        command = [a.stream, "mark", *of_tables(a)]
        done = subprocess.run(command, input=planes.reshape(-1).data, stdout=subprocess.PIPE, stderr=subprocess.PIPE)
        if done.returncode or len(done.stdout) != planes.shape[1]:
            told = done.stderr.decode(errors="replace")[-500:]
            raise RuntimeError(f"stream mark: status {done.returncode}, {len(done.stdout)} codes for {planes.shape[1]} rows. {told}")
        codes = np.frombuffer(done.stdout, np.uint8)
        if codes.max() >= len(CODES):
            raise RuntimeError(f"stream mark: the code {codes.max()}")
        return codes

    return mark


# Solved rows.


def of_tables(a):
    return ["--tables", str(a.tables), *(["--men", str(a.men)] if a.men else []), "--threads", str(a.threads)]


def draw_command(a, seed, skip=0):
    return [str(a.stream), "draw", *of_tables(a), "--seed", str(seed), "--skip", str(skip), "--rows", "0", "--how", *shlex.split(a.how)]


def chunks(command, rows):
    """First the program itself, then the chunks that it writes, (16, rows) each. Ends with an error when it ends, whatever its status."""
    with tempfile.TemporaryFile() as errors:
        # The trainer goes first: its card waits for the processor, too.
        job = subprocess.Popen(["nice", "-n", "10", *command], stdout=subprocess.PIPE, stderr=errors, bufsize=0)
        job.errors = errors
        try:
            import fcntl

            # A read has to wait until the trainer's thread lets go of Python, so each one shall bring much: a megabyte and not 64 KB.
            fcntl.fcntl(job.stdout, fcntl.F_SETPIPE_SZ, 1 << 20)
        except (ImportError, AttributeError, OSError):
            pass  # not on Linux, or not allowed: slower
        try:
            yield job
            while True:
                chunk = np.empty((16, rows), np.uint8)
                rest = memoryview(chunk).cast("B")
                while rest:
                    got = job.stdout.readinto(rest)
                    if not got:
                        errors.seek(0)
                        told = errors.read().decode(errors="replace").strip()[-500:]
                        raise RuntimeError(f"the stream of solved rows ended with status {job.wait()}. {told}")
                    rest = rest[got:]
                yield chunk
        finally:
            job.kill()
            job.wait()


class Tables:
    """A pool of solved rows on the card."""

    def __init__(self, a, rows, device, teacher, seed, never=None, before=None):
        """`rows`: in a batch. `teacher`: gives the expected points of positions, or is None. `never`: numbers of boards, sorted, that
        are not used. `before`: what `state` said when a session before this one ended."""
        import torch

        self.torch, self.device, self.teacher, self.never, self.seed = torch, device, teacher, never, seed
        self.chunk, self.slots, self.reuse, self.patience = a.chunk, a.pool, a.reuse, a.patience
        self.each = rows // self.slots  # rows of a batch from each chunk
        self.turns = self.chunk // (self.each * TURN)  # that a chunk lasts
        if rows % self.slots or not self.turns:
            raise SystemExit(f"{rows} rows of a batch from {self.slots} chunks of {self.chunk}: not possible")
        self.columns = [torch.zeros(self.slots, self.chunk, dtype=torch.int32, device=device) for _ in FIELDS]
        self.target = torch.zeros(self.slots, self.chunk, device=device)
        self.random = torch.Generator(device)
        self.steps = torch.arange(self.each, device=device)
        # The number of the chunk in each place, how often it was put in order, the turns that it still lasts and where it goes on. They
        # run out one after the other.
        left = [max(1, self.turns * (slot + 1) // self.slots) for slot in range(self.slots)]
        before = before or dict(number=list(range(self.slots)), used=[1] * self.slots, left=left,
                                at=[(self.turns - x) * TURN * self.each for x in left], taken=0, fresh=0)
        self.number, self.used, self.left, self.at = (list(before[k]) for k in ("number", "used", "left", "at"))
        self.taken, self.fresh = before["taken"], before["fresh"]
        self.loaded = 0
        self.waited = self.reading = self.judging = 0.0
        self.next, self.again, self.command = min(self.number), None, lambda skip: draw_command(a, seed, skip)
        self.begin()
        while self.next <= max(self.number):
            chunk = self.take()
            if self.next - 1 in self.number:
                slot = self.number.index(self.next - 1)
                self.put(slot, chunk)
                for again in range(1, self.used[slot]):
                    self.shuffle(slot, again)
        self.kept = None
        self.place()

    def state(self):
        """For the next session. If a turn could not begin, that of its beginning."""
        return self.kept or dict(number=list(self.number), used=list(self.used), left=list(self.left), at=list(self.at), taken=self.taken, fresh=self.fresh)

    def begin(self):
        """Starts the program with the chunk `next`."""
        source, self.waiting, self.heard = chunks(self.command(self.next), self.chunk), queue.Queue(maxsize=4), 0
        self.job = next(source)
        threading.Thread(target=self.read, args=(source, self.waiting), daemon=True).start()

    def read(self, source, waiting):
        """In a thread. What is read while nobody waits lies in the pipe, so the time between two chunks is that of the program."""
        try:
            while True:
                begin = time.monotonic()
                chunk = next(source)
                self.reading += time.monotonic() - begin
                waiting.put(chunk)
        except BaseException as e:  # the trainer must hear of it
            waiting.put(e)

    def take(self):
        begin = time.monotonic()
        try:
            chunk = self.waiting.get(timeout=self.patience)
        except queue.Empty:
            self.close()
            chunk = RuntimeError(f"no solved rows for {self.patience} seconds, and the program still runs")
        self.waited += time.monotonic() - begin
        if isinstance(chunk, BaseException):
            if self.again == self.next:
                raise chunk
            # Perhaps the system had no memory left for it. A chunk depends on its number alone, so nothing is lost.
            say(f"WARNING: {chunk} It is started once more, from chunk {self.next} on")
            self.again = self.next
            self.begin()
            return self.take()
        self.next += 1
        return chunk

    def news(self):
        """What the program said since the last time: how many shards it found, and which ones it cannot read."""
        try:
            said = os.pread(self.job.errors.fileno(), 20_000, self.heard)
        except ValueError:  # closed
            return []
        self.heard += len(said)
        return said.decode(errors="replace").splitlines()

    def order(self, slot, again):
        """One that depends on nothing but the chunk and how often it is used, so that another session makes it again."""
        self.random.manual_seed(self.seed + 1009 * self.number[slot] + again)
        return self.torch.randperm(self.chunk, device=self.device, generator=self.random)

    def put(self, slot, chunk):
        torch = self.torch
        *boards, code = unpacked(torch, chunk, self.device)
        order = self.order(slot, 0)
        if self.never is not None:
            order = order[~among(torch, bigtrain.boards(*boards), self.never)[order]]
            order = torch.cat([order, order[: self.chunk - len(order)]])  # others twice: they are a handful
        boards, code = [x[order] for x in boards], code[order]
        for column, x in zip(self.columns, boards, strict=True):
            column[slot] = x
        begin = time.monotonic()
        self.target[slot] = labels(torch, self.teacher, boards, code)
        if self.device.type == "cuda":
            torch.cuda.synchronize()
        self.judging += time.monotonic() - begin
        self.loaded += 1

    def shuffle(self, slot, again):
        """The same rows in another order."""
        order = self.order(slot, again)
        for column in (*self.columns, self.target):
            column[slot] = column[slot][order]

    def place(self):
        self.start = self.torch.tensor([slot * self.chunk + at for slot, at in enumerate(self.at)], device=self.device)

    def keep_up(self):
        """Before each turn: replaces the chunks that are used up. Those of the turn before are then behind us."""
        self.kept = self.state()
        if self.taken:
            self.at = [at + TURN * self.each for at in self.at]
        for slot in range(self.slots):
            if not self.left[slot]:
                if self.used[slot] < self.reuse and self.waiting.empty():
                    self.shuffle(slot, self.used[slot])
                    self.used[slot] += 1
                else:
                    chunk = self.take()
                    self.number[slot], self.used[slot] = self.next - 1, 1
                    self.put(slot, chunk)
                self.left[slot], self.at[slot] = self.turns, 0
            self.left[slot] -= 1
            self.taken += TURN * self.each
            self.fresh += TURN * self.each * (self.used[slot] == 1)
        self.kept = None
        self.place()

    def batch(self, step):
        """The rows of a step of this turn: boards and targets."""
        places = (self.start[:, None] + step * self.each + self.steps).flatten()
        return [x.view(-1)[places] for x in (*self.columns, self.target)]

    def told(self):
        """In numbers. `reuse`: how often a row was met that was met at all. `speed`: million rows a second from the program."""
        speed = self.loaded * self.chunk / max(self.reading, 1e-9) / 1e6
        return dict(rows=self.fresh, reuse=round(self.taken / max(1, self.fresh), 3), speed=round(speed, 3), waited=round(self.waited, 1),
                    teacher=round(self.judging / (self.loaded * self.chunk / 1e6), 4))

    def close(self):
        self.job.kill()  # the thread ends with it


def unpacked(torch, chunk, device):
    """Boards and codes of a chunk of the stream."""
    planes = torch.from_numpy(chunk).to(device)
    code = planes[14].to(torch.int8) + 2
    if not bool(((planes[15] == 2) & (code > 0) & (code < len(CODES))).all()):
        raise ValueError("a row of the stream that has no value or not the mark of a solved one")
    return [*(sum(planes[at + i].int() << 8 * i for i in range(4)) for at in (0, 4, 8)), code]


def labels(torch, teacher, boards, code):
    if teacher is None:
        return torch.tensor(BARE, device=code.device)[code.long()]
    return fenced(torch, teacher(*boards), code)


def among(torch, numbers, known):
    """Which of `numbers` are in `known`, which is sorted."""
    return known[torch.searchsorted(known, numbers).clamp(max=len(known) - 1)] == numbers


def never_of(torch, path, device):
    """Numbers of the boards of a truth set, sorted."""
    truth = np.load(path)["rows"] if path.suffix == ".npz" else np.fromfile(path, harness.RECORD)
    if not len(truth):
        raise SystemExit(f"{path} has no boards")
    say(f"{len(truth)} boards of {path.name} are kept out of everything that is learned")
    return bigtrain.boards(*(torch.from_numpy(truth[n].astype(np.int32)).to(device) for n in FIELDS)).unique()


def teacher_of(torch, recipe, path, device):
    """Expected points of positions according to a network: a .design.npz, or the file of an engine."""
    plan, weights = designs.read_engine_file(path) if path.suffix == ".bin" else designs.read_exact(path)
    weights = [torch.from_numpy(w.astype(np.float32))[None].to(device) for w in weights]
    fast = device.type == "cuda"
    value = lambda views, k: designs.forward(plan, weights, views, k)
    value = torch.compile(value) if fast else value

    @torch.no_grad()
    def expected(white, black, kings):
        found = []
        for w, b, k in zip(*(x.split(16384) for x in (white, black, kings)), strict=True):
            with torch.autocast("cuda", torch.float16, enabled=fast):
                found.append(torch.sigmoid(harness.SLOPE * value(torch.cat(recipe.planes(w, b, k)), recipe.bucket(w, b))[0].float()))
        return torch.cat(found)

    return expected


def as_fields(torch, solved, middle=None):
    """Solved rows as the recipe takes them. Those from `middle` on, by default half, stand where rows of searches do."""
    *boards, target = solved
    middle = len(target) // 2 if middle is None else middle
    return *boards, target, target, torch.arange(len(target), device=target.device) >= middle, torch.ones_like(target)


def mixed(torch, own, solved):
    """The batch of the plan above: `own` as a batch of bigtrain.py, or None."""
    solved = as_fields(torch, solved)
    if own is None:
        return solved
    a, b = len(own[0]) // 2, len(solved[0]) // 2
    return [torch.cat([x[:a], y[:b], x[a:], y[b:]]) for x, y in zip(own, solved, strict=True)]


def share_of(a):
    """Solved rows in a batch: as near to the share as equally many from each chunk allow."""
    wanted, step = 1 if a.only_tables else a.share_tables, 2 * a.pool
    rows = round(wanted * a.batch / step) * step
    if wanted and not 0 < rows <= a.batch or not 0 <= wanted <= 1 or a.only_tables and rows != a.batch:
        raise SystemExit(f"{wanted} of a batch of {a.batch} from {a.pool} chunks: not possible")
    return rows


def digest(path):
    return hashlib.sha256(Path(path).read_bytes()).hexdigest()[:12]


def found(name, folder):
    """A file by its path, or by its name anywhere below `folder`."""
    path = Path(name) if Path(name).exists() else next(iter(sorted(Path(folder).rglob(Path(name).name))), None)
    if path is None:
        raise SystemExit(f"no {name}, not below {folder} either")
    return path


# The training.


def train(a):
    """`train` of bigtrain.py with solved rows in the batches."""
    import torch

    solved_rows, tables = share_of(a), None
    plan, seeds, out = {**designs.DESIGNS[NAME], "width": a.width}, a.seeds, Path(a.out)
    recipe = designs.load_recipe(HERE.parent / "recipe.py", {NAME: plan})
    common = {**recipe.SETTINGS, **designs.SETTINGS, "HIDDEN": a.width, "DESIGN": NAME}
    common |= {k: v for k, v in (("LR", a.lr), ("LR_END", a.lr_end)) if v}
    if common["VISITED_WEIGHT"] != 0.5 or common["REPEATS"] or common["FACTORS"] or a.steps % TURN:
        raise SystemExit("a batch is half from searches, all positions count the same, and steps come in twenties: not so here")
    device = torch.device("cuda" if torch.cuda.is_available() else "cpu")
    fast = device.type == "cuda"
    files, held = bigtrain.shards(a.input, a.held)
    if not (files or a.only_tables) or not held:
        raise SystemExit(f"{len(files)} files to learn from and {len(held)} held back below {a.input}")
    parts = [] if a.only_tables else bigtrain.pieces(files)
    if a.pieces > len(parts) and parts:
        raise SystemExit(f"only {len(parts)} pieces")
    parts = parts[: a.pieces or None]
    loads = max(0, round(a.passes * len(parts)) - min(a.window, len(parts)))
    # What has to be the same when it goes on: with other files, or in another order, it would be another training.
    same = dict(seeds=seeds, steps=a.steps, passes=a.passes, window=a.window, width=a.width, batch=a.batch,
                pieces=[f"{path.name} {bigtrain.rows_of(path)} {stride} {offset}" for path, stride, offset in parts])
    teacher = found(a.teacher, a.input) if solved_rows and a.teacher != "none" else None
    never = found(a.never, a.input) if a.never else None
    same |= dict(arm=a.arm, solved=solved_rows, how=a.how if solved_rows else None, teacher=teacher and digest(teacher), least=a.min_pieces,
                 marks=a.marks, men=bool(a.men), never=never and digest(never), rates=[common["LR"], common["LR_END"]], begin=[digest(found(x, a.input)) for x in a.start])
    tag = f"{a.arm}-" if a.arm else ""
    name = tag + "s" + "-".join(map(str, seeds))
    state = bigtrain.resumed(torch, a, name, same, device)

    exams = {kind: bigtrain.held_back([p for p in held if bigtrain.recipe_of(p) == kind], a.exam, device) for kind in sorted(set(map(bigtrain.recipe_of, held)))}
    everything = [torch.cat(x) for x in zip(*exams.values())]
    data = None
    truth = never_of(torch, never, device) if never else None
    if parts:
        data = Own(parts, device, a.window, loads, state["loaded"] if state else 0, everything, least=a.min_pieces,
                   mark=marker(a) if a.marks else None, result_weight=common["RESULT_WEIGHT"], never=truth)
        if state:
            data.known |= state["known"].to(device)
        by_recipe = {}
        for path in {p[0] for p in parts}:
            by_recipe[bigtrain.recipe_of(path)] = by_recipe.get(bigtrain.recipe_of(path), 0) + bigtrain.rows_of(path)
        say(f"{len(parts)} pieces of {len({p[0] for p in parts})} files,", ", ".join(f"{n / 1e6:.0f} million rows of recipe {k}" for k, n in sorted(by_recipe.items())))
        say(f"{data.slots} pieces on the card, {data.loads} more while training; held back: {', '.join(p.name for p in held)}")
        if never:
            say(f"{data.left_out} rows of these pieces have boards of the truth set and were left out")
    say(f"a batch: {a.batch - solved_rows} rows of our own" + (f" with {a.min_pieces} pieces or more" if a.min_pieces and parts else "")
        + f", {solved_rows} from tables ({a.how}, teacher {teacher and teacher.name}); every row counts the same")
    half = (a.batch - solved_rows) // 2

    group = recipe.Group([(seed, common) for seed in seeds], device)
    if a.start:
        begin_with(torch, group, plan, [found(x, a.input) for x in a.start])
    loss_of = torch.compile(recipe.losses) if fast else recipe.losses
    random = torch.Generator(device).manual_seed(seeds[0])

    solved_exam = None
    if solved_rows:
        expected = teacher_of(torch, recipe, teacher, device) if teacher else None
        *boards, code = unpacked(torch, sample(a), device)
        rows = min(a.exam, len(code) // 2 * 2)
        boards, code = [x[:rows] for x in boards], code[:rows]
        solved_exam = [*boards, labels(torch, expected, boards, code)], code
        unseen = bigtrain.boards(*boards)
        unseen = (unseen if truth is None else torch.cat([unseen, truth])).unique()
        # Arms with equal seeds get the same rows in the same order.
        tables = Tables(a, solved_rows, device, expected, seeds[0], unseen, state["pool"] if state else None)

    def learn(step=0):
        own = data.batch(data.draw(half, random)) if half else None
        fields = mixed(torch, own, tables.batch(step)) if tables else own
        with torch.autocast("cuda", torch.float16, enabled=fast and bool(common["HALF"])):
            loss = loss_of(group.weights, *group.about, *recipe.inputs(fields))
        loss.sum().backward()
        return loss.detach()

    @torch.no_grad()
    def loss_on(fields, some=None, weights=None):
        """Loss of the averaged weights, or of `weights`; every part has the mixture of a batch. `some`: only these positions."""
        middle, places = len(fields[0]) // 2, torch.arange(len(fields[0]), device=device)
        kinds = [part if some is None else part[some[part]] for part in (places[:middle], places[middle:])]
        check, sums, step = min(map(len, kinds)), 0, a.batch // 2
        if not check:
            return None
        for at in range(0, check, step):
            rows = torch.cat([kind[at : min(at + step, check)] for kind in kinds])
            sums = sums + recipe.losses(weights or group.average, *group.about, *recipe.inputs([f[rows] for f in fields]))
        return (sums / (2 * check)).tolist()

    def on_held(weights=None):
        """As in bigtrain.py."""
        result, at = {}, 0
        for kind, fields in exams.items():
            new = ~data.met()[at : at + len(fields[0])] if data else torch.ones(len(fields[0]), dtype=torch.bool, device=device)
            at += len(new)
            share = [round(x.float().mean().item(), 3) for x in new.chunk(2)]
            result[kind] = dict(all=loss_on(fields, None, weights), unknown=loss_on(fields, new, weights), new=share)
        return result

    def by_pieces(weights=None):
        """Loss on the positions held back, by the number of pieces. The labels are those of today, not the truth."""
        row = {}
        for kind, fields in exams.items():
            occupied = fields[0] | fields[1]
            count = ((occupied[:, None] >> recipe.SQUARES.to(device)) & 1).sum(1)
            row[kind] = {n: loss_on(fields, (count >= low) & (count <= high), weights) for n, (low, high) in PIECES.items()}
        return row

    @torch.no_grad()
    def on_solved(weights=None):
        """On solved rows that nobody learns from: the loss, and how often the nearest of lost, drawn and won is the exact value."""
        (white, black, kings, _), code = solved_exam
        own = [recipe.value(weights or group.average, None, torch.cat(recipe.planes(w, b, k)), recipe.bucket(w, b))
               for w, b, k in zip(*(x.split(a.batch) for x in (white, black, kings)), strict=True)]
        points = torch.sigmoid(harness.SLOPE * torch.cat(own, 1))
        said, exact = 1 + (points > 0.25).int() + (points > 0.75).int(), code < 4
        right = (said == code)[:, exact].float().mean(1).tolist()
        return dict(loss=loss_on(as_fields(torch, solved_exam[0]), None, weights), right=[round(x, 4) for x in right])

    def told(row):
        line = lambda x: recipe.line(x) if x else "none"
        text = "; ".join(f"recipe {k}: held {line(x['all'])}, unknown boards ({x['new'][0]:.0%} of games, {x['new'][1]:.0%} of searches) {line(x['unknown'])}" for k, x in row["held"].items())
        for kind, some in row["pieces"].items():
            text += f"; recipe {kind} by pieces: " + ", ".join(f"{n} {line(x)}" for n, x in some.items())
        if "solved" in row:
            text += f"; solved {line(row['solved']['loss'])}, right value {' '.join(f'{x:.1%}' for x in row['solved']['right'])}"
        return text

    def judged(weights=None):
        return dict(held=on_held(weights), pieces=by_pieces(weights), **(dict(solved=on_solved(weights)) if solved_exam else {}))

    def report(progress, mean):
        known = loss_on(data.batch(data.draw(max(len(f[0]) // 2 for f in exams.values()), torch.Generator(device).manual_seed(7)))) if data else None
        row = dict(step=group.steps, loss=mean, speed=round(speed(), 2), trained=known, **judged())
        row |= dict(waited=round(data.waited, 1), loaded=data.loaded, left_out=data.left_out) if data else {}
        if tables:
            row["tables"] = tables.told()
        if fast:
            row["memory"] = round(torch.cuda.max_memory_allocated() / 1e9, 2)
        history.append(row)
        for text in tables.news() if tables else ():
            say("    ", text)
        say(f"{progress:4.0%} step {group.steps} loss {recipe.line(mean)} trained {recipe.line(known) if known else 'none'} waited {row.get('waited', 0):.0f} s | {told(row)}")
        if tables:
            t = row["tables"]
            say(f"     solved rows: {t['rows'] / 1e6:.0f} million different, each {t['reuse']:.2f} times; {t['speed']:.2f} million a second from the program, "
                f"waited {t['waited']:.0f} s; teacher {t['teacher']:.3f} s a million; {row.get('memory', 0)} GB of the card")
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

    def networks(name):
        """Files for the engine with the weights of now."""
        nets = [out / f"{tag}{name}-s{seed}.bin" for seed in seeds]
        group.export(nets)
        for net in nets:
            designs.engine_file(net.with_suffix(".design.npz"), net)
        return nets

    def save():
        """In one stroke, so that a session that is ended here leaves the state before. Also the networks as they are: if nobody goes on,
        the hours have brought something that can play."""
        try:
            networks("unfinished")
        except ValueError as e:
            say("no networks of now:", e)
        path = out / f"state-{name}.pt"
        torch.save({**{k: [w.detach().cpu() for w in own] for k, own in tensors().items()}, "same": same, "steps": group.steps,
                    "pool": tables.state() if tables else None, "loaded": data.loaded if data else 0, "averaged": averaged, "history": history,
                    "known": data.known.cpu() if data else torch.zeros(0, dtype=torch.bool), "random": random.get_state()}, path.with_suffix(".part"))
        path.with_suffix(".part").replace(path)

    start, saved, reported, resting = time.monotonic(), hours(), len(history), 0.0
    speed = lambda: (group.steps - first) / (time.monotonic() - start - resting)  # reports not counted
    try:
        for done in range(first, a.steps, TURN):
            progress = done / a.steps
            # The next session may need the state, and a session that breaks loses an hour at most.
            if done > first and (hours() > a.hours or hours() - saved > 1 or done == a.stop):
                save()
                saved = hours()
                if hours() > a.hours or done == a.stop:
                    say(f"stopped after step {done} of {a.steps}, {speed():.2f} steps a second. Go on with --resume")
                    return
            try:
                if data:
                    data.keep_up(progress)
                if tables:
                    tables.keep_up()
            except Exception as e:
                # Here the weights are those of a whole turn, so nothing of the session has to be lost.
                if done > first:
                    save()
                    say(f"NO MORE ROWS after step {done}; the state is saved, go on with --resume. {e}")
                raise
            total = 0
            for step in range(TURN):
                total = total + learn(step)
                group.step(progress, a.batch)
            group.average_over(progress - averaged)
            averaged = progress
            if fast:  # asleep, and not at full speed as `tolist` would: the program that draws needs the processor
                turn = torch.cuda.Event(blocking=True)
                turn.record()
                turn.synchronize()
            mean = (total / TURN / a.batch).tolist()
            if not any(map(math.isfinite, mean)):
                raise SystemExit(f"the loss after step {group.steps} is {mean}: there is nothing left to train. The state saved last is from before")
            if progress * 10 >= reported:
                begin = time.monotonic()
                report(progress, mean)
                reported, resting = reported + 1, resting + time.monotonic() - begin
            if done == first + 1000:
                say(f"{speed():.2f} steps a second: {(a.steps - done) / speed() / 3600:.2f} hours to go")
    finally:
        if tables:
            tables.close()
    group.average_over(1 - averaged)
    report(1, mean)
    say(f"{speed():.2f} steps a second")
    nets = networks(f"p{len(parts)}-k{a.steps // 1000}")
    # What will play is the file, with weights and values in integers.
    files = [designs.read_engine_file(net)[1] for net in nets]
    exact, recipe.value = recipe.value, lambda w, _, views, k: designs.forward(plan, w, views, k, rounded=True)
    row = judged([torch.from_numpy(np.stack(w).astype(np.float32)).to(device) for w in zip(*files, strict=True)])
    recipe.value = exact
    history.append(dict(step=group.steps, files=row["held"], **{k: x for k, x in row.items() if k != "held"}))
    (out / f"history-{name}.json").write_text(json.dumps({**same, "history": history}))
    say("the files for the engine |", told(row))
    for old in (out / f"state-{name}.pt", *(out / f"{tag}unfinished-s{seed}{end}" for seed in seeds for end in (".bin", ".design.npz"))):
        old.unlink(missing_ok=True)
    say("saved", *(n.name for n in nets))


def sample(a):
    """A chunk for the exam on solved rows, from a seed that no training has."""
    source = chunks(draw_command(a, EXAM_SEED), a.chunk)
    next(source)
    try:
        return next(source)
    finally:
        source.close()


def begin_with(torch, group, plan, paths):
    """Weights of networks in place of random ones: one for each seed, or one for all."""
    if len(paths) not in (1, len(group.weights[0])):
        raise SystemExit(f"{len(paths)} networks to begin with for {len(group.weights[0])} seeds")
    for i in range(len(group.weights[0])):
        path = paths[i % len(paths)]
        other, weights = designs.read_engine_file(path) if path.suffix == ".bin" else designs.read_exact(path)
        if other != plan:
            raise SystemExit(f"{path.name} is another design: {other}")
        with torch.no_grad():
            for own, average, w in zip(group.weights, group.average, weights, strict=True):
                own[i] = average[i] = torch.from_numpy(w.astype(np.float32)).to(own.device)
    say("begins with", *(p.name for p in paths))


# Arms and cards.


def arms_of(text):
    """[(name, its arguments)] of "only: --only-tables; mix: --share-tables 0.5"."""
    arms = []
    for part in filter(str.strip, text.split(";")):
        name, colon, given = part.partition(":")
        if not colon or not re.fullmatch(r"[a-z0-9]+", name.strip()) or name.strip() in dict(arms):
            raise SystemExit(f"an arm is NAME: ARGUMENTS, with a name of its own in small letters, not {part.strip()!r}")
        arms.append((name.strip(), shlex.split(given)))
    return arms


def run(a, given):
    """A process for each arm, one on a card, or without --arms one for each card, with its share of the seeds."""
    import torch

    cards = max(1, torch.cuda.device_count())
    if a.arms:
        # The later one of two equal arguments counts.
        jobs = [(name, ["--arms", "", "--arm", name, *more]) for name, more in arms_of(a.arms)]
    else:
        many = min(cards, len(a.seeds))
        if many == 1:
            return train(a)
        jobs = [(f"{a.arm} seeds {seeds}".strip(), ["--seeds", seeds]) for seeds in (",".join(map(str, a.seeds[i::many])) for i in range(many))]
    checked = [arguments(["run", *given, *more]) for _, more in jobs]  # says at once what is wrong with one of them
    for b in checked:
        share_of(b)
    free = queue.Queue()
    for card in range(cards):
        free.put(card)

    def one(name, more):
        card = free.get()
        try:
            left = ["--hours", f"{a.hours - hours():.3f}"]  # an arm that had to wait for a card has less time
            job = subprocess.Popen([sys.executable, "-u", __file__, "run", *given, *left, *more], text=True, stdout=subprocess.PIPE,
                                   stderr=subprocess.STDOUT, env={**os.environ, "CUDA_VISIBLE_DEVICES": str(card), "OMP_NUM_THREADS": "1"})
            for text in job.stdout:
                say(f"{name} |", text.rstrip())
            if job.wait():
                say(f"{name} | FAILED with status {job.returncode}")
            return job.returncode
        finally:
            free.put(card)

    with ThreadPoolExecutor(len(jobs)) as pool:
        codes = list(pool.map(lambda job: one(*job), jobs))
    if any(codes):
        raise SystemExit("failed: " + ", ".join(f"{name} (status {code})" for (name, _), code in zip(jobs, codes, strict=True) if code))


def arguments(given=None):
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    commands = parser.add_subparsers(dest="command", required=True)
    p = commands.add_parser("pack")
    p.add_argument("--out", required=True)
    p.add_argument("given", nargs="+")
    p = commands.add_parser("run")
    numbers = lambda text: [int(x) for x in text.split(",")]
    # As in bigtrain.py.
    p.add_argument("--steps", type=int, required=True)
    p.add_argument("--passes", type=float, default=0, help="how often each position of our own is met on average, if a batch took all of a piece")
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
    # New here.
    p.add_argument("--arms", default="", help='trainings side by side, "NAME: ARGUMENTS; NAME: ARGUMENTS"')
    p.add_argument("--arm", default="", help="stands in every file name and in the state")
    p.add_argument("--share-tables", type=float, default=0, help="of a batch")
    p.add_argument("--only-tables", action="store_true", help="nothing else")
    p.add_argument("--how", default="uniform", help="how the program draws: uniform, like:FILE or walk:FILES, and more of its options behind that")
    p.add_argument("--reuse", type=int, default=1, help="how often a solved row may be used if the processors cannot keep up")
    p.add_argument("--teacher", default="none", help="a network, .design.npz or .bin, by path or by name below --input; none: 0, 0.5 and 1 alone")
    p.add_argument("--min-pieces", type=int, default=0, help="of our own rows only those with so many")
    p.add_argument("--marks", action="store_true", help="exact values for our own rows")
    p.add_argument("--never", help="truth.npz of judge.py, or a file of records: boards that nobody may learn from, neither from the tables nor from our own rows")
    p.add_argument("--start", type=lambda text: text.split(","), default=[], help="networks to begin with, one for all seeds or one for each")
    p.add_argument("--lr", type=float)
    p.add_argument("--lr-end", type=float)
    p.add_argument("--stream", help="the program of the crate stream/")
    p.add_argument("--tables", help="folder of the published tables")
    p.add_argument("--men", help="folder of tables with men only")
    p.add_argument("--threads", type=int, default=os.cpu_count(), help="of the program, for each arm; it gives way to the trainers")
    p.add_argument("--pool", type=int, default=16, help="chunks of solved rows on the card, 17 MB each")
    p.add_argument("--chunk", type=int, default=CHUNK, help=argparse.SUPPRESS)
    p.add_argument("--exam", type=int, default=EXAM, help=argparse.SUPPRESS)
    p.add_argument("--patience", type=float, default=600, help="seconds without solved rows after which the training gives up")
    a = parser.parse_args(given)
    if a.command == "run" and not a.arms:
        if (a.share_tables or a.only_tables or a.marks) and not (a.stream and a.tables):
            parser.error("--stream and --tables are needed for solved rows and for marks")
        if not a.only_tables and not a.passes:
            parser.error("--passes is needed for rows of our own")
        if a.only_tables and (a.marks or a.min_pieces) or a.share_tables == 1:
            parser.error("--only-tables has no rows of our own")
        if a.reuse < 1:
            parser.error("--reuse is 1 or more")
    return a


if __name__ == "__main__":
    a = arguments()
    if a.command == "pack":
        import jobs

        jobs.pack(a.out, a.given)
    else:
        run(a, sys.argv[2:])
