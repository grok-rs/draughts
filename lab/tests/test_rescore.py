"""Labels from deeper searches: the work of the sessions and the recipe of the experiment.

The tests of the recipe need torch and RECIPE4, the file of the frozen recipe 4. Those of the engine need
`selfplay` with the command `rescore`, built in `lab/selfplay` or named by SELFPLAY.
"""

import json
import os
import subprocess
import sys
from pathlib import Path

import numpy as np
import pytest

import harness
import planner
import rescore
import worker
from hub import DirHub
from planner import HANDCRAFTED, State, to_json

SELFPLAY = Path(os.environ.get("SELFPLAY", Path(__file__).parents[1] / "selfplay/target/release/selfplay"))
needs_recipe = pytest.mark.skipif("RECIPE4" not in os.environ, reason="requires the frozen recipe")


def can_rescore():
    return SELFPLAY.is_file() and "rescore" in subprocess.run([SELFPLAY], capture_output=True, text=True).stderr


def records(n, seed):
    """Men on random squares, half of them from searches."""
    random = np.random.default_rng(seed)
    r = np.zeros(n, harness.RECORD)
    squares = np.uint32(1) << (4 + np.argsort(random.random((n, 24)), 1)[:, :12]).astype(np.uint32)
    r["white"], r["black"] = squares[:, :6].sum(1), squares[:, 6:].sum(1)
    r["score"], r["visited"] = random.integers(-300, 300, n), np.arange(n) % 2
    r["result"] = np.where(r["visited"] == 1, 0, random.choice([-1, 0, 1], n))
    return r


class Fake:
    """Adds 1000 to the scores."""

    selfplay, tables = "selfplay", None

    def _run(self, command):
        a = dict(zip(command[2::2], command[3::2]))
        r = np.fromfile(a["--data"], harness.RECORD)[a["--from"] :][: a["--count"]]
        r["score"] += 1000
        r.tofile(a["--out"])
        return "done"


class Real:
    selfplay, tables = SELFPLAY, None

    def _run(self, command):
        return subprocess.run(list(map(str, command)), check=True, capture_output=True, text=True).stdout


def lab_with(tmp_path, programs, sizes=(2500, 900), part=1024):
    hub = DirHub(tmp_path / "hub")
    files = [f"data/0000/aa-{i:04}-1797506108-600.bin" for i in range(len(sizes))]
    hub.put({f: records(n, i).tobytes() for i, (f, n) in enumerate(zip(files, sizes))}, "")
    hub.put({"champions/0000.json": to_json({"net": HANDCRAFTED}), "recipes/0001.py": b"pass",
             "recipes/0001.json": b'{"title": "initial"}',
             "bench/0001.json": to_json({"train": {"0000": files}, "holdout": "bench/0001-holdout.bin"}),
             "rescore/0001.json": to_json({"net": HANDCRAFTED, "nodes": 300, "part": part})}, "")
    return hub, files, lambda: worker.Worker(hub, programs, tmp_path / "work", 10, [])


def finish(hub, w):
    steps = 0
    while tasks := rescore.tasks(State(hub)):
        assert rescore.work(w, State(hub), tasks[0])
        steps += 1
    return steps


def test_parts_become_files_that_differ_only_in_scores(tmp_path):
    hub, files, session = lab_with(tmp_path, Fake())
    assert finish(hub, session()) == 3 + 1 + 2  # parts, and a merge for each file
    for i, file in enumerate(files):
        old, new = (np.fromfile(hub.fetch(p), harness.RECORD) for p in (file, f"rescore/0001/{i:02}.bin"))
        assert (rescore.same_but_scores(old, new) == old["score"] + 1000).all()
    work = [w for w in State(hub).work if w.path.startswith("rescore/")]
    assert len(work) == 4  # counted as hours of the processors


def test_sessions_share_the_parts_and_a_lost_one_is_done_again(tmp_path, monkeypatch):
    hub, _, session = lab_with(tmp_path, Fake())
    a, b, state = session(), session(), State(hub)
    (first,) = rescore.tasks(state)
    assert a.claim(state, [rescore.claim_name(1, 0, 0)], 3600)  # and then it is killed
    assert not rescore.work(b, state, first)
    (second,) = rescore.tasks(State(hub))
    assert second.detail["part"] == 1
    finish(hub, b)
    assert rescore.Job(State(hub), 1).missing() == [(0, 0)]
    now = planner.time.time() + 4000
    monkeypatch.setattr(planner.time, "time", lambda: now)
    finish(hub, b)
    assert not rescore.Job(State(hub), 1).open_files()


def test_a_session_rescores_before_it_plays_itself_but_not_at_its_end(tmp_path, monkeypatch):
    hub, _, session = lab_with(tmp_path, Fake())
    w, played = session(), []
    monkeypatch.setattr(w, "selfplay", lambda state: played.append(1))
    w.processor_step()
    assert not played and len(rescore.Job(State(hub), 1).done) == 1 and w.owed >= 0
    monkeypatch.setattr(w, "left", lambda: rescore.LEFT - 1)
    w.processor_step()
    assert played


