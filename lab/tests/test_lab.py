"""Tests that need no GPU, no hub account and no training.

    python -m pytest tests

Stand-ins replace the engine and the recipe where a test is about the lab's
logic. Tests that run the real engine need it built (`cargo build --release` in
`shashki` and in `lab/selfplay`) and are skipped otherwise.
"""

import itertools
import json
import os
import random
import re
import subprocess
import sys
import threading
import time
from pathlib import Path

os.environ.setdefault("OPENBLAS_NUM_THREADS", "1")  # small matrices, and other programs need the cores

import numpy as np
import pytest

LAB = Path(__file__).resolve().parent.parent
sys.path.insert(0, str(LAB))

import engine
import harness
import health
import lab
import stats
import tuning
import worker
from hub import DirHub
from planner import HANDCRAFTED, State, Task

SELFPLAY = LAB / "selfplay" / "target" / "release" / "selfplay"
needs_engine = pytest.mark.skipif(not SELFPLAY.is_file(), reason="selfplay is not built")


# Statistics.


def test_elo_agrees_with_the_arena():
    # Lines printed by `shashki arena`.
    for pairs, elo, margin in [([60, 478, 757, 556, 149], 22.3, 7.3), ([82, 277, 363, 230, 48], -20.0, 10.9)]:
        got = stats.elo(pairs)
        assert round(got[0], 1) == elo and round(got[1], 1) == margin


def test_verdicts():
    assert stats.verdict([0, 0, 5, 0, 0], (0, 8), 100) is None
    assert stats.verdict([0, 1, 10, 30, 30], (0, 8), 1000) == "better"
    assert stats.verdict([30, 30, 10, 1, 0], (0, 8), 1000) == "not better"
    assert stats.verdict([100, 200, 400, 200, 100], (0, 8), 1000) == "not better"  # limit reached
    assert stats.verdict([0, 0, 0, 0, 25], (0, 8), 1000) == "better"  # no spread at all


def test_no_turn_of_a_match_repeats_openings(tmp_path, monkeypatch):
    """With a fixed number of nodes they would give the same games again. Every turn is an arena of its own."""
    from types import SimpleNamespace

    import netmatch

    asked = []

    class Programs:
        shashki = "shashki"

        def _run(self, command):
            asked.append(dict(zip(command[2::2], command[3::2])))
            return "final: pairs [0, 0, 500, 0, 0]"

    monkeypatch.setattr(netmatch, "build", lambda work: Programs())
    for name in ("centre-deep-s1", "student-2"):
        (tmp_path / f"{name}.bin").touch()
    netmatch.run(SimpleNamespace(plan="site", nets=tmp_path, out=tmp_path, work=tmp_path, games=1000, hours=1, part="1/1", starts=None))
    turns = {limit: [(a["--seed"], a["--skip"]) for a in asked if a["--nodes"] == limit] for limit in (25_000, 100_000)}
    assert turns == {25_000: [(1000, 0), (1000, 500), (1000, 1000)], 100_000: [(1001, 0), (1001, 500)]}


def test_only_the_first_engine_of_a_match_gets_the_new_options(tmp_path, monkeypatch):
    from types import SimpleNamespace

    import netmatch

    asked = []

    class Programs:
        shashki = "shashki"

        def _run(self, command):
            asked.append([str(word) for word in command])
            Path(asked[-1][asked[-1].index("--out") + 1]).touch() if "--out" in asked[-1] else None
            return "final: pairs [0, 0, 500, 0, 0]"

    monkeypatch.setattr(netmatch, "build", lambda work: Programs())
    a = SimpleNamespace(plan="look", nets=tmp_path, out=tmp_path, work=tmp_path, games=1000, hours=1, part="1/1", starts="wins.jsonl")
    (tmp_path / "champion6.1.bin").touch()
    with pytest.raises(SystemExit, match="no network for endings"):
        netmatch.run(a)
    (tmp_path / "champion6.1-endings.bin").touch()
    netmatch.run(a)
    given = lambda words, option: [words[i + 1] for i, word in enumerate(words) if word == option]
    old = ["Hash=4", f"Champion={tmp_path}/champion6.1.bin"]
    assert all(given(words, "--option1") == [*old, "EndWeaker=false", "second_look=25"] and given(words, "--option2") == old for words in asked)
    fair = [words for words in asked if "--flying" in words]
    assert [given(words, "--skip") for words in fair] == [["0"], ["500"], ["1000"], ["1500"], ["2000"], ["2500"]]
    assert all(Path(*given(words, "--table")).exists() for words in fair)
    assert [given(words, "--table") + given(words, "--games") for words in asked if words not in fair] == [["wins.jsonl", "128"]]
    assert set(json.loads((tmp_path / "matches.json").read_text())) == {f"champion6.1 - champion6.1, nodes 500000, {x}" for x in ("openings", "hidden wins")}


# Storage.


def test_only_one_session_creates(tmp_path):
    hub, won = DirHub(tmp_path), []
    threads = [
        threading.Thread(target=lambda i=i: hub.create("a/b", str(i).encode(), "") and won.append(i)) for i in range(16)
    ]
    [t.start() for t in threads]
    [t.join() for t in threads]
    assert len(won) == 1 and hub.read("a/b") == str(won[0]).encode()
    assert set(hub.files()) == {"a/b"}


class Refusing:
    """Stands in for HfApi: raises the given errors one by one, then answers."""

    def __init__(self, tmp_path, *errors):
        self.errors, self.file = list(errors), tmp_path / "answer"
        self.file.write_bytes(b"{}")

    def hf_hub_download(self, **_):
        if self.errors:
            raise self.errors.pop(0)
        return self.file


@pytest.fixture
def hf(tmp_path, monkeypatch):
    pytest.importorskip("huggingface_hub")
    import hub

    monkeypatch.setattr(hub.time, "sleep", lambda _: None)
    h = hub.HfHub("nobody/nothing", tmp_path / "cache")

    def answer(*errors):
        h.api, h.local = Refusing(tmp_path, *errors), {}
        return h

    return answer


def test_trouble_with_the_service_is_not_a_missing_file(hf):
    from huggingface_hub.errors import HTTPError, LocalEntryNotFoundError

    trouble = [LocalEntryNotFoundError("503"), HTTPError("reset"), TimeoutError()]
    assert hf(*trouble).read("config.json") == b"{}"
    assert Path(hf(*trouble).fetch("a")).read_bytes() == b"{}"


def test_a_missing_file_and_a_bad_token(hf):
    from types import SimpleNamespace

    from huggingface_hub.errors import LocalEntryNotFoundError, RemoteEntryNotFoundError

    missing = RemoteEntryNotFoundError.__new__(RemoteEntryNotFoundError)
    assert hf(missing).read("x") is None
    refused, cause = LocalEntryNotFoundError("403"), Exception()
    cause.response = SimpleNamespace(status_code=403)
    refused.__cause__ = cause
    with pytest.raises(LocalEntryNotFoundError):
        hf(refused).read("x")


def test_a_silent_connection_is_given_up(monkeypatch):
    pytest.importorskip("huggingface_hub")
    import socket

    import hub
    from huggingface_hub.errors import HTTPError

    monkeypatch.setattr(hub, "REQUEST_LIMITS", dict.fromkeys(hub.REQUEST_LIMITS, 0.3))
    with socket.create_server(("127.0.0.1", 0)) as server:
        client = hub.limited_client()
        # A bare request: the library's own hook has nothing to do with this.
        client.event_hooks = {"request": client.event_hooks["request"][-1:]}
        with pytest.raises(HTTPError):
            client.get(f"http://127.0.0.1:{server.getsockname()[1]}/", timeout=None)


# The network format.


