"""The score of lab/tables. The test with real networks needs `selfplay`, built in `lab/selfplay` or named by SELFPLAY."""

import base64
import io
import json
import os
import subprocess
import sys
import tarfile
from pathlib import Path
from types import SimpleNamespace

import numpy as np
import pytest

LAB = Path(__file__).resolve().parents[1]
sys.path[:0] = [str(LAB), str(LAB / "tables")]
import judge
import netmatch

zstandard = pytest.importorskip("zstandard")
SELFPLAY = Path(os.environ.get("SELFPLAY", LAB / "selfplay/target/release/selfplay"))
NETS = LAB.parent / "shashki/nets"


def boards(count, seed, low=7, high=24):
    """Different boards with men on random squares, half of them from games."""
    random, rows = np.random.default_rng(seed), np.zeros(count, judge.RECORD)
    squares = np.uint32(1) << np.argsort(random.random((count, 32)), 1).astype(np.uint32)
    men = random.integers(low, high + 1, count)
    for i in range(high):
        rows["white" if i % 2 else "black"] |= np.where(men > i, squares[:, i], 0).astype(np.uint32)
    rows["score"], rows["visited"] = random.integers(-300, 300, count), np.arange(count) % 2
    return rows


def shard(path, rows):
    planes = rows[np.argsort(rows, order=("black", "white"))].tobytes()
    planes = np.frombuffer(planes, np.uint8).reshape(-1, 16).T.tobytes()
    path.write_bytes(zstandard.ZstdCompressor(1).compress(planes))


def test_pieces_are_counted():
    x = np.array([0, 1, 0xFFFFFFFF, 0x80000001, 0x0F0F0F0F], np.uint32)
    assert judge.count_ones(x).tolist() == [0, 1, 32, 2, 16]


