"""The training on the big collection: which rows it takes, and that a stop in the middle changes nothing."""

import json
import subprocess
import sys

import numpy as np
import pytest

import harness

torch = pytest.importorskip("torch")
zstandard = pytest.importorskip("zstandard")

import bigtrain

RUN = "run", "--steps", "80", "--passes", "3", "--window", "2", "--width", "16", "--batch", "256", "--seeds", "0,1", "--held", "50111"


def file_of(path, rows, seed):
    """Boards with 2 to 24 pieces, sorted as in the collection. The size stands in the header, as store.py writes it."""
    random = np.random.default_rng(seed)
    found = np.zeros(rows, harness.RECORD)
    place = random.random((rows, 32)).argsort(1)
    sides = random.integers(1, 13, (rows, 2))
    bits = lambda some: (some * (1 << np.arange(32, dtype=np.uint64))).sum(1).astype(np.uint32)
    found["white"] = bits(place < sides[:, :1])
    found["black"] = bits((place >= sides[:, :1]) & (place < sides.sum(1)[:, None]))
    found["kings"] = (found["white"] | found["black"]) & bits(random.random((rows, 32)) < 0.1)
    found["score"] = random.normal(0, 90, rows)
    found["visited"] = random.random(rows) < 0.6
    found["result"] = np.where(found["visited"], 0, np.sign(found["score"]))
    found.sort(order=["white", "black", "kings"])
    planes = found.view(np.uint8).reshape(-1, 16).T.tobytes()
    path.write_bytes(zstandard.ZstdCompressor(level=1).compress(planes))
    return found


@pytest.fixture
def collection(tmp_path, monkeypatch):
    """Three files of five pieces to learn from, one of them of another recipe, and one that is held back."""
    monkeypatch.setattr(bigtrain, "PIECE", 1000)
    monkeypatch.setattr(bigtrain, "ROOM", 1100)
    monkeypatch.setattr(torch, "compile", lambda f: f)
    folder = tmp_path / "input" / "some-dataset"
    folder.mkdir(parents=True)
    sizes = {"big-50001-00.zst": 2050, "big-00007-01-r2.zst": 1990, "big-00008-00.zst": 1020, "big-50111-00.zst": 16000}
    return tmp_path, {name: file_of(folder / name, rows, i) for i, (name, rows) in enumerate(sizes.items())}


def on_card(data, slot):
    """What a piece on the card holds, as records again."""
    games, rows = int(data.games[slot]), int(data.games[slot] + data.searches[slot])
    found = np.zeros(rows, harness.RECORD)
    for name in bigtrain.FIELDS:
        found[name] = data.columns[name][slot, :rows].numpy().view(np.uint32)
    found["score"], found["result"], found["visited"][games:] = data.score[slot, :rows], data.result[slot, :rows], 1
    return found


def test_pieces_come_in_order_and_whole(collection):
    folder, records = collection
    files, held = bigtrain.shards(folder / "input", [50111])
    parts = bigtrain.pieces(files)
    assert [p.name for p in held] == ["big-50111-00.zst"] and len(files) == 3 and len(parts) == 5
    assert all(bigtrain.rows_of(f) == len(records[f.name]) for f in files)
    data = bigtrain.Stream(parts, torch.device("cpu"), window=2, loads=6)

    def same(slot, n):
        path, stride, offset = parts[n % 5]
        return np.array_equal(np.sort(on_card(data, slot)), np.sort(records[path.name][offset::stride]))

    assert same(0, 0) and same(1, 1)
    data.keep_up(0.5)
    assert data.loaded == 5 and same(0, 4) and same(1, 3)
    later = bigtrain.Stream(parts, torch.device("cpu"), window=2, loads=6, loaded=5)
    for x in (data, later):
        x.keep_up(1)
    assert data.loaded == later.loaded == 8 and same(0, 6) and same(1, 7)
    assert all(np.array_equal(on_card(data, i), on_card(later, i)) for i in (0, 1))


def test_boards_held_back_that_were_learned_do_not_count_as_unknown(collection):
    """The jobs are named by number, and a board that is on the card once stays known, also after a stop."""
    folder, records = collection
    shared = np.concatenate([records["big-50111-00.zst"][:9000], records["big-00008-00.zst"], records["big-50001-00.zst"][::2]])
    planes = shared.view(np.uint8).reshape(-1, 16).T.tobytes()
    (folder / "input" / "big-00009-00-r3.zst").write_bytes(zstandard.ZstdCompressor(level=1).compress(planes))
    with pytest.raises(SystemExit, match="no file of the jobs 63"):
        bigtrain.shards(folder / "input", [9, 63])
    files, held = bigtrain.shards(folder / "input", [9, 50111])
    assert [p.name for p in held] == ["big-00009-00-r3.zst", "big-50111-00.zst"] and len(files) == 3
    parts, cpu = bigtrain.pieces(files), torch.device("cpu")
    unseen = bigtrain.held_back(held[:1], 10**6, cpu)
    data = bigtrain.Stream(parts, cpu, window=2, loads=3, unseen=unseen)
    numbers = lambda rows: {tuple(x) for x in np.stack([rows[n] for n in bigtrain.FIELDS], 1).tolist()}
    asked = np.stack([x.numpy().view(np.uint32) for x in unseen[:3]], 1).tolist()
    for progress in (0, 1):
        data.keep_up(progress)
        shown = set().union(*(numbers(records[p.name][o::s]) for p, s, o in parts[: data.loaded]))
        assert data.met().tolist() == [tuple(x) in shown for x in asked]
    assert data.loaded == 5 and 0.02 < data.met().float().mean() < 0.9