def random_records(n, seed):
    """Legal-looking quiet positions are not needed: the evaluation takes any board."""
    rng, records = random.Random(seed), np.zeros(n, harness.RECORD)
    for r in records:
        squares = rng.sample(range(32), rng.randint(2, 24))
        cut = rng.randint(1, len(squares) - 1)
        white, black = (sum(1 << s for s in part) for part in (squares[:cut], squares[cut:]))
        kings = sum(1 << s for s in squares if rng.random() < 0.2)
        r["white"], r["black"], r["kings"] = white, black, kings
        r["score"], r["result"] = rng.randint(-300, 300), rng.choice([-1, 0, 1])
    return records


def boards_of(records):
    import torch

    return [torch.from_numpy(records[f].astype(np.int32)) for f in ("white", "black", "kings")]


def group(*settings, seeds=None):
    import recipe

    seeds = seeds or range(len(settings))
    return recipe.Group([(seed, {**recipe.SETTINGS, **s}) for seed, s in zip(seeds, settings)], "cpu")


def a_batch(n=300):
    import torch

    random = torch.Generator().manual_seed(4)
    chance, points = torch.rand(n, generator=random), torch.randint(0, 3, (n,), generator=random) / 2
    return *boards_of(random_records(n, 6)), chance, points, torch.arange(n) % 3 == 0, 1.0 + torch.arange(n) % 5


@needs_engine
@pytest.mark.parametrize("width", [64, 128, 192, 256])
def test_engine_computes_what_the_recipe_computes(tmp_path, width):
    torch = pytest.importorskip("torch")
    import recipe

    rounded = {"HIDDEN": width, "ROUND": 1}
    nets = group({"HIDDEN": width}, rounded, seeds=[7, 8])
    nets.export([tmp_path / "0", tmp_path / "1"])
    records = random_records(500, 1)
    records.tofile(tmp_path / "data.bin")
    views, k, *_ = recipe.inputs((*boards_of(records), None, None, torch.zeros(500, dtype=bool), None))
    exact = harness.SCALE * recipe.value(nets.weights, nets.about[0], views, k).detach().numpy()
    for i, error in enumerate((12, 4)):
        engine = harness.evaluations(SELFPLAY, tmp_path / str(i), tmp_path / "data.bin")
        # Rounding only: a wrong square, colour or bucket would be off by far more.
        assert np.abs(engine - exact[i]).max() < error and exact[i].std() > 20


def test_a_group_learns_what_single_networks_would():
    """Losses, gradients and optimizer against a plain formulation; seeds and settings differ."""
    torch = pytest.importorskip("torch")
    import recipe

    settings = [{"RESULT_WEIGHT": 0.7}, {"LR": 0.01, "WEIGHT_DECAY": 0.1}, {"POWER": 2.5, "VISITED_WEIGHT": 0.6}]
    settings += [{"REPEATS": 1, "VISITED_WEIGHT": 0.3}, {"CROSS_ENTROPY": 0.7}]
    nets, batch = group(*settings, seeds=[3, 3, 5, 5, 6]), a_batch()
    losses = recipe.losses(nets.weights, *nets.about, *recipe.inputs(batch))
    losses.sum().backward()
    white, black, kings, chance, points, visited, copies = batch
    own, other = recipe.planes(white, black, kings)
    bucket = recipe.bucket(white, black)
    for i, s in enumerate(settings):
        c = {**recipe.SETTINGS, **s}
        columns, bias, output, output_bias = single = [w[i].detach().clone().requires_grad_() for w in nets.weights]
        hidden = torch.cat([(view @ columns + bias).clamp(0, 1) ** 2 for view in (own, other)], 1)
        value = (hidden * output.T[bucket]).sum(1) + output_bias[0][bucket]
        target = c["RESULT_WEIGHT"] * points + (1 - c["RESULT_WEIGHT"]) * chance
        guess = torch.sigmoid(harness.SLOPE * value)
        error = (guess - target).abs() ** c["POWER"]
        if c["CROSS_ENTROPY"]:
            spread = lambda p: -(target.xlogy(p) + (1 - target).xlogy(1 - p))
            error = (1 - c["CROSS_ENTROPY"]) * error + c["CROSS_ENTROPY"] * (spread(guess) - spread(target)) / 2
        share, weight = c["VISITED_WEIGHT"], copies ** -c["REPEATS"]
        mean = lambda part: (error * weight)[part].sum() / weight[part].sum()
        loss = (1 - share) * mean(~visited) + share * mean(visited)
        loss.backward()
        assert torch.isclose(loss, losses[i] / len(points))
        for w, g in zip(single, nets.weights):
            assert torch.allclose(w.grad, g.grad[i] / len(points), rtol=1e-3, atol=1e-7)
        nets.single = getattr(nets, "single", []) + [(single, torch.optim.AdamW(single, c["LR"], weight_decay=c["WEIGHT_DECAY"]))]
    # Steps on made-up gradients.
    for _ in range(3):
        for j, w in enumerate(nets.weights):
            w.grad = torch.randn_like(w) * len(points)
            for i, (single, _) in enumerate(nets.single):
                single[j].grad = w.grad[i] / len(points)
        nets.step(0.0, len(points))
        for _, optimizer in nets.single:
            optimizer.step()
    for i, (single, _) in enumerate(nets.single):
        for w, g in zip(single, nets.weights):
            assert torch.allclose(w, g[i], atol=1e-6)


def test_weights_stay_within_the_engine_and_averages_follow(tmp_path):
    torch = pytest.importorskip("torch")

    nets = group({"HIDDEN": 1024, "LR": 5.0}, {"HIDDEN": 1024, "EMA": 0.5}, {"HIDDEN": 1024})
    for w in nets.weights:
        w.grad = torch.randn_like(w)
    nets.step(0.0, 1)
    nets.average_over(0.1)
    nets.export([tmp_path / str(i) for i in range(3)])  # would refuse weights beyond the limits
    assert nets.weights[2][0].abs().sum(0).max() > 499
    for i, average in enumerate(nets.average[0]):  # they are what is written, not the last weights
        assert (np.load(tmp_path / f"{i}.npz")["columns"] == average.numpy()).all()
    start = nets.initial(1)[0]
    assert torch.allclose(nets.average[0][2], nets.weights[0][2])
    assert torch.allclose(nets.average[0][1], start + 0.2 * (nets.weights[0][1] - start), atol=1e-6)
    with pytest.raises(SystemExit):
        group({"HIDDEN": 64}, {"HIDDEN": 128})


@needs_engine
def test_recipe_command_line(tmp_path):
    """The recipe starts, learns from a batch or two of random boards, and writes a file the engine accepts."""
    pytest.importorskip("torch")
    random_records(2000, 3).tofile(tmp_path / "a")
    (tmp_path / "m").write_text(json.dumps({"0000": [str(tmp_path / "a")]}))
    command = [sys.executable, LAB / "recipe.py", "--data", tmp_path / "m", "--out", tmp_path / "net", "--device", "cpu"]
    command += ["--seconds", "0.2", "--set", "HIDDEN=64", "--set", "BATCH=256", "--set", "REPEATS=1", "--set", "FACTORS=0.3"]
    done = subprocess.run(command, capture_output=True, text=True, env={"PYTHONPATH": str(LAB), "OMP_NUM_THREADS": "2"})
    assert done.returncode == 0, done.stderr
    assert "validation" in done.stdout
    result = harness.score(SELFPLAY, tmp_path / "net", tmp_path / "a")
    assert 0 < result["loss"] < 1
    found = lab.flatten(result["study"])
    assert found["share with kings"] > 0.5 and 0 <= found["hidden units on"] <= 1
    # The numpy copy of the network agrees with itself before and after rounding.
    assert 0 < found["rounding, points"] < 5
    bad = subprocess.run([*command, "--set", "WIDTH=1"], capture_output=True, text=True, env={"PYTHONPATH": str(LAB)})
    assert bad.returncode != 0 and "unknown settings" in bad.stderr


