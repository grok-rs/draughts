"""The deep network as an experiment of the lab. Needs torch. With RECIPE4, the file of the frozen recipe 4, it is tested
with that. The comparison with the engine also needs `selfplay`, built in `lab/selfplay` or named by SELFPLAY."""

import io
import json
import os
import sys
import tarfile
from pathlib import Path

import numpy as np
import pytest

import deepnet
import designs
import harness
import planner
from planner import State, constant, to_json
from test_rescore import SELFPLAY, Fake, Real, lab_with, records

torch = pytest.importorskip("torch")
# The frozen recipe 4 is not public. That of today makes the same networks, from batches with one field more.
RECIPE = os.environ.get("RECIPE4", Path(designs.__file__).with_name("recipe.py"))
COMMON = {"HIDDEN": 64, "BATCH": 256, "POWER": 2.5, "VISITED_WEIGHT": 0.5}


def original():
    return Path(RECIPE).read_text()


def load(patched=True):
    """The recipe as a module would be, with the hook that its last lines run."""
    env = {"__name__": "test"}
    exec(deepnet.source_for(original()) if patched else original(), env)
    if patched:
        deepnet.install(env)
    return env


def run(source, tmp_path, monkeypatch, members, steps=40):
    """The whole program on the processor, run as a session runs it, with a clock that counts steps."""
    data = [records(3000, i) for i in (1, 2)]
    for i, r in enumerate(data):
        r["kings"][i::5] = r["white"][i::5] & -r["white"][i::5]  # some kings
        r.tofile(tmp_path / f"d{i}.bin")
    (tmp_path / "data.json").write_text(json.dumps({"3": [str(tmp_path / f"d{i}.bin") for i in range(2)]}))
    listed = [{"seed": seed, "set": {**COMMON, **s}, "out": str(tmp_path / out)} for out, (seed, s) in members.items()]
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
    exec(source, {"__name__": "__main__"})
    return [(tmp_path / out).read_bytes() if (tmp_path / out).exists() else None for out in members]


def batch(env, n=512, seed=0):
    r = records(n, seed)
    r["kings"][::3] = r["black"][::3] & -r["black"][::3]
    fields = [torch.from_numpy(r[f].astype(np.int32)) for f in ("white", "black", "kings")]
    chance = torch.from_numpy(harness.sigmoid(r["score"] / 100).astype(np.float32))
    copies = [torch.ones(n)] if "copies" in env else []  # how often each position is in the data
    return env["inputs"]((*fields, chance, chance, torch.from_numpy(r["visited"] != 0), *copies)), r


def steps(env, group, count):
    for i in range(count):
        env["losses"](group.weights, *group.about, *batch(env, seed=i)[0]).sum().backward()
        group.step(i / count, 512)
        group.average_over(1 / count)


def group_of(env, *designs_, seed=3, **more):
    settings = {**env["SETTINGS"], **COMMON, **more}
    return env["Group"]([(seed, {**settings, "DESIGN": d}) for d in designs_], "cpu")


def test_the_setting_is_one_of_the_recipe_and_not_shared():
    source = deepnet.source_for(original())
    settings, before = constant(source, "SETTINGS"), constant(original(), "SETTINGS")
    assert settings == {**before, "DESIGN": ""}
    assert constant(source, "SHARED") == constant(original(), "SHARED") and "DESIGN" not in constant(source, "SHARED")
    assert constant(source, "TUNE") == constant(original(), "TUNE")
    assert planner.grouped(source.encode())
    with pytest.raises(ValueError, match="unexpected"):
        deepnet.source_for(source)  # twice


def test_unset_it_is_recipe_4_bit_by_bit(tmp_path, monkeypatch):
    members = {"a.bin": (3, {}), "b.bin": (4, {"LR": 0.004})}
    old = run(original(), tmp_path, monkeypatch, members)
    new = run(deepnet.source_for(original()), tmp_path, monkeypatch, members)
    assert old == new and None not in old and old[0][:8] == b"SHNN0001"


def test_a_twin_in_a_group_with_the_design_is_the_plain_network(tmp_path, monkeypatch):
    (alone,) = run(original(), tmp_path, monkeypatch, {"a.bin": (3, {})})
    deep, twin = run(deepnet.source_for(original()), tmp_path, monkeypatch,
                     {"d.bin": (3, {"DESIGN": "centre+deep"}), "t.bin": (3, {})})
    assert deep[:8] == b"SHNN0002" and twin[:8] == b"SHNN0001"
    a, b = (np.frombuffer(x[64:], "<i2") for x in (alone, twin))
    assert len(a) == len(b) and np.abs(a.astype(int) - b).max() <= 1 and (a != b).mean() < 0.001