def test_boards_are_drawn_evenly_and_once(tmp_path):
    files = []
    for job in (34, 63):
        for part in range(2):
            files.append(tmp_path / f"big-{job:05}-{part:02}-r3.zst")
            shard(files[-1], np.concatenate([boards(6000, 10 * job + part), boards(500, 7)]))  # 500 boards are in all of them
    drawn = judge.draw(files, {"7-9": 800, "15-24": 400}, np.random.default_rng(1))
    assert {name: len(rows) for name, (rows, _) in drawn.items()} == {"7-9": 800, "15-24": 400}
    for name, (rows, jobs) in drawn.items():
        low, high = judge.GROUPS[name]
        men = judge.pieces(rows)
        assert men.min() >= low and men.max() <= high and len(np.unique(judge.keys(rows))) == len(rows)
        for job in (34, 63):
            assert [(rows["visited"][jobs == job] == kind).sum() for kind in (0, 1)] == [len(rows) // 4] * 2
        # Who is stopped early has a fair sample: the first half is no different from the second.
        assert abs(np.mean(jobs[: len(jobs) // 2] == 34) - 0.5) < 0.1


def test_bounds_hold_against_scores_and_only_known_rows_are_saved(tmp_path):
    t = judge.Truth({"10-14": (boards(6, 1, 10, 14), np.full(6, 63))}, tmp_path)
    t.solved(np.arange(5), np.array([1, 2, 3, 4, 5], np.uint8), judge.SOLVER)
    assert t.truth[:3].tolist() == [0, 0.5, 1] and t.open(10, 14).tolist() == [3, 4, 5]
    t.searched(np.array([3, 4]), np.array([-200, 200], np.int16))
    assert t.truth[3:5].tolist() == [0.5, 0.5]
    t.save()
    data = np.load(tmp_path / "truth.npz")
    assert len(data["rows"]) == 5 and data["how"].tolist() == [1, 1, 1, 2, 2] and data["deep"].tolist() == [0, 0, 0, -200, 200]
    assert t.about()["10-14"]["without"] == 1
    with pytest.raises(SystemExit, match="capture"):
        t.solved(np.array([5]), np.array([255], np.uint8), judge.TABLES)


def solved_tables(folder, *names):
    for name in names:
        path = folder / f"solved/tables/{name}.eq2"
        path.parent.mkdir(parents=True, exist_ok=True)
        path.write_bytes(b"x")


@pytest.mark.parametrize("hours", [1, 0])
def test_a_session(tmp_path, monkeypatch, hours):
    """With stand-ins for the programs. Without time it leaves what it has."""
    shard(tmp_path / "big-00063-00.zst", boards(20_000, 1))
    solved_tables(tmp_path, "c7/4m0k.3m0k", "c8/4m0k.3m1k", "e9/4m1k.4m0k")
    programs = SimpleNamespace(shashki=Path("shashki"), build_tables=lambda pieces: None)
    monkeypatch.setattr(judge.engine, "Programs", lambda work, crates: programs)
    asked = []

    def solve(program, tables, rows, threads, seconds=0):
        assert (program, tables) == (Path("truth"), tmp_path / "solved/tables")
        asked.append((seconds, len(rows)))
        rows = rows["score"]
        sure = np.where(rows < -98, 1, np.where(rows > 98, 3, 2)).astype(np.uint8)
        return np.where(np.arange(len(rows)) % 10 == 0, 0, sure).astype(np.uint8)

    monkeypatch.setattr(judge, "solve", solve)
    monkeypatch.setattr(judge, "search", lambda programs, net, rows, *rest: rows["score"])
    judge.main(["truth", "--input", str(tmp_path), "--out", str(tmp_path / "out"), "--work", str(tmp_path / "work"),
                "--net", "net.bin", "--jobs", "63", "--rows", "600,300,400", "--hours", str(hours), "--seconds", "3"])
    about = json.loads((tmp_path / "out/truth.json").read_text())["groups"]
    if hours:
        assert {k: v["rows"] for k, v in about.items()} == {"7-9": 600, "10-14": 300, "15-24": 400}
        assert about["7-9"]["tables"] == 540 and about["7-9"]["solver"] == 54 and about["7-9"]["search"] == 6
        assert about["10-14"]["search"] == 30 and about["15-24"]["search"] == 400 and asked == [(0, 1300), (3, 60), (3, 300)]
        # A training can find the same boards on its own, also if the files lie elsewhere or twice.
        for folder in ("a/b", "z"):
            (tmp_path / "there" / folder).mkdir(parents=True)
            (tmp_path / "there" / folder / "big-00063-00.zst").write_bytes((tmp_path / "big-00063-00.zst").read_bytes())
        words = ["--input", str(tmp_path / "there"), "--out", str(tmp_path / "never.bin"), "--jobs", "63", "--rows", "600,300,400"]
        judge.main(["boards", *words])
        assert np.array_equal(np.fromfile(tmp_path / "never.bin", judge.RECORD), np.load(tmp_path / "out/truth.npz")["rows"])
    else:
        assert set(about) == {"7-9"} and about["7-9"]["rows"] == 540 and about["7-9"]["without"] == 60
    with pytest.raises(SystemExit, match="no files of the jobs"):
        judge.main(["truth", "--input", str(tmp_path), "--out", str(tmp_path / "out")])


def test_a_fault_ends_a_step_and_not_the_session(tmp_path, monkeypatch):
    """Kaggle hands on nothing of a failed session, so what there is has to stay."""
    shard(tmp_path / "big-00063-00.zst", boards(20_000, 1))
    solved_tables(tmp_path, "c7/4m0k.3m0k", "c8/4m0k.3m1k", "e9/4m1k.4m0k")
    monkeypatch.setattr(judge.engine, "Programs", lambda work, crates: SimpleNamespace(shashki=Path("shashki"), build_tables=lambda pieces: None))
    monkeypatch.setattr(judge, "CHUNK", 100)

    def solve(program, tables, rows, threads, seconds=0):
        if seconds:
            raise judge.subprocess.CalledProcessError(-9, "truth")
        return np.where(judge.pieces(rows) > 9, 0, np.where(rows["score"] < -98, 1, np.where(rows["score"] > 98, 3, 2))).astype(np.uint8)

    def search(programs, net, rows, *rest):
        if judge.pieces(rows).min() >= 15 and len(list(tmp_path.glob("out/*.npz"))) and np.load(tmp_path / "out/truth.npz")["truth"].size >= 1100:
            raise RuntimeError("killed")
        return rows["score"]

    monkeypatch.setattr(judge, "solve", solve)
    monkeypatch.setattr(judge, "search", search)
    words = ["truth", "--input", str(tmp_path), "--out", str(tmp_path / "out"), "--work", str(tmp_path / "work"), "--net", "net.bin"]
    judge.main([*words, "--jobs", "63", "--rows", "600,300,400"])
    data, faults = np.load(tmp_path / "out/truth.npz"), (tmp_path / "out/FAILED.txt").read_text().splitlines()
    assert len(data["rows"]) == 1100 and len(faults) == 2 and "search above" in faults[0] and "after 200 of 400" in faults[1]
    # A row that no file of ours can have is noticed before the long steps.
    monkeypatch.setattr(judge, "solve", lambda *a: np.where(judge.pieces(a[2]) > 20, 255, 2).astype(np.uint8))
    with pytest.raises(SystemExit, match="with a capture"):
        judge.main([*words, "--jobs", "63", "--rows", "600,300,400"])
    solved = tmp_path / "other"
    solved_tables(solved, "c7/4m0k.3m0k", "e9/4m1k.4m0k")
    with pytest.raises(SystemExit, match=r"no solved tables with \[8\] pieces"):
        judge.tables_in(solved, tmp_path)


def test_tables_that_do_not_fit_are_noticed(tmp_path):
    rows = boards(1000, 1, 7, 9)
    t = judge.Truth({"7-9": (rows, np.full(1000, 63))}, tmp_path)
    t.solved(np.arange(1000), np.where(rows["score"] > 0, 1, 3).astype(np.uint8), judge.TABLES)
    with pytest.raises(SystemExit, match="do not fit"):
        t.check()


def test_the_rising_curve():
    x, y = judge.rising(np.arange(5.0), np.array([0, 2, 1, 3, 3.0]), np.array([1, 1, 3, 1, 1.0]))
    assert x.tolist() == [0, 1.75, 3.5] and y.tolist() == [0, 1.25, 3]
    random = np.random.default_rng(1)
    x = np.arange(300.0)
    y = x / 300 + random.normal(0, 0.3, 300)
    places, heights = judge.rising(x, y, np.ones(300))
    assert (np.diff(heights) > 0).all() and (np.diff(places) > 0).all()
    assert ((np.interp(x, places, heights) - x / 300) ** 2).mean() < 0.01


def test_few_boards_share_a_curve():
    men = np.repeat([7, 8, 9, 10, 15, 16, 17, 24], [1200, 300, 900, 50, 1100, 1100, 10, 3])
    curve, bins = judge.curves(men)
    assert bins == [[7], [8, 9], [10], [15], [16, 17, 24]] and curve[[0, 1200, 1500, 2400, -1]].tolist() == [0, 1, 1, 2, 4]


def test_a_scale_changes_nothing_and_a_better_network_is_seen():
    random, rows = np.random.default_rng(2), boards(12_000, 3, 7, 9)
    truth = random.choice([0, 0.5, 1], len(rows))
    noise = random.normal(0, 1, (2, len(rows)))
    good, bad = (np.rint(400 * (truth - 0.5) + n) for n in (120 * noise[0], 120 * noise[0] + 60 * noise[1]))
    j = judge.Judge(rows, truth, 60)
    found = {"good": j.fitted(good), "bad": j.fitted(bad), "scaled": j.fitted(3 * good + 50)}
    assert abs(j.raw(good)["7-9"] - j.raw(3 * good + 50)["7-9"]) > 0.01
    assert np.allclose(found["good"]["7-9"], found["scaled"]["7-9"])
    change = judge.compare(found, [("bad", "good"), ("good", "bad"), ("scaled", "good")], False)["7-9"]
    (up, error), (down, _), (same, none) = change.values()
    assert up - error > 0 > down and abs(same) < 1e-9 and none < 1e-9
    # The curve is never measured on the boards that it was fitted to: noise alone gives what one number for all gives, and no less.
    assert j.fitted(np.rint(random.normal(0, 200, len(rows))))["7-9"][0] > truth.var() * 0.995


def test_numbers_that_jump_between_numbers_of_pieces_are_seen(capsys):
    """Each number of pieces has its own curve, so that alone would not show it. A change of scale is no such jump."""
    random, rows = np.random.default_rng(4), boards(16_000, 6, 7, 14)
    truth, men = random.choice([0, 0.5, 1], len(rows)), judge.pieces(rows)
    good = np.rint(400 * (truth - 0.5) + random.normal(0, 120, len(rows)))
    nets = {"good": good, "jump": np.where(men > 9, good + 100, good), "steep": np.where(men > 9, good, 3 * good), "scaled": 3 * good + 50}
    j = judge.Judge(rows, truth, 30)
    own, one = ({name: j.fitted(x, common) for name, x in nets.items()} for common in (False, True))
    seams = {name: {g: one[name][g] / own[name][g] for g in j.groups} for name in nets}
    pairs = [(name, "good") for name in nets if name != "good"]
    for group in j.groups:
        change, seam = (judge.compare(x, pairs, False)[group] for x in (own, seams))
        assert all(abs(change[f"{name} against good"][0]) < 1e-9 for name, _ in pairs)
        for name, least in ("jump", 3), ("steep", 3), ("scaled", None):
            more, error = seam[f"{name} against good"]
            assert more - error > least if least else abs(more) < 1e-9
    result = dict(rows={g: 1 for g in j.groups}, raw={}, fitted={}, unseen=False)
    result |= dict(change=judge.compare(own, pairs, False), seam=judge.compare(seams, pairs, False))
    text = "\n".join(judge.table(result))
    assert text.count("SEAM") == 4 and "Without --unseen" in text


def test_pairs_by_name():
    assert judge.pairs_of(None, ["a", "b", "c"]) == [("b", "a"), ("c", "a")]
    assert judge.pairs_of("b:a,c:b", ["a", "b", "c"]) == [("b", "a"), ("c", "b")]
    for wrong in ("b", "b:x"):
        with pytest.raises(SystemExit, match="not two"):
            judge.pairs_of(wrong, ["a", "b"])


def test_boards_of_training_files_are_counted(tmp_path):
    rows, other = boards(300, 1), boards(5000, 2)
    np.savez(tmp_path / "truth.npz", rows=rows)
    other["score"] = 5
    shard(tmp_path / "big-00001-00.zst", np.concatenate([other, rows[:100], rows[:40]]))
    shard(tmp_path / "big-00002-00.zst", np.concatenate([rows[90:120], other]))
    shard(tmp_path / "big-00063-00.zst", rows)  # held back
    judge.main(["seen", "--truth", str(tmp_path), "--input", str(tmp_path), "--out", str(tmp_path)])
    counts = np.load(tmp_path / "seen.npz")["counts"]
    assert counts[:120].tolist() == [2] * 40 + [1] * 50 + [2] * 10 + [1] * 20 and not counts[120:].any()
    # As many boards, but others: then the counts are not about them.
    (tmp_path / "other").mkdir()
    np.savez(tmp_path / "other/truth.npz", rows=rows[::-1], truth=np.zeros(300), how=np.zeros(300))
    with pytest.raises(SystemExit, match="another truth set"):
        judge.main(["score", "a.bin", "--truth", str(tmp_path / "other"), "--unseen", str(tmp_path / "seen.npz"), "--work", str(tmp_path)])


def session(folder, seed=1000, first=0, tables=True, **found):
    """What a session of netmatch.py leaves; `found` has the pairs for each number of nodes, as new_100000=[...]."""
    folder.mkdir()
    found = {f"{key.rpartition('_')[0]} - champion6.1, nodes {key.rpartition('_')[2]}": pairs for key, pairs in found.items()}
    (folder / "matches.json").write_text(json.dumps(found))
    turns = [dict(match=name, seed=seed, first=first, pairs=sum(pairs), tables=tables) for name, pairs in found.items()]
    (folder / "turns.json").write_text(json.dumps(turns))
    return str(folder / "matches.json")


def test_matches_are_added_up_and_the_rule_is_applied(tmp_path, capsys):
    quick, slow = [0, 300, 4300, 400, 0], [0, 200, 4100, 200, 0]
    files = [session(tmp_path / f"{i}", first=5000 * i, new_100000=quick, new_500000=slow) for i in range(2)]
    total, verdicts = judge.main(["matches", *files, "--rule", "champion"])
    assert total["new - champion6.1, nodes 100000"] == [0, 600, 8600, 800, 0]
    assert verdicts == {"new": {100_000: True, 500_000: False, "all": False}}
    _, verdicts = judge.main(["matches", files[0], "--rule", "champion"])
    assert verdicts == {"new": {100_000: None, 500_000: None, "all": False}}
    assert "20000 are needed" in capsys.readouterr().out
    more = session(tmp_path / "3", first=10_000, new_500000=[0, 0, 100, 30, 0])
    assert judge.main(["matches", *files, more, "--rule", "champion"])[1]["new"]["all"]


def test_the_rule_is_for_one_network_against_the_champion(tmp_path):
    """A good one does not carry a bad one, and to beat somebody else is not enough."""
    both = session(tmp_path / "a", good_100000=[0, 200, 4300, 500, 0], bad_100000=[0, 340, 4330, 330, 0], good_500000=[0, 200, 3800, 500, 0], bad_500000=[0, 340, 3830, 330, 0])
    assert judge.main(["matches", both, "--rule", "champion"])[1] == {n: {100_000: None, 500_000: None, "all": False} for n in ("bad", "good")}
    (tmp_path / "matches.json").write_text(json.dumps({f"new - champion5, nodes {n}": [0, 200, 9000, 800, 0] for n in judge.CHAMPION}))
    assert not judge.main(["matches", str(tmp_path / "matches.json"), "--rule", "champion"])[1]["new"]["all"]


def test_no_game_is_counted_twice(tmp_path):
    """The same openings give the same games, and the margin would shrink for nothing."""
    pairs = [0, 300, 4300, 400, 0]
    first = session(tmp_path / "a", new_100000=pairs)
    for name, more in ("again", {}), ("overlap", dict(first=4999)), ("tables", dict(seed=1001, first=5000)):
        with pytest.raises(SystemExit, match="twice|from tables"):
            judge.main(["matches", first, session(tmp_path / name, **more, new_100000=pairs)])
    fine = [session(tmp_path / "b", first=5000, new_100000=pairs)]
    fine.append(session(tmp_path / "c", first=10_000, new_100000=pairs))
    assert sum(judge.main(["matches", first, *fine])[0]["new - champion6.1, nodes 100000"]) == 15_000
    # Without the list of turns at least a copy is noticed.
    for name in ("x", "y"):
        (tmp_path / f"{name}.json").write_text(json.dumps({"new - old, nodes 25000": pairs}))
    (tmp_path / "turns.json").unlink(missing_ok=True)
    with pytest.raises(SystemExit, match="twice"):
        judge.main(["matches", str(tmp_path / "x.json"), str(tmp_path / "y.json")])


def test_the_packed_jobs(tmp_path, monkeypatch):
    done = subprocess.run
    monkeypatch.setattr(judge.subprocess, "run", lambda c, **k: SimpleNamespace(stdout="") if "status" in c else done(c, **k))
    judge.main(["pack", "--out", str(tmp_path / "a")])
    (tmp_path / "meta.json").write_text(json.dumps({"dataset_sources": ["x/d"], "kernel_sources": ["x/k"]}))
    judge.main(["pack", "--seen", str(tmp_path / "meta.json"), "--out", str(tmp_path / "b")])
    for name, kernels in ("a", judge.SOURCES["kernel_sources"]), ("b", ["x/k", "dromix/shashki-tables-truth"]):
        about, code = json.loads((tmp_path / name / "kernel-metadata.json").read_text()), (tmp_path / name / "run.py").read_text()
        assert about["is_private"] is True and about["enable_gpu"] is False and about["kernel_sources"] == kernels
        compile(code, name, "exec")
        packed = code.split("SOURCES = '")[1].split("'")[0]
        names = tarfile.open(fileobj=io.BytesIO(base64.b64decode(packed))).getnames()
        crates = {f"lab/tables/{crate}/Cargo.lock" for crate in ("solve", "stream")} | {"shashki/Cargo.lock", "lab/selfplay/Cargo.lock"}
        assert "lab/tables/judge.py" in names and crates & set(names) == (crates if name == "a" else set()) and not any("/target/" in n for n in names)
        assert str(LAB.parent) not in code


@pytest.mark.skipif(not SELFPLAY.is_file(), reason="selfplay is not built")
@pytest.mark.skipif(not (NETS / "champion5.bin").is_file(), reason="needs the private networks")
def test_network_files_are_scored(tmp_path):
    rows = boards(900, 5)
    rows = rows[(rows["white"] & 0xF0000000 | rows["black"] & 0xF) == 0]
    values = judge.evaluate(SELFPLAY, NETS / "champion.bin", rows, tmp_path)
    np.savez(tmp_path / "truth.npz", rows=rows, truth=judge.sigmoid(values / 89.3), how=np.full(len(rows), judge.SEARCH))
    result = judge.main(["score", str(NETS / "champion5.bin"), str(NETS / "champion.bin"), "--truth", str(tmp_path), "--selfplay", str(SELFPLAY),
                         "--draws", "20", "--work", str(tmp_path), "--pairs", "champion:champion5", "--out", str(tmp_path / "score.json")])
    assert all(result["change"][g]["champion against champion5"][0] < -50 for g in result["rows"])
    assert json.loads((tmp_path / "score.json").read_text())["rows"] == result["rows"]


# The plans of steps 2 and 3 in netmatch.py.


class Arena:
    shashki, tables = "shashki", None

    def __init__(self):
        self.asked = []

    def build_tables(self, pieces):
        self.tables = f"tables-{pieces}"

    def _run(self, command):
        self.asked.append([str(word) for word in command])
        return "final: pairs [0, 0, 500, 0, 0]"


def played(tmp_path, monkeypatch, plan, **more):
    arena = Arena()
    monkeypatch.setattr(netmatch, "build", lambda work: arena)
    a = dict(plan=plan, pairs="new-s0:old-s0", nets=tmp_path, out=tmp_path / "out", work=tmp_path / "work")
    a |= dict(games=1000, hours=99, part="1/1", starts=None, pieces=6)
    netmatch.run(SimpleNamespace(**a | more))
    return arena.asked, json.loads((tmp_path / "out/matches.json").read_text())


def given(words, option):
    return [words[i + 1] for i, word in enumerate(words) if word == option]


def test_twins_have_the_conditions_of_the_ladder(tmp_path, monkeypatch):
    for name in ("new-s0", "old-s0", "new-s1", "old-s1"):
        (tmp_path / f"{name}.bin").touch()
    asked, found = played(tmp_path, monkeypatch, "twin", pairs="new-s0:old-s0,new-s1:old-s1")
    assert set(found) == {"new-s0 - old-s0, nodes 25000", "new-s1 - old-s1, nodes 25000"} and len(asked) == 10
    for words in asked:
        assert given(words, "--option1")[::2] == ["Hash=4", "Tables=tables-6"] == given(words, "--option2")[::2]
    assert {(*given(w, "--seed"), *given(w, "--skip")) for w in asked} == {(s, str(n)) for s in ("1000", "1001") for n in range(0, 5000, 1000)}


def test_the_champion_is_met_with_the_settings_of_the_website(tmp_path, monkeypatch):
    """Both sides get the same network for endings, all of 38,000 games have an opening, and the parts do not repeat any."""
    for name in ("new-s0", "champion6.1", "champion6-endings"):
        (tmp_path / f"{name}.bin").write_text(name)
    with pytest.raises(SystemExit, match="is not our champion6"):
        played(tmp_path, monkeypatch, "champion", pairs="new-s0:champion6.1")
    monkeypatch.setattr(netmatch, "PUBLIC", {name: (name, "") for name in netmatch.PUBLIC})
    asked, turns = [], []
    for part in range(1, 5):
        asked += played(tmp_path, monkeypatch, "champion", pairs="new-s0:champion6.1", part=f"{part}/4")[0]
        turns += json.loads((tmp_path / "out/turns.json").read_text())
    assert judge.repeated([{**turn, "pairs": 500} for turn in turns]) is None and {turn["seed"] for turn in turns} == {1000}
    # What one session left out another can play: the plans for one speed have the same list.
    played(tmp_path, monkeypatch, "champion-500", pairs="new-s0:champion6.1", part="1/18")
    assert "twice" in judge.repeated([*turns, *json.loads((tmp_path / "out/turns.json").read_text())])
    for nodes, turns in ("100000", 8), ("500000", 18):
        own = [w for w in asked if given(w, "--nodes") == [nodes]]
        games = int(given(own[0], "--games")[0])
        assert sorted(int(given(w, "--skip")[0]) for w in own) == [n * games // 2 for n in range(turns)]
        kinds = 874 + int(given(own[0], "--flying")[0]) + int(given(own[0], "--random")[0])
        assert turns * games // 2 <= kinds and all(Path(t).is_file() for t in given(own[0], "--table"))
        look = ["EndWeaker=false", "second_look=25"] if nodes == "500000" else []
        for option, name in ("--option1", "new-s0"), ("--option2", "champion6.1"):
            hash_, net, *more = given(own[0], option)
            path = Path(net.removeprefix("Champion="))
            assert hash_ == "Hash=4" and more == look and path.read_text() == name
            assert path.with_name(f"{name}-endings.bin").read_text() == "champion6-endings"


def test_plans_for_any_networks_need_names(tmp_path, monkeypatch):
    for plan, pairs, word in ("twin", None, "needs --pairs"), ("site", "a:b", "itself"), ("twin", "a:a", "not two"), ("champion", "a", "not two"):
        with pytest.raises(SystemExit, match=word):
            netmatch.matches_of(plan, pairs)
    with pytest.raises(SystemExit, match="missing"):
        played(tmp_path, monkeypatch, "twin")


def test_two_files_with_one_name(tmp_path, monkeypatch):
    """Two jobs of one arm name their networks alike, and the wrong one would play."""
    for folder, text in ("a", "one"), ("b", "another"):
        (tmp_path / folder).mkdir()
        (tmp_path / folder / "new-s0.bin").write_text(text)
    (tmp_path / "a/old-s0.bin").touch()
    with pytest.raises(SystemExit, match="one name"):
        played(tmp_path, monkeypatch, "twin")
    (tmp_path / "b/new-s0.bin").write_text("one")
    played(tmp_path, monkeypatch, "twin")
