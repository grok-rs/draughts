"""Lost games per 1,000 (`lostgames.py`): the margins, the counting and the search for the move that lost. The engine is a stand-in;
`shashki/tests/arena.rs` has the openings and the files of games of the real one."""

import json
import random
import sys
from types import SimpleNamespace

import pytest

import lostgames
import netmatch
import stats


def test_margins_of_lost_games():
    # Every game on its own: Wilson's interval.
    assert [round(x, 1) for x in stats.share([[1, 1]] * 10 + [[0, 1]] * 990)] == [10.0, 5.4, 18.3]
    # Two games of an opening that are always lost together say as much as one.
    (_, low, high), (_, low2, high2) = stats.share([[1, 1]] * 10 + [[0, 1]] * 990), stats.share([[2, 2]] * 10 + [[0, 2]] * 990)
    assert low == pytest.approx(low2, abs=0.1) and high == pytest.approx(high2, abs=0.1)
    # No lost game is not the same as never.
    rate, low, high = stats.share([[0, 2]] * 500)
    assert (rate, low) == (0, 0) and 3 < high < 4


def test_margins_cover_the_truth():
    """Openings differ in how dangerous they are, and two networks have that in common."""
    draw, inside = random.Random(5), [0, 0]
    for _ in range(400):
        new, old = {}, {}
        for opening in range(300):
            danger = draw.choice((0.0, 0.0, 0.0, 0.2))
            for found, share in ((new, 0.5 * danger), (old, danger)):
                found[opening] = [sum(draw.random() < share for _ in range(4)), 4]
        _, low, high = stats.share(old.values())
        gap, margin = stats.share_gap(new, old)
        inside[0] += low <= 50 <= high
        inside[1] += abs(gap + 25) <= margin
    assert all(0.92 < x / 400 < 0.98 for x in inside), inside
    same = {i: [i % 9 == 0, 4] for i in range(300)}
    assert stats.share_gap(same, same) == (0, 0)


START = "W:Wa1,c1:Bf8,h8"


def game(result="0-1", white=1, moves="a b c d e f", start=START, player="new", opponent="old", fault=False, pair=0):
    return {"player": player, "opponent": opponent, "nodes": 5, "against": 20, "pair": pair, "white": white, "result": result,
            "reason": "no moves", "fault": fault, "start": start, "moves": moves}


def write(path, games):
    path.parent.mkdir(parents=True, exist_ok=True)
    path.write_text("".join(json.dumps(g) + "\n" for g in games))


def test_lost_games_are_counted(tmp_path):
    games = [game("0-1", 1), game("0-1", 2), game("1/2-1/2", 1, start="B:Wa1:Bh8"), game("1-0", 2, start="B:Wa1:Bh8"),
             *(game("1/2-1/2", white, player="other") for white in (1, 2))]
    write(tmp_path / "one" / "games.jsonl", games[:3])
    write(tmp_path / "two" / "games.jsonl", games[3:])
    lines = lostgames.table(lostgames.read([tmp_path]))
    assert lines[0].startswith("new against old: lost 2 of 4, 500.0 in 1,000") and lines[1].startswith("new in all: lost 2 of 4")
    assert lines[2].startswith("other against old: lost 0 of 2, 0.0 in 1,000 (0.0 to") and lines[4].startswith("other against new: -500.0 ±")
    # The same games again, or an engine that failed: no number at all.
    write(tmp_path / "three" / "games.jsonl", games[:1])
    with pytest.raises(SystemExit, match="twice"):
        lostgames.read([tmp_path])
    write(tmp_path / "three" / "games.jsonl", [game(fault=True, start="W:Wc1:Bh8")])
    with pytest.raises(SystemExit, match="failed"):
        lostgames.read([tmp_path])


class Scores:
    """A judge with the answers written down: for each number of moves the score, whether it is proved, and the best move."""

    pieces = 3

    def __init__(self, answers, fen=START):
        self.answers, self.fen, self.asked = answers, fen, []

    def new_game(self):
        self.asked.clear()

    def ask(self, _, moves):
        self.asked.append(len(moves))
        return self.fen, *self.answers[len(moves)]


