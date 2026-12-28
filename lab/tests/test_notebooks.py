"""What the public notebooks on Kaggle do with this repository, in miniature. They clone main, so a change here reaches
their readers at once: russian-draughts-engine-quickstart and train-a-draughts-network-from-zero.

Needs torch, Rust and PROGRAMS, a folder in which the engine is built as they build it, `engine.Programs(PROGRAMS)`; and in
CHAMPION6 the two files of champion 6, `champion.bin` and `champion-endings.bin`.
"""

import json
import os
import re
import subprocess
import sys
from pathlib import Path

import numpy as np
import pytest

import engine
import harness
import stats

pytestmark = pytest.mark.skipif("PROGRAMS" not in os.environ, reason="PROGRAMS names no folder to build in")
# The settings of champion 6 in the quickstart.
CHAMPION6 = ["Endgame=true", "EndCap=110", "EndWeaker=true", "pace=1", "soft_pieces=24"]


@pytest.fixture(scope="module")
def programs():
    return engine.Programs(os.environ["PROGRAMS"])


def match(programs, first, second, games):
    """The function of both notebooks, with fewer games."""
    command = [programs.shashki, "arena", "--games", games, "--concurrency", engine.cpus(), "--movetime", 20]
    command += ["--random-plies", 8, "--opening-bias", 120, "--seed", 1]
    for option, settings in (("--option1", first), ("--option2", second)):
        command += ["--engine", programs.shashki, option, "Hash=16"]
        for setting in [*settings, f"Tables={programs.tables}"]:
            command += [option, setting]
    text = subprocess.run([str(c) for c in command], capture_output=True, text=True, check=True).stdout
    final = text[text.rindex("final:"):]
    assert "FAULTS" not in final, final
    pairs = [int(x) for x in re.search(r"pairs \[([\d, ]+)\]", final)[1].split(",")]
    assert sum(pairs) == games // 2 and all(np.isfinite(stats.elo(pairs)))


def test_train_from_zero(programs, tmp_path):
    assert engine.describe_cpu()
    assert "nodes/s" in subprocess.run([programs.shashki, "bench"], capture_output=True, text=True).stdout.strip()[-400:]
    programs.build_tables(3)
    data, net = tmp_path / "games.bin", tmp_path / "my-first-network.bin"
    command = [programs.selfplay, "generate", "--out", data, "--positions", 20_000, "--threads", engine.cpus()]
    command += ["--nodes", 100, "--seed", 1, "--visited", 2, "--visited-nodes", 100]
    subprocess.run([str(c) for c in command], check=True, capture_output=True)
    records = np.fromfile(data, dtype=harness.RECORD)
    assert len(records) >= 20_000 and harness.mixture(records)
    assert harness.piece_counts(records).max() <= 24 and 0 < (records["visited"] != 0).mean() < 1
    (tmp_path / "data.json").write_text(json.dumps({"0": [str(data)]}))
    command = [sys.executable, "-u", engine.LAB / "recipe.py", "--device", "cpu", "--data", tmp_path / "data.json", "--out", net]
    command += ["--seconds", 5, "--seed", 1]
    for setting in ("HIDDEN=128", "POWER=2.5", "VISITED_WEIGHT=0.5", "BATCH=4096"):
        command += ["--set", setting]
    done = subprocess.run([str(c) for c in command], capture_output=True, text=True)
    assert done.returncode == 0, done.stderr[-2000:]
    match(programs, [f"EvalFile={net}"], [], 20)


@pytest.mark.skipif("CHAMPION6" not in os.environ, reason="CHAMPION6 names no folder with its files")
def test_quickstart(programs):
    nets = Path(os.environ["CHAMPION6"])
    options = [f"EvalFile={nets / 'champion.bin'}", f"EndFile={nets / 'champion-endings.bin'}", *CHAMPION6]
    puzzle = json.loads((engine.LAB.parent / "puzzles/puzzles.json").read_text())[0]
    assert puzzle["moves"] and puzzle["ideas"]
    commands = "".join(f"setoption name {o.replace('=', ' value ', 1)}\n" for o in options)
    with subprocess.Popen([programs.shashki], stdin=subprocess.PIPE, stdout=subprocess.PIPE, text=True) as talk:
        talk.stdin.write(f"{commands}position fen {puzzle['fen']}\ngo nodes 500000\n")
        talk.stdin.flush()
        lines = []
        for line in talk.stdout:
            lines.append(line)
            if line.startswith("bestmove"):
                break
    assert not [x for x in lines if x.startswith("info string")], lines[:3]  # an option it does not know
    assert lines[-1].split()[1] == puzzle["moves"][0]
    programs.build_tables(3)
    match(programs, options, [], 20)
