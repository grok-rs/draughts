"""The training on solved tables: what a batch is made of, the fence around the labels, and what happens when something ends.

A small program stands in for the crate `stream`: it draws boards at random, and their value is how many men one side is ahead."""

import base64
import io
import json
import os
import subprocess
import sys
import tarfile
import time
from pathlib import Path

import numpy as np
import pytest

import bigtrain
import designs
import harness
import test_bigtrain
from test_rescore import SELFPLAY

torch = pytest.importorskip("torch")
pytest.importorskip("zstandard")

sys.path.insert(0, str(Path(bigtrain.__file__).parent / "tables"))

import jobs
import train

collection = test_bigtrain.collection  # the fixture: three small files to learn from and one that is held back
CPU = torch.device("cpu")
OWN = "--passes", "3", "--window", "2", "--held", "50111", "--seeds", "0,1", "--width", "16", "--batch", "256", "--steps", "80"
SMALL = "--chunk", "1280", "--pool", "4", "--exam", "512", "--threads", "1"  # a chunk lasts 2 turns if a batch has 128 rows of the tables

STAND_IN = f'''#!{sys.executable}
"""In place of `stream`. DIE and HANG: after so many chunks. ONCE: a file that says that it has died already."""
import argparse, os, sys, time
import numpy as np

p = argparse.ArgumentParser()
p.add_argument("command")
p.add_argument("words", nargs="*")
for name in ("--tables", "--men", "--threads", "--seed", "--how", "--rows", "--skip"):
    p.add_argument(name)
a = p.parse_args()
bits = lambda some: (some * (1 << np.arange(32, dtype=np.uint64))).sum(1).astype(np.uint32)
count = lambda x: np.unpackbits(np.ascontiguousarray(x).view(np.uint8).reshape(-1, 4), axis=1).sum(1).astype(int)


def codes(white, black):
    ahead = count(white) - count(black)
    found = np.select([ahead < -1, ahead == -1, ahead == 0, ahead == 1], [1, 5, 2, 4], 3).astype(np.uint8)
    return np.where(count(white | black) > 9, 0, found).astype(np.uint8)


if a.command == "follow":
    sys.exit("1 value does not follow" if "BAD" in os.environ else 0)
if a.command == "mark":
    planes = np.frombuffer(sys.stdin.buffer.read(), np.uint8).reshape(16, -1)
    white, black = (planes[i : i + 4].T.copy().view(np.uint32)[:, 0] for i in (0, 4))
    sys.stdout.buffer.write(codes(white, black).tobytes())
    sys.exit()
rows, n, exam = 1280, int(a.skip), int(a.seed) == 10**15
while True:
    random = np.random.default_rng([int(a.seed), n])
    if not exam and n == int(os.environ.get("DIE", -1)) and not os.path.exists(os.environ.get("ONCE", "")):
        open(os.environ.get("ONCE", os.devnull), "w").close()
        sys.exit("a table is damaged")
    if not exam and n == int(os.environ.get("HANG", -1)):
        time.sleep(600)
    sides = random.integers(1, 5, (rows, 2)) + random.integers(0, 2, (rows, 1)) * [1, 0]
    place = random.random((rows, 32)).argsort(1)
    found = np.zeros(rows, [("white", "<u4"), ("black", "<u4"), ("kings", "<u4"), ("score", "<i2"), ("result", "i1"), ("visited", "u1")])
    found["white"] = bits(place < sides[:, :1])
    found["black"] = bits((place >= sides[:, :1]) & (place < sides.sum(1)[:, None]))
    found["kings"] = (found["white"] | found["black"]) & bits(random.random((rows, 32)) < 0.1)
    found["result"] = codes(found["white"], found["black"]).astype(np.int8) - 2
    found["visited"] = 2
    sys.stdout.buffer.write(found.view(np.uint8).reshape(-1, 16).T.tobytes())
    n += 1
'''


@pytest.fixture
def stream(tmp_path, monkeypatch):
    monkeypatch.setattr(torch, "compile", lambda f: f)
    path = tmp_path / "stream"
    path.write_text(STAND_IN)
    path.chmod(0o755)
    return "--stream", str(path), "--tables", str(tmp_path)


