"""One session: looks at what there is, does the most useful thing, repeats.

    python worker.py --hub USER/REPOSITORY --hours 11.3
    python worker.py --smoke                  five-minute check, touches no hub

The processor plays: matches that decide something come first, then self-play.
Every GPU trains: candidates for the champion first, then research experiments,
then settings that the lab makes up itself.
Any number of sessions may run at once and any of them may be killed; see
`planner.py` for how they share the work.
"""

import argparse
import functools
import json
import os
import secrets
import subprocess
import sys
import threading
import time
import traceback
from pathlib import Path

import numpy as np

import deepnet
import harness
import propose
import rescore
import tuning
from engine import LAB, Programs, cpus, describe_cpu
from hub import DirHub, open_hub
from planner import HANDCRAFTED, VISITED, State, Task, adopt, grouped, new_experiment, to_json

MAX_FAILURES = 5


def log(*words):
    print(time.strftime("%H:%M:%S"), *words, flush=True)


def gpu_count():
    try:
        out = subprocess.run(["nvidia-smi", "-L"], capture_output=True, text=True).stdout
    except FileNotFoundError:
        return 0
    return sum(line.startswith("GPU ") for line in out.splitlines())


class Tunable(Programs):
    """Programs that play with other numbers in the search than those built in."""

    values = {}, {}  # of the two players; with itself the champion plays with the first

    def parameters(self):
        """Name, value, smallest, largest and step of each number; [] if the engine does not list them."""
        done = subprocess.run([self.shashki, "params"], capture_output=True, text=True)
        rows = [line.split() for line in done.stdout.splitlines()]
        return [[name, *map(int, numbers)] for name, *numbers in rows if len(numbers) == 4 and numbers[0].lstrip("-").isdigit()]

    def _run(self, command):
        flags = {"arena": ["--option1", "--option2"], "generate": ["--option"]}.get(command[1], [])
        if any(self.values) and flags:
            # Values from an older engine may be unknown to this one.
            known = {p[0] for p in self.parameters()}
            for flag, values in zip(flags, self.values):
                command = [*command, *(w for k, v in values.items() if k in known for w in (flag, f"{k}={v}"))]
        return super()._run(command)