@needs_engine
def test_a_session_trains_a_group(tmp_path):
    """Twins start equal; a member that diverges does not take the others with it."""
    pytest.importorskip("torch")
    random_records(2000, 3).tofile(tmp_path / "a")
    w = worker.Worker(DirHub(tmp_path), None, tmp_path, 1, [])
    common = {"HIDDEN": 64, "BATCH": 256}
    members = [(5, common), (5, common), (5, {**common, "LR": 1e30}), (6, common)]
    nets, text = w.run_recipe(LAB / "recipe.py", {"0000": ["a"]}, w.scratch("x"), 0.2, members, "cpu")
    assert [n is not None for n in nets] == [True, True, False, True], text
    assert nets[0].read_bytes() == nets[1].read_bytes() != nets[3].read_bytes()


def test_export_rejects_what_the_engine_cannot_hold(tmp_path):
    def export(width=64, column=0.0, output=0.0):
        shape = (harness.BUCKETS, 2, width)
        columns = np.full((harness.INPUTS, width), column)
        harness.export(tmp_path / "n", columns, np.zeros(width), np.full(shape, output), np.zeros(harness.BUCKETS))

    export()
    for bad in ({"width": 100}, {"width": 2048}, {"column": 8.0}, {"output": 1.5}, {"column": np.nan}):
        with pytest.raises(ValueError):
            export(**bad)
    with pytest.raises(ValueError):
        export(width=1024, output=1.4)


def test_the_learning_rate_falls():
    """The same gradient moves the weights by LR at the beginning and by LR_END at the end."""
    torch = pytest.importorskip("torch")

    rates = {"LR": 0.001, "LR_END": 0.00001}
    for progress, rate in zip((0.0, 1.0), rates.values()):
        nets = group({"HIDDEN": 64, "WEIGHT_DECAY": 0, **rates})
        before = [w.detach().clone() for w in nets.weights]
        for w in nets.weights:
            w.grad = torch.ones_like(w)
        nets.step(progress, 1)
        for old, new in zip(before, nets.weights):
            assert (old - new).mean().item() == pytest.approx(rate, rel=0.02)


def test_score_unit_is_recovered():
    rng = np.random.default_rng(1)
    score = rng.normal(0, 200, 200_000)
    points = (rng.random(len(score)) < harness.sigmoid(score / 130)).astype(float)
    assert 120 < harness.fit_unit(score, points) < 140


def test_data_is_split_and_scaled(tmp_path):
    pytest.importorskip("torch")
    random_records(1000, 2).tofile(tmp_path / "a")
    (tmp_path / "m").write_text(json.dumps({"0000": [str(tmp_path / "a")]}))
    data = harness.Data(tmp_path / "m", "cpu")
    assert data.size == 990 and len(data.validation["white"]) == 10
    records = np.fromfile(tmp_path / "a", harness.RECORD)
    assert (data.white.numpy().view(np.uint32) == records["white"][:990]).all()
    # A win is a point and a loss none, and whoever the search sees ahead has the better chance.
    assert (data.points.numpy() == (records["result"][:990] + 1) / 2).all() and len(set(data.points.tolist())) == 3
    assert (np.sign(data.chance.numpy() - 0.5) == np.sign(records["score"][:990])).all()


def test_positions_from_searches_are_only_for_recipes_that_ask(tmp_path):
    pytest.importorskip("torch")
    import recipe

    records = random_records(3000, 2)
    records["visited"][::10] = 1
    records["result"][::10] = 0
    records.tofile(tmp_path / "a")
    (tmp_path / "m").write_text(json.dumps({"0000": [str(tmp_path / "a")]}))
    plain = harness.Data(tmp_path / "m", "cpu")
    assert plain.size == 2673 and not plain.visited.any()
    data = harness.Data(tmp_path / "m", "cpu", searches=True)
    assert data.size == 2970 and data.visited.sum() == 297
    # They have no result, so the search has the only say.
    assert (data.points == data.chance)[data.visited].all()
    # Half of a batch, although they are a tenth of the data, unless nobody wants them.
    assert data.visited[recipe.Sampler(data, 1000, True).draw("cpu")].sum() == 500
    assert not data.visited[recipe.Sampler(data, 1000, False).draw("cpu")].any()
    assert len(recipe.Sampler(plain, 1000, True).draw("cpu")) == 1000


def test_copies_of_a_position_are_counted():
    torch = pytest.importorskip("torch")
    import recipe

    white, black, kings = boards_of(random_records(2000, 8))
    index = torch.cat([torch.arange(2000), torch.arange(500), torch.arange(100)])[torch.randperm(2600)]
    counts = recipe.copies(white[index], black[index], kings[index])
    assert (counts == 1.0 + (index < 500).float() + (index < 100).float()).all()


@needs_engine
def test_inputs_learn_from_their_relatives(tmp_path):
    """Helper weights start at nothing, reach inputs that were never on, and are in the exported network."""
    torch = pytest.importorskip("torch")
    import recipe

    table = recipe.factors()
    assert (table.sum(1) == 3).all() and (table.sum(0)[:64] == 2).all() and (table.sum(0)[64:] == 4).all()
    # Corners of the board as the engine numbers them: a1 is 28, h8 is 3. The other view is the board turned around.
    assert table[28, 64] == table[28, 96] == table[3, 71] == table[3, 103] == 1
    assert (table[:32, 64:72] == table[:32, 64:72].flip(0, 1)).all()

    nets = group({"FACTORS": 0.3}, {}, {"FACTORS": 0.3, "LR": 5.0}, seeds=[1, 1, 1])
    start = nets.folded(nets.weights)[0].detach().clone()
    assert torch.equal(start[0], start[1])
    batch = a_batch()
    men = (batch[0], batch[1], torch.zeros_like(batch[2]), *batch[3:])
    for _ in range(3):
        recipe.losses(nets.folded(nets.weights), *nets.about, *recipe.inputs(men)).sum().backward()
        nets.step(0.0, 300)
        nets.average_over(0.1)
    change = (nets.folded(nets.weights)[0] - start).abs().mean(2)
    assert (change[0, 32:64] > 1e-4).all() and (change[1, 32:64] < 1e-6).all()
    nets.export([tmp_path / str(i) for i in range(3)])  # would refuse weights beyond the limits
    records = random_records(500, 1)
    records.tofile(tmp_path / "data.bin")
    views, k, *_ = recipe.inputs((*boards_of(records), None, None, torch.zeros(500, dtype=bool), None))
    exact = harness.SCALE * recipe.value(nets.folded(nets.weights), 0, views, k).detach().numpy()
    engine = harness.evaluations(SELFPLAY, tmp_path / "0", tmp_path / "data.bin")
    assert np.abs(engine - exact[0]).max() < 12


def test_a_recipe_without_searches_learns_as_before():
    """With VISITED_WEIGHT 0 the loss is that of the games, whatever is in the batch."""
    torch = pytest.importorskip("torch")
    import recipe

    nets, batch = group({}), a_batch()
    games = tuple(column[~batch[5]] for column in batch)
    both, alone = (recipe.losses(nets.weights, *nets.about, *recipe.inputs(b)) / len(b[0]) for b in (batch, games))
    assert torch.isclose(both, alone).all()