@pytest.fixture
def one_thread():
    """With more of them no two trainings round alike."""
    threads = torch.get_num_threads()
    torch.set_num_threads(1)
    yield
    torch.set_num_threads(threads)


def trained(folder, out, *given):
    train.train(train.arguments(["run", *OWN, "--input", str(folder / "input"), "--out", str(folder / out), *given]))
    return folder / out


def files_of(folder):
    """What the networks of a folder are, bit for bit."""
    found = {p.name: p.read_bytes() for p in folder.glob("*.bin")}
    for p in folder.glob("*.npz"):
        with np.load(p) as f:
            found |= {f"{p.name} {n}": f[n].tobytes() for n in f.files}
    return found


def count(boards):
    return harness.bits(boards.numpy().astype(np.int32).view(np.uint32))


def test_without_the_switches_it_is_the_training_of_bigtrain(collection, stream, one_thread, monkeypatch):
    """Every batch, and so the networks."""
    folder, _ = collection
    seen = {}
    fields_of = bigtrain.fields_of

    def watched(*given):
        fields = fields_of(*given)
        seen.setdefault(where, []).append(fields)
        return fields

    monkeypatch.setattr(bigtrain, "fields_of", watched)
    where = "theirs"
    bigtrain.train(bigtrain.arguments(["run", *OWN, "--input", str(folder / "input"), "--out", str(folder / "theirs")]))
    where = "ours"
    trained(folder, "ours", *stream)
    # 80 steps, one to warm up, one for each of five reports, and the positions held back.
    assert len(seen["ours"]) == len(seen["theirs"]) == 87
    assert all(torch.equal(x, y) for a, b in zip(seen["ours"], seen["theirs"], strict=True) for x, y in zip(a, b, strict=True))
    ours, theirs = files_of(folder / "ours"), files_of(folder / "theirs")
    assert ours == theirs and any(name.endswith("p5-k0-s1.bin") for name in ours)


def test_the_fence_holds_for_every_code():
    asked = torch.linspace(0, 1, 101)
    low, high = {}, {}
    for code, name in enumerate(train.CODES):
        got = train.fenced(torch, asked, torch.full((101,), code, dtype=torch.int8))
        low[name], high[name] = round(got.min().item(), 6), round(got.max().item(), 6)
        assert (got.diff() >= 0).all()  # the order of the teacher stays, or is lost, but never turns
        assert (got[1:] > got[:-1]).float().mean() > (0.08 if name in ("lost", "won") else 0.19)
    assert low == {"nothing": 0, "lost": 0, "drawn": 0.45, "won": 0.9, "draw or win": 0.45, "loss or draw": 0}
    assert high == {"nothing": 1, "lost": 0.1, "drawn": 0.55, "won": 1, "draw or win": 1, "loss or draw": 0.55}
    bare = train.labels(torch, None, None, torch.arange(1, 6, dtype=torch.int8)).tolist()
    assert bare == [0, 0.5, 1, 0.75, 0.25]


@pytest.mark.parametrize("how", ["none", "teacher"])
def test_solved_rows_are_met_once_and_have_the_labels_of_the_fence(stream, how):
    """The pool against what the program wrote, and the order of a teacher inside the fence."""
    a = train.arguments(["run", "--steps", "20", "--passes", "1", "--seeds", "0", "--share-tables", "0.5", *stream, *SMALL])
    asked = []

    def teacher(white, black, kings):
        asked.append(len(white))
        return torch.sigmoid((white.double() / 2**29).float())

    never = bigtrain.boards(*train.unpacked(torch, train.sample(a), CPU)[:3]).unique()
    pool = train.Tables(a, 128, CPU, teacher if how == "teacher" else None, 5, never)
    try:
        assert pool.each == 32 and pool.turns == 2
        rows = []
        for _ in range(9):
            pool.keep_up()
            rows += [torch.stack([x.double() for x in pool.batch(step)]) for step in range(20)]
        white, black, kings, target = torch.cat(rows, 1)
        assert all(r.shape == (4, 128) for r in rows)
        boards = torch.stack([white, black, kings], 1)
        numbers = bigtrain.boards(*(x.int() for x in (white, black, kings)))
        # Few boards of 2 to 9 pieces come twice by themselves.
        assert len(numbers) == 9 * 20 * 128 and len(boards.unique(dim=0)) > 0.97 * len(boards) and not torch.isin(numbers, never).any()
        ahead = torch.from_numpy(count(white) - count(black))
        code = torch.where(ahead < -1, 1, torch.where(ahead == -1, 5, torch.where(ahead == 0, 2, torch.where(ahead == 1, 4, 3))))
        assert set(code.tolist()) == {1, 2, 3, 4, 5}
        for number in range(1, 6):
            some = target[code == number]
            if how == "none":
                assert (some == train.BARE[number]).all()
            else:
                assert some.min() > train.LOW[number] - 1e-6 and some.max() < train.HIGH[number] + 1e-6 and len(some.unique()) > 5
        told = pool.told()
        assert told["reuse"] == 1 and told["rows"] == len(numbers) and pool.taken == pool.fresh
        assert how == "none" or set(asked) == {1280}
    finally:
        pool.close()


