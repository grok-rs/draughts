"""What there is, and what to do next.

`State` is computed from the list of files in the hub. The layout:

    config.json                          settings, may be edited at any time
    code/bundle.tar.gz                   engine and lab sources
    champions/0003.json                  the third network that became best
    data/0003/<session>-<n>-....bin      games the third champion played with itself
    data/0003/<session>-<n>-..._visited.bin   the same, and positions that its searches evaluated
    nets/g0003-a0-v1.bin, .json, .log    candidate: trained while champion 3 reigned,
                                         first attempt, second variant
    recipes/0002.py, .json               training program in use: the highest number
    bench/0001.json, 0001-holdout.bin    frozen data for comparing recipes
    bench/0002.request                   somebody wants a newer one
    experiments/e0007/recipe.py, meta.json, s0.bin, s0.json, s0.log
    trials/<recipe>-b0001/<session>-<n>-<end>-<seconds>.json   a group with settings the lab made up
    trials/<recipe>-b0001/<session>-<n>/m0.bin, ...   its networks, which play the first one:
                                         matches/trial/<session>-<n>.<member>--0/
    screens/                             older groups, of which only the losses are known
    matches/<kind>/<a>--<b>/<session>-<n>-<end>-<seconds>_<pairs>_<faults>
    tunes/0001.json                      numbers of the search to be tuned, see `tuning.py`
    tunes/0001/<as for matches>          one batch of games with moved numbers
    tunes/0001/final.json                what came out; used if it wins its match
    tunes/0002.request                   somebody wants the search tuned (again)
    claims/<task>/<n>                    who works on a training task, until when
    sessions/<session>-<start>-<GPUs>.json
    gpu/<kind>/<as for matches>          what a GPU did and for how long
    failures/<as for matches>.txt        what went wrong

Match results are in the file names, so one listing is enough to add them up.
So are the times of all work (older files lack them): <end> in seconds since
1970, and how long it took.

A recipe that knows `args.members` trains a group of networks at once, and an
experiment then trains *twins*: next to every network one with the settings of
the recipe in use, the same seed and the same batches.
"""

import ast
import functools
import hashlib
import json
import math
import re
import time
from dataclasses import dataclass, field

import stats
import tuning

SAMPLE = 16  # bytes per position

DEFAULTS = {
    # Self-play.
    "nodes": 5000,
    "chunk_minutes": 10,
    "tables_pieces": 6,
    # Positions that each search of a game evaluated, labelled by searches of their own.
    "visited": 2,
    "visited_nodes": 2000,
    # A training attempt needs this many positions of the current champion
    # (by generation, the last entry repeats). If all candidates of an attempt
    # fail, the next attempt waits for as many again.
    "attempt_positions": [8_000_000, 15_000_000, 25_000_000, 40_000_000],
    # Training.
    "window_positions": 150_000_000,
    # Settings on top of the recipe's, one network each. The first is the recipe
    # as it was adopted, so that what research found is what gets trained.
    "variants": [{}, {"HIDDEN": 256}],
    "train_seconds": {"cuda": 900, "cpu": 3600},
    "group": 8,  # networks a GPU trains at once, if the recipe can
    # For variants with a DESIGN of deepnet.py: they learn slower and gain from more data. With equal variants each GPU
    # trains other seeds. 4,500 seconds were 110,000 steps for two networks of width 256 on a T4.
    "design_seconds": 4800,
    "design_group": 2,
    "design_window_positions": 300_000_000,
    "cpu_training_after_minutes": 30,
    # Matches.
    "movetime_ms": 20,
    # As the arena does by itself. Until 30 December 2026 these were 8 and 120: four in ten such openings are lost for one side, so a
    # match needed about twice as many games, and the same difference in strength gave only 0.5 to 0.75 of the Elo.
    "opening_plies": 10,
    "opening_bias": 80,
    "batch_pairs": 300,
    "gate_bounds": [0, 8],
    "gate_max_pairs": 4000,
    "progress_pairs": 1000,
    # Research.
    "bench_positions": 40_000_000,
    "holdout_positions": 200_000,
    "holdout_nodes": 50_000,
    "experiment_seconds": 300,
    "twins": 8,  # seeds of every experiment and of the recipe in use, if it trains groups
    "experiment_seeds": 2,  # if not
    "baseline_seeds": 4,
    # The match is the only test of an experiment with `--play`. For others the
    # loss has shown a gain, and the match has to exclude that it is deceptive.
    "experiment_bounds": [0, 8],
    "experiment_max_pairs": 2000,
    "confirm_bounds": [-4, 4],
    "confirm_max_pairs": 4000,
    # GPUs without work try settings of the recipe, until sessions with a GPU
    # have lasted this many hours in seven days, or until this many groups in a
    # row have led to nothing.
    "research_hours": 20,
    "screens": 48,
    # The settings are compared by games: this many pairs for each network, and
    # no new groups while this many wait for them, since a GPU trains faster
    # than the processors play. Like tuning the search, see below, these games
    # take turns with self-play.
    "trial_pairs": 100,
    "trials_waiting": 6,
    # Tuning the search: size, and seconds for it per second of self-play. With
    # `tune_every` it starts by itself after that many new champions.
    "tune_pairs": 30_000,
    "tune_batch_pairs": 100,
    "tune_per_selfplay": 1.0,
    "tune_bounds": [-2, 4],
    "tune_max_pairs": 6000,
    "tune_every": 0,
    # A session with a GPU ends after this long without GPU work, because the
    # weekly quota runs on, unless a training will be due this soon.
    "gpu_idle_minutes": 10,
    "gpu_wait_minutes": 60,
}

