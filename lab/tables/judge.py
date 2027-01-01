"""The score of program.md: how far a network is from the truth, and what the matches say.

    python judge.py truth --input FOLDER --out FOLDER                    makes the truth set, hours of processors
    python judge.py boards --input FOLDER --out FILE                     only its boards, in minutes, for --never of train.py
    python judge.py pack --out FOLDER                                    a folder with `truth` as a private Kaggle job. Sends nothing
    python judge.py pack --seen kernel-metadata.json --out FOLDER        the same for `seen`, with the inputs of that training
    python judge.py score OLD.bin NEW.bin ... --truth truth.npz          step 1: the others against the first, on the same positions
    python judge.py seen --truth truth.npz --input FOLDER --out FOLDER   counts each of its boards in the files somebody learns from
    python judge.py matches FILE ... --rule champion                     steps 2 and 3: adds up the matches.json of several sessions

The truth set has positions of jobs that nobody learns from, half from games and half from searches, every board once:

    7 to 9 pieces     the published tables, and a search above them where they have only bounds
    10 to 14          that search. What it leaves open gets the score of champion 6.1 with 500,000 nodes and six-piece tables
    15 to 24          that score

`truth` is in points for the side to move: 0, 0.5, 1, or sigmoid(score / 89.3). `how` says where from: 0 tables, 1 the search above
them, 2 champion 6.1. So above 14 pieces the judge is an engine of ours, and a network that errs as champion 6.1 errs looks better
than it is.

Step 1 is the squared distance from the truth after a rising curve from the network's own numbers to the truth, one for each number of
pieces, fitted on one half of the boards and measured on the other, and the other way round. Without the curve a change of scale alone
moves the distance by 5 to 18% and not one move. But such curves also hide it if a network's numbers jump by a man from 10 pieces to 9,
and a search compares just these. So the same is done with one curve for all, and `seams` says how much more that costs one network than
the other: nine networks of ours are within 2% of each other. The margins are 95% ranges over boards. The luck of a training is not in
them: for that, compare several seeds.
"""

import argparse
import base64
import io
import json
import os
import re
import subprocess
import sys
import tarfile
import time
import traceback
from pathlib import Path

import numpy as np

LAB = Path(__file__).resolve().parents[1]
sys.path.insert(0, str(LAB))
import bigtrain
import engine
import netmatch
import stats
from harness import RECORD, sigmoid

HELD = 50111, 50112, 34, 63
GROUPS = {"7-9": (7, 9), "10-14": (10, 14), "15-24": (15, 24)}
TABLES, SOLVER, SEARCH = range(3)
WORTH = np.array([np.nan, 0, 0.5, 1, np.nan, np.nan])  # of the solver's codes: nothing, lost, drawn, won, draw or win, loss or draw
TRUTH_JOB = "shashki-tables-truth"
CHUNK = 2048  # positions between two savings
LEAST = 1000  # boards for a curve; numbers of pieces with fewer share one
SHARDS = "big-*.zst"
SOURCES = {
    "dataset_sources": [f"dromix/russian-draughts-self-play-positions-colab-{n}" for n in ("001", "002")],
    "kernel_sources": ["dromix/shashki-solved-tables", "dromix/shashki-big-00034", "dromix/shashki-big-00063"],
}
began = time.monotonic()


def say(*words):
    print(f"{(time.monotonic() - began) / 60:6.1f}", *words, flush=True)


def hours():
    return (time.monotonic() - began) / 3600


# The positions.


def count_ones(x):
    """Of 32-bit numbers. numpy has its own only from version 2 on."""
    x = x - (x >> 1 & 0x55555555)
    x = (x & 0x33333333) + (x >> 2 & 0x33333333)
    return ((x + (x >> 4) & 0x0F0F0F0F) * np.uint32(0x01010101) >> 24).astype(np.uint8)


def pieces(rows):
    return count_ones(rows["white"] | rows["black"])


def keys(rows):
    """A number for each board, well mixed."""
    x = (rows["white"].astype(np.uint64) | rows["black"].astype(np.uint64) << np.uint64(32)) * np.uint64(0x9E3779B97F4A7C15)
    x = (x ^ x >> np.uint64(29) ^ rows["kings"].astype(np.uint64)) * np.uint64(0xBF58476D1CE4E5B9)
    return x ^ x >> np.uint64(32)


def job_of(path):
    return int(path.name.split("-")[1].removesuffix(".zst"))


def records(planes):
    return planes.T.copy().view(RECORD).reshape(-1)