def test_rows_are_used_again_only_when_the_program_is_late(stream, monkeypatch):
    a = train.arguments(["run", "--steps", "20", "--passes", "1", "--seeds", "0", "--share-tables", "0.5", "--reuse", "3", "--patience", "2", *stream, *SMALL])
    monkeypatch.setenv("HANG", "4")  # the pool can be filled, and then nothing comes
    pool = train.Tables(a, 128, CPU, None, 5)
    with pytest.raises(RuntimeError, match="no solved rows for 2.0 seconds"):
        for _ in range(100):
            pool.keep_up()
    pool.close()
    # The first time lasts 1, 1, 1 and 2 turns, so the first place is empty after 5 of them.
    assert pool.used == [3, 3, 3, 3] and pool.told()["reuse"] == 4


def test_a_batch_has_the_rows_that_the_plan_says(collection, stream, one_thread, monkeypatch):
    """A quarter from the tables, our own rows with ten pieces or more, games in the first half, and the weight 1 for every row."""
    folder, _ = collection
    batches = []
    mixed = train.mixed
    monkeypatch.setattr(train, "mixed", lambda *given: batches.append((given[2], mixed(*given))) or batches[-1][1])
    given = *stream, *SMALL, "--share-tables", "0.25", "--min-pieces", "10", "--arm", "mix"
    trained(folder, "out", *given)
    solved = lambda: torch.cat([bigtrain.boards(*x[0][:3]) for x in batches[1:]])
    first = batches[1][0]  # the truth set has some boards that came just now, so they have to stay out the next time
    truth = np.zeros(64, harness.RECORD)
    for name, x in zip(bigtrain.FIELDS, first, strict=False):
        truth[name] = x.numpy().view(np.uint32)
    np.savez(folder / "input" / "truth.npz", rows=truth)
    numbers = bigtrain.boards(*first[:3])
    assert torch.isin(solved(), numbers).sum() >= 64
    batches.clear()
    trained(folder, "out", *given, "--never", "truth.npz")
    assert len(batches) == 81 and not torch.isin(solved(), numbers).any()
    for solved, batch in batches:
        white, black, _, chance, points, visited, ones = batch
        pieces = count(white | black)
        few = pieces < 10
        assert few.sum() == len(solved[0]) == 64 and few[96:128].all() and few[224:].all() and pieces.max() <= 24
        assert visited.tolist() == [False] * 128 + [True] * 128 and (ones == 1).all()
        assert torch.equal(chance[few], points[few]) and torch.equal(chance[few], solved[3])
    # The recipe makes of `visited` that every row counts the same: the loss is the plain sum of the errors.
    recipe = designs.load_recipe(Path(bigtrain.__file__).with_name("recipe.py"), {"x": {**designs.DESIGNS["centre+deep"], "width": 16}})
    group = recipe.Group([(0, {**recipe.SETTINGS, **designs.SETTINGS, "HIDDEN": 16, "DESIGN": "x"})], CPU)
    views, k, chance, points, *_ = recipe.inputs(batch)
    output = torch.sigmoid(harness.SLOPE * recipe.value(group.weights, None, views, k)[0])
    error = (output - (0.4 * points + 0.6 * chance)).abs() ** 2.5
    assert recipe.losses(group.weights, *group.about, *recipe.inputs(batch)).item() == pytest.approx(error.sum().item(), rel=1e-5)
    # A network that saw the tables knows them better than one that did not.
    history = json.loads((folder / "out" / "history-mix-s0-1.json").read_text())
    assert history["arm"] == "mix" and history["history"][-2]["tables"]["rows"] > 0 and len(history["history"][-1]["solved"]["right"]) == 2
    assert set(history["history"][0]["pieces"]["1"]) == {"7-9", "10-14", "15-24"}