@needs_engine
def test_both_kinds_of_positions_count_the_same_on_the_holdout(tmp_path):
    """However many there are of each."""
    records = random_records(4000, 5)
    records["visited"][::4] = 1
    records["result"][::4] = 0
    group({"HIDDEN": 64}).export([tmp_path / "net"])
    records.tofile(tmp_path / "all")
    result = harness.score(SELFPLAY, tmp_path / "net", tmp_path / "all")
    assert abs(result["loss"] - (result["game_loss"] + result["visited_loss"]) / 2) < 1e-9
    assert "searches, uneven" in result["study"]["loss e-6"]
    records[records["visited"] == 0].tofile(tmp_path / "games")
    old = harness.score(SELFPLAY, tmp_path / "net", tmp_path / "games")
    assert old["visited_loss"] is None and old["loss"] == old["game_loss"]
    # Boards that the tables play change nothing, whatever is said about them.
    small = harness.piece_counts(records) <= 6
    assert 0.02 < small.mean() < 0.9 and result["small_loss"] > 0
    records["score"][small] *= -1
    records.tofile(tmp_path / "all")
    again = harness.score(SELFPLAY, tmp_path / "net", tmp_path / "all")
    assert all(again[k] == result[k] for k in ("loss", "game_loss", "visited_loss", "search_loss", "unit"))
    assert again["small_loss"] != result["small_loss"]


def test_risk_of_a_false_gain_in_loss():
    random_ = random.Random(1)
    luck = lambda n: [random_.gauss(0, 1) for _ in range(n)]
    trials = range(4000)
    assert 0.035 < sum(stats.lower(luck(2), luck(4)) for _ in trials) / 4000 < 0.065
    assert 0.035 < sum(stats.twins_lower(list(zip(luck(8), luck(8)))) for _ in trials) / 4000 < 0.065
    assert stats.twins_lower([(0.1, 0.2), (0.3, 0.5)] * 2)


# The loop, with stand-ins.


class FakePrograms:
    """Networks have a strength, written into the file; the stronger one wins."""

    selfplay, values = None, ({}, {})
    optimum = {"margin": 60, "depth": 3}

    def parameters(self):
        return [["margin", 35, 0, 200, 5], ["depth", 7, 1, 12, 1]]

    def generate(self, network, positions, nodes, threads, out, visited=0, visited_nodes=0):
        records = random_records(positions, random.random())
        records["visited"][:: 2 if visited else len(records)] = bool(visited)
        records.tofile(out)
        return 1000.0

    def build_tables(self, pieces):
        pass

    def match(self, first, second, pairs, concurrency, config):
        a, b = (float(Path(n).read_text()) if n else 0.0 for n in (first, second))
        # One step away from the best number costs 3% of the points.
        a, b = (
            x - sum(0.0012 * ((v[k] - self.optimum[k]) / step) ** 2 for k, _, _, _, step in self.parameters() if v)
            for x, v in zip((a, b), self.values)
        )
        counts = [0] * 5
        for _ in range(pairs):
            counts[min(4, max(0, round(random.gauss(2 + 2 * (a - b), 0.8))))] += 1
        return counts, 0, "final: fake"


@pytest.fixture
def session(tmp_path, monkeypatch):
    """A worker whose recipes produce the strengths in `outcomes`, in turn; None crashes."""
    hub = DirHub(tmp_path / "hub")
    config = {**worker.SMOKE, "attempt_positions": [1000], "bench_positions": 2000, "holdout_positions": 50}
    config.update(progress_pairs=40, batch_pairs=50, gate_max_pairs=500, confirm_max_pairs=500, chunk_minutes=0.01)
    config.update(experiment_seeds=2, baseline_seeds=3)
    hub.put(
        {
            "config.json": json.dumps(config).encode(),
            "champions/0000.json": json.dumps({"net": HANDCRAFTED}).encode(),
            "recipes/0001.py": b"pass",
            "recipes/0001.json": b'{"title": "initial"}',
        },
        "",
    )
    w = worker.Worker(hub, FakePrograms(), tmp_path / "work", 10, [])
    w.outcomes = []

    def run_recipe(recipe, groups, folder, seconds, members, device):
        nets = []
        for i, (seed, settings) in enumerate(members):
            strength = w.outcomes(seed, settings) if callable(w.outcomes) else w.outcomes.pop(0)
            nets.append(None if strength is None else folder / f"net{i}.bin")
            if strength is not None:
                nets[-1].write_text(str(strength))
        return nets, "fine" if any(nets) else "Traceback: boom"

    w.run_recipe = run_recipe
    # A stronger fake network also has a lower loss.
    monkeypatch.setattr(harness, "score", lambda _, net, __: {"loss": 0.01 - 0.001 * float(Path(net).read_text())})
    return w


def champion(w):
    return State(w.hub).champion


def test_a_better_network_takes_over_and_a_worse_one_does_not(session):
    w = session
    w.outcomes = [0.5, 0.1, 0.4, 0.9]
    while champion(w) < 1:
        w.processor_step()
    assert State(w.hub).champion_net(1) == "g0000-a0-v0"
    for _ in range(200):
        if champion(w) == 2:
            break
        w.processor_step()
    state = State(w.hub)
    # 0.1 and 0.4 lost to 0.5, then 0.9 won.
    assert state.champion_net(2) == "g0001-a2-v0" and w.outcomes == []
    assert state.verdict("gate/g0001-a0-v0--0001", "gate") == "not better"
    w.processor_step()
    assert sum(State(w.hub).pairs("progress/0002--0000")) >= 40


def test_sessions_do_not_repeat_a_claimed_training(session):
    w = session
    while not State(w.hub).training_tasks():
        w.selfplay(State(w.hub))
    state = State(w.hub)
    task = state.training_tasks()[0]
    assert w.claim(state, task.claims(), 100)
    assert not w.claim(State(w.hub), task.claims(), 100)
    assert not w.claim(state, task.claims(), 100), "a session with an outdated listing must lose as well"


def test_a_crashing_recipe_is_given_up(session):
    w = session
    while not State(w.hub).training_tasks():
        w.selfplay(State(w.hub))
    for _ in range(3):
        w.outcomes = [None]
        state = State(w.hub)
        with pytest.raises(RuntimeError):
            w.train(state, state.training_tasks()[0], "cpu")
        # The claim of a dead session runs out.
        claim = max(p for p in w.hub.files() if p.startswith("claims/"))
        w.hub.put({claim: b'{"until": 0}'}, "")
    assert State(w.hub).training_tasks() == []


def test_research_from_proposal_to_adoption(session, monkeypatch, tmp_path, capsys):
    w = session
    monkeypatch.setattr(lab, "connect", lambda: w.hub)
    monkeypatch.setattr(lab, "LAB", tmp_path)
    while not State(w.hub).bench():
        state = State(w.hub)
        if tasks := state.bench_task():
            w.make_bench(state, tasks[0])
        else:
            w.selfplay(state)

    def propose(source, *flags):
        (tmp_path / "recipe.py").write_text(source)
        lab.propose(type("A", (), {"title": source, "set": [], "play": "play" in flags, "next_bench": "next" in flags}))

    with pytest.raises(SystemExit):
        propose("pass")  # nothing changed
    propose("better = 1")
    propose("worse = 1")
    propose("crash = 1")
    w.outcomes = [0.50, 0.51, 0.52, 0.9, 0.91, 0.1, 0.1, None, None]
    for task in State(w.hub).gpu_tasks():
        if task.kind == "experiment":
            assert w.experiment(State(w.hub), task, "cuda:0")
    assert w.outcomes == []
    state = State(w.hub)
    assert [state.judge(e) for e in state.experiments()] == ["playing", "worse loss", "crashed"]
    while State(w.hub).judge("e0001") == "playing":
        w.match(State(w.hub), next(t for t in State(w.hub).match_tasks() if t.name.startswith("experiment")))
    for name in ("e0002", "e0003"):
        with pytest.raises(SystemExit):
            lab.adopt(type("A", (), {"id": name}))
    lab.adopt(type("A", (), {"id": "e0001"}))
    state = State(w.hub)
    assert state.recipe() == 2 and w.hub.read("recipes/0002.py") == b"better = 1"
    assert state.baseline() == "r0002-b0001" and state.open_experiments() == ["r0002-b0001"]
    lab.results(type("A", (), {"id": None}))
    lab.status(None)
    lab.study(type("A", (), {"id": ["e0001"]}))
    assert "better = 1" in capsys.readouterr().out