HANDCRAFTED = "handcrafted"
VISITED = "_visited.bin"
MAX_CLAIMS = 3


def to_json(value):
    return json.dumps(value, indent=1).encode()


@functools.lru_cache(1000)
def constant(source, name):
    """A dictionary or tuple written out in a recipe, without running it; {} if there is none."""
    for node in ast.parse(source).body:
        if isinstance(node, ast.Assign) and getattr(node.targets[0], "id", None) == name:
            try:
                return ast.literal_eval(node.value)
            except ValueError:  # it has to be computed
                return {}
    return {}


def grouped(source):
    """Whether a recipe can train several networks at once."""
    return b"members" in source


@dataclass
class Work:
    """Something a session has done, read from a file name."""

    path: str
    session: str
    end: int
    seconds: int


@dataclass
class Task:
    kind: str  # train, experiment, screen, match, bench, tune
    name: str = ""
    detail: dict = field(default_factory=dict)

    def claims(self):
        """What has to be reserved before working on it."""
        return [f"{self.name}-s{s}" for s in self.detail["seeds"]] if self.kind == "experiment" else [self.name]


class State:
    def __init__(self, hub):
        self.hub = hub
        self.files = hub.files()
        self.config = {**DEFAULTS, **(hub.json("config.json") or {})}
        self.results, self.batches, self.work, self.sessions = {}, {}, [], {}
        for path in self.files:
            if m := re.search(r"/(\w+)-\d{4}-(\d{10})-(\d+)[._]", path):
                self.work.append(Work(path, m[1], int(m[2]), int(m[3])))
            elif m := re.fullmatch(r"sessions/(\w+)-(\d+)-(\d+)\.json", path):
                self.sessions[m[1]] = {"start": int(m[2]), "gpus": int(m[3])}
            # matches/<kind>/<a>--<b>/<session>-<n>_<p0>-<p1>-<p2>-<p3>-<p4>_<faults>
            if m := re.fullmatch(r"matches/(\w+/[^/]+)/[^/]+_(\d+)-(\d+)-(\d+)-(\d+)-(\d+)_(\d+)", path):
                counts = [int(x) for x in m.groups()[1:]]
                self.results[m[1]] = stats.add(self.results.get(m[1], [0] * 6), counts)
                self.batches[m[1]] = self.batches.get(m[1], 0) + 1
        self.champion = max(self.numbers("champions"), default=0)

    def gpu_hours(self, days=7):
        """Length of the recent sessions with a GPU, up to their last sign of life."""
        since, seconds = time.time() - days * 86400, 0
        for name, session in self.sessions.items():
            if session["gpus"]:
                last = max((w.end for w in self.work if w.session == name), default=session["start"])
                seconds += max(0, last - max(since, session["start"]))
        return seconds / 3600

    def numbers(self, folder, suffix=".json"):
        pattern = re.compile(rf"{folder}/(\d{{4}}){re.escape(suffix)}")
        return sorted(int(m[1]) for p in self.files if (m := pattern.fullmatch(p)))

    def pairs(self, key):
        return self.results.get(key, [0] * 6)[:5]

    # Champions and their data.

    def champion_net(self, number):
        return self.hub.fixed_json(f"champions/{number:04}.json")["net"]

    def data_files(self, number):
        """The oldest first, but those with positions from searches last."""
        prefix = f"data/{number:04}/"
        ends = {w.path: w.end for w in self.work}
        files = (p for p in self.files if p.startswith(prefix) and p.endswith(".bin"))
        return sorted(files, key=lambda p: (p.endswith(VISITED), ends.get(p, 0), p))

    def positions(self, number):
        return sum(self.files[p] for p in self.data_files(number)) // SAMPLE

    def visited_positions(self):
        """In files that have positions from searches."""
        return sum(size for p, size in self.files.items() if p.startswith("data/") and p.endswith(VISITED)) // SAMPLE

    def total_positions(self):
        return sum(size for p, size in self.files.items() if p.startswith("data/")) // SAMPLE

    def window(self, limit):
        """The newest files that hold about `limit` positions."""
        chosen, total = [], 0
        for number in range(self.champion, -1, -1):
            for path in reversed(self.data_files(number)):
                if chosen and total >= limit:
                    return sorted(chosen)
                chosen.append(path)
                total += self.files[path] // SAMPLE
        return sorted(chosen)

    # Candidates.

    def attempt_size(self):
        sizes = self.config["attempt_positions"]
        return sizes[min(self.champion, len(sizes) - 1)]

    def attempts_due(self):
        return self.positions(self.champion) // self.attempt_size()

    def minutes_to_training(self):
        """Until there is enough data for the next attempt, at the speed of the last hour."""
        missing = (self.attempts_due() + 1) * self.attempt_size() - self.positions(self.champion)
        recent = [w for w in self.work if w.path.startswith("data/") and w.end > time.time() - 3600]
        hourly = sum(self.files[w.path] for w in recent) // SAMPLE
        return 60 * missing / hourly if hourly else float("inf")

    def training_tasks(self):
        """Trainings whose data is there; only the newest attempt counts."""
        due = self.attempts_due()
        if due == 0:
            return []
        names = [(f"g{self.champion:04}-a{due - 1}-v{v}", v) for v in range(len(self.config["variants"]))]
        return [
            Task("train", name, {"variant": self.config["variants"][v]})
            for name, v in names
            if f"nets/{name}.bin" not in self.files and self.claims(name) < MAX_CLAIMS
        ]

    def candidates(self):
        """Networks to test against the champion, the most promising first.

        Those of the previous generation that were not beaten get a chance
        too: the one that became champion was merely tested first.
        """
        found = []
        for path in self.files:
            if not (m := re.fullmatch(r"nets/(g(\d{4})-a(\d+)-v\d+)\.bin", path)):
                continue
            name, generation = m[1], int(m[2])
            if generation == self.champion:
                found.append(name)
            elif generation == self.champion - 1 and name != self.champion_net(self.champion):
                if self.verdict(self.gate_key(name, generation), "gate") != "not better":
                    found.append(name)
        loss = {n: self.hub.fixed_json(f"nets/{n}.json").get("validation", 1) for n in found}
        return sorted(found, key=lambda n: (-int(n[1:5]), loss[n], n))

    def gate_key(self, name, champion=None):
        return f"gate/{name}--{self.champion if champion is None else champion:04}"

    def verdict(self, key, kind):
        c = self.config
        return stats.verdict(self.pairs(key), c[f"{kind}_bounds"], c[f"{kind}_max_pairs"])

    # Research.

    def recipe(self):
        return max(self.numbers("recipes", ".py"), default=0)

    def bench(self):
        return max(self.numbers("bench"), default=0)

    def baseline(self):
        """Pseudo-experiment: the recipe in use on the current bench."""
        return f"r{self.recipe():04}-b{self.bench():04}"

    def experiments(self):
        found = (re.fullmatch(r"experiments/(e\d{4})/meta\.json", p) for p in self.files)
        return sorted(m[1] for m in found if m)

    def meta(self, name):
        if name.startswith("r"):
            recipe = self.hub.fixed_json(f"recipes/{name[1:5]}.json")
            return {"title": "recipe in use", "baseline": name, "bench": int(name[-4:]), "set": recipe.get("set", {})}
        return self.hub.fixed_json(f"experiments/{name}/meta.json")

    def source(self, name):
        path = f"recipes/{name[1:5]}.py" if name.startswith("r") else f"experiments/{name}/recipe.py"
        return self.hub.fetch(path).read_bytes()

    def settings(self, name):
        """All settings of a recipe, also those it leaves as they are in the source."""
        return {**constant(self.source(name), "SETTINGS"), **self.meta(name)["set"]}

    def control(self, name):
        """Settings of the twins trained beside an experiment, or None if it has none."""
        source, meta = self.source(name), self.meta(name)
        if name.startswith("r") or not grouped(source):
            return None
        mine = self.settings(name)
        theirs = {**constant(source, "SETTINGS"), **self.meta(meta["baseline"])["set"]}
        # Networks that differ in these cannot be in one group.
        shared = constant(source, "SHARED")
        return None if mine == theirs or any(mine.get(k) != theirs.get(k) for k in shared) else theirs

    def seeds(self, name):
        if grouped(self.source(name)):
            return self.config["twins"]
        return self.config["baseline_seeds" if name.startswith("r") else "experiment_seeds"]

    def runs(self, name):
        """Results of the finished seeds."""
        paths = {seed: f"experiments/{name}/s{seed}.json" for seed in range(self.seeds(name))}
        return {seed: self.hub.fixed_json(path) for seed, path in paths.items() if path in self.files}

    def losses(self, name):
        """Holdout losses of the finished seeds; a crash counts as None."""
        return {seed: run.get("loss") for seed, run in self.runs(name).items()}

    def open_experiments(self):
        """The baseline, then the experiments compared with a baseline that
        is still current; older ones had their chance."""
        if not self.bench():
            return []
        current = self.baseline()
        return [current] + [e for e in self.experiments() if self.meta(e)["baseline"] == current]

    def experiment_tasks(self):
        tasks, current = [], self.baseline()
        for name in self.open_experiments():
            if name != current and self.judge(name) != "running":
                continue
            seeds, size = range(self.seeds(name)), 1
            if grouped(self.source(name)):
                size = max(1, self.config["group"] // (2 if self.control(name) else 1))
            for start in range(0, len(seeds), size):
                missing = [
                    s
                    for s in seeds[start : start + size]
                    if f"experiments/{name}/s{s}.json" not in self.files and self.claims(f"{name}-s{s}") < MAX_CLAIMS
                ]
                if missing:
                    tasks.append(Task("experiment", name, {"seeds": missing}))
        return tasks

    def judge(self, name):
        """`waiting` for the next benchmark, `running`, `crashed`, `worse loss`,
        `playing`, `better`, `not better` or `abandoned`: nobody will work on it again."""
        meta, losses = self.meta(name), self.losses(name)
        base = meta["baseline"]
        if meta["bench"] > self.bench() and base.startswith(f"r{self.recipe():04}-"):
            return "waiting"
        if None in losses.values():
            return "crashed"
        outdated = base != self.baseline()
        # With a part of the seeds the verdict would change with every result.
        if any(len(self.losses(n)) + self.lost_seeds(n) < self.seeds(n) for n in (name, base)):
            return "abandoned" if outdated else "running"
        if not losses or len(self.good_losses(base)) < 2:
            return "abandoned"
        if not meta.get("play") and not self.loss_is_lower(name):
            return "worse loss"
        kind = "experiment" if meta.get("play") else "confirm"
        return self.verdict(self.experiment_key(name), kind) or ("abandoned" if outdated else "playing")

    def twins(self, name):
        """Losses of an experiment, each with that of its twin under the settings in use."""
        return [(run["loss"], run["control"]) for run in self.runs(name).values() if run["loss"] and run.get("control")]

    def loss_is_lower(self, name):
        twins = self.twins(name)
        if len(twins) > 1:
            return stats.twins_lower(twins)
        return stats.lower([*self.losses(name).values()], [*self.good_losses(self.meta(name)["baseline"]).values()])

    def good_losses(self, name):
        return {seed: loss for seed, loss in self.losses(name).items() if loss is not None}

    def lost_seeds(self, name):
        """Number of seeds without a result that will not be tried again."""
        missing = [f"{name}-s{s}" for s in range(self.seeds(name)) if f"experiments/{name}/s{s}.json" not in self.files]
        return sum(self.claims(task) >= MAX_CLAIMS and not self.in_work(task) for task in missing)

    def experiment_key(self, name):
        return f"experiment/{name}--{self.meta(name)['baseline']}"

    def adoption(self):
        """A winner the lab itself proposed. It waits for experiments of others, which a new recipe would end."""
        names = self.open_experiments()[1:]
        if any("screens" not in self.meta(e) and self.judge(e) in ("running", "playing") for e in names):
            return None
        return next((e for e in names if "screens" in self.meta(e) and self.judge(e) == "better"), None)

    # Screens: research without a human, see `propose.py`.

    def tune(self):
        """Ranges of the settings that may be tuned: {name: (scale, low, high)}."""
        known = constant(self.source(self.baseline()), "SETTINGS")
        ranges = constant(self.source(self.baseline()), "TUNE")
        fixed = constant(self.source(self.baseline()), "SHARED")  # equal in a group, so a screen cannot vary them
        usable = lambda k, s, a, b: k in known and k not in fixed and a < b and (s != "log" or a > 0)
        return {k: (s, a, b) for k, (s, a, b) in ranges.items() if usable(k, s, a, b)}

    def series(self):
        """Folder of the screens that can be compared: the same bench, program and untuned settings."""
        rest = {k: v for k, v in self.settings(self.baseline()).items() if k not in self.tune()}
        content = self.source(self.baseline()) + json.dumps(rest, sort_keys=True).encode()
        return f"trials/{hashlib.sha256(content).hexdigest()[:8]}-b{self.bench():04}"

    def screens(self):
        folder = self.series() + "/"
        return sorted(p for p in self.files if p.startswith(folder) and p.endswith(".json"))

    def trials(self, path):
        """(member, its match, its networks) of a screen, without those that crashed."""
        folder, name = path.rsplit("/", 1)
        label = "-".join(name.split("-")[:2])
        members = self.hub.fixed_json(path)["members"]
        nets = lambda i: (f"{folder}/{label}/m{i}", f"{folder}/{label}/m0")
        return [(m, f"trial/{label}.{i}--0", nets(i)) for i, m in enumerate(members) if i and m["loss"] is not None]

    def unplayed(self, path):
        """The matches that a screen still needs."""
        return [(key, nets) for _, key, nets in self.trials(path) if sum(self.pairs(key)) < self.config["trial_pairs"]]

    def played(self):
        """Screens whose games are all played."""
        return [path for path in self.screens() if not self.unplayed(path)]

    def own_experiments(self):
        """Those that came out of the present series."""
        series = self.series()
        return [e for e in self.experiments() if self.meta(e).get("series") == series]

    def screens_since(self):
        """Groups trained and played since the lab last proposed something."""
        return len(self.played()) - max((self.meta(e)["screens"] for e in self.own_experiments()), default=0)

    def bench_is_outdated(self):
        """Whether the benchmark is older than positions from searches. What it says is of little use then."""
        if not self.bench() or not self.config["visited"]:
            return False
        return not self.hub.fixed_json(f"bench/{self.bench():04}.json").get("visited")

    def research_goes_on(self):
        if not self.bench() or self.bench_is_outdated() or not self.tune():
            return False
        if self.screens_since() >= self.config["screens"]:
            return False
        return self.gpu_hours() < self.config["research_hours"]

    def trial_tasks(self):
        """Games between the networks of a screen, the oldest first."""
        if not self.bench() or not self.tune():
            return []
        waiting = sorted((path for path in self.screens() if self.unplayed(path)), key=lambda p: p.split("-")[-2:])
        pairs = self.config["trial_pairs"]
        return [Task("match", key, {"nets": [nets], "pairs": pairs}) for p in waiting for key, nets in self.unplayed(p)]

    def screen_tasks(self):
        if not self.research_goes_on():
            return []
        if len(self.screens()) - len(self.played()) >= self.config["trials_waiting"]:
            return []
        # Always the same task: what is tried is random, so nobody has to reserve anything.
        return [Task("screen", self.series())]

    def screen_runs(self):
        """What is known of the strength of settings, for `propose`: screens, and experiments that were played."""
        from propose import encode  # needs numpy, which lab.py does without

        tune, runs = self.tune(), []
        for path in self.screens():
            members = self.hub.fixed_json(path)["members"]
            found = [(encode(m["set"], tune), None, 0.0, path) for m in members if m["loss"] is None]
            for member, key, _ in self.trials(path):
                if sum(self.pairs(key)):
                    found.append((encode(member["set"], tune), *self.deficit(key), path))
            if found:
                runs += [(encode(members[0]["set"], tune), 0.0, 0.0, path), *found]
        for e in self.experiments():
            key = self.experiment_key(e)
            if self.meta(e)["bench"] != self.bench() or sum(self.pairs(key)) < stats.MIN_PAIRS:
                continue
            if any(self.source(n) != self.source(self.baseline()) for n in (e, self.meta(e)["baseline"])):
                continue
            # Only numbers that may be tuned make the difference.
            first, then = self.settings(self.meta(e)["baseline"]), self.settings(e)
            now = self.settings(self.baseline())
            if all(x.get(k) == now.get(k) for x in (first, then) for k in {*now, *x} - {*tune}):
                runs += [(encode(first, tune), 0.0, 0.0, e), (encode(then, tune), *self.deficit(key), e)]
        return runs

    def deficit(self, key):
        """Elo that the first player of a match lacks, and the standard error."""
        elo, margin = stats.elo(self.pairs(key))
        # A few pairs may all be alike and then show no spread.
        return -elo, max(margin / 1.96, 30 / math.sqrt(sum(self.pairs(key))))

    def proposal(self):
        """Settings that deserve an experiment, or None.

        The first after 4 played screens, the next after another 8, then 16: while a
        recipe is in use, every further one is another chance for a false winner.
        """
        if not self.research_goes_on():
            return None
        mine = [e for e in self.own_experiments() if self.meta(e)["baseline"] == self.baseline()]
        if self.screens_since() < 4 * 2 ** len(mine) or any(self.judge(e) in ("running", "playing") for e in mine):
            return None
        import propose

        here = propose.encode(self.settings(self.baseline()), self.tune())
        place = propose.best(self.screen_runs(), here, len(self.played()))
        return None if place is None else propose.decode(place, self.tune())

    # Claims.

    def claims(self, task):
        return sum(p.startswith(f"claims/{task}/") for p in self.files)

    def given_up(self):
        """Tasks of the last two days that were begun too often, without a result."""
        results = (
            (r"(g\d.*)", r"nets/\1.bin"),
            (r"(e\d+|r\d+-b\d+)-(s\d+)", r"experiments/\1/\2.json"),
            (r"bench-(\d+)", r"bench/\1.json"),
        )
        lost = []
        for name in sorted({p.split("/")[1] for p in self.files if p.startswith("claims/")}):
            done = any(re.sub(task, path, name) in self.files for task, path in results if re.fullmatch(task, name))
            if not done and self.claims(name) >= MAX_CLAIMS:
                until = self.hub.fixed_json(f"claims/{name}/{self.claims(name) - 1}")["until"]
                if -2 * 86400 < until - time.time() < 0:
                    lost.append(name)
        return lost

    def in_work(self, task):
        """The claim of the session that works on a task, if any."""
        n = self.claims(task)
        claim = self.hub.fixed_json(f"claims/{task}/{n - 1}") if n else {"until": 0}
        return claim if claim["until"] > time.time() else None

    # Tuning the search, see `tuning.py`.

    def tune_doc(self, number):
        return self.hub.fixed_json(f"tunes/{number:04}.json")

    def tune_batches(self, number):
        """(name, pair counts) of every batch, in the order of their ends."""
        pattern = re.compile(rf"tunes/{number:04}/(\w+-\d+)-(\d+)-\d+_(\d+)-(\d+)-(\d+)-(\d+)-(\d+)_\d+")
        found = sorted((int(m[2]), m[1], [int(m[i]) for i in range(3, 8)]) for p in self.files if (m := pattern.fullmatch(p)))
        return [(name, pairs) for _, name, pairs in found]

    def tune_centre(self, number):
        doc = self.tune_doc(number)
        planned = doc["pairs"] / self.config["tune_batch_pairs"]
        return tuning.estimate(doc["parameters"], self.tune_batches(number), planned)

    def tune_verdict(self, number):
        """`running`, `playing`, `better` or `not better`."""
        if not self.tune_doc(number)["parameters"]:
            return "not better"  # an engine without any
        if f"tunes/{number:04}/final.json" not in self.files:
            return "running"
        return self.verdict(f"tune/{number:04}--before", "tune") or "playing"

    def search_values(self):
        """Numbers of the search to play with, {} for what the engine has built in."""
        values = {}
        for n in self.numbers("tunes"):  # a later one may have tuned other numbers
            if self.tune_verdict(n) == "better":
                values |= self.hub.fixed_json(f"tunes/{n:04}/final.json")
        return values

    def tune_tasks(self):
        """The newest if it is not finished, else a next one if somebody asked or it is time."""
        number, last = max(self.numbers("tunes"), default=0), 0
        if number:
            verdict, last = self.tune_verdict(number), self.tune_doc(number)["champion"]
            if verdict == "running":
                return [Task("tune", f"tune-{number:04}", {"number": number})]
            if verdict == "playing":
                return []
        every = self.config["tune_every"]
        due = every and self.champion - last >= every
        if due or f"tunes/{number + 1:04}.request" in self.files:
            return [Task("tune", f"tune-{number + 1:04}", {"number": number + 1, "new": True})]
        return []

    # Plans.

    def gpu_tasks(self):
        return self.training_tasks() + self.experiment_tasks() + self.screen_tasks()

    def match_tasks(self):
        tasks = []
        champion = None
        for name in self.candidates():
            key = self.gate_key(name)
            if self.verdict(key, "gate") is None:
                champion = champion or self.champion_net(self.champion)
                tasks.append(Task("match", key, {"nets": [(name, champion)]}))
        for name in self.open_experiments()[1:]:
            if self.judge(name) == "playing":
                # Seeds differ in strength, so a match should not hang on one
                # of them: equal ones first, then all other combinations.
                base = self.meta(name)["baseline"]
                mine, theirs = list(self.losses(name)), list(self.good_losses(base))
                nets = [
                    (f"experiments/{name}/s{s}", f"experiments/{base}/s{theirs[(i + shift) % len(theirs)]}")
                    for shift in range(len(theirs))
                    for i, s in enumerate(mine)
                ]
                tasks.append(Task("match", self.experiment_key(name), {"nets": nets}))
        if (number := max(self.numbers("tunes"), default=0)) and self.tune_verdict(number) == "playing":
            name, final = self.champion_net(self.champion), self.hub.fixed_json(f"tunes/{number:04}/final.json")
            before = {p: start for p, start, *_ in self.tune_doc(number)["parameters"]}
            tasks.append(Task("match", f"tune/{number:04}--before", {"nets": [(name, name)], "values": (final, before)}))
        if self.champion >= 2:
            # An independent look at real progress: the matches that choose a
            # champion flatter it.
            key = f"progress/{self.champion:04}--{self.champion - 2:04}"
            if sum(self.pairs(key)) < self.config["progress_pairs"]:
                nets = [(self.champion_net(self.champion), self.champion_net(self.champion - 2))]
                tasks.append(Task("match", key, {"nets": nets}))
        return tasks

    def bench_task(self):
        """The first benchmark when there is enough data, later ones on request or when it is outdated."""
        number = self.bench() + 1
        wanted = number == 1 or f"bench/{number:04}.request" in self.files
        # The newest files come first, so half of the new one will have positions from searches.
        wanted |= self.bench_is_outdated() and self.visited_positions() >= self.config["bench_positions"] // 2
        if not wanted or self.total_positions() < self.config["bench_positions"]:
            return []
        name = f"bench-{number:04}"
        return [Task("bench", name)] if self.claims(name) < MAX_CLAIMS else []

    def promotion(self):
        """A candidate that has beaten the champion, if any."""
        return next((n for n in self.candidates() if self.verdict(self.gate_key(n), "gate") == "better"), None)


def new_experiment(hub, state, source, title, settings, **about):
    """Queues a recipe as an experiment against the one in use and returns its name."""
    meta = {"title": title, "baseline": state.baseline(), "bench": state.bench(), "set": settings}
    meta |= {"time": time.strftime("%Y-%m-%d %H:%M"), **about}
    number = max((int(e[1:]) for e in state.experiments()), default=0) + 1
    while True:
        folder = f"experiments/e{number:04}"
        if hub.create(f"{folder}/meta.json", to_json(meta), title, {f"{folder}/recipe.py": source}):
            return f"e{number:04}"
        number += 1


def adopt(hub, state, name):
    """Makes a winner the recipe in use. Returns its number, or None if another one came first."""
    meta, number = state.meta(name), state.recipe() + 1
    about = {"title": meta["title"], "from": name, "set": meta["set"], "pairs": state.pairs(state.experiment_key(name))}
    files = {f"recipes/{number:04}.py": state.source(name)}
    return number if hub.create(f"recipes/{number:04}.json", to_json(about), f"recipe {number}", files) else None
