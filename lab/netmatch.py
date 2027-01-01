"""Matches between network files on Kaggle's processors: no GPU, no hub, no secrets.

    python netmatch.py notebook --plan site --out FILE     write a notebook with this program and the engine as committed
    python netmatch.py run --nets FOLDER --out FOLDER     what that notebook does

The networks come from what is attached to the notebook. Every match goes on in turns of 1,000 games, so that all of
them have about equally many if the time is short. No opening comes twice in a match.

The plans `twin` and `champion` are for any networks, named by the files that hold them: `--pairs NEW:OLD,NEW:OLD`. They are steps 2
and 3 of tables/program.md, and tables/judge.py adds up what several sessions of them leave.

A plan with openings from a file needs `--starts FILE`, made by lostgames.py, and leaves all its games in games.jsonl. If it
is too long for one session, `--part 2/8` takes every eighth turn, from the second on.
"""

import argparse
import base64
import hashlib
import io
import json
import os
import re
import subprocess
import tarfile
import time
import urllib.request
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
# Lost games, issue 44: a network as released against one with four times the positions, from level openings.
LOST = {**SITE, "limit": ("--nodes", 500_000), "against": 2_000_000, "released": True, "starts": True}
# A second look (shashki/src/engine.rs) and the network for endings asked from every root, against the engine as released. First from
# fair openings: is it weaker? Then from positions with a hidden win, which each side plays with both colours: does it win more?
LOOK = {**SITE, "limit": ("--nodes", 500_000), "released": True, "new": ["EndWeaker=false", "second_look=25"]}
FAIR = ["--table", LAB.parent / "play" / "openings.json", "--flying", 1200, "--random", 1200]
# Any network against any other, with the settings of the website: champion 6 with 100,000 nodes, and with 500,000 also a second look.
# 874 openings of the official tables, 3,000 with flying men and 6,200 of random moves: enough for 20,000 games. Every turn judges all
# of them anew, which takes a minute or two, so quick matches have longer turns.
MANY = [x for name in ("openings", "women") for x in ("--table", LAB.parent / "play" / f"{name}.json")] + ["--flying", 3000, "--random", 6200]
CHAMPION = {**SITE, "released": True, "ends": True, "openings": MANY}
QUICK = (None, None, {**CHAMPION, "limit": ("--nodes", 100_000), "games": 2500}, 8)
SLOW = (None, None, {**CHAMPION, "limit": ("--nodes", 500_000), "both": ["EndWeaker=false", "second_look=25"]}, 18)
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
    # Against its own network, too, but never only that: a network does not meet its own blind spots.
    "lost": [(a, b, LOST, 4) for a in ("champion5", "champion6") for b in ("champion5", "champion6")],
    "look": [
        ("champion6.1", "champion6.1", {**LOOK, "name": "openings", "openings": FAIR}, 6),
        ("champion6.1", "champion6.1", {**LOOK, "name": "hidden wins", "against": 500_000, "starts": True, "games": 128}, 1),
    ],
    # A network against its twin, 10,000 games for every pair, under the conditions of "ladder".
    "twin": [(None, None, {**LADDER, "limit": ("--nodes", 25_000), "games": 2000}, 5)],
    # 20,000 games, about 6 hours, and 18,000, about 29 hours, which is more than a session: --part 1/4 to 4/4.
    "champion": [QUICK, SLOW],
    "champion-100": [QUICK],
    "champion-500": [SLOW],
}
# What is fetched if no file has it: names on Hugging Face and the beginnings of their hashes. Champion 6.1 has the endings of champion 6.
PUBLIC = {
    "champion6.1": ("champion6.1", "45bd7d159d8f98d5"),
    "champion6": ("champion6", "006633b9e163"),
    "champion6.1-endings": ("champion6-endings", "5e5a06b7842cdeb0"),
    "champion6-endings": ("champion6-endings", "5e5a06b7842cdeb0"),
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


def public(name, folder):
    """One of our released networks, checked."""
    source, digest = PUBLIC[name]
    for wait in (5, 20, 60, 0):
        try:
            with urllib.request.urlopen(f"https://huggingface.co/dromix/shashki/resolve/main/{source}.bin", timeout=120) as answer:
                data = answer.read()
            break
        except OSError as problem:
            print(f"{name}: {problem}", flush=True)
            time.sleep(wait)
    else:
        raise SystemExit(f"{name} cannot be fetched")
    if not hashlib.sha256(data).hexdigest().startswith(digest):
        raise SystemExit(f"{name} is another file than it was")
    path = Path(folder) / f"{name}.bin"
    path.write_bytes(data)
    return path


def matches_of(plan, pairs):
    """The matches of a plan; one that names no networks is played by each of the pairs."""
    if any(match[0] is None for match in PLANS[plan]) != bool(pairs):
        raise SystemExit(f"the plan {plan} needs --pairs NEW:OLD" if not pairs else f"the plan {plan} names its networks itself")
    if not pairs:
        return PLANS[plan]
    pairs = [tuple(pair.split(":")) for pair in pairs.split(",")]
    if bad := [pair for pair in pairs if len(pair) != 2 or pair[0] == pair[1]]:
        raise SystemExit(f"not two networks: {bad}")
    return [(*pair, *match[2:]) for match in PLANS[plan] for pair in pairs]


def right(path, name):
    """The file, if it is what was released under this name."""
    if name in PUBLIC and not hashlib.sha256(path.read_bytes()).hexdigest().startswith(PUBLIC[name][1]):
        raise SystemExit(f"{path} is not our {name}")
    return path


def find(nets, plan, work):
    """The files of the networks of a plan, None for those that are missing. In a match with `ends` the released networks are fetched, and
    who has no network for endings beside it gets that of champion 6, which is also that of champion 6.1. So the first network decides."""
    given, wanted, own = {}, {name for match in plan for name in match[:2]}, Path(work) / "nets"
    for path in sorted(Path(nets).rglob("*.bin")):
        other = given.setdefault(path.stem, path)
        if path.stem.removesuffix("-endings") in wanted and other.read_bytes() != path.read_bytes():
            raise SystemExit(f"two networks have one name: {other} and {path}")
    files = {name: given.get(name) for name in wanted}
    ours = lambda name: right(given[name], name) if name in given else public(name, own)
    for name in sorted({name for *match, how, _ in plan if how.get("ends") for name in match}):
        own.mkdir(parents=True, exist_ok=True)
        path, beside = ours(name) if name in PUBLIC else files[name], f"{name}-endings"
        if path and path.with_name(f"{beside}.bin").exists():
            right(path.with_name(f"{beside}.bin"), beside)
        elif path:
            ends = right(given[beside], beside) if beside in given else ours("champion6-endings")
            for source, target in ((path, own / f"{name}.bin"), (ends, own / f"{beside}.bin")):
                if source != target:
                    target.unlink(missing_ok=True)
                    target.symlink_to(source.resolve())
            path = own / f"{name}.bin"
        files[name] = path
    return files


def settings(net, how):
    """The options of an engine with this network. As released, a network has the settings of the website: with a file for endings
    beside it those of champion 6, else those of champion 5."""
    if not how.get("released"):
        return [f"EvalFile={net}"]
    pair = net.with_name(f"{net.stem}-endings.bin").exists()
    return [f"Champion={net}"] if pair else [f"EvalFile={net}", "Endgame=true", "EndTriangle=false"]


def play(programs, new, old, how, games, seed, skip=0, starts=None, out=None):
    cpus = sorted(os.sched_getaffinity(0))
    command = [programs.shashki, "arena", "--games", games, "--concurrency", len(cpus), *how["limit"], "--seed", seed, "--skip", skip]
    command += ["--cpus", ",".join(map(str, cpus))]
    both = how.get("both", [])
    for option, net, more in (("--option1", new, [*both, *how.get("new", [])]), ("--option2", old, both)):
        command += ["--engine", programs.shashki, option, f"Hash={how['hash']}"]
        command += [x for setting in [*settings(net, how), *more] for x in (option, setting)]
        command += [option, f"Tables={programs.tables}"] if how["tables"] else []
    command += ["--nodes2", how["against"]] if "against" in how else []
    command += ["--table", starts] if starts else how.get("openings", [])
    command += ["--out", out] if out else []
    text = programs._run(command)
    final = text[text.rindex("final:") :]
    if "FAULTS" in final:
        raise RuntimeError(final)
    return [int(x) for x in re.search(r"pairs \[([\d, ]+)\]", final)[1].split(",")]


def keep(file, games, new, old, how):
    """Adds the games of a turn to `file`, with who played them. Only whole turns: short games end first, so half of one
    would have too many of them."""
    who = {"player": new, "opponent": old, "nodes": how["limit"][1], "against": how["against"]}
    with file.open("a") as target:
        for line in games.read_text().splitlines():
            target.write(json.dumps(who | json.loads(line)) + "\n")


def run(a):
    began, out, plan = time.monotonic(), Path(a.out), matches_of(a.plan, getattr(a, "pairs", None))
    out.mkdir(parents=True, exist_ok=True)
    files = find(a.nets, plan, a.work)
    if missing := [name for name, path in files.items() if path is None]:
        raise SystemExit(f"missing: {missing}")
    if alone := [new for new, _, how, _ in plan if how.get("new") and not settings(files[new], how)[0].startswith("Champion=")]:
        raise SystemExit(f"no network for endings beside {alone[0]}, so its options would do nothing")
    if any(how.get("starts") for *_, how, _ in plan) and not a.starts:
        raise SystemExit(f"the plan {a.plan} needs --starts")
    if (out / "games.jsonl").exists():
        raise SystemExit(f"{out} has games already")
    print(engine.describe_cpu(), flush=True)
    programs = build(Path(a.work))
    if any(how["tables"] for *_, how, _ in plan):
        programs.build_tables(a.pieces)
    hours = lambda: (time.monotonic() - began) / 3600
    print(f"engine ready after {60 * hours():.0f} minutes", flush=True)
    results, played, longest = {}, [], 0
    tasks = [(turn, i) for turn in range(max(turns for *_, turns in plan)) for i, match in enumerate(plan) if turn < match[-1]]
    part, parts = map(int, a.part.split("/"))
    for turn, i in tasks[part - 1 :: parts]:
        new, old, how, _ = plan[i]
        if hours() + 1.2 * longest > a.hours:
            print(f"no time for turn {turn + 1} of match {i + 1} and what comes after it", flush=True)
            return
        start, name = hours(), f"{new} - {old}, {' '.join(map(str, how['limit']))[2:]}" + (f", {how['name']}" if "name" in how else "")
        # Every turn goes on in the same list of openings. From a file all matches take the same ones, so that they can be compared.
        # A plan for the champion has the same list in every session, so that what one left out another can play.
        more, seed = {}, 1000 if how.get("ends") else 1000 + i
        if how.get("starts"):
            more, seed = {"starts": a.starts, "out": Path(a.work) / f"games-{turn}-{i}.jsonl"}, 1000
        games = how.get("games", a.games)
        if a.games < TURN:  # a trial
            games = min(games, a.games)
        first = turn * ((games + 1) // 2)
        pairs = play(programs, files[new], files[old], how, games, seed, first, **more)
        longest = max(longest, hours() - start)
        results[name] = stats.add(results.get(name, [0] * 5), pairs)
        (out / "matches.json").write_text(json.dumps(results, indent=1))
        # Which openings these were: the same ones would give the same games again, and tables/judge.py counts none twice.
        played.append(dict(match=name, seed=seed, first=first, pairs=sum(pairs), tables="--table" in how.get("openings", []) or bool(how.get("starts"))))
        (out / "turns.json").write_text(json.dumps(played, indent=1))
        elo, error = stats.elo(results[name])
        print(f"{60 * hours():4.0f} min  {name}: {2 * sum(results[name])} games  {elo:+.1f} ± {error:.1f}", flush=True)
        if more:
            import lostgames  # not in every bundle that has this file

            keep(out / "games.jsonl", more["out"], " ".join([new, *how.get("new", [])]), old, how)
            print("\n".join(lostgames.table(lostgames.read([out / "games.jsonl"]))), flush=True)


CODE = '''import base64, io, subprocess, sys, tarfile
from pathlib import Path

with tarfile.open(fileobj=io.BytesIO(base64.b64decode(SOURCES))) as tar:
    tar.extractall("/tmp/match", filter="data")
job = subprocess.Popen(
    [sys.executable, "-u", "/tmp/match/lab/netmatch.py", "run", "--nets", "/kaggle/input", "--out", "/kaggle/working", *OPTIONS],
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
        clean = lambda t: t.replace(uid=0, gid=0, uname="", gname="", deep=False)
        for name in [*names.split(), "play/openings.json", "play/women.json", "lab/netmatch.py", "lab/lostgames.py", "lab/engine.py", "lab/stats.py"]:
            tar.add(root / name, name, filter=clean)
        if a.starts:
            tar.add(a.starts, "starts.jsonl", filter=clean)
    matches_of(a.plan, a.pairs)  # says what is wrong before anything is sent
    options = ["--plan", a.plan, "--part", a.part, "--games", str(a.games), *(["--starts", "/tmp/match/starts.jsonl"] if a.starts else [])]
    options += ["--pairs", a.pairs] if a.pairs else []
    code = f"OPTIONS = {options!r}\nSOURCES = {base64.b64encode(packed.getvalue()).decode()!r}\n" + CODE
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
    p.add_argument("--hours", type=float, default=9)
    p = commands.add_parser("notebook")
    p.add_argument("--out", required=True)
    for p in commands.choices.values():
        p.add_argument("--plan", choices=PLANS, required=True)
        p.add_argument("--games", type=int, default=TURN, help="in a turn, if the plan does not say; fewer than that make a trial of any plan")
        p.add_argument("--part", default="1/1")
        p.add_argument("--pairs", help="NEW:OLD,NEW:OLD, for the plans that are for any networks: the names of their files without .bin")
        p.add_argument("--starts", type=Path, help="openings for a plan that takes them from a file")
    args = parser.parse_args()
    globals()[args.command](args)