def test_a_failure_lets_the_session_go_on(tmp_path, monkeypatch):
    hub, _, session = lab_with(tmp_path, Fake())
    w, played = session(), []
    monkeypatch.setattr(w, "selfplay", lambda state: played.append(1))
    monkeypatch.setattr(w.programs, "_run", lambda command: 1 / 0, raising=False)
    with pytest.raises(ZeroDivisionError):
        w.processor_step()
    w.processor_step()
    assert played


def test_nothing_happens_without_a_request(tmp_path):
    hub, _, _ = lab_with(tmp_path, Fake())
    (hub.root / "rescore/0001.json").unlink()
    assert rescore.tasks(State(hub)) == []


@pytest.mark.skipif(not can_rescore(), reason="selfplay is not built with rescore")
def test_with_the_engine_parts_give_what_the_whole_file_gives(tmp_path):
    hub, files, session = lab_with(tmp_path, Real())
    finish(hub, session())
    out = tmp_path / "whole.bin"
    Real()._run([SELFPLAY, "rescore", "--data", hub.fetch(files[0]), "--out", out, "--nodes", 300, "--threads", 3])
    assert out.read_bytes() == hub.read("rescore/0001/00.bin") != hub.read(files[0])


def test_the_experiment_gets_both_copies(tmp_path, monkeypatch):
    hub, files, session = lab_with(tmp_path, Fake())
    hub.put({"recipes/0001.py": b"SETTINGS = {'DEEP': 0}"}, "")
    finish(hub, session())
    monkeypatch.setattr(rescore, "BASE", "r0001-b0001")
    monkeypatch.setattr(rescore, "source_for", lambda source: source)
    rescore.queue(hub)
    with pytest.raises(SystemExit, match="already"):
        rescore.queue(hub)
    hub.put({"bench/0001-holdout.bin": b""}, "")
    w, seen = session(), []
    monkeypatch.setattr(w, "run_recipe", lambda r, groups, *rest: seen.append(groups) or ([None], "boom"))
    w.experiment(State(hub), planner.Task("experiment", "e0001", {"seeds": [0]}), "cpu")
    assert seen == [{"0000": files, "0000-rescored": ["rescore/0001/00.bin", "rescore/0001/01.bin"]}]


# The recipe.


def load(patched=True):
    source = Path(os.environ["RECIPE4"]).read_text()
    env = {"__name__": "test"}
    exec(rescore.source_for(source) if patched else source, env)
    return env


def run(env, tmp_path, monkeypatch, manifest, members, steps=40):
    """The whole program on the processor, with a clock that counts steps."""
    (tmp_path / "data.json").write_text(json.dumps(manifest))
    common = {"HIDDEN": 64, "BATCH": 256, "POWER": 2.5, "VISITED_WEIGHT": 0.5}
    listed = [{"seed": 3, "set": {**common, **s}, "out": str(tmp_path / out)} for out, s in members.items()]
    (tmp_path / "members.json").write_text(json.dumps(listed))

    class Clock:
        def __init__(self, seconds):
            self.n = -1

        def progress(self):
            self.n += 1
            return min(1.0, self.n * 20 / steps)

    monkeypatch.setattr(harness, "Clock", Clock)
    monkeypatch.setattr(sys, "argv", ["recipe", "--data", str(tmp_path / "data.json"), "--members",
                                      str(tmp_path / "members.json"), "--seconds", "1", "--device", "cpu"])
    env["main"]()
    return [(tmp_path / out).read_bytes() for out in members]


@needs_recipe
def test_twins_learn_the_old_scores_and_the_others_the_new(tmp_path, monkeypatch):
    pytest.importorskip("torch")
    old = [records(6000, i) for i in (1, 2)]
    new = [r.copy() for r in old]
    for r in new:
        r["score"] = -r["score"] // 2
    names = {}
    for kind, files in (("old", old), ("new", new)):
        names[kind] = [str(tmp_path / f"{kind}{i}.bin") for i in range(2)]
        [r.tofile(p) for r, p in zip(files, names[kind])]
    both = {"3": names["old"], "3-rescored": names["new"]}
    twin, deep = run(load(), tmp_path, monkeypatch, both, {"t.bin": {"DEEP": 0}, "d.bin": {"DEEP": 1}})
    # Bit by bit what recipe 4 makes of either copy alone.
    (a,) = run(load(False), tmp_path, monkeypatch, {"3": names["old"]}, {"a.bin": {}})
    (b,) = run(load(False), tmp_path, monkeypatch, {"3": names["new"]}, {"b.bin": {}})
    assert twin == a and deep == b and a != b


@needs_recipe
def test_without_rescored_files_it_refuses(tmp_path, monkeypatch):
    pytest.importorskip("torch")
    records(6000, 1).tofile(tmp_path / "x.bin")
    with pytest.raises(SystemExit, match="rescored"):
        run(load(), tmp_path, monkeypatch, {"3": [str(tmp_path / "x.bin")]}, {"n.bin": {"DEEP": 1}})