def test_an_old_benchmark_is_replaced_and_experiments_wait_for_it(session, monkeypatch, tmp_path, capsys):
    """One without positions from searches: the lab tries no settings on it, and makes another when there is data."""
    w = session
    monkeypatch.setattr(lab, "connect", lambda: w.hub)
    monkeypatch.setattr(lab, "LAB", tmp_path)
    config = w.hub.json("config.json")
    setting = lambda **kw: w.hub.put({"config.json": json.dumps(config | kw).encode()}, "")
    setting(visited=0)
    while not (tasks := State(w.hub).bench_task()):
        w.selfplay(State(w.hub))
    assert w.make_bench(State(w.hub), tasks[0])
    state = State(w.hub)
    assert state.bench() == 1 and not state.bench_is_outdated() and not state.visited_positions()
    setting(visited=2)
    state = State(w.hub)
    assert state.bench_is_outdated() and not state.bench_task() and not state.screen_tasks()

    source = "SETTINGS = {'SHARE': 0}"
    (tmp_path / "recipe.py").write_text(source)
    lab.propose(type("A", (), {"title": "searches", "set": ["SHARE=1"], "play": True, "next_bench": True}))
    state = State(w.hub)
    assert state.judge("e0001") == "waiting" and "e0001" not in {t.name for t in state.gpu_tasks()}
    lab.status(None)
    assert "research waits" in capsys.readouterr().out

    while not (tasks := State(w.hub).bench_task()):
        w.selfplay(State(w.hub))
    state = State(w.hub)
    assert 1000 <= state.visited_positions() < 2000
    files = state.window(2000)
    assert sum(p.endswith("_visited.bin") for p in files) >= len(files) / 2
    assert w.make_bench(state, tasks[0])
    state = State(w.hub)
    assert state.bench() == 2 and not state.bench_is_outdated() and not state.bench_task()
    assert state.judge("e0001") == "running" and "e0001" in {t.name for t in state.gpu_tasks()}


def test_a_sibling_that_also_beat_the_old_champion_gets_its_match(session):
    w = session
    files = {f"nets/g0000-a0-v{v}.bin": b"1" for v in range(3)}
    files |= {f"nets/g0000-a0-v{v}.json": b'{"validation": 0.1}' for v in range(3)}
    for v, counts in enumerate(("0-0-0-0-50", "0-0-0-0-50", "50-0-0-0-0")):
        files[f"matches/gate/g0000-a0-v{v}--0000/x_{counts}_0"] = b""
    w.hub.put(files | {"champions/0001.json": b'{"net": "g0000-a0-v1", "pairs": [0,0,0,0,50]}'}, "")
    assert State(w.hub).candidates() == ["g0000-a0-v0"]
    assert State(w.hub).promotion() is None, "it has not played the new champion"


GROUPS = b"""
SETTINGS = {"LR": 0.01, "MIX": 0.2, "HIDDEN": 128}  # args.members
SHARED = ("HIDDEN",)
TUNE = {"LR": ("log", 0.001, 0.1), "MIX": ("linear", 0.0, 1.0), "GONE": ("log", 1, 2), "HIDDEN": ("linear", 64, 256)}
"""


def test_a_recipe_can_be_replaced_without_a_test(session, monkeypatch, tmp_path):
    w = session
    monkeypatch.setattr(lab, "connect", lambda: w.hub)
    monkeypatch.setattr(lab, "LAB", tmp_path)
    w.hub.put({"recipes/0001.json": b'{"title": "old", "set": {"LR": 0.02, "OLD": 1}}'}, "")
    (tmp_path / "recipe.py").write_bytes(GROUPS)
    lab.replace(type("A", (), {"title": "trains groups"}))
    state = State(w.hub)
    assert state.recipe() == 2 and state.source("r0002") == GROUPS and state.meta("r0002-b0000")["set"] == {"LR": 0.02}


def test_the_best_of_a_group_becomes_the_candidate(session):
    w = session
    w.hub.put({"recipes/0001.py": GROUPS}, "")
    while not State(w.hub).training_tasks():
        w.selfplay(State(w.hub))
    w.outcomes = [0.2, None, 0.7, 0.4]
    assert w.train(State(w.hub), State(w.hub).training_tasks()[0], "cuda:0")
    assert w.hub.read("nets/g0000-a0-v0.bin") == b"0.7"
    assert len(w.hub.json("nets/g0000-a0-v0.json")["seeds"]) == 3


def grouped_hub(w, settings, shared=False):
    """A recipe that trains groups, with a benchmark and one experiment."""
    meta = {"title": "t", "baseline": "r0001-b0001", "bench": 1, "set": settings}
    config = json.loads(w.hub.read("config.json")) | {"twins": 4, "group": 4}
    files = {"recipes/0001.py": GROUPS, "experiments/e0001/recipe.py": GROUPS}
    files |= {"bench/0001.json": b'{"train": {}, "holdout": "config.json", "visited": 1}'}
    files |= {"experiments/e0001/meta.json": json.dumps(meta).encode(), "config.json": json.dumps(config).encode()}
    w.hub.put(files, "")
    return State(w.hub)


def test_an_experiment_is_judged_by_its_twins(session):
    w = session
    state = grouped_hub(w, {"LR": 0.02})
    tasks = state.experiment_tasks()
    assert [(t.name, t.detail["seeds"]) for t in tasks] == [("r0001-b0001", [0, 1, 2, 3]), ("e0001", [0, 1]), ("e0001", [2, 3])]
    assert tasks[1].claims() == ["e0001-s0", "e0001-s1"]
    # Seeds differ by much more than the settings do, which only twins can show.
    w.outcomes = lambda seed, settings: 0.1 * seed + 0.01 * (settings.get("LR") == 0.02) + 0.001 * random.random()
    for task in tasks:
        assert w.experiment(State(w.hub), task, "cuda:0")
        assert not w.experiment(state, task, "cuda:1"), "claimed"
    state = State(w.hub)
    assert state.judge("e0001") == "playing"
    assert not stats.lower([*state.losses("e0001").values()], [*state.losses("r0001-b0001").values()])


def test_networks_of_another_width_have_no_twins(session):
    state = grouped_hub(session, {"HIDDEN": 256})
    assert state.control("e0001") is None
    assert [t.detail["seeds"] for t in state.experiment_tasks()] == [[0, 1, 2, 3]] * 2


def test_a_recipe_that_cannot_be_read_stops_nobody(session):
    w = session
    grouped_hub(w, {})
    w.hub.put({"recipes/0001.py": GROUPS.replace(b"0.01", b"1 / 100")}, "")
    assert State(w.hub).screen_tasks() == []