def test_marks_put_the_fence_around_our_own_rows(collection, stream):
    folder, records = collection
    files, _ = bigtrain.shards(folder / "input", [50111])
    a = train.arguments(["run", "--steps", "20", "--passes", "1", "--seeds", "0", "--marks", *stream, *SMALL])
    parts = bigtrain.pieces(files)
    plain = train.Own(parts, CPU, 5, 0)
    marked = train.Own(parts, CPU, 5, 0, mark=train.marker(a))
    places = plain.draw(3000, torch.Generator().manual_seed(3))
    before, after = plain.batch(places), marked.batch(places)
    assert all(torch.equal(x, y) for i, (x, y) in enumerate(zip(before, after, strict=True)) if i not in (3, 4))
    ahead = torch.from_numpy(count(before[0]) - count(before[1]))
    few = torch.from_numpy(count(before[0] | before[1]) <= 9)
    code = torch.where(ahead < -1, 1, torch.where(ahead == -1, 5, torch.where(ahead == 0, 2, torch.where(ahead == 1, 4, 3)))) * few
    target = lambda fields: 0.4 * fields[4] + 0.6 * fields[3]
    assert torch.equal(before[3][code == 0], after[3][code == 0]) and torch.equal(before[4][code == 0], after[4][code == 0])
    for number in range(1, 6):
        some, old = target(after)[code == number], target(before)[code == number]
        assert len(some) > 50 and some.min() > train.LOW[number] - 1e-6 and some.max() < train.HIGH[number] + 1e-6
        if number != 2:
            inside = (old > train.LOW[number]) & (old < train.HIGH[number])
            assert torch.allclose(some[inside], old[inside], atol=1e-6) and not inside.all()
    with pytest.raises(RuntimeError, match="stream mark: status"):
        a.stream = "/bin/false"
        train.Own(parts, CPU, 5, 0, mark=train.marker(a))


def test_own_rows_with_few_pieces_stay_out(collection):
    folder, records = collection
    files, _ = bigtrain.shards(folder / "input", [50111])
    parts = bigtrain.pieces(files)
    data = train.Own(parts, CPU, 5, 0, least=10)
    rows = [data.columns[n].flatten() for n in ("white", "black")]
    kept = sum(int(x) for x in data.games + data.searches)
    everything = np.concatenate([records[f.name] for f in files])
    assert kept == (harness.piece_counts(everything) >= 10).sum() < 0.9 * len(everything)
    pieces = count(rows[0] | rows[1])
    assert (pieces > 0).sum() == kept and pieces[pieces > 0].min() == 10
    with pytest.raises(ValueError, match="without rows"):
        train.Own(parts, CPU, 5, 0, least=25)


def test_boards_of_the_truth_set_are_not_in_our_own_rows(collection):
    """They are in the files of other jobs, too. All other rows stay, those of games first."""
    folder, records = collection
    files, _ = bigtrain.shards(folder / "input", [50111])
    parts = bigtrain.pieces(files)
    everything = np.concatenate([records[f.name] for f in files])
    np.savez(folder / "truth.npz", rows=everything[::7])
    never = train.never_of(torch, folder / "truth.npz", CPU)
    data = train.Own(parts, CPU, 5, 0, never=never)
    rows = np.concatenate([test_bigtrain.on_card(data, slot) for slot in range(5)])
    number = lambda x: bigtrain.boards(*(torch.from_numpy(x[n].astype(np.int32)) for n in bigtrain.FIELDS))
    wanted = everything[~torch.isin(number(everything), never).numpy()]
    assert 0 < data.left_out == len(everything) - len(wanted) and np.array_equal(np.sort(rows), np.sort(wanted))
    places = data.draw(2000, torch.Generator().manual_seed(1))
    assert not torch.isin(bigtrain.boards(*data.batch(places)[:3]), never).any()