def test_a_batch_is_half_from_games(collection):
    files, _ = bigtrain.shards(collection[0] / "input", [50111])
    data = bigtrain.Stream(bigtrain.pieces(files), torch.device("cpu"), window=2, loads=0)
    places = data.draw(5000, torch.Generator().manual_seed(1))
    slot, row = places // bigtrain.ROOM, places % bigtrain.ROOM
    assert (row < (data.games + data.searches)[slot]).all() and len(places.unique()) > 1500
    visited = data.batch(places)[5]
    assert torch.equal(row >= data.games[slot], visited) and not visited[:5000].any() and visited[5000:].all()
    chance, points = data.batch(places)[3:5]
    assert torch.equal(points[5000:], chance[5000:]) and set(points[:5000].tolist()) <= {0, 0.5, 1}


def test_a_stop_changes_nothing(collection, request):
    """Two stops, the first between two reports, end with the same files as no stop. And nothing begins anew by mistake."""
    folder, _ = collection
    threads = torch.get_num_threads()
    torch.set_num_threads(1)  # with more of them no two trainings round alike
    request.addfinalizer(lambda: torch.set_num_threads(threads))
    train = lambda out, *more: bigtrain.train(bigtrain.arguments([*RUN, "--input", str(folder / "input"), "--out", str(folder / out), *more]))
    train("whole")
    train("parts", "--stop", "20")
    with pytest.raises(SystemExit, match="--resume goes on"):
        train("parts")
    with pytest.raises(SystemExit, match="had other passes"):
        train("parts", "--resume", "--passes", "2")
    # On Kaggle the next session finds the state among its inputs.
    (folder / "parts" / "state-s0-1.pt").rename(folder / "input" / "state-s0-1.pt")
    train("parts", "--resume", "--stop", "60")
    train("parts", "--resume")
    names = [p.name for p in (folder / "whole").iterdir()]
    assert "p5-k0-s0.bin" in names and not any("state" in n for n in names)
    for name in names:
        if name.endswith(".npz"):
            a, b = (np.load(folder / x / name) for x in ("whole", "parts"))
            assert all(np.array_equal(a[n], b[n]) for n in a.files)
        elif name.endswith(".bin"):
            assert (folder / "whole" / name).read_bytes() == (folder / "parts" / name).read_bytes()
    whole, parts = (json.loads((folder / x / "history-s0-1.json").read_text())["history"] for x in ("whole", "parts"))
    assert [x.get("held") for x in whole] == [x.get("held") for x in parts] and whole[-2]["held"]["1"]["new"] == [1, 1]
    # The file that the engine plays is judged, too: near the weights, but not the same.
    exact, file = whole[-2]["held"]["1"]["all"], whole[-1]["files"]["1"]["all"]
    assert exact != file and np.allclose(exact, file, rtol=0.1)
    assert (folder / "whole" / "p5-k0-s0.bin").read_bytes() != (folder / "whole" / "p5-k0-s1.bin").read_bytes()
    (folder / "input" / "state-s0-1.pt").unlink()
    with pytest.raises(SystemExit, match="no state"):
        train("other", "--resume")


def test_every_card_has_its_seeds(collection, monkeypatch):
    """Two cards that are none, as the processes see for themselves. One that fails is not passed over."""
    folder, _ = collection
    monkeypatch.setattr(torch.cuda, "device_count", lambda: 2)
    given = [*RUN, "--seeds", "0,1,2", "--steps", "20", "--input", str(folder / "input"), "--out", str(folder / "out")]
    monkeypatch.setattr(sys, "argv", ["bigtrain.py", *given])
    bigtrain.run(bigtrain.arguments(given))
    assert sorted(p.name for p in (folder / "out").glob("*.bin")) == [f"p3-k0-s{s}.bin" for s in (0, 1, 2)]
    monkeypatch.setattr(sys, "argv", ["bigtrain.py", *given, "--resume"])
    with pytest.raises(SystemExit, match="codes"):
        bigtrain.run(bigtrain.arguments([*given, "--resume"]))


def test_the_file_for_kaggle_runs(collection, tmp_path):
    """The packed sources are whole: they train in a process of their own, which knows nothing of this folder."""
    folder, _ = collection
    given = [*RUN[1:], "--steps", "20", "--input", str(folder / "input"), "--out", str(tmp_path / "out")]
    bigtrain.pack(tmp_path / "run.py", given)
    text = (tmp_path / "run.py").read_text().replace("/tmp/lab", str(tmp_path / "lab"))
    (tmp_path / "run.py").write_text(text)
    job = subprocess.run([sys.executable, tmp_path / "run.py"], cwd=tmp_path, capture_output=True, text=True, timeout=300)
    assert job.returncode == 0, job.stdout + job.stderr
    assert (tmp_path / "out" / "p3-k0-s1.bin").exists()  # whole files are pieces here, as they are far below 4 million