def test_the_twin_keeps_its_added_weights_at_zero_and_learns_as_alone():
    env, plain_env = load(), load(False)
    group = group_of(env, "centre+deep", "")
    plain = plain_env["Group"]([(3, {**plain_env["SETTINGS"], **COMMON})], "cpu")
    steps(env, group, 6), steps(plain_env, plain, 6)
    for w in group.weights[4:]:
        assert w[0].any() and not w[1].any()
    for a, b in zip(plain.weights, group.weights[:4]):
        assert torch.allclose(a[0], b[1], atol=2e-5)  # rounding depends on the processor and the number of threads
    assert not torch.equal(group.weights[0][0], plain.weights[0][0])  # the design learned something else


def test_starts_as_the_plain_network():
    env, plain_env = load(), load(False)
    group = group_of(env, "centre+deep")
    plain = plain_env["Group"]([(3, {**plain_env["SETTINGS"], **COMMON})], "cpu")
    (views, k, *_), _ = batch(env)
    same = env["value"](group.weights, 0, views, k), plain_env["value"](plain.weights, 0, views, k)
    assert torch.allclose(*same, atol=1e-6)


def test_export_reads_back_as_trained(tmp_path):
    env = load()
    group = group_of(env, "centre+deep", "", EMA=0.2)  # the averages are not the last weights
    steps(env, group, 10)
    paths = [tmp_path / "deep.bin", tmp_path / "twin.bin"]
    group.export(paths)
    raw = paths[0].read_bytes()
    assert raw[:8] == b"SHNN0002" and list(np.frombuffer(raw, "<u4", 4, 8)) == [128, 64, 6, 128]
    assert paths[1].read_bytes()[:8] == b"SHNN0001" and not paths[1].with_suffix(".design.npz").exists()
    # The same file as designs.py writes from the same weights.
    designs.engine_file(paths[0].with_suffix(".design.npz"), tmp_path / "again.bin")
    assert (tmp_path / "again.bin").read_bytes() == raw
    (views, k, *_), r = batch(env, seed=5)
    with torch.no_grad():
        expected = harness.SCALE * env["value"](group.average, 0, views, k).numpy()
    exact = designs.values(paths[0].with_suffix(".design.npz"), r, rounded=False)
    rounded = designs.values(paths[0].with_suffix(".design.npz"), r)
    assert np.abs(exact - expected[0]).max() <= 1.01
    assert np.abs(rounded - expected[0]).mean() < 7
    # The twin's file is what harness.export makes of its weights.
    columns, bias, output, output_bias = (w[1].detach().numpy() for w in group.average[:4])
    harness.export(tmp_path / "plain.bin", columns, bias[0], output.T.reshape(6, 2, 64), output_bias[0])
    assert (tmp_path / "plain.bin").read_bytes() == paths[1].read_bytes()
    if SELFPLAY.is_file():
        r.tofile(tmp_path / "positions")
        engine = harness.evaluations(SELFPLAY, paths[0], tmp_path / "positions")
        # The engine rounds the output weights of the bucket and of the centre each by itself and adds them,
        # `designs.values` adds and then rounds: up to about ten points apart. With weights on the grid they agree.
        assert np.abs(rounded - engine).mean() < 20
        names = ["", "", "", "", *group.names]
        with torch.no_grad():
            for i in (2, names.index("centre")):
                group.average[i].mul_(harness.QB).round_().div_(harness.QB)
        group.export(paths)
        engine = harness.evaluations(SELFPLAY, paths[0], tmp_path / "positions")
        assert np.abs(designs.values(paths[0].with_suffix(".design.npz"), r) - engine).max() <= 1
        twin = harness.evaluations(SELFPLAY, paths[1], tmp_path / "positions")
        assert np.abs(twin - expected[1]).mean() < 7
        # What the worker does with a network: the score, with `study`, which reads the first layer.
        r.tofile(tmp_path / "holdout")
        found = harness.score(SELFPLAY, paths[0], tmp_path / "holdout")
        assert found["loss"] > 0 and "hidden units" in found["study"] and "rounding, points" not in found["study"]