def test_a_stop_changes_nothing(collection, stream, one_thread):
    """Neither do two of them, for rows of our own and solved ones, with marks and a teacher. Another arm is not taken for this one."""
    folder, _ = collection
    teacher = trained(folder, "teacher", *stream, *SMALL, "--steps", "20", "--arm", "t") / "t-p5-k0-s0.bin"
    mix = *stream, *SMALL, "--share-tables", "0.5", "--marks", "--min-pieces", "7", "--teacher", str(teacher), "--arm", "mix"
    whole = trained(folder, "whole", *mix)
    trained(folder, "parts", *mix, "--stop", "20")
    assert designs.read_engine_file(folder / "parts" / "mix-unfinished-s1.bin")[0]["width"] == 16  # for the case that nobody goes on
    with pytest.raises(SystemExit, match="had other solved"):
        trained(folder, "parts", *mix, "--resume", "--share-tables", "0.25")
    with pytest.raises(SystemExit, match="no state-only-s0-1.pt"):
        trained(folder, "parts", *mix, "--resume", "--arm", "only")
    # On Kaggle the next session finds the state among its inputs.
    (folder / "parts" / "state-mix-s0-1.pt").rename(folder / "input" / "state-mix-s0-1.pt")
    trained(folder, "parts", *mix, "--resume", "--stop", "60")
    parts = trained(folder, "parts", *mix, "--resume")
    assert files_of(whole) == files_of(parts) and any(n.startswith("mix-p5-k0-s1.design.npz") for n in files_of(whole))
    assert not list(parts.glob("state*"))
    a, b = (json.loads((x / "history-mix-s0-1.json").read_text())["history"] for x in (whole, parts))
    assert [x["held"] for x in a[:-1]] == [x["held"] for x in b[:-1]] and a[-2]["tables"]["rows"] == b[-2]["tables"]["rows"] == 80 * 128


@pytest.mark.parametrize("how, told", [("DIE", "ended with status 1. a table is damaged"), ("HANG", "no solved rows for 3.0 seconds")])
def test_a_stream_that_ends_ends_the_training(collection, stream, one_thread, monkeypatch, how, told, capsys):
    """Loudly and soon. What was learned is kept, and the next session ends as if nothing had happened."""
    folder, _ = collection
    only = *stream, *SMALL, "--only-tables", "--arm", "only", "--patience", "3", "--batch", "128"
    trained(folder, "whole", *only)
    monkeypatch.setenv(how, "10")
    begin = time.monotonic()
    with pytest.raises(RuntimeError, match=told):
        trained(folder, "out", *only)
    assert time.monotonic() - begin < 60 and "NO MORE ROWS after step" in capsys.readouterr().out
    state = torch.load(folder / "out" / "state-only-s0-1.pt", weights_only=True)
    assert state["steps"] % 20 == 0 and 0 < state["steps"] < 80
    monkeypatch.delenv(how)
    trained(folder, "out", *only, "--resume")
    assert files_of(folder / "out") == files_of(folder / "whole") and (folder / "out" / "only-p0-k0-s0.bin").exists()
    if how == "DIE":  # a single time is no reason to stop
        monkeypatch.setenv("DIE", "10")
        monkeypatch.setenv("ONCE", str(folder / "once"))
        assert files_of(trained(folder, "hurt", *only)) == files_of(folder / "whole") and "started once more, from chunk 10 on" in capsys.readouterr().out


def test_a_training_without_a_loss_ends(collection, stream, one_thread):
    folder, _ = collection
    with pytest.raises(SystemExit, match="nothing left to train"):
        trained(folder, "out", *stream, *SMALL, "--only-tables", "--batch", "128", "--lr", "nan")


def cards(monkeypatch, *given):
    monkeypatch.setattr(torch.cuda, "device_count", lambda: 2)  # the processes see for themselves that there are none
    monkeypatch.setattr(sys, "argv", ["train.py", "run", *given])
    train.run(train.arguments(["run", *given]), [*given])


