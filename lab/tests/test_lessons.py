"""The lessons on endings in miniature: tables up to four pieces, labels, a few steps of each lesson with a small network, and
the engine plays with what comes out.

Needs torch, Rust and PROGRAMS, a folder to build in, as test_notebooks.py.
"""

import json
import os
import subprocess

import numpy as np
import pytest

torch = pytest.importorskip("torch")

import designs
import endnet
import ends
import harness
import lessons

pytestmark = pytest.mark.skipif("PROGRAMS" not in os.environ, reason="PROGRAMS names no folder to build in")


def read(path):
    return np.fromfile(path, harness.RECORD)


@pytest.fixture(scope="module")
def built():
    return lessons.programs(os.environ["PROGRAMS"], 4)


@pytest.fixture(scope="module")
def folder(built, tmp_path_factory):
    out = tmp_path_factory.mktemp("labels")
    lessons.labels(built, out, pieces=3, teacher=1, boards=9000, pairs=3000, per_million=200_000, families=4000)
    return out


@pytest.fixture(scope="module")
def base(tmp_path_factory):
    """An untrained network with the design of champion 6, an eighth as wide."""
    plan, clock = {**designs.DESIGNS["centre+deep"], "width": 64}, harness.Clock
    recipe = designs.load_recipe(lessons.HERE / "recipe.py", {"centre+deep": plan})
    harness.Clock = clock
    group = recipe.Group([(1, {**recipe.SETTINGS, **designs.SETTINGS, "HIDDEN": 64, "DESIGN": "centre+deep"})], "cpu")
    return endnet.export(group, tmp_path_factory.mktemp("base") / "base.bin")


def test_labels_of_lost_endings(folder):
    near, new = read(folder / "near.bin"), read(folder / "all.bin")
    assert (near["white"] == new["white"]).all() and (near["result"] == new["result"]).all()
    assert len(read(folder / "lost.bin")) == 9000 and len(read(folder / "lost-held.bin")) == 200
    boards = read(folder / "lost.bin")
    assert {*np.unique(boards["result"])} == {-1, 0, 1} and (np.sign(boards["score"]) == boards["result"]).all()
    # From 97% one ply from the end down to 60%, for one of 60 plies in which a person never wins.
    assert np.abs(boards["score"][boards["score"] != 0]).max() <= 385 and np.abs(boards["score"][boards["score"] != 0]).min() >= 55
    pairs = read(folder / "pairs.bin").reshape(-1, 2)
    assert len(pairs) == 3000 and (pairs["result"][:, 0] == pairs["result"][:, 1]).all() and pairs["result"].all()
    assert (pairs["score"][:, 0] != pairs["score"][:, 1]).mean() > .5


def test_a_position_is_worth_what_its_best_move_leads_to(folder):
    """The solved boards against each other. A few may differ: in a family the fifteen moves begin anew after each move."""
    for name in ("families", "held-families"):
        families = ends.Boards(folder / f"ends/{name}.bin", "cpu")
        index, owner = families.children(torch.arange(len(families.parents)))
        parent, child = families.code[families.parents], families.code[index].int()
        assert len(families.parents) == (4000 if name == "families" else 50)
        kinds = [(parent > 0).float().mean(), (parent < 0).float().mean()]
        assert torch.allclose(torch.tensor(kinds), torch.tensor([.4, .4]))
        # For the player who moves: a win in as many plies and one more, a loss too, and wins before draws before losses.
        own = torch.where(child < 0, -child, torch.where(child > 0, -child - 2, 0))
        worth = lambda code: torch.where(code > 0, 1000 - code, torch.where(code < 0, -1000 - code, 0))
        best = torch.full((len(parent),), -9999, dtype=torch.int32).scatter_reduce(0, owner, worth(own), "amax")
        assert (best == worth(parent.int())).float().mean() > .99


def test_main_network(built, folder, base, tmp_path):
    import zstandard

    games = tmp_path / "games.bin"
    subprocess.run([str(x) for x in (built.selfplay, "generate", "--out", games, "--positions", 20_000, "--nodes", 100,
                                     "--threads", 2, "--seed", 1, "--visited", 2, "--visited-nodes", 100)], check=True, capture_output=True)
    rows = read(games)
    planes = np.ascontiguousarray(rows[np.argsort(rows["white"])]).view(np.uint8).reshape(-1, 16).T
    collected = tmp_path / "collected.zst"
    collected.write_bytes(zstandard.ZstdCompressor().compress(planes.tobytes()))
    lessons.teach(built, base, folder, tmp_path / "out", [games, games], [collected], steps=(3, 3), device="cpu")
    report = json.loads((tmp_path / "out/main.json").read_text())
    assert [*report] == ["base.bin", "first.bin", "main.bin"] and all(0 < x < 1 for r in report.values() for x in r.values())
    assert len({(tmp_path / "out" / n).read_bytes() for n in ("first.bin", "main.bin")} | {base.read_bytes()}) == 3


def test_second_network_and_the_engine_with_both(built, folder, base, tmp_path):
    found = ends.teach(base, folder / "ends", tmp_path, steps=20, device="cpu", batch=1024, search=20_000)
    assert [f["step"] for f in found] == [6, 11, 16, 20]
    # What it was judged by is what the engine sees.
    held, network = folder / "ends/held.bin", tmp_path / "main-endings.bin"
    engine = harness.evaluations(built.selfplay, network, held)
    assert np.abs(designs.values(network.with_suffix(".design.npz"), read(held)) - engine).max() <= 1
    (tmp_path / "main.bin").write_bytes(base.read_bytes())
    command = [built.selfplay.with_name("men"), "--tables", built.tables, "--material", "KKM-K", "--positions", 2, "--nodes", 200,
               "--champion", tmp_path / "main.bin"]
    text = subprocess.run([str(c) for c in command], check=True, capture_output=True, text=True).stdout
    assert "result: endgame=on nodes=200 games=2" in text


def test_lessons_draw_what_they_should(folder):
    (fields, target), draw, order = lessons.lost_endings(folder, "cpu")
    some, weak = len(read(folder / "all.bin")), len(read(folder / "lost.bin"))
    pick = draw(4096)
    assert len(pick) == 4096 and len(fields[0]) == len(target) == some + weak + 6000
    counts = [(pick < some).sum(), ((pick >= some) & (pick < some + weak)).sum(), (pick >= some + weak).sum()]
    assert counts == [2048, 1024, 1024]
    assert (pick[-512:] - pick[-1024:-512] == 1).all() and ((pick[-1024:-512] - some - weak) % 2 == 0).all()
    right = torch.logit(target.double())[pick].float()
    assert order(right, pick) < 1e-3 < order(-right, pick)


def test_what_a_wrong_choice_costs():
    """Two families: wins in 5 and 9 plies and a draw; losses in 4 and in 20."""
    truth = torch.cat([ends.points(torch.tensor([5, 9, 0])), ends.points(torch.tensor([-5, -21]))])
    assert truth.tolist() == [2050, 2010, 0, -2060, -1900]
    owner = torch.tensor([0, 0, 0, 1, 1])
    assert ends.waste(truth, truth, owner, 2, .01).tolist() == [0, 0]
    assert ends.waste(-truth, truth, owner, 2, .01).tolist() == [205, 16]
    assert ends.waste(torch.zeros(5), truth, owner, 2, .01)[1] == 8
    assert (ends.regression(truth, truth) == 0).all() and (ends.regression(-truth, truth)[[0, 1, 3, 4]] > 900).all()
