"""Network designs. Needs torch. With RECIPE4, the file of the frozen recipe 4, they are tested with that. The comparison
with the engine also needs `selfplay`, built in `lab/selfplay` or named by SELFPLAY."""

import importlib.util
import json
import os
from pathlib import Path

import numpy as np
import pytest

import designs
import harness
from designs import BASE, CEILING, DESIGNS, FREE, WIDE
from test_rescore import SELFPLAY, needs_recipe, records

torch = pytest.importorskip("torch")
# The frozen recipe 4 is not public. That of today makes the same networks, from batches with one field more.
RECIPE = os.environ.get("RECIPE4", Path(designs.__file__).with_name("recipe.py"))
ADDED = [n for n in DESIGNS if n not in (BASE, WIDE)]


@pytest.fixture(autouse=True)
def small(monkeypatch):
    monkeypatch.setattr(harness, "Clock", harness.Clock)  # put back afterwards
    for name, design in DESIGNS.items():
        board = 8 if design["board"] else 0
        monkeypatch.setitem(DESIGNS, name, {**design, "width": design["width"] // 4, "board": board})
    monkeypatch.setattr(designs, "PLAIN", DESIGNS[BASE])


def group_of(*names, seed=3):
    recipe = designs.load_recipe(RECIPE, {n: DESIGNS[n] for n in names})
    common = {**recipe.SETTINGS, **designs.SETTINGS, "HIDDEN": DESIGNS[names[0]]["width"]}
    return recipe, recipe.Group([(seed, {**common, "DESIGN": n}) for n in names], "cpu")


def mixed(n, seed):
    """Like `records`, with some kings."""
    r = records(n, seed)
    r["kings"] = (r["white"] | r["black"]) & np.random.default_rng(seed).integers(0, 2**32, n, np.uint32)
    r["kings"][::3] = 0
    return r


def batch(recipe, n=512, seed=0):
    r = mixed(n, seed)
    fields = [torch.from_numpy(r[f].astype(np.int32)) for f in ("white", "black", "kings")]
    chance = torch.from_numpy(harness.sigmoid(r["score"] / 100).astype(np.float32))
    copies = [torch.ones(n)] if hasattr(recipe, "copies") else []  # how often each position is in the data
    return recipe.inputs((*fields, chance, chance, torch.from_numpy(r["visited"] != 0), *copies))


def steps(recipe, group, count):
    for i in range(count):
        recipe.losses(group.weights, *group.about, *batch(recipe, seed=i)).sum().backward()
        group.step(i / count, 512)
        group.average_over(1 / count)


def test_geometry():
    where = {designs.square(f, r): (f, r) for r in range(8) for f in range(r % 2, 8, 2)}
    assert sorted(where) == list(range(32))
    assert designs.square(0, 0) == 28 and designs.square(7, 7) == 3 and designs.square(4, 4) == 0  # bitboard.rs
    for patch in designs.PATCHES:
        files, ranks = zip(*(where[s] for s in patch))
        assert len(set(patch)) == 8 and max(files) - min(files) == 3 and max(ranks) - min(ranks) == 3
    assert {s for p in designs.PATCHES for s in p} == set(range(32))
    for s, (me, *others) in enumerate(designs.NEIGHBOURS):
        assert me == s and len({o for o in others if o < 32}) == sum(o < 32 for o in others)
        for o in others:
            assert o == 32 or {abs(a - b) for a, b in zip(where[s], where[o])} == {1}
    assert sum(o < 32 for row in designs.NEIGHBOURS for o in row[1:]) == 2 * 49  # 7 x 7 pairs on diagonals


def test_plain_is_recipe_4():
    spec = importlib.util.spec_from_file_location("original4", RECIPE)
    old = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(old)
    plain = old.Group([(3, {**old.SETTINGS, **designs.SETTINGS, "HIDDEN": DESIGNS[BASE]["width"]})], "cpu")
    recipe, group = group_of(BASE, "units 8")
    steps(old, plain, 12), steps(recipe, group, 12)
    for a, b in zip(plain.weights, group.weights):
        assert torch.allclose(a[0], b[0], atol=2e-5)  # another processor rounds otherwise, which alone makes up to 4e-6
    assert not group.weights[6][0].any()  # no second layer


@pytest.mark.parametrize("name", ADDED)
def test_starts_as_the_plain_network_and_then_uses_what_it_has(name):
    plain_recipe, plain = group_of(BASE)
    recipe, group = group_of(name)
    views, k = batch(recipe)[:2]
    same = plain_recipe.value(plain.weights, 0, views, k), recipe.value(group.weights, 0, views, k)
    assert torch.allclose(*same, atol=1e-6)
    before = [w.detach().clone() for w in group.weights]
    steps(recipe, group, 4)
    for n, a, b in zip(["", "", "", "", *group.names], before, group.weights):
        assert not torch.equal(a, b), n  # every weight learns
        assert torch.isfinite(b).all()


def test_smaller_member_is_as_if_alone():
    (one, together), (two, alone) = group_of("units 8", "units 16"), group_of("units 8")
    steps(one, together, 8), steps(two, alone, 8)
    views, k = batch(one, seed=99)[:2]
    a, b = one.value(together.weights, 0, views, k)[0], two.value(alone.weights, 0, views, k)[0]
    assert torch.allclose(a, b, atol=2e-5)


@pytest.mark.parametrize("name", ["centre", "centre+deep"])
def test_positions_meet_the_weights_of_their_own_case(name):
    """Training puts the positions of a batch together by their cases. The way of the engine for one position alone gives the
    same, but for the rounding. The weights are far from the zeros of the start, where a wrong case would hardly be seen."""
    recipe, group = group_of(name)
    random = torch.Generator().manual_seed(6)
    views, k = batch(recipe, 64)[0], torch.randint(0, harness.BUCKETS, (64,), generator=random)
    with torch.no_grad():
        for w in group.weights[1:]:
            w.uniform_(-0.25, 0.25, generator=random)
        together = designs.forward(DESIGNS[name], group.weights, views, k)[0]
        alone = [designs.forward(DESIGNS[name], group.weights, views[[i, i + 64]], k[[i]], True)[0] for i in range(64)]
    assert (together - torch.cat(alone)).std() < 0.1 * together.std()


def test_few_products_are_thrown_away():
    """The multiplications of a training step for two networks of the size of champion 6, counted on a device that has only
    shapes. 49.9 billion if positions met the output weights of all cases. The 37.1 could be 21.3 without the first weights of
    all six groups by pieces, but on a T4 that was slower, see notes.md."""
    from torch.utils.flop_counter import FlopCounterMode

    plan = {**DESIGNS["centre+deep"], "width": 512}
    recipe = designs.load_recipe(RECIPE, {"x": plan})
    group = recipe.Group([(s, {**recipe.SETTINGS, **designs.SETTINGS, "HIDDEN": 512, "DESIGN": "x"}) for s in (0, 1)], "meta")
    fields = [x.to("meta") for x in batch(recipe, 16384)]
    with FlopCounterMode(display=False) as counted:
        recipe.losses(group.weights, *group.about, *fields).sum().backward()
    assert 10e9 < counted.get_total_flops() / 2 < 38e9  # it counts additions, too


def test_optimiser_is_adamw():
    """As the recipe writes it, for each network with a rate and a decay of its own. And the moments and the number of steps
    are all that it remembers: a group that gets them in the middle of a training goes on in the same way."""
    names = "units 8", "units 16"
    recipe = designs.load_recipe(RECIPE, {n: DESIGNS[n] for n in names})
    common = {**recipe.SETTINGS, "HIDDEN": DESIGNS[BASE]["width"]}
    own = {"LR": 0.001, "LR_END": 0.0005, "WEIGHT_DECAY": 5}, {"LR": 0.004, "WEIGHT_DECAY": 0.5}
    group, later = (recipe.Group([(3, {**common, **x, "DESIGN": n}) for x, n in zip(own, names)], "cpu") for _ in range(2))
    wanted = [[w.detach().clone(), torch.zeros_like(w), torch.zeros_like(w)] for w in group.weights[4:]]
    random = torch.Generator().manual_seed(2)
    for i in range(6):
        if i == 3:
            later.steps = group.steps
            for theirs, mine in ((later.weights, group.weights), (later.mean, group.mean), (later.square, group.square)):
                [a.data.copy_(b) for a, b in zip(theirs, mine, strict=True)]
        gradients = [torch.randn(w.shape, generator=random) * 300 for w in group.weights]
        for g in (group, later)[: 1 + (i >= 3)]:
            for w, x in zip(g.weights, gradients, strict=True):
                w.grad = x.clone()
            g.step(i / 6, 512)
            assert all(w.grad is None for w in g.weights)
        rate = group.lr * (group.lr_end / group.lr) ** (i / 6)
        for (w, mean, square), x in zip(wanted, gradients[4:], strict=True):
            mean.lerp_(x / 512, 0.1), square.lerp_((x / 512) ** 2, 0.001)
            w.mul_(1 - rate * group.weight_decay)
            w.sub_(rate / (1 - 0.9 ** (i + 1)) * mean / ((square / (1 - 0.999 ** (i + 1))).sqrt() + 1e-8))
        wanted[group.names.index("after")][0].mul_(group.on)
    for i, found in enumerate((group.weights, group.mean, group.square)):
        assert all(torch.allclose(a, b[i], rtol=1e-5, atol=1e-7) for a, b in zip(found[4:], wanted, strict=True))
    for a, b in zip((*group.weights, *group.mean, *group.square), (*later.weights, *later.mean, *later.square), strict=True):
        assert torch.equal(a, b)


def test_tables_read_the_right_entry():
    _, group = group_of("patches")
    r = mixed(64, 4)
    tables = torch.arange(len(designs.PATCHES) * designs.CASES * harness.BUCKETS).float()
    weights = [torch.zeros_like(w) for w in group.weights[:4]]
    views = torch.from_numpy(np.concatenate(list(harness.features(r))))
    k = torch.from_numpy(np.minimum((harness.piece_counts(r) - 1) // 4, 5))
    random = torch.rand(len(tables), generator=torch.Generator().manual_seed(1))
    found = designs.forward(DESIGNS["patches"], [*weights, random[None, :, None]], views, k)[0]
    for x, bucket, value in zip(r, k.tolist(), found.tolist()):
        men = [int(x[side]) & ~int(x["kings"]) for side in ("white", "black")]
        expected = 0
        for p, patch in enumerate(designs.PATCHES):
            case = sum(3**i * (1 if men[0] >> s & 1 else 2 if men[1] >> s & 1 else 0) for i, s in enumerate(patch))
            expected += random[(p * designs.CASES + case) * harness.BUCKETS + bucket].item()
        assert value == pytest.approx(expected, abs=1e-4)


def test_king_outputs():
    _, group = group_of("kings")
    weights = [torch.zeros_like(w) for w in group.weights]
    weights[3] += torch.arange(24.0)
    r = np.zeros(4, harness.RECORD)
    r["white"], r["black"], r["kings"] = 1, 2, [0, 1, 2, 3]
    views = torch.from_numpy(np.concatenate(list(harness.features(r))))
    found = designs.forward(DESIGNS["kings"], weights, views, torch.tensor([0, 1, 2, 5]))[0]
    assert found.tolist() == [0, 7, 14, 23]


def test_centre_outputs():
    _, group = group_of("centre")
    weights = [torch.zeros_like(w) for w in group.weights]
    weights[5] += torch.arange(128.0)
    assert designs.CENTRE == [31, 25, 6, 0, 7, 1, 8]  # the picture in bitboard.rs
    r = np.zeros(4, harness.RECORD)
    r["white"], r["black"] = 1 << 31, [1, 1 << 31, 1 << 8 | 1 << 12, 0]  # ours do not count, nor a5
    r["kings"][1] = 1 << 31
    r["white"][1] = 2
    views = torch.from_numpy(np.concatenate(list(harness.features(r))))
    assert designs.forward(DESIGNS["centre"], weights, views, torch.zeros(4).long())[0].tolist() == [8, 1, 64, 0]


def test_export_and_values(tmp_path, monkeypatch):
    monkeypatch.setitem(designs.SETTINGS, "EMA", 0.2)  # the averages are not the last weights
    for names in ((BASE, "units 8", "units 32"), *((n,) for n in ADDED[2:])):
        recipe, group = group_of(*names)
        steps(recipe, group, 10)
        paths = [tmp_path / f"{n}.bin" for n in names]
        group.export(paths)
        assert [p.is_file() for p in paths] == [n == BASE for n in names]
        r = mixed(512, 5)
        views, k = batch(recipe, seed=5)[:2]
        with torch.no_grad():
            expected = 200 * recipe.value(group.average, 0, views, k).numpy()
        for i, path in enumerate(paths):
            exact, rounded = (designs.values(path.with_suffix(".design.npz"), r, rounded=x) for x in (False, True))
            assert np.abs(exact - expected[i]).max() <= 1.01, names
            # After ten steps the weights by case are smaller than one step of the engine's integers, which so lose them.
            assert np.abs(rounded - expected[i]).mean() < (25 if "centre" in names[i] else 10), names
    if SELFPLAY.is_file():
        r.tofile(tmp_path / "positions")
        engine = harness.evaluations(SELFPLAY, tmp_path / f"{BASE}.bin", tmp_path / "positions")
        assert np.abs(designs.values(tmp_path / f"{BASE}.design.npz", r) - engine).max() <= 1


def test_engine_file_refuses_large_stack_biases(tmp_path):
    recipe, group = group_of("deeper")
    steps(recipe, group, 2)
    group.export([tmp_path / "deeper.bin"])
    with np.load(tmp_path / "deeper.design.npz") as f:
        plan, arrays = str(f["plan"]), [f[f"arr_{i}"] for i in range(len(f.files) - 1)]
    names = ["columns", "bias", "output", "output bias", *designs.extras_names(json.loads(plan))]
    for bias, fits in ((32640, True), (-32640, True), (32641, False), (-32641, False)):
        arrays[names.index("stack bias")].flat[5] = bias / designs.Q_IN  # still within 16 bits
        np.savez(tmp_path / "edited.npz", *arrays, plan=plan)
        if fits:
            designs.engine_file(tmp_path / "edited.npz", tmp_path / "edited.bin")
        else:
            with pytest.raises(ValueError, match="limit"):
                designs.engine_file(tmp_path / "edited.npz", tmp_path / "edited.bin")


def test_engine_file_with_large_weights_by_centre(tmp_path, capsys):
    """Weights that need more than 8 bits: exact where the sum with the other weight fits, or else clipped."""
    recipe, group = group_of("centre+deep")
    steps(recipe, group, 10)
    group.export([tmp_path / "n.bin"])
    with np.load(tmp_path / "n.design.npz") as f:
        plan, arrays = str(f["plan"]), [f[f"arr_{i}"].copy() for i in range(len(f.files) - 1)]
    names = ["columns", "bias", "output", "output bias", *designs.extras_names(json.loads(plan))]
    before, more = (arrays[names.index(n)] for n in ("before", "before centre"))
    found = []
    for i, x in enumerate((0, 1.5)):  # the same sums, first from weights that fit
        before[::9], more[::9] = -x, 1 + x
        before[4::9], more[4::9] = x, -1 - x
        np.savez(tmp_path / "edited.npz", *arrays, plan=plan)
        designs.engine_file(tmp_path / "edited.npz", tmp_path / f"{i}.bin")
        if SELFPLAY.is_file():
            mixed(512, 5).tofile(tmp_path / "positions")
            found.append(harness.evaluations(SELFPLAY, tmp_path / f"{i}.bin", tmp_path / "positions"))
    assert "clipped" not in capsys.readouterr().out
    assert (tmp_path / "0.bin").read_bytes() != (tmp_path / "1.bin").read_bytes()
    assert not found or np.array_equal(*found)
    more[0, 0] = 5
    np.savez(tmp_path / "edited.npz", *arrays, plan=plan)
    designs.engine_file(tmp_path / "edited.npz", tmp_path / "edited.bin")
    assert f"edited.bin: {harness.BUCKETS} of" in capsys.readouterr().out


@needs_recipe  # it is long, and `run` takes no other
def test_whole_run(tmp_path, monkeypatch, capsys):
    """In miniature, on two processors instead of GPUs. With POSITIONS on real ones."""
    hub, real = tmp_path / "hub", os.environ.get("POSITIONS")
    r = np.fromfile(real, harness.RECORD) if real else mixed(20_000, 1)
    r = np.random.default_rng(1).permutation(r)[:20_000]
    for path in ("bench", "recipes", "data"):
        (hub / path).mkdir(parents=True)
    r[:4000].tofile(hub / "bench/holdout.bin")
    r[4000:12000].tofile(hub / "data/a.bin"), r[12000:].tofile(hub / "data/b.bin")
    (hub / "recipes/0004.py").write_bytes(Path(os.environ["RECIPE4"]).read_bytes())
    bench = {"train": {"3": ["data/a.bin", "data/b.bin"]}, "holdout": "bench/holdout.bin"}
    (hub / "bench/0002.json").write_text(json.dumps(bench))
    monkeypatch.setattr(designs, "STEPS", 40), monkeypatch.setattr(designs, "TRIAL", 20)
    monkeypatch.setitem(designs.SETTINGS, "BATCH", 512)
    # One kind that cannot work: it must not cost the others.
    monkeypatch.setitem(DESIGNS, "deeper", {**DESIGNS["deeper"], "units": 0})
    a = type("A", (), {"hub": f"dir:{hub}", "out": str(tmp_path / "out"), "devices": ["cpu"] * 4, "hours": 3})
    designs.run(a)
    found = json.loads((tmp_path / "out/results.json").read_text())["results"]
    text = capsys.readouterr().out
    assert {x["design"] for x in found} == set(DESIGNS) - {"deeper"}
    assert len(found) == 10 * 4 + 2  # four seeds of each, two of the ceiling
    assert "FAILED" in text and "LEFT OUT, failed or no time: deeper" in text
    assert "GO" in text or "STOP" in text
    assert "The ceiling is" in text and harness.evaluations.__name__ == "evaluations"


def test_choose():
    hours = {designs.kind(m): 1.0 for m in designs.jobs()}
    everything, total = designs.choose(designs.jobs(), hours, 2, 99)
    assert everything == designs.jobs() and total == len(everything) / 2
    few, total = designs.choose(designs.jobs(), hours, 2, 3.5)
    assert few == designs.jobs()[:6] and total == 3
    assert designs.choose(designs.jobs(), hours, 2, 0.5) == ([], 0.0)


def test_verdict():
    def results(**gain):
        found = {}
        for name, seed in (m for group in designs.jobs() for m in group):
            random = np.random.default_rng([list(DESIGNS).index(name), seed])
            below = {BASE: 0, WIDE: 0.085, CEILING: 0.3, **gain}.get(name, 0 if name in FREE else 0.01)
            x = 0.019 * (1 - below) * (1 + 0.002 * random.normal())
            found[name, seed] = dict.fromkeys(("loss", "game_loss", "visited_loss", "unrounded_loss"), x)
        return found

    assert designs.verdict(results())[1] == []
    assert designs.verdict(results(patches=0.15))[1] == ["patches"]
    assert designs.verdict(results(patches=0.087))[1] == []  # not clearly
    lines, good = designs.verdict(results(kings=0.03))
    assert good == ["kings"] and "ceiling is +30" in lines[-1]


def test_notebook(tmp_path):
    if not (designs.LAB / ".lab.json").is_file():
        pytest.skip("no hub")
    designs.notebook(type("A", (), {"out": str(tmp_path / "n.ipynb")}))
    code = "".join(json.loads((tmp_path / "n.ipynb").read_text())["cells"][1]["source"])
    compile(code, "notebook", "exec")
    assert "hf_" not in code.split("SOURCES")[0]


def test_first_weights_stay_within_8_bits(tmp_path, capsys):
    """The step keeps what the engine adds up within its 8 bits, and a file of older weights gets as near as it can."""
    recipe = designs.load_recipe(Path(designs.__file__).with_name("recipe.py"), {"centre+deep": {**designs.DESIGNS["centre+deep"], "width": 8}})
    group = recipe.Group([(1, {**recipe.SETTINGS, **designs.SETTINGS, "HIDDEN": 8, "DESIGN": "centre+deep"})], "cpu")
    at = {n: 4 + group.names.index(n) for n in ("before", "before centre")}
    sums = lambda: group.weights[at["before"]].unflatten(2, (6, 1, -1)) + group.weights[at["before centre"]].unflatten(2, (1, designs.HELD, -1))
    with torch.no_grad():
        # As after a long training: `before` has not much room left, and one case in a hundred has a large weight.
        group.weights[at["before"]].normal_(0, 0.6).clamp_(-1.9, 1.9)
        centre = group.weights[at["before centre"]].normal_(0, 0.1)
        centre[torch.rand_like(centre) < 0.01] = 3.0
        for average, w in zip(group.average, group.weights):
            average.copy_(w)
    wanted = np.rint(sums()[0].detach().numpy() * designs.Q_WEIGHT)
    group.export([tmp_path / "old.bin"])
    designs.engine_file(tmp_path / "old.design.npz", tmp_path / "old.bin")
    assert "WARNING" in capsys.readouterr().out
    _, read = designs.read_engine_file(tmp_path / "old.bin")
    before, centre = (np.asarray(read[i]) * designs.Q_WEIGHT for i in at.values())
    played = np.clip(before.reshape(16, 6, 1, -1) + centre.reshape(16, 1, designs.HELD, -1), -128, 127)
    assert (np.abs(played - np.clip(wanted, -128, 127)) > 1).mean() < 0.005  # 1 is the rounding of two weights
    for w in group.weights:
        w.grad = torch.zeros_like(w)
    group.step(0.0, 1)
    assert sums().abs().max() <= designs.WEIGHT_LIMIT + 1e-6
    for average, w in zip(group.average, group.weights):
        average.copy_(w.detach())
    group.export([tmp_path / "new.bin"])
    designs.engine_file(tmp_path / "new.design.npz", tmp_path / "new.bin")
    assert "WARNING" not in capsys.readouterr().out