def test_first_layers_stay_within_what_the_engine_adds():
    env = load()
    group = group_of(env, "centre+deep")
    names = ["", "", "", "", *group.names]
    with torch.no_grad():
        group.weights[names.index("before")].fill_(1.9)
        group.weights[names.index("before centre")].fill_(1.9)
    steps(env, group, 2)
    before = group.weights[names.index("before")].reshape(1, 128, 6, 1, 32)
    centre = group.weights[names.index("before centre")].reshape(1, 128, 1, 128, 32)
    assert (before + centre).abs().max() <= deepnet.FIRST_LIMIT + 1e-6


@pytest.mark.parametrize("design", deepnet.CHOICES)
def test_added_weights_stay_within_8_bits(tmp_path, monkeypatch, design):
    """With either training, however far a step goes. What is beyond is lost in the file: clipped, or no file at all."""
    monkeypatch.setattr(harness, "Clock", harness.Clock)  # `load_recipe` replaces it
    theirs = designs.load_recipe(RECIPE, {design: {**designs.DESIGNS[design], "width": 64}})
    scales = {"before": designs.Q_WEIGHT, "after": designs.Q_LAST, "end": designs.Q_LAST}
    scales |= {f"stack {i}": designs.Q_WEIGHT for i in (1, 2, 3)}
    for env in (load(), vars(theirs)):
        group = group_of(env, design, LR=5.0)
        for w in group.weights:
            w.grad = torch.randn_like(w)
        group.step(0.0, 1)
        largest = {n: w.abs().max().item() * scales[n] for n, w in zip(group.names, group.weights[4:]) if n in scales}
        assert largest == dict.fromkeys(scales, 127)
        group.average_over(1.0)
        group.export([tmp_path / "net.bin"])
        deepnet.engine_file(tmp_path / "net.design.npz", tmp_path / "net.bin")  # would refuse too large output weights


def test_what_the_engine_would_refuse_is_not_written(tmp_path):
    env = load()
    group = group_of(env, "centre+deep", HIDDEN=256)
    names = ["", "", "", "", *group.names]
    with torch.no_grad():
        group.average[names.index("centre")].fill_(0.4)
        group.average[2].fill_(1.0)
    group.export([tmp_path / "n.bin"])
    assert not (tmp_path / "n.bin").exists()


def test_what_cannot_be_combined():
    env = load()
    with pytest.raises(SystemExit, match="ROUND"):
        group_of(env, "centre+deep", "", ROUND=1)
    with pytest.raises(SystemExit, match="one design"):
        group_of(env, "centre+deep", "deeper")
    with pytest.raises(SystemExit, match="must be one of"):
        group_of(env, "patches")
    assert type(group_of(env, "", "")).__module__ == "test" and env["value"].__module__ == "test"  # the recipe's own
    assert type(group_of(env, "deeper", "")).__module__ == "deepnet" and env["value"].__module__ == "deepnet"


def test_deeper_alone_too(tmp_path):
    env = load()
    group = group_of(env, "deeper", "")
    steps(env, group, 3)
    group.export([tmp_path / "d.bin", tmp_path / "t.bin"])
    raw = (tmp_path / "d.bin").read_bytes()
    assert raw[:8] == b"SHNN0002" and np.frombuffer(raw, "<u4", 1, 20)[0] == 1


# The queue.


def bundle(names):
    buffer = io.BytesIO()
    with tarfile.open(fileobj=buffer, mode="w:gz") as tar:
        for name in names:
            info = tarfile.TarInfo(name)
            tar.addfile(info, io.BytesIO(b""))
    return buffer.getvalue()


def test_queued_with_twins(tmp_path, monkeypatch):
    hub, _, _ = lab_with(tmp_path, Fake())
    hub.put({"recipes/0001.py": original().encode(), "recipes/0001.json": to_json({"title": "t", "set": {"POWER": 2.5}}),
             "code/bundle.tar.gz": bundle(["lab/worker.py"])}, "")
    monkeypatch.setattr(deepnet, "BASE", "r0001-b0001")
    with pytest.raises(SystemExit, match="push"):
        deepnet.queue(hub)
    hub.put({"code/bundle.tar.gz": bundle(["lab/deepnet.py", "lab/designs.py", "shashki/src/eval/deep.rs"])}, "")
    deepnet.queue(hub)
    with pytest.raises(SystemExit, match="already"):
        deepnet.queue(hub)
    state = State(hub)
    meta = state.meta("e0001")
    assert meta["set"] == {"POWER": 2.5, "DESIGN": "centre+deep"} and meta["play"]
    assert hub.read("experiments/e0001/recipe.py").decode() == deepnet.source_for(original())
    assert state.control("e0001") == {**constant(deepnet.source_for(original()), "SETTINGS"), "POWER": 2.5}
    assert state.control("e0001")["DESIGN"] == ""