def test_two_arms_with_equal_seeds_write_files_of_their_own(collection, stream, monkeypatch, capfd):
    """Whatever happens to one of them, the other one is brought to its end."""
    folder, _ = collection
    given = [*OWN, *stream, *SMALL, "--input", str(folder / "input"), "--out", str(folder / "out"), "--steps", "40"]
    cards(monkeypatch, *given, "--arms", "only: --only-tables; mix: --share-tables 0.5 --min-pieces 10")
    # Whole files are pieces there, as they are far below 4 million.
    names = [f"{arm}-k0-s{seed}" for arm in ("mix-p3", "only-p0") for seed in (0, 1)]
    found = files_of(folder / "out")
    assert sorted(p.stem for p in (folder / "out").glob("*.bin")) == names and len({found[f"{n}.bin"] for n in names}) == 4
    assert sorted(p.name for p in (folder / "out").glob("history*")) == ["history-mix-s0-1.json", "history-only-s0-1.json"]
    for name in names:
        (folder / "out" / f"{name}.bin").unlink()
    with pytest.raises(SystemExit, match=r"failed: bad \(status 1\)"):
        cards(monkeypatch, *given, "--arms", "bad: --share-tables 0.5 --start nothing.bin; good: --share-tables 0.5")
    assert (folder / "out" / "good-p3-k0-s0.bin").exists()
    with pytest.raises(SystemExit, match="an arm is NAME"):
        cards(monkeypatch, *given, "--arms", "a: --only-tables; a: --share-tables 0.5")
    with pytest.raises(SystemExit):  # what is wrong with one arm is said before any begins
        cards(monkeypatch, *given, "--arms", "a: --only-tables; b: --share-table-typo 1")
    capfd.readouterr()


def test_it_begins_with_a_network_and_a_network_teaches(collection, stream, one_thread, capsys):
    folder, _ = collection
    first = trained(folder, "first", *stream, *SMALL, "--only-tables", "--arm", "a", "--batch", "128")
    teacher = "--teacher", str(first / "a-p0-k0-s0.design.npz")
    second = trained(folder, "second", *stream, *SMALL, "--only-tables", "--arm", "b", "--batch", "128", *teacher, "--steps", "20",
                     "--start", f"{first}/a-p0-k0-s1.design.npz,{first}/a-p0-k0-s0.bin", "--lr", "1e-9", "--lr-end", "1e-9")
    for one, two in ((1, 0), (0, 1)):
        before, after = (designs.read_exact(x)[1] for x in (first / f"a-p0-k0-s{one}.design.npz", second / f"b-p0-k0-s{two}.design.npz"))
        assert all(np.allclose(x, y, atol=8e-3) for x, y in zip(before, after, strict=True))  # the file of the engine has steps of 1/64
    history = json.loads((second / "history-b-s0-1.json").read_text())
    assert history["teacher"] == train.digest(first / "a-p0-k0-s0.design.npz") and len(history["begin"]) == 2
    assert "teacher a-p0-k0-s0.design.npz" in capsys.readouterr().out