class Worker:
    def __init__(self, hub, programs, work, hours, devices, session=None):
        self.hub, self.programs, self.devices = hub, programs, devices
        self.work = Path(work)
        self.deadline = time.monotonic() + hours * 3600
        self.session = session or secrets.token_hex(4)
        self.lock = threading.Lock()
        self.count = 0  # files named by this session
        self.busy = 0  # devices at work
        self.finished = 0  # device threads that ended
        self.stop = False  # device threads start nothing new
        self.idle_limit = 600.0  # seconds a GPU may wait for work
        self.failures = {}  # in a row, of the processor and of each device
        self.owed = 0.0  # seconds of tuning the search
        self.put_off = {}  # matches and tunes that failed: until when
        self.rate = None  # self-play positions per second
        self.waiting = {}  # training tasks: when this session first saw them

    # Helpers.

    def left(self):
        return self.deadline - time.monotonic()

    def label(self):
        with self.lock:
            self.count += 1
            return f"{self.session}-{self.count:04}"

    def record(self, start):
        """Name for what was done since `start`, a time.time(); the planner reads the times from it."""
        return f"{self.label()}-{time.time():.0f}-{time.time() - start:.0f}"

    def scratch(self, name):
        folder = self.work / "scratch" / f"{self.label()}-{name}"
        folder.mkdir(parents=True)
        return folder

    def network(self, name):
        """Local file of `g0003-a0-v1` or `experiments/e0007/s0`; None is the hand-written evaluation."""
        if name == HANDCRAFTED:
            return None
        return self.hub.fetch(f"{name}.bin" if "/" in name else f"nets/{name}.bin")

    def claim(self, state, names, seconds):
        """Reserves names, so that two sessions do not train the same thing."""
        if any(state.in_work(name) for name in names):
            return False
        content = to_json({"session": self.session, "id": secrets.token_hex(4), "until": time.time() + seconds})
        first, *others = [f"claims/{name}/{state.claims(name)}" for name in names]
        return self.hub.create(first, content, f"claim {names[0]}", dict.fromkeys(others, content))

    def threads(self):
        # A training process keeps one processor busy.
        return max(1, cpus() - sum(d != "cpu" for d in self.devices[: self.busy]))

    # Training.

    def run_recipe(self, recipe, groups, folder, seconds, members, device):
        """Runs a training program for `members`, a list of (seed, settings).

        Returns a network file or None for each, and the output. Only recipes
        that train groups can have more than one member.
        """
        manifest, logfile = folder / "manifest.json", folder / "log.txt"
        manifest.write_text(json.dumps({g: [str(self.hub.fetch(p)) for p in files] for g, files in groups.items()}))
        command = [sys.executable, str(recipe), "--data", str(manifest)]
        command += ["--seconds", str(seconds), "--device", device.split(":")[0]]
        outs = [folder / f"net{i}.bin" for i in range(len(members))]
        if grouped(Path(recipe).read_bytes()):
            listed = [{"seed": seed, "set": settings, "out": str(out)} for (seed, settings), out in zip(members, outs)]
            (folder / "members.json").write_text(json.dumps(listed))
            command += ["--members", str(folder / "members.json")]
        else:
            ((seed, settings),) = members
            command += ["--out", str(outs[0]), "--seed", str(seed)]
            for key, value in settings.items():
                command += ["--set", f"{key}={json.dumps(value)}"]
        environment = {**os.environ, "PYTHONPATH": str(LAB)}
        # The recipe needs no access to the hub.
        environment.pop("HF_TOKEN", None)
        if device.startswith("cuda:"):
            environment["CUDA_VISIBLE_DEVICES"] = device.split(":")[1]
            environment["OMP_NUM_THREADS"] = "1"
        with open(logfile, "w") as output:
            try:
                status = subprocess.run(
                    command, stdout=output, stderr=subprocess.STDOUT, env=environment, timeout=1.5 * seconds + 600
                ).returncode
            except subprocess.TimeoutExpired:
                status = "timeout"
        text = logfile.read_text()
        if status != 0:
            text += f"\nended with status {status}\n"
        return [out if status == 0 and out.is_file() else None for out in outs], text

    def score(self, net, positions):
        """The holdout loss and more; a network that was not written has none."""
        return {"loss": None} if net is None else harness.score(self.programs.selfplay, net, positions)

    def train(self, state, task, device):
        c, design = state.config, task.detail["variant"].get("DESIGN")
        if design and device == "cpu":
            return False  # it would take days
        start = time.time()
        seconds = c["design_seconds"] if design else c["train_seconds"]["cpu" if device == "cpu" else "cuda"]
        if self.left() < 1.5 * seconds + 300 or not self.claim(state, task.claims(), 1.5 * seconds + 1200):
            return False
        files = state.window(c["design_window_positions" if design else "window_positions"])
        groups = {}
        for path in files:
            groups.setdefault(path.split("/")[1], []).append(path)
        number = state.recipe()
        recipe = self.hub.fetch(f"recipes/{number:04}.py")
        settings = {**self.hub.fixed_json(f"recipes/{number:04}.json").get("set", {}), **task.detail["variant"]}
        # On a GPU several seeds cost little more than one, and the best is kept.
        seeds = range(c["group"] if device != "cpu" and grouped(recipe.read_bytes()) else 1)
        folder = self.scratch(task.name)
        if design:
            source, recipe = Path(recipe).read_text(), folder / "recipe.py"
            recipe.write_text(deepnet.source_for(source))
            size, variant = c["design_group"], int(task.name.rsplit("-v", 1)[1])
            seeds = range(size * variant, size * (variant + 1))
        log(f"training {task.name} x {len(seeds)} on {device}: {len(files)} files, recipe {number}, {settings}")
        nets, text = self.run_recipe(recipe, groups, folder, seconds, [(s, settings) for s in seeds], device)
        if not any(nets):
            self.hub.put({f"nets/{task.name}-failed-{self.label()}.log": text.encode()}, f"{task.name} failed")
            raise RuntimeError(f"training failed:\n{text[-2000:]}")
        # The part of the data that every recipe holds back ranks the candidates.
        held = folder / "held.bin"
        with open(held, "wb") as f:
            for path in files:
                records = np.fromfile(self.hub.fetch(path), dtype=harness.RECORD)
                f.write(records[len(records) - len(records) // 100 :].tobytes())
        results = [(self.score(net, held), net) for net in nets if net]
        result, net = min(results, key=lambda r: r[0]["loss"])
        validation = result["loss"]
        meta = {
            "validation": validation,
            "seeds": [r["loss"] for r, _ in results],
            "study": result.get("study"),
            "recipe": number,
            "set": settings,
            "positions": sum(state.files[p] for p in files) // 16,
            **self.circumstances(start, device),
        }
        name = f"nets/{task.name}"
        # The .json comes with the .bin in one step: a network is never half there.
        files = {f"{name}.bin": net, f"{name}.json": to_json(meta), f"{name}.log": text.encode()}
        self.hub.put(files | self.spent(start, task, device), f"net {task.name}")
        log(f"{task.name}: validation {validation:.6f}")
        return True

    def circumstances(self, start, device):
        return {"device": device, "session": self.session, "seconds": int(time.time() - start)}

    def spent(self, start, task, device):
        """A file whose name says how long a GPU was busy."""
        if device == "cpu":
            return {}
        return {f"gpu/{task.kind}/{self.record(start)}_{device.replace(':', '')}": task.name.encode()}

    def experiment(self, state, task, device):
        start, seconds, seeds = time.time(), state.config["experiment_seconds"], task.detail["seeds"]
        if self.left() < 1.5 * seconds + 300 or not self.claim(state, task.claims(), 1.5 * seconds + 1200):
            return False
        name, meta, control = task.name, state.meta(task.name), state.control(task.name)
        bench = self.hub.fixed_json(f"bench/{meta['bench']:04}.json")
        source = f"recipes/{name[1:5]}.py" if name.startswith("r") else f"experiments/{name}/recipe.py"
        log(f"experiment {name}, seeds {seeds} on {device}: {meta['title']}")
        members = [(s, x) for x in [meta.get("set", {})] + ([control] if control else []) for s in seeds]
        nets, text = self.run_recipe(
            self.hub.fetch(source), {**bench["train"], **meta.get("train", {})}, self.scratch(name), seconds, members, device
        )
        if not any(nets) and (name.startswith("r") or "screens" in meta):
            # The recipe in use has worked before, so this says something about
            # the machine. Without a result the seeds are tried again.
            log_name = f"experiments/{name}/failed-s{seeds[0]}-{self.label()}.log"
            self.hub.put({log_name: text.encode()}, f"{name} failed")
            raise RuntimeError(f"the recipe in use failed:\n{text[-2000:]}")
        results = [self.score(net, self.hub.fetch(bench["holdout"])) for net in nets]
        files = {f"experiments/{name}/s{seeds[0]}.log": text.encode()}
        for i, seed in enumerate(seeds):
            path, result = f"experiments/{name}/s{seed}", {**results[i], **self.circumstances(start, device)}
            if control:
                result["control"] = results[len(seeds) + i]["loss"]
            if nets[i] is None:
                result["error"] = text[-1500:]
            else:
                files[f"{path}.bin"] = nets[i]
            files[f"{path}.json"] = to_json(result)
        self.hub.put(files | self.spent(start, task, device), f"experiment {name}")
        log(f"experiment {name}: losses {[r['loss'] for r in results]}")
        return True

    def screen(self, state, task, device):
        """Trains the recipe in use and other settings of it side by side; see `propose.py`."""
        start, seconds, seed = time.time(), state.config["experiment_seconds"], secrets.randbelow(2**31)
        if self.left() < 1.5 * seconds + 300:
            return False
        bench = self.hub.fixed_json(f"bench/{state.bench():04}.json")
        here, tune = state.settings(state.baseline()), state.tune()
        places = propose.suggest(state.screen_runs(), propose.encode(here, tune), state.config["group"] - 1, seed)
        sets = [here] + [{**here, **propose.decode(place, tune)} for place in places]
        log(f"screen on {device}: {[{k: x[k] for k in tune} for x in sets[1:]]}")
        recipe = self.hub.fetch(f"recipes/{state.recipe():04}.py")
        nets, text = self.run_recipe(
            recipe, bench["train"], self.scratch("screen"), seconds, [(seed, x) for x in sets], device
        )
        if not nets[0]:
            raise RuntimeError(f"the recipe in use failed:\n{text[-2000:]}")
        losses = [self.score(net, self.hub.fetch(bench["holdout"]))["loss"] for net in nets]
        members = [{"set": x, "loss": loss} for x, loss in zip(sets, losses)]
        content, record = {"members": members, **self.circumstances(start, device)}, self.record(start)
        # The networks play each other later, because the loss does not tell which is stronger.
        folder = f"{task.name}/{'-'.join(record.split('-')[:2])}"
        files = {f"{folder}/m{i}.bin": net for i, net in enumerate(nets) if net}
        self.hub.put({f"{task.name}/{record}.json": to_json(content)} | files, "screen")
        log(f"screen: losses {losses}")
        return True

    def propose_experiment(self, state):
        """Turns the best settings of the screens into an experiment, if it is time for one."""
        if (found := state.proposal()) is None:
            return False
        series, number = state.series(), len(state.played())
        # GPUs that work side by side have the same idea within seconds.
        if not self.claim(state, [f"proposal-{series.split('/')[1]}-{len(state.own_experiments())}"], 600):
            return False
        base = state.meta(state.baseline())["set"]
        title = "automatic: " + ", ".join(f"{k} {v:g}" for k, v in found.items())
        about = {"series": series, "screens": number, "play": True}
        name = new_experiment(self.hub, state, state.source(state.baseline()), title, {**base, **found}, **about)
        log(f"experiment {name}, {title}")
        return True

    # Playing.

    def play(self, state, first, second, pairs, *values):
        """Pairs of games between two networks, with numbers of the search for each if given."""
        self.programs.values = tuple({**state.search_values(), **v} for v in values or ({}, {}))
        counts, faults, report = self.programs.match(
            self.network(first), self.network(second), pairs, self.threads(), state.config
        )
        if faults > pairs * 0.02:
            raise RuntimeError(f"too many faults, result dropped: {report}")
        return counts, faults, report

    def match(self, state, task):
        start, nets = time.time(), task.detail["nets"]
        first, second = nets[state.batches.get(task.name, 0) % len(nets)]
        pairs = task.detail.get("pairs", state.config["batch_pairs"])
        log(f"match {task.name}: {first} against {second}, {pairs} pairs")
        counts, faults, report = self.play(state, first, second, pairs, *task.detail.get("values", ()))
        path = f"matches/{task.name}/{self.record(start)}_{'-'.join(map(str, counts))}_{faults}"
        self.hub.put({path: report.encode()}, f"match {task.name}")
        log(report.splitlines()[0])

    def trial(self, state, task):
        """A match of a screen. It costs time for self-play, as tuning does."""
        start = time.time()
        self.match(state, task)
        self.owed -= time.time() - start

    def tune(self, state, task):
        """Begins to tune the search, plays a batch for it or ends it."""
        start, number = time.time(), task.detail["number"]
        folder = f"tunes/{number:04}"
        if task.detail.get("new"):
            wanted = (state.hub.json(f"{folder}.request") or {}).get("names")
            now = state.search_values()
            parameters = [
                [name, now.get(name, value), *rest]
                for name, value, *rest in self.programs.parameters()
                if not wanted or name in wanted
            ]
            about = {"parameters": parameters, "pairs": state.config["tune_pairs"], "champion": state.champion}
            self.hub.create(f"{folder}.json", to_json(about), f"tune {number}")
            log(f"tune {number}: {parameters or 'this engine has no parameters'}")
            return
        doc, centre = state.tune_doc(number), state.tune_centre(number)
        names = [p[0] for p in doc["parameters"]]
        if sum(sum(pairs) for _, pairs in state.tune_batches(number)) >= doc["pairs"]:
            final = dict(zip(names, map(round, centre)))
            self.hub.create(f"{folder}/final.json", to_json(final), f"tune {number} ends")
            log(f"tune {number} ends with {final}")
            return
        label, net = self.label(), state.champion_net(state.champion)
        values = tuning.players(doc["parameters"], centre, label)
        counts, faults, report = self.play(state, net, net, state.config["tune_batch_pairs"], *values)
        path = f"{folder}/{label}-{time.time():.0f}-{time.time() - start:.0f}_{'-'.join(map(str, counts))}_{faults}"
        self.hub.put({path: report.encode()}, f"tune {number}")
        self.owed -= time.time() - start
        log(f"tune {number}: {dict(zip(names, (round(v, 1) for v in centre)))}, {report.splitlines()[0]}")

    def promote(self, state):
        """Crowns a candidate whose match is decided."""
        name = state.promotion()
        if name is None:
            return False
        key = state.gate_key(name)
        content = {"net": name, "pairs": state.pairs(key), "beat": state.champion_net(state.champion)}
        content["time"] = int(time.time())
        number = state.champion + 1
        if self.hub.create(f"champions/{number:04}.json", to_json(content), f"champion {number}: {name}"):
            log(f"NEW CHAMPION {number}: {name}, pairs {content['pairs']}")
        return True

    def selfplay(self, state):
        start = time.time()
        minutes = min(state.config["chunk_minutes"], self.left() / 60 - 3)
        positions = int(self.rate * minutes * 60) if self.rate else 1000 * state.config["chunk_minutes"] * cpus()
        folder = self.scratch("games")
        file = folder / "games.bin"
        net = self.network(state.champion_net(state.champion))
        self.programs.values = (state.search_values(),)
        c = state.config
        about = c["nodes"], self.threads(), file, c["visited"], c["visited_nodes"]
        self.rate = self.programs.generate(net, max(positions, 1000), *about)
        size = file.stat().st_size // 16
        suffix = VISITED if c["visited"] else ".bin"
        self.hub.put({f"data/{state.champion:04}/{self.record(start)}{suffix}": file}, f"{size} positions")
        mix = harness.mixture(np.fromfile(file, dtype=harness.RECORD))
        file.unlink()
        self.owed = (time.time() - start) * state.config["tune_per_selfplay"]
        log(f"self-play of champion {state.champion}: {size} positions, {self.rate:.0f}/s, {mix}")

    def make_bench(self, state, task):
        """Freezes data for experiments and has the champion play a holdout with deep searches."""
        if self.left() < 5400 or not self.claim(state, task.claims(), 7200):
            return False
        log("making the benchmark")
        files = state.window(state.config["bench_positions"])
        groups = {}
        for path in files:
            groups.setdefault(path.split("/")[1], []).append(path)
        holdout = self.scratch("bench") / "holdout.bin"
        net = self.network(state.champion_net(state.champion))
        c = state.config
        nodes = c["holdout_nodes"]
        self.programs.generate(net, c["holdout_positions"], nodes, self.threads(), holdout, c["visited"], nodes)
        records = np.fromfile(holdout, dtype=harness.RECORD)
        boards = lambda r: (r["white"] * np.uint64(0x9E3779B97F4A7C15) ^ r["black"]) * np.uint64(0xBF58476D1CE4E5B9) ^ r["kings"]
        known = np.zeros(len(records), bool)
        for path in files:
            known |= np.isin(boards(records), boards(np.fromfile(self.hub.fetch(path), dtype=harness.RECORD)))
        records = records[~known]
        number = int(task.name[-4:])
        target = f"bench/{number:04}-holdout.bin"
        content = {"train": groups, "holdout": target, "positions": len(records), "champion": state.champion}
        content["visited"] = int(np.count_nonzero(records["visited"]))
        self.hub.put({f"bench/{number:04}.json": to_json(content), target: records.tobytes()}, task.name)
        log(f"{task.name}: {len(records)} positions, {known.sum()} dropped because the training data has them")
        return True

    # The loops.

    def processor_step(self):
        state = State(self.hub)
        if self.promote(state):
            return
        if state.bench() and (winner := state.adoption()):
            log(f"recipe {adopt(self.hub, state, winner)}: {state.meta(winner)['title']}")
            return
        games = [(self.match, task) for task in state.match_tasks()]
        if self.owed > 0:
            games += [(self.tune, task) for task in state.tune_tasks()]
            games += [(self.trial, task) for task in state.trial_tasks()]
        if self.left() > rescore.LEFT:
            games += [(functools.partial(rescore.work, self), task) for task in rescore.tasks(state)]
        for play, task in games:
            if self.put_off.get(task.name, 0) < time.monotonic():
                # If it fails, the rest goes first for an hour: one bad match must not stop everything.
                self.put_off[task.name] = time.monotonic() + 3600
                play(state, task)
                self.put_off[task.name] = 0
                return
        if not self.devices:
            # An hour of processor work: not while a GPU is rented.
            for task in state.bench_task():
                if self.make_bench(state, task):
                    return
            # Nobody with a GPU came: train here rather than wait for ever.
            for task in state.training_tasks():
                seen = self.waiting.setdefault(task.name, time.monotonic())
                if time.monotonic() - seen >= 60 * state.config["cpu_training_after_minutes"]:
                    if self.train(state, task, "cpu"):
                        return
        self.selfplay(state)

    def device_step(self, device):
        """Returns False if there was nothing to do."""
        state = State(self.hub)
        soon = state.minutes_to_training() < state.config["gpu_wait_minutes"]
        self.idle_limit = 60 * state.config["gpu_wait_minutes" if soon else "gpu_idle_minutes"]
        for task in state.gpu_tasks():
            if task.kind == "screen" and self.propose_experiment(state):
                return True
            with self.lock:
                self.busy += 1
            try:
                if getattr(self, task.kind)(state, task, device):
                    return True
            finally:
                with self.lock:
                    self.busy -= 1
        # While screens wait for their games there is none to train, but perhaps enough are played.
        return self.propose_experiment(state)

    def guarded(self, step, *args):
        """Runs a step; a failure is reported and tried again later, but not for ever."""
        who = args[0] if args else "cpu"
        try:
            result = step(*args)
            self.failures[who] = 0
            return result
        except Exception:
            self.failures[who] = self.failures.get(who, 0) + 1
            text = traceback.format_exc()
            log(f"failure {self.failures[who]} of {MAX_FAILURES} on {who}\n{text}")
            try:
                self.hub.put({f"failures/{self.record(time.time())}.txt": text.encode()}, f"failure on {who}")
            except Exception as e:
                log(f"not reported: {e}")
            time.sleep(min(60, self.left() / 10) if self.left() > 0 else 0)
            return True

    def device_works(self, device):
        """A GPU that fails at everything must not use up the tries of every task."""
        program = "import torch; a = torch.ones(8, 8, device='cuda'); (a @ a).sum().item()"
        environment = {**os.environ, "CUDA_VISIBLE_DEVICES": device.split(":")[-1]}
        done = subprocess.run([sys.executable, "-c", program], env=environment, capture_output=True, text=True)
        if done.returncode:
            log(done.stderr[-1000:])
        return done.returncode == 0

    def device_loop(self, device):
        idle_since = time.monotonic()
        try:
            if not self.device_works(device):
                log(f"{device} does not work with the installed torch; it is not used")
                return
            while not self.stop and self.failures.get(device, 0) < MAX_FAILURES and self.left() > 600:
                if self.guarded(self.device_step, device):
                    idle_since = time.monotonic()
                elif time.monotonic() - idle_since > self.idle_limit:
                    log(f"{device}: nothing left to train")
                    return
                else:
                    time.sleep(30)
        finally:
            with self.lock:
                self.finished += 1

    def run(self, prepare=lambda: None):
        """`prepare` is what only the processor's work needs; the GPUs do not wait for it."""
        log(f"session {self.session}: {describe_cpu()}, devices {self.devices or 'none'}, {self.left() / 3600:.1f} h")
        threads = [threading.Thread(target=self.device_loop, args=(d,), daemon=True) for d in self.devices]
        for t in threads:
            t.start()
        prepare()
        while self.failures.get("cpu", 0) < MAX_FAILURES and self.left() > 600:
            self.guarded(self.processor_step)
            if self.devices and self.finished == len(self.devices):
                log("ending the session to save GPU quota; CPU sessions can carry on")
                break
        failed = max(self.failures.values(), default=0) >= MAX_FAILURES
        # Trainings that have begun may finish and upload.
        self.stop = True
        for t in threads:
            t.join(max(0, min(2400, self.left() + 900)))
        if failed:
            raise SystemExit("too many failures in a row")
        log("session complete")


SMOKE = {
    "nodes": 300,
    "chunk_minutes": 0.2,
    "tables_pieces": 4,
    "attempt_positions": [40_000],
    "variants": [{"HIDDEN": 64}],
    "train_seconds": {"cuda": 15, "cpu": 15},
    "cpu_training_after_minutes": 0,
    "movetime_ms": 5,
    "batch_pairs": 20,
    "gate_max_pairs": 40,
    "progress_pairs": 0,
    "bench_positions": 40_000,
    "holdout_positions": 5_000,
    "holdout_nodes": 1_000,
    "experiment_seconds": 15,
    "group": 4,
    "twins": 2,
    "screens": 2,
    "trial_pairs": 10,
    "experiment_max_pairs": 40,
    "tune_pairs": 20,
    "tune_batch_pairs": 10,
    "tune_max_pairs": 20,
}


def smoke(work, devices):
    """Every kind of task once, with toy sizes, in a folder instead of the hub."""
    start = time.monotonic()
    hub = DirHub(Path(work) / f"smoke-{secrets.token_hex(3)}")
    recipe = (LAB / "recipe.py").read_bytes()
    hub.put(
        {
            "config.json": to_json(SMOKE),
            "champions/0000.json": to_json({"net": HANDCRAFTED}),
            "recipes/0001.py": recipe,
            "recipes/0001.json": to_json({"title": "initial"}),
        },
        "smoke",
    )
    programs = Tunable(work)
    programs.build_tables(SMOKE["tables_pieces"])
    w = Worker(hub, programs, work, 3, devices or ["cpu"])
    log(f"{describe_cpu()}, devices {w.devices}")
    w.selfplay(State(hub))
    while State(hub).attempts_due() < 1:
        w.selfplay(State(hub))
    assert w.make_bench(State(hub), Task("bench", "bench-0001"))
    meta = {"title": "smoke", "baseline": State(hub).baseline(), "bench": 1, "set": {"LR": 0.001}, "play": True}
    hub.put({"experiments/e0001/meta.json": to_json(meta), "experiments/e0001/recipe.py": recipe}, "smoke")
    tasks = State(hub).gpu_tasks()
    assert {task.kind for task in tasks} == {"train", "experiment", "screen"}
    for i, task in enumerate([*tasks, tasks[-1]]):  # the second screen learns from the first
        assert getattr(w, task.kind)(State(hub), task, w.devices[i % len(w.devices)]), task
    state = State(hub)
    assert state.screen_runs() == [] and len(state.trial_tasks()) == 2 * (SMOKE["group"] - 1)
    assert state.judge("e0001") != "crashed", hub.read("experiments/e0001/s0.log").decode()
    hub.put({"tunes/0001.request": b"{}"}, "smoke")
    while tunes := State(hub).tune_tasks():
        w.tune(State(hub), tunes[0])
    while matches := State(hub).match_tasks() + State(hub).trial_tasks():
        w.match(State(hub), matches[0])
        w.promote(State(hub))
    state = State(hub)
    log(f"champion {state.champion}, experiment e0001: {state.judge('e0001')}")
    log(f"SMOKE TEST PASSED in {(time.monotonic() - start) / 60:.1f} minutes")


def on_free_colab(environment):
    """Kaggle's images are made from Colab's and carry its variables as well."""
    kaggle = any(name.startswith("KAGGLE_") for name in environment)
    return "COLAB_RELEASE_TAG" in environment and not kaggle


def main():
    p = argparse.ArgumentParser()
    p.add_argument("--hub", help="USER/REPOSITORY on Hugging Face, or dir:PATH")
    p.add_argument("--hours", type=float, default=11.3, help="when to stop; Kaggle ends sessions after 12 hours")
    p.add_argument("--work", default="/tmp/shashki-lab")
    p.add_argument("--smoke", action="store_true")
    p.add_argument("--colab-with-compute-units", action="store_true")
    a = p.parse_args()
    if on_free_colab(os.environ) and not a.colab_with_compute_units:
        raise SystemExit(
            "Colab's FAQ rules out 'chess training' and 'running distributed computing workers' on free runtimes.\n"
            "Run the worker on Kaggle, or pass --colab-with-compute-units if your account has a positive balance."
        )
    devices = [f"cuda:{i}" for i in range(gpu_count())]
    if a.smoke:
        return smoke(a.work, devices)
    if not a.hub:
        p.error("--hub is missing")
    # Must be set before huggingface_hub is loaded; its progress bars flood the log.
    os.environ.setdefault("HF_HUB_DISABLE_PROGRESS_BARS", "1")
    hub = open_hub(a.hub, Path(a.work) / "hub")
    session = secrets.token_hex(4)
    about = {"cpu": describe_cpu(), "devices": devices, "hours": a.hours}
    hub.put({f"sessions/{session}-{time.time():.0f}-{len(devices)}.json": to_json(about)}, f"session {session}")
    log("building the engine")
    programs = Tunable(a.work)
    pieces = State(hub).config["tables_pieces"]

    def prepare():
        log(f"building endgame tables up to {pieces} pieces")
        programs.build_tables(pieces)

    Worker(hub, programs, a.work, a.hours, devices, session).run(prepare)


if __name__ == "__main__":
    main()