def test_the_lab_tunes_its_recipe_by_itself(session, monkeypatch):
    """Screens, their games, an experiment, its match and its adoption, with nobody around, though the loss deceives."""
    monkeypatch.setattr(harness, "score", lambda _, net, __: {"loss": 0.01 + 0.001 * float(Path(net).read_text())})
    w = session
    grouped_hub(w, {})
    w.hub.put({"config.json": json.dumps(w.hub.json("config.json") | {"group": 8, "twins": 4, "screens": 40}).encode()}, "")
    optimum = {"LR": 0.04, "MIX": 0.7}

    def outcome(seed, settings):
        settings = {"LR": 0.01, "MIX": 0.2, **settings}
        off = np.log10(settings["LR"] / optimum["LR"]), settings["MIX"] - optimum["MIX"]
        return 3 - 3 * float(np.square(off).sum()) + random.gauss(0, 0.05)

    w.outcomes = outcome

    def processor(state):
        w.owed = 1e9
        if state.match_tasks() or state.trial_tasks() or state.adoption():
            w.processor_step()
            return True

    for _ in range(80):
        w.device_step("cuda:0")
        while processor(State(w.hub)):
            pass
        if State(w.hub).recipe() >= 2:
            break
    state = State(w.hub)
    found = state.settings(state.baseline())
    # It began with 1.2; the best is 3.
    assert state.recipe() == 2 and outcome(0, found) > 1.8, found
    assert found["HIDDEN"] == 128 and state.meta(state.own_experiments()[0])["play"] and "automatic" in state.meta(state.own_experiments()[0])["title"]
    assert len(state.screens()) < 40


def test_networks_of_a_screen_play_the_first_one(session):
    w = session
    grouped_hub(w, {"LR": 0.02})
    w.hub.put({"config.json": json.dumps(w.hub.json("config.json") | {"trial_pairs": 100, "trials_waiting": 2}).encode()}, "")
    w.outcomes = [0.2, 0.4, None, 0.0] * 2
    assert w.screen(State(w.hub), State(w.hub).screen_tasks()[0], "cuda:0")
    state = State(w.hub)
    assert len(state.trial_tasks()) == 2 and state.screens_since() == 0 and state.screen_tasks()
    assert [run[1] for run in state.screen_runs()] == [0.0, None], "so far only a crash is known"
    # Games only take the time that self-play has earned.
    w.owed = 0.0
    w.processor_step()
    assert len(State(w.hub).trial_tasks()) == 2 and State(w.hub).positions(0) > 0
    w.owed = 1e9
    w.processor_step()
    w.processor_step()
    state = State(w.hub)
    assert state.trial_tasks() == [] and state.screens_since() == 1
    assert health.kind(next(x for x in state.work if x.path.startswith("matches"))) == "trial"
    stronger, weaker = (state.deficit(key)[0] for _, key, _ in state.trials(state.screens()[0]))
    assert stronger < 0 < weaker
    assert {run[1] for run in state.screen_runs()} == {0.0, stronger, weaker, None}
    # With enough groups waiting, GPUs train no more.
    for _ in range(2):
        w.outcomes = [0.2, 0.4, 0.1, 0.0]
        assert w.screen(State(w.hub), Task("screen", state.series()), "cuda:0")
    assert State(w.hub).screen_tasks() == [] and len(State(w.hub).trial_tasks()) == 6


def test_games_of_earlier_experiments_teach_the_screens(session):
    w = session
    grouped_hub(w, {"LR": 0.02})
    assert State(w.hub).screen_runs() == []
    w.hub.put({"matches/experiment/e0001--r0001-b0001/x-0001_40-60-100-60-20_0": b""}, "")
    (_, zero, _, job), (_, deficit, error, same) = State(w.hub).screen_runs()
    assert zero == 0 < deficit and 5 < error < 20 and job == same
    # Another width is another matter.
    meta = w.hub.json("experiments/e0001/meta.json") | {"set": {"LR": 0.02, "HIDDEN": 256}}
    w.hub.put({"experiments/e0001/meta.json": json.dumps(meta).encode()}, "")
    assert DirHub(w.hub.root).json("experiments/e0001/meta.json")["set"]["HIDDEN"] == 256
    assert State(DirHub(w.hub.root)).screen_runs() == []


def test_two_gpus_do_not_propose_the_same(session, monkeypatch):
    w = session
    grouped_hub(w, {})
    w.hub.put({"experiments/e0001/meta.json": b'{"title": "old", "baseline": "r0000-b0001", "bench": 1, "set": {}}'}, "")
    monkeypatch.setattr(State, "proposal", lambda self: {"LR": 0.03} if not self.own_experiments() else None)
    before = State(w.hub)
    folder = before.series()
    w.hub.put({f"{folder}/x-0001-{n}-300.json": b'{"members": []}' for n in range(1700000000, 1700000004)}, "")
    other = State(w.hub)  # has seen one more screen, but not yet the experiment
    assert w.propose_experiment(before) and not w.propose_experiment(other) and not w.propose_experiment(State(w.hub))
    assert len(State(w.hub).own_experiments()) == 1


def test_a_broken_machine_does_not_spoil_what_the_lab_proposed(session):
    w = session
    grouped_hub(w, {"LR": 0.02})
    meta = w.hub.json("experiments/e0001/meta.json") | {"series": "x", "screens": 4}
    w.hub.put({"experiments/e0001/meta.json": json.dumps(meta).encode()}, "")
    w.outcomes = lambda *_: None
    with pytest.raises(RuntimeError):
        w.experiment(State(w.hub), Task("experiment", "e0001", {"seeds": [0, 1]}), "cuda:0")
    assert State(w.hub).judge("e0001") == "running"


def test_the_smoke_test_visits_every_kind_of_task(session, monkeypatch, tmp_path):
    session.outcomes = lambda seed, settings: random.random()
    # Nothing may be played for real here, also if the classes get other names.
    monkeypatch.setattr(engine.Programs, "__init__", lambda *_: pytest.fail("the real programs"))
    monkeypatch.setattr(worker, "Tunable", lambda _: FakePrograms())
    monkeypatch.setattr(worker.Worker, "run_recipe", lambda self, *a: session.run_recipe(*a))
    monkeypatch.setitem(worker.SMOKE, "chunk_minutes", 0.01)
    monkeypatch.setitem(worker.SMOKE, "attempt_positions", [1000])
    monkeypatch.setitem(worker.SMOKE, "bench_positions", 1000)
    worker.smoke(tmp_path / "smoke", [])


def test_the_search_is_tuned_by_any_number_of_sessions(session, tmp_path, monkeypatch):
    # The estimate follows from the games, the names of the batches and the seconds in which they end. With luck in any of
    # them it misses the limits below once in some hundred runs.
    random.seed(1)
    seconds = itertools.count(int(time.time()))
    monkeypatch.setattr(time, "time", lambda: float(next(seconds)))
    w = session
    w.session = "a"
    other = worker.Worker(w.hub, FakePrograms(), tmp_path / "other", 10, [], session="b")
    other.run_recipe = None
    config = json.loads(w.hub.read("config.json")) | {"tune_pairs": 20_000, "tune_batch_pairs": 100, "tune_max_pairs": 9000}
    w.hub.put({"config.json": json.dumps(config).encode(), "tunes/0001.request": b'{"names": null}'}, "")
    w.tune(State(w.hub), State(w.hub).tune_tasks()[0])
    steps = 0
    while tasks := State(w.hub).tune_tasks():
        old = State(w.hub)
        for s in (w, other):
            s.tune(old, tasks[0])  # the second one does not know of the first one's games
        steps += 1
    final = w.hub.json("tunes/0001/final.json")
    assert 95 < steps < 110 and 50 <= final["margin"] <= 70 and 2 <= final["depth"] <= 4, final
    assert State(w.hub).search_values() == {}, "not before it has won"
    while State(w.hub).tune_verdict(1) == "playing":
        task = next(t for t in State(w.hub).match_tasks() if t.name.startswith("tune/"))
        assert task.detail["values"][1] == {"margin": 35, "depth": 7}
        w.match(State(w.hub), task)
    assert State(w.hub).search_values() == final
    w.selfplay(State(w.hub))
    assert w.programs.values[0] == final
    # The next one starts from there.
    w.hub.put({"tunes/0002.request": b'{"names": ["depth"]}'}, "")
    w.tune(State(w.hub), State(w.hub).tune_tasks()[0])
    assert w.hub.json("tunes/0002.json")["parameters"] == [["depth", final["depth"], 1, 12, 1]]