def test_the_move_that_lost():
    ask = lambda answers, one=None, fen=START: lostgames.blame(one or game(), Scores(answers, fen))
    # White lost and has the moves 0, 2 and 4: a, c and e.
    found = ask({4: (-8, True, "e"), 2: (-20, False, "x"), 0: (0, False, "a")})
    assert (found["by"], found["ply"], found["played"], found["better"], found["proved"]) == ("search", 2, "c", "x", True)
    # The last mistake counts, not an earlier one that was not punished.
    assert ask({4: (-10, False, "x"), 2: (-900, False, "c"), 0: (0, False, "x")})["ply"] == 4
    # Black lost: b, d and f. Then the same with Black to move first.
    assert ask({5: (-9, True, "f"), 3: (-300, False, "d"), 1: (5, False, "x")}, game("1-0"))["played"] == "b"
    assert ask({4: (-9, True, "e"), 2: (5, False, "x")}, game("1-0", start="B:Wa1,c1:Bf8,h8"))["played"] == "c"
    # Not clear enough, or a move that the judge would play.
    assert ask({4: (-8, True, "e"), 2: (-60, False, "c"), 0: (-20, False, "x")})["by"] == "not known"
    assert ask({4: (-8, True, "e"), 2: (-20, False, "c"), 0: (0, False, "x")})["by"] == "not known"
    assert ask({4: (-8, True, "e"), 2: (-200, False, "c"), 0: (-80, False, "x")}) == {"by": "opening"}
    # With the pieces of the tables an estimate says nothing against a draw.
    assert ask({4: (-8, True, "e"), 2: (-200, False, "x")}, fen="W:Wa1:Bf8,Kh8:4")["by"] == "tables"


ENGINE = '''
import sys
for line in sys.stdin:
    words = line.split()
    if words[0] == "quit":
        break
    if words[0] == "position":
        moves = words[words.index("moves") + 1:]
    if words[0] == "d":
        print("8 . . x\\nmoves: a b")
        print("W:Wa1,Kc3:Bh8,f6:3")
    if words[0] == "go":
        print("info depth 1 score cp 7 nodes 9 pv a", flush=True)
        print("info depth 2 score", "win -4" if len(moves) > 1 else "cp -12", "nodes 9 pv a", flush=True)
        print("bestmove", "b" if moves else "a", flush=True)
'''


def test_answers_of_the_engine_are_read(tmp_path):
    program = tmp_path / "engine"
    program.write_text(f"#!{sys.executable}\n{ENGINE}")
    program.chmod(0o755)
    (tmp_path / "4.tbl").touch()
    judge = lostgames.Judge(program, tmp_path / "net.bin", tmp_path, 1000)
    assert judge.pieces == 4 and lostgames.men("W:Wa1,Kc3:Bh8,f6:3") == 4 and lostgames.men("B:W:Bh8") == 1
    assert judge.ask(START, []) == ("W:Wa1,Kc3:Bh8,f6:3", -12, False, "a")
    assert judge.ask(START, ["a", "b"]) == ("W:Wa1,Kc3:Bh8,f6:3", -4, True, "b")
    judge.close()
    assert judge.engine.returncode == 0


def test_a_plan_from_openings_of_a_file(tmp_path, monkeypatch):
    """Eight sessions play every turn once, all matches from the same openings in the same order, and all games are kept."""
    asked = []

    class Programs:
        shashki = "shashki"

        def _run(self, command):
            words = [str(c) for c in command]
            of = {name: words[words.index(name) + 1] for name in ("--nodes", "--nodes2", "--seed", "--skip", "--table", "--out")}
            asked.append((*[w for w in words if w.startswith(("EvalFile", "Champion"))], of["--seed"], of["--skip"]))
            assert (of["--nodes"], of["--nodes2"], of["--table"]) == ("500000", "2000000", "starts.jsonl")
            one = {k: v for k, v in game(pair=int(of["--skip"])).items() if k not in ("player", "opponent", "nodes", "against")}
            with open(of["--out"], "x") as file:
                file.write("".join(json.dumps(one | {"white": white, "start": f"W:Wa1:B{of['--skip']}"}) + "\n" for white in (1, 2)))
            return "final: pairs [0, 0, 500, 0, 0]"

    monkeypatch.setattr(netmatch, "build", lambda work: Programs())
    for name in ("champion5", "champion6", "champion6-endings"):
        (tmp_path / f"{name}.bin").touch()
    for part in range(1, 9):
        out = tmp_path / f"out{part}"
        (out / "work").mkdir(parents=True)
        a = SimpleNamespace(plan="lost", nets=tmp_path, out=out, work=out / "work", games=1000, hours=99, part=f"{part}/8", starts="starts.jsonl")
        netmatch.run(a)
        assert len((out / "games.jsonl").read_text().splitlines()) == 4
    five, six = f"EvalFile={tmp_path}/champion5.bin", f"Champion={tmp_path}/champion6.bin"
    assert sorted(asked) == sorted((a, b, "1000", str(skip)) for a in (five, six) for b in (five, six) for skip in (0, 500, 1000, 1500))
    lines = lostgames.table(lostgames.read([tmp_path]))
    assert len(lines) == 7 and lines[-1].startswith("champion6 against champion5: +0.0")
    a.starts = None
    with pytest.raises(SystemExit, match="needs --starts"):
        netmatch.run(a)