def test_a_folder_for_kaggle_is_private_and_whole(tmp_path, monkeypatch, capsys):
    """Two T4, every input by name, all sources in one file, and nothing in it that is not for others."""
    for given in (["smoke"], ["long", "--after", "shashki-tables-long", "--slug", "next", "--", "--steps", "40", "--arms", "mix: --share-tables 0.25"]):
        monkeypatch.setattr(sys, "argv", ["jobs.py", given[0], "--out", str(tmp_path / given[0]), *given[1:]])
        jobs.main()
    about = [json.loads((tmp_path / name / "kernel-metadata.json").read_text()) for name in ("smoke", "long")]
    assert all(x["is_private"] is True and x["machine_shape"] == "NvidiaTeslaT4" and x["enable_internet"] for x in about)
    assert about[0]["id"] == "dromix/shashki-tables-smoke" and jobs.TABLES in about[0]["kernel_sources"] and len(about[0]["dataset_sources"]) == 8
    assert about[1]["id"] == "dromix/next" and about[1]["kernel_sources"][-1] == "dromix/shashki-tables-long"
    text = (tmp_path / "long" / "run.py").read_text()
    names = {}
    exec(text.split("\nimport base64")[0], names)
    assert names["ARGUMENTS"][-4:] == ["--steps", "40", "--arms", "mix: --share-tables 0.25"] and "--resume" in names["ARGUMENTS"]
    # A session draws the truth set from all held jobs and learns from none of them, and it knows every input that it has to find.
    assert names["ARGUMENTS"][names["ARGUMENTS"].index("--draw") + 1] == names["ARGUMENTS"][names["ARGUMENTS"].index("--held") + 1] == jobs.HELD
    assert "--never" not in names["ARGUMENTS"] and {"dromix/shashki-big-00034", "dromix/shashki-big-00063"} <= set(about[1]["kernel_sources"])
    needed = names["ARGUMENTS"][names["ARGUMENTS"].index("--need") + 1].split(",")
    assert needed == [x.removeprefix("dromix/") for x in about[1]["dataset_sources"] + about[1]["kernel_sources"]]
    with tarfile.open(fileobj=io.BytesIO(base64.b64decode(names["SOURCES"]))) as tar:
        packed = {m.name: m for m in tar.getmembers()}
        for name in ("shashki/Cargo.lock", "shashki/src/main.rs", "lab/bigtrain.py", "lab/recipe.py", "lab/tables/train.py", "lab/tables/jobs.py"):
            assert tar.extractfile(packed[name]).read() == (jobs.ROOT / name).read_bytes()
        assert not any(m.uname or m.uid for m in packed.values()) and not any("/target/" in n or n.endswith(".bin") for n in packed)
    assert len(text) < 1e6 and str(Path.home()) not in text
    for wrong in (["--share-tabel", "1"], ["--arms", "a: --share-tables 2"], ["--arms", "a b: --only-tables"]):
        with pytest.raises(SystemExit):
            jobs.pack(tmp_path / "wrong.py", ["--steps", "40", "--seeds", "0", "--passes", "1", *wrong])
    # Exact values for our own rows, also from tables with men only, and boards that another job has drawn.
    monkeypatch.setattr(sys, "argv", ["jobs.py", "marks", "--out", str(tmp_path / "marks"), "--men", "shashki-men-10", "--truth", "some-job", "--rows", "public"])
    jobs.main()
    exec((tmp_path / "marks" / "run.py").read_text().split("\nimport base64")[0], names)
    words, kernels = names["ARGUMENTS"], json.loads((tmp_path / "marks" / "kernel-metadata.json").read_text())["kernel_sources"]
    assert kernels == [jobs.TABLES, *(f"dromix/{x}" for x in ("shashki-big-00034", "shashki-big-00063", "some-job", "shashki-men-10"))]
    assert words[words.index("--men") + 1] == "{input}" and words[words.index("--never") + 1] == "truth.npz" and "--draw" not in words
    assert train.arms_of(words[words.index("--arms") + 1]) == [("marks", ["--marks"]), ("today", [])]
    capsys.readouterr()


@pytest.fixture
def kaggle(collection, stream, tmp_path, monkeypatch):
    """What a session finds: archives of tables, and a `cargo` that builds the stand-in and an engine that knows one move."""
    folder, _ = collection
    (tmp_path / "1m0k.1m0k.eq2").write_text("a table")
    for name in ("2-7", "8", "9"):
        with tarfile.open(folder / "input" / f"tables-{name}.tar", "w") as tar:
            tar.add(tmp_path / "1m0k.1m0k.eq2", f"tables/c{name}/1m0k.1m0k.eq2")
    (tmp_path / "bin").mkdir()
    (tmp_path / "bin" / "engine").write_text("""#!/bin/sh
read option; read position; read go
case "$option" in *good*) echo "info string error: not a network";; esac
echo "info depth 1"; echo "bestmove c3-d4"
""")
    (tmp_path / "bin" / "cargo").write_text(f"""#!/bin/sh
mkdir -p "$CARGO_TARGET_DIR/release"
cp {stream[1]} "$CARGO_TARGET_DIR/release/stream"; cp {tmp_path}/bin/engine "$CARGO_TARGET_DIR/release/shashki"
""")
    for path in (tmp_path / "bin").iterdir():
        path.chmod(0o755)
    environment = lambda work: {**os.environ, "CARGO_TARGET_DIR": str(work / "target"), "PATH": f"{tmp_path}/bin:{os.environ['PATH']}"}
    monkeypatch.setattr(jobs, "rust", environment)

    def session(*arms, out="out", need="some-dataset", more=()):
        given = ["session", "--work", str(tmp_path / "work"), "--input", str(folder / "input"), "--out", str(tmp_path / out), "--hours", "1", "--need", need, *more, "--"]
        given += [*OWN, *SMALL, "--steps", "20", "--how", "walk:{input}", "--arms", "; ".join(arms)]
        monkeypatch.setattr(sys, "argv", ["jobs.py", *given])
        jobs.main()
        return tmp_path / out

    return session