def draw(files, wanted, random):
    """{group: (rows, jobs)}: `wanted` boards for each group, all different, as many from each job and as many from games as from
    searches, in random order. So also the first thousand of them are a fair sample."""
    found = {name: [] for name in wanted}
    of_job = {job: [f for f in files if job_of(f) == job] for job in sorted(set(map(job_of, files)))}
    share = {name: -(-n // (2 * len(of_job))) for name, n in wanted.items()}
    for job, own in of_job.items():
        for path in own:
            planes = bigtrain.unpack(path)
            some = random.permutation(planes.shape[1])[:4_000_000]
            rows = records(planes[:, np.sort(some)])
            del planes
            rows, men = rows[random.permutation(len(rows))], None
            men = pieces(rows)
            for name, (low, high) in GROUPS.items():
                if name in wanted:
                    for kind in (0, 1):
                        # A fifth more than needed, as some boards come twice.
                        at = np.flatnonzero((men >= low) & (men <= high) & ((rows["visited"] != 0) == kind))[: 2 + share[name] * 6 // (5 * len(own))]
                        found[name].append((np.full(len(at), job), np.full(len(at), kind), rows[at]))
            say(f"drew from {path.name}")
    out = {}
    for name, parts in found.items():
        jobs, kinds, rows = (np.concatenate(x) for x in zip(*parts))
        order = random.permutation(len(rows))
        order = np.sort(order[np.unique(keys(rows[order]), return_index=True)[1]])  # one of each board, any
        order = random.permutation(order)
        kept = np.concatenate([order[(jobs[order] == job) & (kinds[order] == kind)][: share[name]] for job in of_job for kind in (0, 1)])
        kept = random.permutation(kept)[: wanted[name]]
        out[name] = rows[kept], jobs[kept]
        say(f"{name} pieces: {len(kept)} boards, {np.mean(kinds[kept] == 0):.0%} from games")
    return out


def chosen(a):
    """The boards of the truth set. They depend on the files of the held jobs and the seed alone, not on where the files lie."""
    found = {path.name: path for path in sorted(Path(a.input).rglob(SHARDS)) if job_of(path) in a.jobs}
    if missing := sorted(set(a.jobs) - {job_of(path) for path in found.values()}):
        raise SystemExit(f"no files of the jobs {missing} below {a.input}")
    say(f"{len(found)} files:", *sorted(found))
    return lambda: draw([found[name] for name in sorted(found)], {name: n for name, n in zip(GROUPS, a.rows) if n}, np.random.default_rng(a.seed))


def boards(a):
    """The same boards as records in one file, for --never of train.py: a training need not wait for the truth about them."""
    rows = np.concatenate([rows for rows, _ in chosen(a)().values()])
    rows.tofile(a.out)
    say(f"{len(rows)} boards in {a.out}")


class Truth:
    """The rows and what is known of them, saved after every step."""

    def __init__(self, drawn, out):
        self.out = out
        self.rows = np.concatenate([rows for rows, _ in drawn.values()])
        self.job = np.concatenate([jobs for _, jobs in drawn.values()]).astype(np.int32)
        self.truth = np.full(len(self.rows), np.nan, np.float32)
        self.how = np.zeros(len(self.rows), np.uint8)
        self.code = np.zeros(len(self.rows), np.uint8)
        self.deep = np.zeros(len(self.rows), np.int16)
        self.pieces = pieces(self.rows)

    def open(self, low, high):
        return np.flatnonzero(np.isnan(self.truth) & (self.pieces >= low) & (self.pieces <= high))

    def solved(self, at, codes, how):
        if (codes == 255).any():
            raise SystemExit(f"{(codes == 255).sum()} positions with a capture or without a move: the files are not what they should be")
        self.code[at], exact = codes, ~np.isnan(WORTH[codes])
        self.truth[at[exact]], self.how[at[exact]] = WORTH[codes[exact]], how

    def searched(self, at, scores):
        """A bound of the solver holds against a score."""
        points = sigmoid(scores / bigtrain.UNIT)
        points = np.where(self.code[at] == 4, np.maximum(points, 0.5), np.where(self.code[at] == 5, np.minimum(points, 0.5), points))
        self.truth[at], self.how[at], self.deep[at] = points, SEARCH, scores

    def check(self):
        """A clear score on the opposite side of an exact value: 1 in a million rows of the collection. More of them, and the tables or
        the records are read wrongly."""
        exact = ~np.isnan(self.truth) & (self.how == TABLES)
        truth, score = self.truth[exact], self.rows["score"][exact]
        wrong = np.mean((truth == 1) & (score <= -98) | (truth == 0) & (score >= 98))
        clear = np.mean(np.abs(sigmoid(score / bigtrain.UNIT) - truth) < 0.25)
        say(f"tables against the scores of the files: {clear:.1%} agree, {wrong:.3%} on the opposite side")
        if wrong > 0.002 or clear < 0.7:
            raise SystemExit("the tables do not fit the files")

    def save(self):
        """Only rows with a truth, in one stroke."""
        good = ~np.isnan(self.truth)
        part = self.out / "truth.part"
        with part.open("wb") as f:
            np.savez_compressed(f, **{n: getattr(self, n)[good] for n in ("rows", "job", "truth", "how", "code", "deep")})
        part.replace(self.out / "truth.npz")

    def about(self):
        good, lines = ~np.isnan(self.truth), {}
        for name, (low, high) in GROUPS.items():
            here = (self.pieces >= low) & (self.pieces <= high)
            kinds = dict(rows=here, games=here & (self.rows["visited"] == 0), **{k: here & (self.how == i) for i, k in enumerate(("tables", "solver", "search"))})
            if (here & good).any():
                lines[name] = {k: int((v & good).sum()) for k, v in kinds.items()}
                lines[name] |= dict(without=int((here & ~good).sum()), drawn=round(float(np.mean(self.truth[here & good] == 0.5)), 3))
        return lines


# The session that makes the truth set.


def tables_in(folder, work):
    """The folder with the tables; archives are unpacked first."""
    if found := list(Path(folder).rglob("*.eq2")):
        # Named as 3m1k.2m0k. Without a whole file of 8 or 9 pieces the rows would go to champion 6.1, and nobody would notice.
        if missing := {7, 8, 9} - {sum(map(int, re.findall(r"\d", path.stem))) for path in found}:
            raise SystemExit(f"no solved tables with {sorted(missing)} pieces below {folder}")
        return Path(os.path.commonpath([path.parent for path in found]))
    archives = sorted(Path(folder).rglob("tables-*.tar"))
    if [p.name for p in archives] != ["tables-2-7.tar", "tables-8.tar", "tables-9.tar"]:
        raise SystemExit(f"no solved tables below {folder}: {[p.name for p in archives]}")
    for path in archives:
        with tarfile.open(path) as tar:
            tar.extractall(work / "solved", filter="data")
        say("unpacked", path.name)
    return work / "solved"


def read_once(folder):
    """So that the files are in memory when the first positions come."""
    for path in sorted(Path(folder).rglob("*.eq2")):
        with path.open("rb", buffering=0) as f:
            while f.read(1 << 24):
                pass


def solve(program, tables, rows, threads, seconds=0):
    command = [program, "solve", "--tables", tables, "--threads", threads, "--seconds", seconds]
    done = subprocess.run(list(map(str, command)), input=rows.tobytes(), stdout=subprocess.PIPE, check=True)
    return np.frombuffer(done.stdout, np.uint8)


def search(programs, net, rows, nodes, threads, work):
    """Scores of champion 6.1."""
    asked = rows.copy()
    asked["score"] = 0  # with a score of the cap a row would keep it
    asked.tofile(work / "asked.bin")
    command = [programs.selfplay, "rescore", "--data", work / "asked.bin", "--out", work / "scored.bin", "--nodes", nodes]
    programs._run([*command, "--threads", threads, "--network", net, "--tables", programs.tables])
    scored = np.fromfile(work / "scored.bin", RECORD)
    if any((scored[n] != rows[n]).any() for n in ("white", "black", "kings", "visited")):
        raise ValueError("these are not the positions that were asked")
    return scored["score"]


def truth(a):
    out, work, threads = Path(a.out), Path(a.work), a.threads or engine.cpus()
    out.mkdir(parents=True, exist_ok=True)
    work.mkdir(parents=True, exist_ok=True)
    say(engine.describe_cpu())
    drawn = chosen(a)
    net = Path(a.net) if a.net else netmatch.public("champion6.1", work)
    programs = engine.Programs(work, (LAB / "selfplay", LAB / "tables" / "solve"))
    solver = programs.shashki.with_name("truth")
    say("programs built")
    programs.build_tables(a.pieces)
    say(f"our own tables with up to {a.pieces} pieces built")
    solved = Path(a.tables) if a.tables else tables_in(a.input, work)
    t = Truth(drawn(), out)
    read_once(solved)
    say("tables read once")

    def report():
        t.save()
        (out / "truth.json").write_text(json.dumps(dict(jobs=a.jobs, seconds=a.seconds, nodes=a.nodes, groups=t.about()), indent=1))

    # All rows at once, so that a file that is not what it should be is noticed now and not after hours.
    codes, at = solve(solver, solved, t.rows, threads), t.open(7, 9)
    if (codes == 255).any():
        raise SystemExit(f"{(codes == 255).sum()} positions with a capture or without a move: the files are not what they should be")
    if len(at):
        t.solved(at, codes[at], TABLES)
        t.check()
        report()
    say("tables asked:", t.about())
    faults = []

    def through(low, high, what, until, ask):
        """Asks about the open rows in pieces, until the time is over. A fault ends this step and not the session: Kaggle gives nothing of
        a failed one to other jobs."""
        at, start = t.open(low, high), time.monotonic()
        what = f"{low} to {high} pieces, {what}"
        for i in range(0, len(at), CHUNK):
            if hours() > until:
                say(f"no time for {len(at) - i} of {len(at)} positions, {what}")
                return
            try:
                ask(at[i : i + CHUNK])
            except Exception as fault:
                traceback.print_exc()
                faults.append(f"{what}, after {i} of {len(at)} positions: {fault!r}")
                say("FAILED:", faults[-1])
                return
            report()
            if i == 0 or (i // CHUNK) % 5 == 4:
                done = min(len(at), i + CHUNK)
                say(f"{what}: {done} of {len(at)}, {(time.monotonic() - start) / done * (len(at) - done) / 60:.0f} minutes to go")

    # The search above the tables may use half of the time.
    for low, high in (7, 9), (10, 14):
        through(low, high, "search above the tables", a.hours / 2, lambda at: t.solved(at, solve(solver, solved, t.rows[at], threads, a.seconds), SOLVER))
    # What is open comes first: without it the set would have only the easy ones.
    for low, high in (7, 14), (15, 24):
        through(low, high, "champion 6.1", a.hours, lambda at: t.searched(at, search(programs, net, t.rows[at], a.nodes, threads, work)))
    report()
    if faults:
        (out / "FAILED.txt").write_text("\n".join(faults) + "\n")
    if np.isnan(t.truth).all():
        raise SystemExit("nothing to keep")
    say("finished, with faults:" if faults else "finished:", json.dumps(t.about()))


def pack(a):
    """run.py and kernel-metadata.json."""
    root, out, packed = LAB.parent, Path(a.out), io.BytesIO()
    git = lambda *words: subprocess.run(["git", *words], cwd=root, check=True, capture_output=True, text=True).stdout
    if a.seen:
        given = json.loads(Path(a.seen).read_text())
        kernels = dict.fromkeys([*given["kernel_sources"], f"dromix/{TRUTH_JOB}"])
        sources = {"dataset_sources": given["dataset_sources"], "kernel_sources": list(kernels)}
        name, names, options = a.name or "shashki-tables-seen", [], ["seen", "--truth", "/kaggle/input"]
    else:
        if git("status", "--porcelain", "shashki", "lab/selfplay"):
            raise SystemExit("the engine or the self-play has changes that are not committed")
        crates = "shashki", "lab/selfplay", "lab/tables/solve", "lab/tables/stream"
        sources, name, names = SOURCES, a.name or TRUTH_JOB, git("ls-files", "--cached", "--others", "--exclude-standard", *crates).split()
        options = ["truth", "--hours", str(a.hours), "--rows", ",".join(map(str, a.rows)), "--seconds", str(a.seconds), "--work", "/tmp/judge-work"]
    names += [f"lab/{n}.py" for n in ("bigtrain", "designs", "engine", "harness", "netmatch", "stats", "tables/judge")]
    clean = lambda t: t.replace(uid=0, gid=0, uname="", gname="", deep=False)
    with tarfile.open(fileobj=packed, mode="w:gz") as tar:
        for path in names:
            tar.add(root / path, path, filter=clean)
    code = base64.b64encode(packed.getvalue()).decode()
    out.mkdir(parents=True, exist_ok=True)
    (out / "run.py").write_text(f"{ABOUT}OPTIONS = {options!r}\nSOURCES = {code!r}\n{CODE}")
    about = {"id": f"dromix/{name}", "title": name, "code_file": "run.py", "language": "python", "kernel_type": "script", "is_private": True,
             "enable_gpu": False, "enable_tpu": False, "enable_internet": True, **sources, "competition_sources": [], "model_sources": []}
    (out / "kernel-metadata.json").write_text(json.dumps(about, indent=1))
    print(f"{out}: {(out / 'run.py').stat().st_size / 1e3:.0f} kB. To send it: kaggle kernels push -p {out}")


ABOUT = '"""The truth set of lab/tables/judge.py, processors only. Endgame tables: V. Naumik and V. Naumik, arXiv 2612.47009, CC BY 4.0."""\n'
CODE = '''import base64, io, subprocess, sys, tarfile

with tarfile.open(fileobj=io.BytesIO(base64.b64decode(SOURCES))) as tar:
    tar.extractall("/tmp/judge", filter="data")
command = [sys.executable, "-u", "/tmp/judge/lab/tables/judge.py", *OPTIONS, "--input", "/kaggle/input", "--out", "/kaggle/working"]
job = subprocess.Popen(command, stdout=subprocess.PIPE, stderr=subprocess.STDOUT, text=True)
for line in job.stdout:
    print(line, end="", flush=True)
assert job.wait() == 0, "failed, see above"
'''


# Step 1.


def rising(x, y, w):
    """The rising curve through the points (x, y) with weights w that has the least squared distance: its corners. x rises."""
    blocks = []
    for one in zip((w * x).tolist(), (w * y).tolist(), w.tolist()):
        while blocks and blocks[-1][1] * one[2] >= one[1] * blocks[-1][2]:  # it would fall, so both become one
            last = blocks.pop()
            one = last[0] + one[0], last[1] + one[1], last[2] + one[2]
        blocks.append(one)
    x, y, w = np.array(blocks).T
    return x / w, y / w


def curves(men):
    """For every row the number of its curve: one for each number of pieces, or for neighbours of a group that are few."""
    out, found = np.zeros(len(men), np.int64), []
    for low, high in GROUPS.values():
        bins, rows = [], 0
        for n in range(low, high + 1):
            here = int((men == n).sum())
            if not here:
                continue
            if bins and rows < LEAST:
                bins[-1].append(n)
                rows += here
            else:
                bins.append([n])
                rows = here
        if len(bins) > 1 and rows < LEAST:
            last = bins.pop()
            bins[-1] += last
        found += bins
    for i, numbers in enumerate(found):
        out[np.isin(men, numbers)] = i
    return out, found


class Judge:
    """Distances of networks from the truth on the same boards."""

    def __init__(self, rows, truth, draws=200, seed=1):
        self.truth, self.men = truth.astype(np.float64), pieces(rows)
        self.curve, self.bins = curves(self.men)
        self.half = (keys(rows) >> np.uint64(40) & np.uint64(1)).astype(np.int64)  # the same for every network
        random, n = np.random.default_rng(seed), len(rows)
        # The first one is the set as it is, the others are drawn from it with repetition.
        self.weights = [np.ones(n), *(np.bincount(random.integers(n, size=n), minlength=n).astype(np.float64) for _ in range(draws))]
        self.groups = {name: [i for i, b in enumerate(self.bins) if low <= b[0] <= high] for name, (low, high) in GROUPS.items()}
        self.groups = {name: own for name, own in self.groups.items() if own}

    def raw(self, scores):
        """Without a curve: what the network says is sigmoid(score / 100)."""
        error = (sigmoid(scores / 100) - self.truth) ** 2
        return {name: float(error[np.isin(self.curve, own)].mean()) for name, own in self.groups.items()}

    def fitted(self, scores, common=False):
        """{group: distance for each of the weights}. With `common` there is one curve for all boards, in which every number of pieces
        counts the same."""
        scores, sums = scores.astype(np.float64), np.zeros((len(self.groups), len(self.weights), 2))
        group = np.zeros(len(self.bins), np.int64)
        for g, own in enumerate(self.groups.values()):
            group[own] = g
        pull = 1 / np.bincount(self.curve)[self.curve] if common else np.ones(len(scores))
        for at in [np.arange(len(scores))] if common else [np.flatnonzero(self.curve == i) for i in range(len(self.bins))]:
            places, cell = np.unique(scores[at], return_inverse=True)
            n, y, own = len(places), self.truth[at], group[self.curve[at]]
            cell = cell.reshape(-1) + n * self.half[at]
            for d, weight in enumerate(self.weights):
                w, guess = weight[at], np.full((2, n), np.nan)
                mass, points = (np.bincount(cell, v, 2 * n).reshape(2, n) for v in (w * pull[at], w * pull[at] * y))
                for half in (0, 1):  # the curve for one half comes from the other
                    there = mass[1 - half] > 0
                    if there.any():
                        guess[half] = np.interp(places, *rising(places[there], points[1 - half][there] / mass[1 - half][there], mass[1 - half][there]))
                error = w * (guess.ravel()[cell] - y) ** 2
                good = ~np.isnan(error)
                sums[:, d, 0] += np.bincount(own[good], error[good], len(sums))
                sums[:, d, 1] += np.bincount(own[good], w[good], len(sums))
        return {name: sums[g, :, 0] / sums[g, :, 1] for g, name in enumerate(self.groups)}


def change(ratios):
    """By how many percent a network is further from the truth than another, and half of the 95% range. The first ratio is that of the
    set itself, the others say how much it moves with other boards."""
    logs = np.log(ratios)
    return 100 * (float(ratios[0]) - 1), float(196 * logs[1:].std() * ratios[0]) if len(logs) > 2 else float("nan")


def compare(found, pairs, together):
    """For each group the change of every pair, and `together` that of their mean: several seeds of one change."""
    out = {}
    for group in next(iter(found.values())):
        ratios = {f"{new} against {old}": found[new][group] / found[old][group] for new, old in pairs}
        if together and len(pairs) > 1:
            ratios["mean of the pairs"] = np.exp(np.mean(np.log(list(ratios.values())), 0))
        out[group] = {name: change(r) for name, r in ratios.items()}
    return out


def evaluate(program, net, rows, work):
    """What the engine makes of the network file, with its integers."""
    rows.tofile(work / "judged.bin")
    command = [program, "evaluate", "--data", work / "judged.bin", "--out", work / "judged.i16", "--network", net]
    subprocess.run(list(map(str, command)), check=True, stdout=subprocess.DEVNULL)
    return np.fromfile(work / "judged.i16", "<i2")


def pairs_of(text, names):
    """What is compared: `a:b,c:d`, or everybody with the first."""
    if not text:
        return [(n, names[0]) for n in names[1:]]
    found = [tuple(p.split(":")) for p in text.split(",")]
    if bad := [p for p in found if len(p) != 2 or not set(p) <= set(names)]:
        raise SystemExit(f"not two of the networks: {bad}")
    return found


def found_at(path):
    """The truth set, or the one somewhere below a folder."""
    path = Path(path)
    if path.is_dir():
        below = next(path.rglob("truth.npz"), None)
        if not below:
            raise SystemExit(f"no truth.npz below {path}")
        return below
    return path


def score(a):
    work = Path(a.work)
    work.mkdir(parents=True, exist_ok=True)
    nets = {p.stem: p for p in map(Path, a.nets)}
    if len(nets) < len(a.nets):
        raise SystemExit("two networks have the same name")
    pairs = pairs_of(a.pairs, list(nets))
    data = np.load(found_at(a.truth))
    keep = np.ones(len(data["rows"]), bool)
    if a.unseen:
        met = np.load(a.unseen)
        if not np.array_equal(met["boards"], keys(data["rows"])):
            raise SystemExit(f"{a.unseen} belongs to another truth set")
        keep = met["counts"] == 0
    if a.exact:
        keep &= data["how"] != SEARCH
    rows, points = data["rows"][keep], data["truth"][keep]
    program = Path(a.selfplay) if a.selfplay else engine.Programs(work).selfplay
    judge = Judge(rows, points, a.draws)
    found, one, seam, result = {}, {}, {}, dict(rows={g: int(np.isin(judge.curve, own).sum()) for g, own in judge.groups.items()}, raw={}, fitted={})
    for name, path in nets.items():
        scores = evaluate(program, path, rows, work)
        found[name], one[name], result["raw"][name] = judge.fitted(scores), judge.fitted(scores, True), judge.raw(scores)
        seam[name] = {g: one[name][g] / found[name][g] for g in judge.groups}
        result["fitted"][name] = {g: float(v[0]) for g, v in found[name].items()}
    result["change"] = compare(found, pairs, bool(a.pairs)) if pairs else {}
    result["seam"] = compare(seam, pairs, bool(a.pairs)) if pairs else {}
    result["unseen"] = bool(a.unseen)
    print("\n".join(table(result)), flush=True)
    if a.out:
        Path(a.out).write_text(json.dumps(result, indent=1))
    return result


def table(result):
    groups = list(result["rows"])
    yield "Squared distance from the truth x 1000 after a rising curve (without it)"
    yield " | ".join(["", *(f"{g} pieces, {result['rows'][g]} boards" for g in groups)])
    for name, own in result["fitted"].items():
        yield " | ".join([name, *(f"{1000 * own[g]:.2f} ({1000 * result['raw'][name][g]:.2f})" for g in groups)])
    if result["change"]:
        yield "Change in percent, with 95% margins over boards. Below 0: nearer to the truth"
        for pair in result["change"][groups[0]]:
            yield " | ".join([pair, *("{:+.1f} ± {:.1f}".format(*result["change"][g][pair]) for g in groups)])
        yield "Seams: how much more one curve for all numbers of pieces costs it than the other network, in percent. Above 0: its"
        yield "estimates fit together worse from one number of pieces to the next, which a search feels and the lines above do not show"
        for pair in result["seam"][groups[0]]:
            own = [result["seam"][g][pair] for g in groups]
            yield " | ".join([pair, *(f"{more:+.1f} ± {error:.1f}" + (" SEAM" if more - error > 1 else "") for more, error in own)])
    if not result["unseen"]:
        yield "Without --unseen: some of these boards are in training files. Networks that learned from different rows are not compared fairly"


def seen(a):
    """How many rows of the files each board of the truth set is in. The held jobs do not count."""
    known = keys(np.load(found_at(a.truth))["rows"])
    order = np.argsort(known)
    ordered, counts = known[order], np.zeros(len(known), np.int64)
    first = np.zeros(1 << 24, bool)  # most rows can be dropped by a look at 24 bits
    first[ordered >> np.uint64(40)] = True
    files = [p for p in {p.name: p for p in sorted(Path(a.input).rglob(SHARDS))}.values() if job_of(p) not in a.jobs]
    for i, path in enumerate(files):
        planes = bigtrain.unpack(path)
        word = lambda at: np.ascontiguousarray(planes[at : at + 4].T).view("<u4")[:, 0]
        found = keys(dict(white=word(0), black=word(4), kings=word(8)))
        found = found[first[found >> np.uint64(40)]]
        at = np.minimum(np.searchsorted(ordered, found), len(ordered) - 1)
        counts += np.bincount(at[ordered[at] == found], minlength=len(ordered))
        if i % 20 == 0:
            say(f"{i + 1} of {len(files)} files, {np.mean(counts > 0):.1%} of the boards met")
    out = np.empty_like(counts)
    out[order] = counts
    Path(a.out).mkdir(parents=True, exist_ok=True)
    np.savez_compressed(Path(a.out) / "seen.npz", counts=out, boards=known)
    say(f"{len(files)} files: {np.mean(out > 0):.1%} of the boards are in them")
    return out


# Steps 2 and 3.


# Nodes a move: games at least, and what the 95% range has to be above. See step 3 of program.md.
CHAMPION = {100_000: (20_000, 0.0), 500_000: (18_000, -0.7)}
RIVAL = "champion6.1"


def repeated(turns):
    """What is wrong with turns of matches that are to be added up. With a fixed number of nodes an opening gives the same two games
    again, so each may count once."""
    for i, one in enumerate(turns):
        for other in turns[:i]:
            if one["match"] != other["match"]:
                continue
            if one["seed"] == other["seed"] and max(one["first"], other["first"]) < min(one["first"] + one["pairs"], other["first"] + other["pairs"]):
                return f"{one['match']}: openings {one['first']} to {one['first'] + one['pairs']} of seed {one['seed']} are there twice"
            if one["seed"] != other["seed"] and one["tables"] and other["tables"]:
                return f"{one['match']}: seeds {other['seed']} and {one['seed']} have the same openings from tables"
    return None


def matches(a):
    """Adds up what the sessions of netmatch.py have left. The rule is for one network against champion 6.1, not for several together."""
    total, turns, files = {}, [], [Path(path) for path in a.files]
    for path in files:
        found = json.loads(path.read_text())
        for name, pairs in found.items():
            total[name] = stats.add(total.get(name, [0] * 5), pairs)
        if (beside := path.with_name("turns.json")).is_file():
            turns += json.loads(beside.read_text())
        else:
            # Without the list of its turns a file counts as one, and another with the very same numbers as its copy.
            turns += [dict(match=name, seed=f"of {pairs}", first=0, pairs=sum(pairs), tables=False) for name, pairs in found.items()]
            print(f"no turns.json beside {path}: that it has other openings than the rest is not checked")
    if fault := repeated(turns):
        raise SystemExit(fault)
    found, lines, verdicts = {}, [], {}
    for name, pairs in sorted(total.items()):
        elo, error = stats.elo(pairs)
        lines.append(f"{name}: {2 * sum(pairs)} games, {elo:+.2f} ± {error:.2f}, pairs {pairs}")
        players, _, how = name.partition(", nodes ")
        new, _, old = players.partition(" - ")
        found[new, old, int(how.split(",")[0]) if how else 0] = pairs
    if a.rule == "twin":
        for nodes in sorted({nodes for *_, nodes in found}):
            all_of = [pairs for (*_, n), pairs in found.items() if n == nodes]
            if len(all_of) > 1:
                elo, error = stats.elo(stats.add(*all_of))
                lines.append(f"all with {nodes} nodes: {2 * sum(map(sum, all_of))} games, {elo:+.2f} ± {error:.2f}")
    if a.rule == "champion":
        for new in sorted({new for new, _, _ in found}):
            own = verdicts[new] = {}
            for nodes, (least, bound) in CHAMPION.items():
                pairs = found.get((new, RIVAL, nodes), [0] * 5)
                (elo, error), games = stats.elo(pairs), 2 * sum(pairs)
                own[nodes] = None if games < least else elo > 0 and elo - error > bound
                word = {None: f"{games} games against {RIVAL}, {least} are needed", True: "passed", False: "not passed"}[own[nodes]]
                lines.append(f"{new}, rule for {nodes} nodes, mean above 0 and lower end above {bound}: {word}")
            own["all"] = all(own.values())
            lines.append(f"{new}: {'a candidate' if own['all'] else 'not a candidate, or not yet'}")
    print("\n".join(lines), flush=True)
    return total, verdicts


def main(words=None):
    numbers = lambda text: [int(x) for x in text.split(",")]
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    commands = parser.add_subparsers(dest="command", required=True)
    p = commands.add_parser("truth")
    p.add_argument("--input", required=True, help="with the files of the held jobs, and the solved tables or their archives")
    p.add_argument("--out", required=True)
    p.add_argument("--work", default="/tmp/judge-work")
    p.add_argument("--tables", help="the solved tables, unpacked")
    p.add_argument("--net", help="champion 6.1, if it is not to be fetched")
    p.add_argument("--nodes", type=int, default=500_000)
    p.add_argument("--pieces", type=int, default=6, help="tables of our own for the search")
    p.add_argument("--threads", type=int)
    q = commands.add_parser("pack")
    q.add_argument("--out", required=True)
    q.add_argument("--name", help="of the job")
    q.add_argument("--seen", help="the kernel-metadata.json of a training whose files are to be looked through")
    b = commands.add_parser("boards")
    b.add_argument("--input", required=True, help="with the files of the held jobs")
    b.add_argument("--out", required=True)
    for both in (p, b):  # with other values these are other boards
        both.add_argument("--jobs", type=numbers, default=HELD)
        both.add_argument("--seed", type=int, default=2027)
    for each in (p, q, b):
        # More than half of the boards of held jobs are in training files too, so much fewer are left with --unseen.
        each.add_argument("--rows", type=numbers, default=[200_000, 40_000, 40_000], help="with 7 to 9, 10 to 14, 15 to 24 pieces")
    for both in (p, q):
        both.add_argument("--seconds", type=float, default=2, help="for a position in the search above the tables")
        both.add_argument("--hours", type=float, default=6)
    p = commands.add_parser("score")
    p.add_argument("nets", nargs="+")
    p.add_argument("--truth", required=True)
    p.add_argument("--pairs", help="NEW:OLD,NEW:OLD by the names of the files; without it all are compared with the first")
    p.add_argument("--selfplay", help="the program, if it is built already")
    p.add_argument("--draws", type=int, default=200)
    p.add_argument("--unseen", help="seen.npz of this truth set: only boards that are in none of those files")
    p.add_argument("--exact", action="store_true", help="without the rows that champion 6.1 has judged")
    p.add_argument("--work", default="/tmp/judge-work")
    p.add_argument("--out", help="a file for all the numbers")
    p = commands.add_parser("seen")
    p.add_argument("--truth", required=True)
    p.add_argument("--input", required=True)
    p.add_argument("--jobs", type=numbers, default=HELD, help="that nobody learns from")
    p.add_argument("--out", required=True)
    p = commands.add_parser("matches")
    p.add_argument("files", nargs="+")
    p.add_argument("--rule", choices=("twin", "champion"), default="twin")
    a = parser.parse_args(words)
    return globals()[a.command](a)


if __name__ == "__main__":
    main()