def test_not_while_sessions_with_older_sources_run(tmp_path, monkeypatch):
    hub, _, _ = lab_with(tmp_path, Fake())
    hub.put({"recipes/0001.py": original().encode(), "recipes/0001.json": to_json({"title": "t"}),
             "code/bundle.tar.gz": bundle(["lab/deepnet.py", "lab/designs.py", "shashki/src/eval/deep.rs"])}, "")
    monkeypatch.setattr(deepnet, "BASE", "r0001-b0001")
    now = deepnet.pushed(hub)
    hub.put({f"sessions/old-{now - 3600:.0f}-2.json": b"{}", f"sessions/new-{now + 60:.0f}-0.json": b"{}",
             f"sessions/gone-{now - 7200:.0f}-0.json": b"{}"}, "")
    hub.put({f"gpu/train/old-0001-{now - 600:.0f}-300_cuda0": b"g", f"data/0001/gone-0001-{now - 5000:.0f}-600.bin": b""}, "")
    monkeypatch.setattr(deepnet.time, "time", lambda: now)
    assert deepnet.older_sessions(State(hub), now) == ["old"]
    with pytest.raises(SystemExit, match="old"):
        deepnet.queue(hub)
    deepnet.queue(hub, anyway=True)
    assert State(hub).meta("e0001")["set"]["DESIGN"] == "centre+deep"


def test_it_learns_what_designs_py_learned(monkeypatch):
    """The network that became champion 5 was trained by `designs.py`. The lab's own training has to do the same."""
    monkeypatch.setattr(harness, "Clock", harness.Clock)  # `load_recipe` replaces it
    plan = {**designs.DESIGNS["centre+deep"], "width": 64}
    theirs = designs.load_recipe(RECIPE, {"centre+deep": plan})
    env = load()
    settings = {**env["SETTINGS"], **COMMON, "DESIGN": "centre+deep"}
    a = theirs.Group([(3, settings), (4, settings)], "cpu")
    b = env["Group"]([(3, settings), (4, settings)], "cpu")
    assert a.names == b.names
    steps(vars(theirs), a, 6), steps(env, b, 6)
    for name, x, y in zip(["columns", "bias", "output", "output bias", *a.names], a.average, b.average):
        assert torch.allclose(x, y, atol=1e-5), name


@pytest.mark.skipif(not SELFPLAY.is_file(), reason="requires selfplay")
def test_the_lab_trains_candidates_of_the_design(tmp_path, monkeypatch):
    """From the settings on the hub to two candidates, with the real training program and engine."""
    hub, _, session = lab_with(tmp_path, Real())
    variant = {**COMMON, "DESIGN": "centre+deep"}
    config = {"attempt_positions": [2000], "variants": [variant, variant], "design_seconds": 3, "design_group": 2,
              "design_window_positions": 3000}
    hub.put({"config.json": to_json(config), "recipes/0001.py": original().encode()}, "")
    w, asked = session(), []
    real = w.run_recipe

    def run_recipe(recipe, groups, folder, seconds, members, device):
        asked.append((sorted(p for files in groups.values() for p in files), seconds, [s for s, _ in members], device))
        return real(recipe, groups, folder, seconds, members, "cpu")

    monkeypatch.setattr(w, "run_recipe", run_recipe)
    tasks = State(hub).training_tasks()
    assert [t.name for t in tasks] == ["g0000-a0-v0", "g0000-a0-v1"]
    assert not w.train(State(hub), tasks[0], "cpu") and State(hub).claims(tasks[0].name) == 0  # not on a processor
    for i, task in enumerate(tasks):
        assert w.train(State(hub), task, f"cuda:{i}")
    assert [a[1:] for a in asked] == [(3, [0, 1], "cuda:0"), (3, [2, 3], "cuda:1")]
    assert len(asked[0][0]) == 2  # both files: the window is that of the design
    state = State(hub)
    assert state.training_tasks() == []
    for task in tasks:
        about = hub.json(f"nets/{task.name}.json")
        assert hub.read(f"nets/{task.name}.bin")[:8] == b"SHNN0002" and len(about["seeds"]) == 2
        assert about["set"]["DESIGN"] == "centre+deep" and about["validation"] == min(about["seeds"])
    assert sorted(state.candidates()) == [t.name for t in tasks]
