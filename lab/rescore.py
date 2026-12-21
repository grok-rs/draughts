"""Do labels from deeper searches make a stronger network? Re-scores the benchmark and queues the experiment.

    python rescore.py request    ask CPU sessions to re-score the training data of the benchmark
    python rescore.py status
    python rescore.py queue      when they are done: the experiment, see `source_for`

`planner.py` is not involved. On the hub:

    rescore/0002.json                          request, for benchmark 2: network, nodes, positions in a part
    rescore/0002/<file>-<part>/<as for data>.scores   new scores, int16, in the order of the records
    rescore/0002/<file>.bin                    a file of the benchmark with the new scores, else the same
"""

import argparse
import re
import time

import numpy as np

import harness
from planner import HANDCRAFTED, State, Task, new_experiment, to_json

NODES = 20_000
PART = 256_000  # positions, about six minutes of a session; a multiple of the blocks in rescore.rs
LEFT = 1800  # seconds a session must have left to begin a part
TITLE = f"Labels from searches of {NODES:,} nodes"
BASE = "r0004-b0002"


# What sessions do.


class Job:
    def __init__(self, state, number):
        self.state, self.folder = state, f"rescore/{number:04}"
        self.about = state.hub.fixed_json(f"{self.folder}.json")
        self.train = state.hub.fixed_json(f"bench/{number:04}.json")["train"]
        self.sources = [p for files in self.train.values() for p in files]
        self.done = {}  # (file, part): path of its scores; any of several is as good
        for path in sorted(state.files):
            if m := re.fullmatch(rf"{self.folder}/(\d+)-(\d+)/[^/]+\.scores", path):
                self.done[int(m[1]), int(m[2])] = path

    def parts(self, file):
        return range(-(-self.state.files[self.sources[file]] // 16 // self.about["part"]))

    def merged(self, file):
        return f"{self.folder}/{file:02}.bin"

    def open_files(self):
        return [i for i in range(len(self.sources)) if self.merged(i) not in self.state.files]

    def missing(self):
        return [(i, j) for i in self.open_files() for j in self.parts(i) if (i, j) not in self.done]


def tasks(state):
    """The next part that nobody works on, or a file whose parts are all there."""
    number = max(state.numbers("rescore"), default=0)
    if not number:
        return []
    job = Job(state, number)
    for i in job.open_files():
        wanted = [j for j in job.parts(i) if (i, j) not in job.done]
        if not wanted:
            return [Task("rescore", "rescore", {"number": number, "file": i})]
        for j in wanted:
            if not state.in_work(claim_name(number, i, j)):
                return [Task("rescore", "rescore", {"number": number, "file": i, "part": j})]
    return []


def claim_name(number, file, part):
    return f"rescore-{number:04}-{file:02}-{part:03}"


def work(worker, state, task):
    """Does one task for a session, see `Worker.processor_step`."""
    start, job, file = time.time(), Job(state, task.detail["number"]), task.detail["file"]
    if "part" not in task.detail:
        return merge(state.hub, job, file)
    part, count = task.detail["part"], job.about["part"]
    if not worker.claim(state, [claim_name(task.detail["number"], file, part)], 3600):
        return False
    source, out = state.hub.fetch(job.sources[file]), worker.scratch("rescore") / "out.bin"
    command = [worker.programs.selfplay, "rescore", "--data", source, "--out", out]
    command += ["--from", part * count, "--count", count, "--nodes", job.about["nodes"], "--threads", worker.threads()]
    command += ["--tables", worker.programs.tables] if worker.programs.tables else []
    net = worker.network(job.about["net"])
    said = worker.programs._run(command + (["--network", net] if net else []))
    scores = same_but_scores(np.fromfile(source, harness.RECORD)[part * count :][:count], np.fromfile(out, harness.RECORD))
    path = f"{job.folder}/{file:02}-{part:03}/{worker.record(start)}.scores"
    state.hub.put({path: scores.astype("<i2").tobytes()}, f"rescored {file}-{part}")
    out.unlink()
    # As after self-play: tuning the search takes turns with this.
    worker.owed = (time.time() - start) * state.config["tune_per_selfplay"]
    print(time.strftime("%H:%M:%S"), f"rescored part {part} of file {file}: {said.strip()}", flush=True)
    return True


def same_but_scores(old, new):
    if len(old) != len(new) or any((old[f] != new[f]).any() for f in ("white", "black", "kings", "result", "visited")):
        raise ValueError("the rescored records are not those of the source")
    return new["score"]


def merge(hub, job, file):
    records = np.fromfile(hub.fetch(job.sources[file]), harness.RECORD)
    scores = np.concatenate([np.fromfile(hub.fetch(job.done[file, j]), "<i2") for j in job.parts(file)])
    if len(scores) != len(records):
        raise ValueError(f"{len(scores)} scores for {len(records)} records of {job.sources[file]}")
    records["score"] = scores
    hub.put({job.merged(file): records.tobytes()}, f"rescored file {file}")
    return True


# The experiment: the networks and their twins see the same batches of the same positions, with the new and with the
# old scores. `Data` reads both copies of the files, one after the other, and `pair` folds the second onto the first.

HELPER = '''
def pair(data):
    """Keeps the first half of `data` and adds `deep`, the chances from the second: the same positions, rescored."""
    half = data.size // 2
    names = (*data.FIELDS, "visited")
    for fields in ({name: getattr(data, name) for name in names}, data.validation):
        n = len(fields["white"]) // 2
        if any(not torch.equal(fields[name][:n], fields[name][n:]) for name in ("white", "black", "kings", "visited")):
            raise SystemExit("the second half of the data is not the first one rescored")
    data.deep = data.chance[half:]
    held = len(data.validation["white"]) // 2
    data.validation = {"deep": data.validation["chance"][held:], **{k: v[:held] for k, v in data.validation.items()}}
    for name in names:
        setattr(data, name, getattr(data, name)[:half])
    data.size = half


'''

PATCHES = [
    ('    "ROUND": 0,', '    "DEEP": 0,  # 1: search scores from the rescored copy of the data, see `pair`\n    "ROUND": 0,'),
    ("def losses(weights,", HELPER.lstrip("\n") + "def losses(weights,"),
    ("visited_weight, views, k, chance, points,", "visited_weight, deeper, views, k, chance, deep, points,"),
    ("    target = result_weight",
     "    chance = chance + deeper * (deep - chance)\n"
     "    points = torch.where(visited, chance, points)  # those from searches have no result\n"
     "    target = result_weight"),
    ("    white, black, kings, chance, points, visited = batch", "    white, black, kings, chance, points, visited, deep = batch"),
    ("bucket(white, black), chance, points, share, visited", "bucket(white, black), chance, deep, points, share, visited"),
    ('("RESULT_WEIGHT", "POWER", "VISITED_WEIGHT")', '("RESULT_WEIGHT", "POWER", "VISITED_WEIGHT", "DEEP")'),
    ('for name in (*data.FIELDS, "visited")))', 'for name in (*data.FIELDS, "visited", "deep")))'),
    ("data.visited[index])))", "data.visited[index], data.deep[index])))"),
    ("    group = Group(members, device)\n", "    pair(data)\n    group = Group(members, device)\n"),
]


def source_for(source):
    for old, new in PATCHES:
        if source.count(old) != 1:
            raise ValueError(f"unexpected baseline at {old}")
        source = source.replace(old, new)
    compile(source, "rescore", "exec")
    return source


# Commands.


def request(hub):
    state = State(hub)
    if state.baseline() != BASE:
        raise SystemExit(f"the baseline is {state.baseline()}, not {BASE}: review before requesting")
    net = state.champion_net(state.champion)
    if net == HANDCRAFTED:
        raise SystemExit("no network to search with")
    about = {"net": net, "nodes": NODES, "part": PART}
    if not hub.create(f"rescore/{state.bench():04}.json", to_json(about), f"rescore benchmark {state.bench()}"):
        raise SystemExit("requested before, with other values")
    print(f"CPU sessions with these sources will rescore benchmark {state.bench()}: {about}")


def status(hub):
    state = State(hub)
    for number in state.numbers("rescore"):
        job = Job(state, number)
        total = sum(len(job.parts(i)) for i in range(len(job.sources)))
        seconds = sum(w.seconds for w in state.work if w.path.startswith(job.folder + "/"))
        print(f"benchmark {number}: {total - len(job.missing())} of {total} parts in {seconds / 3600:.1f} hours, "
              f"{len(job.sources) - len(job.open_files())} of {len(job.sources)} files")


def queue(hub):
    state = State(hub)
    if state.baseline() != BASE:
        raise SystemExit(f"the baseline is {state.baseline()}, not {BASE}: review before queueing")
    job = Job(state, state.bench())
    if job.open_files():
        raise SystemExit(f"{len(job.open_files())} files are not rescored yet")
    if any(state.meta(e)["title"] == TITLE and state.meta(e)["baseline"] == BASE for e in state.experiments()):
        raise SystemExit("already queued")
    # A group for each of the benchmark, so that files follow in the same order.
    train, at = {}, 0
    for generation, files in job.train.items():
        train[f"{generation}-rescored"] = [job.merged(i) for i in range(at, at + len(files))]
        at += len(files)
    source = source_for(state.source(BASE).decode()).encode()
    settings = {**state.meta(BASE)["set"], "DEEP": 1}
    print(new_experiment(hub, state, source, TITLE, settings, play=True, train=train))
    print("If it wins, do not `adopt` it: the recipe needs both copies of the data. Give self-play more nodes instead.")


if __name__ == "__main__":
    import lab

    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    parser.add_argument("command", choices=("request", "status", "queue"))
    globals()[parser.parse_args().command](lab.connect())
