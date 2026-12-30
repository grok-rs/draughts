"""Matches between network files on Kaggle's processors: no GPU, no hub, no secrets.

    python netmatch.py notebook --plan site --out FILE     write a notebook with this program and the engine as committed
    python netmatch.py run --nets FOLDER --out FOLDER     what that notebook does

The networks come from what is attached to the notebook. Every match goes on in turns of 1,000 games, so that all of
them have about equally many if the time is short. No opening comes twice in a match.
"""

import argparse
import base64
import io
import json
import os
import re
import subprocess
import tarfile
import time
from pathlib import Path

import engine
import stats

LAB = Path(__file__).resolve().parent
TURN = 1000
TIMED = {"limit": ("--movetime", 20), "hash": 16, "tables": True}
SITE = {"hash": 4, "tables": False}  # as play/wasm/src/lib.rs
# Networks of the data ladder, issue 42: learned from 300 million positions (r75) or 1.75 billion (r437), in 110,000 or 330,000 steps.
# None has seen fewer than seven pieces, so both sides have tables.
LADDER = {"hash": 4, "tables": True}
PLANS = {
    # centre+deep trained on 300 million positions, against champion 4 and the plain twins; seeds 0 and 1 have met the former.
    "designs": [("centre-deep-s2", "champion4", TIMED, 6), ("centre-deep-s3", "champion4", TIMED, 6)]
    + [(f"centre-deep-s{s}", f"plain-s{s}", TIMED, 6) for s in range(4)],
    # The lab's champion 5 against the network of the website, which was distilled to do without tables.
    "site": [
        ("centre-deep-s1", "student-2", {**SITE, "limit": ("--nodes", 25_000)}, 3),
        ("centre-deep-s1", "student-2", {**SITE, "limit": ("--nodes", 100_000)}, 2),
    ],
    # First against the base of champion 6 (w512), every seed against every seed. Then what more positions bring, and what more steps bring.
    "ladder": [
        *((f"r437-k330-s{a}", f"w512s{b}", {**LADDER, "limit": ("--nodes", 25_000)}, 5) for a in (0, 1) for b in (0, 1)),
        *((f"r437-k330-s{a}", f"w512s{b}", {**LADDER, "limit": ("--nodes", 100_000)}, 1) for a in (0, 1) for b in (0, 1)),
        *((f"r437-k330-s{s}", f"r75-k330-s{s}", {**LADDER, "limit": ("--nodes", 25_000)}, 5) for s in (0, 1)),
        *((f"r437-k330-s{s}", f"r437-k110-s{s}", {**LADDER, "limit": ("--nodes", 25_000)}, 5) for s in (0, 1)),
    ],
}


def build(work):
    """The engine and its tables. `Programs` would also build the generator of training data."""
    programs = engine.Programs.__new__(engine.Programs)
    programs.work, target = work, work / "target"
    programs.shashki = target / "release" / "shashki"
    flags = "-C target-cpu=native" + (" --cfg slow_pext" if engine.slow_pext() else "")
    environment = {**os.environ, "CARGO_TARGET_DIR": str(target), "RUSTFLAGS": flags}
    environment["PATH"] = f"{Path.home()}/.cargo/bin:{environment['PATH']}"
    work.mkdir(parents=True, exist_ok=True)
    programs._install_rust(environment)
    subprocess.run(["cargo", "build", "--release", "--quiet"], cwd=LAB.parent / "shashki", env=environment, check=True)
    return programs


def play(programs, new, old, how, games, seed, skip=0):
    cpus = sorted(os.sched_getaffinity(0))
    command = [programs.shashki, "arena", "--games", games, "--concurrency", len(cpus), *how["limit"], "--seed", seed, "--skip", skip]
    command += ["--cpus", ",".join(map(str, cpus))]
    for option, net in (("--option1", new), ("--option2", old)):
        command += ["--engine", programs.shashki, option, f"Hash={how['hash']}", option, f"EvalFile={net}"]
        command += [option, f"Tables={programs.tables}"] if how["tables"] else []
    text = programs._run(command)
    final = text[text.rindex("final:") :]
    if "FAULTS" in final:
        raise RuntimeError(final)
    return [int(x) for x in re.search(r"pairs \[([\d, ]+)\]", final)[1].split(",")]