def test_a_session_keeps_what_one_arm_made_and_names_what_failed(kaggle, tmp_path, monkeypatch, capfd):
    out = kaggle("only: --only-tables", "mix: --share-tables 0.5 --min-pieces 10")
    told = capfd.readouterr().out
    assert (tmp_path / "work" / "tables" / "tables" / "c9" / "1m0k.1m0k.eq2").exists() and "FAILED" not in told and not (out / "FAILED.txt").exists()
    assert told.count("the engine plays c3-d4") == 4 and told.count("SUMMARY") == 2 and f"walk:{tmp_path}" in told
    out = kaggle("good: --share-tables 0.5", "bad: --share-tables 0.5 --start nothing.bin", out="half")
    told = capfd.readouterr().out
    assert "FAILED: the training ended with status 1" in told and "FAILED: good-p3-k0-s0.bin: info string error: not a network" in told
    assert len((out / "FAILED.txt").read_text().splitlines()) == 3 and len(list(out.glob("*.bin"))) == 2
    with pytest.raises(SystemExit, match="nothing to keep"):
        kaggle("bad: --share-tables 0.5 --start nothing.bin", out="none")
    monkeypatch.setenv("BAD", "1")
    with pytest.raises(subprocess.CalledProcessError):  # tables that contradict themselves teach nobody
        kaggle("only: --only-tables", out="never")
    with pytest.raises(SystemExit, match="from shashki-big-00034: not attached"):
        kaggle("only: --only-tables", out="never", need="some-dataset,shashki-big-00034")
    (tmp_path / "input" / "tables-9.tar").unlink()
    with pytest.raises(SystemExit, match="2 archives of tables"):
        kaggle("only: --only-tables", out="never")
    assert not list((tmp_path / "never").iterdir())


def test_a_session_draws_the_boards_that_nobody_may_learn_from(kaggle, collection, tmp_path, capfd):
    """Those of the truth set, which are all from the held jobs. They are kept, to be compared with the truth set."""
    _, records = collection
    out = kaggle("mix: --share-tables 0.5", more=("--draw", "50111"))
    boards = np.fromfile(out / "never.rec", harness.RECORD)
    number = lambda x: bigtrain.boards(*(torch.from_numpy(x[n].astype(np.int32)) for n in bigtrain.FIELDS))
    assert len(boards) > 1000 and torch.isin(number(boards), number(records["big-50111-00.zst"])).all()
    told = capfd.readouterr().out
    assert f"{len(boards)} boards of never.rec are kept out" in told and "FAILED" not in told and (out / "mix-p3-k0-s0.bin").exists()
    with pytest.raises(SystemExit, match="could not be drawn"):
        kaggle("mix: --share-tables 0.5", out="none", more=("--draw", "99"))


@pytest.mark.skipif(not SELFPLAY.is_file(), reason="selfplay is not built")
def test_the_engine_plays_what_was_trained(collection, stream, tmp_path):
    """The file loads, and the engine's values are those that the lab computes from the file, to the last point."""
    folder, records = collection
    out = trained(folder, "out", *stream, *SMALL, "--share-tables", "0.5", "--arm", "mix", "--width", "64")
    some = records["big-50111-00.zst"][::8]
    some.tofile(tmp_path / "some.rec")
    net = out / "mix-p5-k0-s0.bin"
    plan, weights = designs.read_engine_file(net)
    np.savez(tmp_path / "again.npz", *weights, plan=json.dumps(plan))
    ours = designs.values(tmp_path / "again.npz", some)
    theirs = harness.evaluations(SELFPLAY, net, tmp_path / "some.rec")
    assert len(np.unique(theirs)) > 20 and np.abs(ours - theirs).max() <= 1