def test_a_tune_of_some_numbers_keeps_the_others(session):
    w = session
    doc = lambda *parameters: json.dumps({"parameters": parameters, "pairs": 100, "champion": 0}).encode()
    files = {"tunes/0001.json": doc(["margin", 35, 0, 200, 5], ["depth", 7, 1, 12, 1])}
    files |= {"tunes/0001/final.json": b'{"margin": 60, "depth": 4}', "matches/tune/0001--before/a-0001_0-0-0-0-50_0": b""}
    w.hub.put(files | {"tunes/0002.request": b'{"names": ["depth"]}'}, "")
    for _ in range(2):  # begins, plays a batch
        w.tune(State(w.hub), State(w.hub).tune_tasks()[0])
    assert [v["margin"] for v in w.programs.values] == [60, 60] and w.programs.values[0]["depth"] != 4
    w.hub.put({"tunes/0002/final.json": b'{"depth": 3}', "matches/tune/0002--before/a-0002_0-0-0-0-50_0": b""}, "")
    assert State(w.hub).search_values() == {"margin": 60, "depth": 3}


def test_tuning_survives_steep_numbers():
    """Where one step costs 1.5 Elo on average, and with batches of other sessions not yet known."""
    from planner import DEFAULTS

    left, numbers = [], 12
    for trial in range(5):
        luck = np.random.default_rng(trial)
        parameters = [[str(i), 1000, 0, 2000, 10] for i in range(numbers)]
        cost = luck.exponential(size=numbers)
        cost *= 1.5 * numbers / cost.sum()
        optimum = luck.normal(size=numbers)
        optimum *= (4 / (cost @ optimum**2)) ** 0.5  # 4 Elo to gain
        elo = lambda v: -float(cost @ ((np.array([*v.values()]) - 1000) / 10 - optimum) ** 2)
        size, batches = DEFAULTS["tune_batch_pairs"], []
        planned = DEFAULTS["tune_pairs"] // size
        for k in range(planned):
            a, b = tuning.players(parameters, tuning.estimate(parameters, batches[: max(0, k - 2)], planned), f"{trial}-{k}")
            # Pairs of 5 outcomes with the spread of real matches.
            points = luck.normal(stats.points_of(elo(a) - elo(b)), 0.2265, size) * 4
            batches.append((f"{trial}-{k}", np.bincount(np.clip(np.rint(points), 0, 4).astype(int), minlength=5).tolist()))
        left.append(-elo(dict(enumerate(tuning.estimate(parameters, batches, planned)))))
    assert np.mean(left) < 4, left


def test_an_engine_without_parameters_is_not_tuned(session):
    w = session
    w.programs.parameters = lambda: []
    w.hub.put({"config.json": json.dumps(w.hub.json("config.json") | {"tune_every": 1}).encode()}, "")
    assert State(w.hub).tune_tasks() == []
    w.hub.put({"champions/0001.json": b'{"net": "handcrafted"}'}, "")
    w.tune(State(w.hub), State(w.hub).tune_tasks()[0])
    assert State(w.hub).tune_tasks() == [] and State(w.hub).search_values() == {}


def test_numbers_of_the_search_reach_the_programs(tmp_path):
    """A shell script in place of the programs shows how it is called."""
    script = tmp_path / "engine"
    script.write_text("""#!/bin/sh
case $1 in
params) echo "name default min max step"; echo "margin 35 -5 200 5";;
arena) echo "final: pairs [1, 2, 3, 4, 5] $*";;
generate) echo "$*"; echo "7/s";;
esac
""")
    script.chmod(0o755)
    programs = object.__new__(worker.Tunable)
    programs.shashki = programs.selfplay = programs.tables = script
    assert programs.parameters() == [["margin", 35, -5, 200, 5]]
    programs.values = {"margin": 40, "unknown": 1}, {"margin": 30}
    _, _, text = programs.match(None, None, 5, 1, worker.State(DirHub(tmp_path / "hub")).config)
    assert text.strip().endswith("--option1 margin=40 --option2 margin=30")
    assert "--option margin=40" in programs._run([script, "generate", "--seed", 1])


def test_one_bad_match_does_not_stop_a_session(session, monkeypatch):
    w, played = session, []
    monkeypatch.setattr(worker.time, "sleep", lambda _: None)
    w.hub.put({"nets/g0000-a0-v0.bin": b"not a number", "nets/g0000-a0-v0.json": b'{"validation": 0.1}'}, "")
    w.selfplay = lambda state: played.append(1)
    for _ in range(10):
        w.guarded(w.processor_step)
    assert len(played) == 9 and w.failures == {"cpu": 0}
    # It left a trace, and status shows it.
    state = State(w.hub)
    assert any("ValueError" in text for text in health.problems(state))
    now = int(worker.time.time()) + 5
    w.hub.put({f"failures/x-0001-{now}-0.txt": b"Traceback\nOutOfMemoryError: CUDA\n\nended with status 1\n"}, "")
    assert "OutOfMemoryError" in health.problems(State(w.hub))[0]


def test_a_gpu_that_always_fails_ends_its_session(session, monkeypatch):
    """Also while the processor has success after success."""
    w = session
    monkeypatch.setattr(worker.time, "sleep", lambda _: None)
    w.devices, w.device_works = ["cuda:0"], lambda _: True
    w.device_step = lambda device: 1 / 0
    w.processor_step = lambda: threading.Event().wait(0.01)
    with pytest.raises(SystemExit):
        w.run()
    assert w.left() > 3600


def test_status_tells_what_the_sessions_did(session, monkeypatch, capsys):
    w, now = session, int(worker.time.time())
    data = lambda champion, name, ago, positions: {f"data/{champion}/{name}-{now - ago}-600.bin": bytes(16 * positions)}
    files = data("0000", "aaaa-0001", 5000, 6000) | data("0004", "aaaa-0002", 4000, 12000) | data("0004", "bbbb-0001", 900, 600)
    files |= {f"sessions/aaaa-{now - 6000}-0.json": b"{}", f"sessions/bbbb-{now - 7200}-2.json": b"{}"}
    files |= {f"sessions/cccc-{now - 7200}-0.json": b"{}"}
    files |= {f"matches/gate/g0003-a0-v0--0003/aaaa-0003-{now - 3000}-1800_1-2-3-4-5_0": b""}
    files |= {f"gpu/train/bbbb-0002-{now - 3600}-900_cuda0": b"", f"screens/ab-b0001/bbbb-0003-{now - 1800}-300.json": b""}
    for n in range(1, 5):
        files[f"champions/{n:04}.json"] = json.dumps({"net": HANDCRAFTED, "pairs": [1, 2, 3, 4, 5]}).encode()
    files |= {"matches/progress/0004--0002/x-0001_10-20-100-50-20_0": b"", "matches/progress/0002--0000/x-0001_5-20-100-50-20_0": b""}
    w.hub.put(files, "")
    state = State(w.hub)
    day = health.activity(state, 1)
    assert day["positions"] == 18600 and day["speed"] == 15 and 1.7 < day["gpu hours"] < 1.8
    assert day["seconds"] == {"self-play": 1800, "gate": 1800, "gpu train": 900, "gpu screen": 300}
    assert health.problems(state)[0] == "session cccc did nothing: see its log on Kaggle"
    (week, margin), (total, _) = health.progress(state, 7), health.progress(state)
    # Nobody knows when champion 2 was crowned, so it does not count for this week.
    assert round(week, 1) == round(stats.elo([10, 20, 100, 50, 20])[0], 1) and total > 2 * week - 5 and margin > 0
    monkeypatch.setattr(lab, "connect", lambda: w.hub)
    lab.status(None)
    assert "PROBLEMS" in capsys.readouterr().out
    assert state.minutes_to_training() < 60 * 1000 / 600