def run(a):
    began, out, plan = time.monotonic(), Path(a.out), PLANS[a.plan]
    out.mkdir(parents=True, exist_ok=True)
    files = {name: next(Path(a.nets).rglob(f"{name}.bin"), None) for match in plan for name in match[:2]}
    if missing := [name for name, path in files.items() if path is None]:
        raise SystemExit(f"missing: {missing}")
    print(engine.describe_cpu(), flush=True)
    programs = build(Path(a.work))
    if any(how["tables"] for *_, how, _ in plan):
        programs.build_tables(a.pieces)
    hours = lambda: (time.monotonic() - began) / 3600
    print(f"engine ready after {60 * hours():.0f} minutes", flush=True)
    results, longest = {}, 0
    for turn in range(max(turns for *_, turns in plan)):
        for i, (new, old, how, turns) in enumerate(plan):
            if turn >= turns:
                continue
            if hours() + 1.2 * longest > a.hours:
                print(f"no time for more than {turn} whole turns", flush=True)
                return
            start, name = hours(), f"{new} - {old}, {' '.join(map(str, how['limit']))[2:]}"
            # Every turn goes on in the same list of openings.
            pairs = play(programs, files[new], files[old], how, a.games, 1000 + i, turn * ((a.games + 1) // 2))
            longest = max(longest, hours() - start)
            results[name] = stats.add(results.get(name, [0] * 5), pairs)
            (out / "matches.json").write_text(json.dumps(results, indent=1))
            elo, error = stats.elo(results[name])
            print(f"{60 * hours():4.0f} min  {name}: {2 * sum(results[name])} games  {elo:+.1f} ± {error:.1f}", flush=True)


CODE = '''import base64, io, subprocess, sys, tarfile
from pathlib import Path

with tarfile.open(fileobj=io.BytesIO(base64.b64decode(SOURCES))) as tar:
    tar.extractall("/tmp/match", filter="data")
job = subprocess.Popen(
    [sys.executable, "-u", "/tmp/match/lab/netmatch.py", "run", "--plan", PLAN, "--nets", "/kaggle/input", "--out", "/kaggle/working"],
    stdout=subprocess.PIPE, stderr=subprocess.STDOUT, text=True,
)
for line in job.stdout:
    print(line, end="", flush=True)
assert job.wait() == 0, "failed, see above"
'''


def notebook(a):
    root, packed = LAB.parent, io.BytesIO()
    if subprocess.run(["git", "status", "--porcelain", "shashki"], cwd=root, check=True, capture_output=True).stdout:
        raise SystemExit("the engine has changes that are not committed")
    names = subprocess.run(["git", "ls-files", "shashki"], cwd=root, check=True, capture_output=True, text=True).stdout
    with tarfile.open(fileobj=packed, mode="w:gz") as tar:
        for name in [*names.split(), "lab/netmatch.py", "lab/engine.py", "lab/stats.py"]:
            tar.add(root / name, name, filter=lambda t: t.replace(uid=0, gid=0, uname="", gname="", deep=False))
    code = f"PLAN = {a.plan!r}\nSOURCES = {base64.b64encode(packed.getvalue()).decode()!r}\n" + CODE
    about = f"# Shashki: matches between networks\n\nProcessors only. Plan: {a.plan}, see lab/netmatch.py."
    book = {"nbformat": 4, "nbformat_minor": 5, "metadata": {
        "kernelspec": {"name": "python3", "display_name": "Python 3", "language": "python"}}, "cells": [
        {"cell_type": "markdown", "id": "about", "metadata": {}, "source": about.splitlines(True)},
        {"cell_type": "code", "id": "run", "metadata": {}, "execution_count": None, "outputs": [], "source": code.splitlines(True)}]}
    Path(a.out).write_text(json.dumps(book, indent=1))


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    commands = parser.add_subparsers(dest="command", required=True)
    p = commands.add_parser("run")
    p.add_argument("--nets", required=True)
    p.add_argument("--out", required=True)
    p.add_argument("--work", default="/tmp/match-work")
    p.add_argument("--pieces", type=int, default=6)
    p.add_argument("--games", type=int, default=TURN)
    p.add_argument("--hours", type=float, default=9)
    p = commands.add_parser("notebook")
    p.add_argument("--out", required=True)
    for p in commands.choices.values():
        p.add_argument("--plan", choices=PLANS, required=True)
    args = parser.parse_args()
    globals()[args.command](args)