def test_tasks_begun_in_vain_are_named(session):
    w, now = session, worker.time.time()
    names = {"g0000-a0-v0": now - 10, "e0001-s1": now - 10, "g0000-a1-v0": now + 10, "r0001-b0001-s0": now - 9e5}
    w.hub.put({f"claims/{name}/{n}": json.dumps({"until": t}).encode() for name, t in names.items() for n in range(3)}, "")
    assert State(w.hub).given_up() == ["e0001-s1", "g0000-a0-v0"]
    w.hub.put({"experiments/e0001/s1.json": b"{}"}, "")
    assert State(w.hub).given_up() == ["g0000-a0-v0"]


def test_screens_end_with_the_allowance(session):
    w = session
    grouped_hub(w, {})
    assert State(w.hub).screen_tasks()
    now = int(worker.time.time())
    files = {f"sessions/abcd-{now - 30 * 3600}-2.json": b"{}", f"sessions/ef01-{now - 99 * 3600}-0.json": b"{}"}
    files |= {f"data/0000/abcd-0007-{now - 3600}-600.bin": b"", f"data/0000/ef01-0007-{now}-600.bin": b""}
    w.hub.put(files, "")
    assert round(State(w.hub).gpu_hours()) == 29
    assert State(w.hub).screen_tasks() == []


def experiment_hub(w, baseline, experiment=(0.1, 0.1)):
    """A hub with one experiment; losses by seed, None for a crash, "-" for no result."""
    files = {
        "bench/0001.json": b"{}",
        "experiments/e0001/meta.json": json.dumps({"title": "t", "baseline": "r0001-b0001", "bench": 1, "set": {}}).encode(),
        "experiments/e0001/recipe.py": b"pass",
    }
    for name, losses in (("r0001-b0001", baseline), ("e0001", experiment)):
        files |= {f"experiments/{name}/s{i}.json": json.dumps({"loss": x}).encode() for i, x in enumerate(losses) if x != "-"}
    config = json.loads(w.hub.read("config.json")) | {"baseline_seeds": 4}
    w.hub.put(files | {"config.json": json.dumps(config).encode()}, "")
    return State(w.hub)


def test_any_two_baseline_seeds_are_enough_for_a_match(session):
    for n in range(3):
        session.hub.put({f"claims/r0001-b0001-s0/{n}": b'{"until": 0}'}, "")
    state = experiment_hub(session, ["-", None, 0.20, 0.21])
    task = next(t for t in state.match_tasks() if t.name.startswith("experiment"))
    # Every batch has another pair of networks, and all get their turn.
    nets = [(f"experiments/e0001/s{i}", f"experiments/r0001-b0001/s{j}") for i, j in ((0, 2), (1, 3), (0, 3), (1, 2))]
    assert task.detail["nets"] == nets


def test_experiments_nobody_will_finish_are_abandoned(session):
    w, base = session, [0.20, 0.21, 0.2, 0.21]
    assert experiment_hub(w, base, ["-", "-"]).judge("e0001") == "running"
    for n in range(3):
        w.hub.put({f"claims/e0001-s{s}/{n}": b'{"until": 0}' for s in (0, 1)}, "")
    assert State(w.hub).judge("e0001") == "abandoned"
    assert not any(t.name == "e0001" for t in State(w.hub).experiment_tasks())
    state = experiment_hub(w, base)
    assert state.judge("e0001") == "playing"
    w.hub.put({"recipes/0002.py": b"new", "recipes/0002.json": b"{}"}, "")
    assert State(w.hub).judge("e0001") == "abandoned"


def test_no_verdict_before_all_seeds_are_there(session):
    assert experiment_hub(session, [0.20, 0.21, "-", "-"], [0.3, 0.3]).judge("e0001") == "running"


def test_a_broken_machine_does_not_spoil_the_baseline(session):
    w = session
    experiment_hub(w, [], ["-"])
    w.hub.put({"bench/0001.json": b'{"train": {}, "holdout": "config.json", "visited": 1}'}, "")
    w.outcomes = [None]
    with pytest.raises(RuntimeError):
        w.experiment(State(w.hub), Task("experiment", "r0001-b0001", {"seeds": [0]}), "cuda:0")
    state = State(w.hub)
    assert state.losses("r0001-b0001") == {} and state.in_work("r0001-b0001-s0")


def test_an_adopted_width_reaches_the_candidates():
    from planner import DEFAULTS

    assert DEFAULTS["variants"][0] == {}


def test_a_session_waits_for_trainings_in_progress(session):
    w, done = session, []
    w.devices, w.device_works = ["cuda:0"], lambda _: True

    def slow_step(device):
        if not done:
            threading.Event().wait(0.5)
            done.append(device)
            w.deadline = 0
            return True

    w.device_step = slow_step
    w.processor_step = lambda: setattr(w, "deadline", worker.time.monotonic() + 1)
    w.run()
    assert done == ["cuda:0"]


def test_failures_end_a_session(session, monkeypatch):
    w = session
    monkeypatch.setattr(worker.time, "sleep", lambda _: None)
    w.processor_step = lambda: 1 / 0
    with pytest.raises(SystemExit):
        w.run()


def test_free_colab_is_refused():
    done = subprocess.run(
        [sys.executable, LAB / "worker.py", "--smoke"], env={"COLAB_RELEASE_TAG": "x"}, capture_output=True, text=True
    )
    assert done.returncode != 0 and "distributed computing workers" in done.stderr


def test_kaggle_is_not_taken_for_colab():
    assert worker.on_free_colab({"COLAB_RELEASE_TAG": "x"})
    assert not worker.on_free_colab({"COLAB_RELEASE_TAG": "x", "KAGGLE_KERNEL_RUN_TYPE": "Batch"})


def test_the_smoke_notebook_carries_the_sources():
    import base64

    source = "".join(json.loads(lab.notebook("me/hub", True))["cells"][1]["source"])
    settings = {}
    exec(source, settings)
    assert settings["SMOKE"] and settings["HUB"] == "me/hub" and base64.b64decode(settings["BUNDLE"])[:2] == b"\x1f\x8b"
    exec("".join(json.loads(lab.notebook("me/hub", False))["cells"][1]["source"]), settings)
    assert not settings["SMOKE"] and settings["BUNDLE"] == ""


@pytest.mark.parametrize("smoke", [True, False])
def test_only_the_smoke_test_is_run_through_the_api(monkeypatch, tmp_path, smoke):
    settings = tmp_path / "lab.json"
    settings.write_text('{"hub": "me/hub"}')
    calls = []
    monkeypatch.setattr(lab, "SETTINGS", settings)
    monkeypatch.setattr(lab, "kaggle", lambda *arguments: calls.append(arguments) or "")
    lab.push_notebook("me", "x", False, smoke)
    assert len(calls) == 1 and ("--no-run" in calls[0]) == (not smoke)


def test_the_bundle_is_complete():
    import io
    import tarfile

    names = set(tarfile.open(fileobj=io.BytesIO(lab.bundle())).getnames())
    assert {"shashki/src/main.rs", "lab/worker.py", "lab/recipe.py", "lab/selfplay/src/main.rs"} <= names
    assert not any(re.search(r"target|\.bin|\.tbl|\.lab\.json", n) for n in names)
