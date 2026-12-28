"""The judge of lab/endings: does a change win won endings more surely and faster? One number, and keep or discard.

    python judge.py CANDIDATE --base ENGINE --tables DIR --champion FILE        the exam of every experiment
    python judge.py ... --set check      other starts, for what the first exam kept. Never look at it to find ideas
    python judge.py ... --set deep       few starts, but as many positions a move as the website searches

The engines get the same starts against a perfect opponent (lab/exam, `endings`). `cost` is what a won ending costs on
average: the half-moves above the shortest win, and 60 for a win given away. Lower is better, 0 is perfect. The groups of
`SETS` run side by side. The line `verdict` follows a rule fixed before the first experiment: `keep` needs a difference
of the cost that chance makes in 1 of 200 exams, no more wins given away, lost endings that are held no shorter, and
hardly more work for the same number of positions (`MOST_WORK`).
"""

import argparse
import hashlib
import math
import re
import subprocess
import sys
import time
from pathlib import Path

LAB = Path(__file__).resolve().parent.parent
EXAM = LAB / "exam" / "target" / "release" / "endings"
# Endings with kings, the pieces of the engine first. Those of five pieces have the long wins.
WON = ("KKK-K,KKM-K,KMM-K,KKK-M,KKM-M", "KKK-KM,KKM-KM,KMM-KM,KKK-MM", "KKKM-K,KKMM-K,KMMM-K,KKM-MM")
LOST = ("K-KKK,K-KKM,K-KMM,KM-KKK,KM-KKM,KM-KMM",)
# positions a move, starts for each material, the first seed, plies that a start is from its end at least
SETS = dict(dev=(25_000, 80, 1, 15), check=(100_000, 60, 1001, 15), deep=(3_200_000, 6, 2001, 17))
CLEAR = 2.6  # standard errors
# How much more work a search of as many positions may be, in percent. The same engine measures 0 ± 1.
MOST_WORK = dict(endings=10.0, middlegame=2.0)
ENDINGS = ["fen W:WKa1,Kc1,Ke1:BKh4,h6", "fen W:WKd8,c3,e3:BKh4,a7", "fen W:WKa1,Kc1,c3,e3:BKh8", "fen W:WKe1,Kg1,a3:BKb8,d8", "fen W:WKa1,c1,e1:BKh2"]
MIDDLE = ["startpos", "startpos moves c3-d4 b6-c5 d4:b6 a7:c5", "startpos moves g3-h4 b6-c5 f2-g3 c7-b6"]


def exam(a, engine, materials, role):
    """Starts the exam of one engine, or finds what it was before: the same engine makes the same moves again."""
    nodes, count, seed, least = SETS[a.set]
    ask = ["--material", materials, "--role", role, "--nodes", nodes, "--positions", a.positions or count, "--seed", seed + a.seed, "--min-plies", least]
    ask = [str(x) for x in ask]
    files = [EXAM, engine, a.champion]
    name = hashlib.sha256(b"".join(hashlib.sha256(Path(f).read_bytes()).digest() for f in files) + " ".join(ask).encode()).hexdigest()
    kept = Path(a.cache).with_suffix(".games") / name[:24]
    if kept.exists():
        return kept, None
    command = [EXAM, "--tables", a.tables, "--pieces", "5", "--cache", a.cache, "--engine", engine, "--option", f"Champion={a.champion}"]
    command += [*ask, "--threads", max(1, a.threads // (len(WON) + len(LOST))), "--pairs", "yes"]
    return kept, subprocess.Popen([str(x) for x in command], stdout=subprocess.PIPE, stderr=subprocess.PIPE, text=True)


def games_of(kept, process):
    """What the engine paid for every start: (material, half-moves, whether the side that should win did)."""
    if process:
        out, err = process.communicate()
        if "result:" not in out:
            sys.exit(f"the exam failed: {err[-2000:]}")
        kept.parent.mkdir(exist_ok=True)
        part = kept.with_suffix(f".{process.pid}")
        part.write_text(out)
        part.replace(kept)
    return [(m, int(paid), won == "1") for m, paid, won in re.findall(r"^pair (\S+) (-?\d+) (\d)$", kept.read_text(), re.M)]


def work(engine, champion, positions, nodes=60_000):
    """Millions of processor instructions for fixed searches. Unlike time they do not depend on what else is running."""
    process = subprocess.Popen(["perf", "stat", "-x,", "-e", "instructions:u", engine], stdin=subprocess.PIPE, stdout=subprocess.PIPE, stderr=subprocess.PIPE, text=True)

    def ask(text, answer):
        print(text, file=process.stdin, flush=True)
        while not process.stdout.readline().startswith(answer):
            assert process.poll() is None, "the engine ended"

    ask(f"setoption name Champion value {champion}\nisready", "readyok")
    for position in positions:
        # The next question would end a search that is still running.
        ask(f"ucinewgame\nposition {position}\ngo nodes {nodes}", "bestmove")
    _, said = process.communicate("quit\n")
    # A processor with two kinds of cores has a line for each, scaled up as if the program had always run on that kind.
    # The fifth field is the share of the time that it did.
    counts = [line.split(",") for line in said.splitlines() if "instructions" in line]
    return sum(int(c[0]) * float(c[4]) / 100 for c in counts if c[0].isdigit()) / 1e6


def mean(values):
    """The mean and its standard error."""
    n = max(len(values), 2)
    m = sum(values) / n
    return m, math.sqrt(sum((v - m) ** 2 for v in values) / (n - 1) / n)


def main():
    p = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    p.add_argument("candidate")
    for name in ("base", "tables", "champion"):
        p.add_argument(f"--{name}", required=True)
    p.add_argument("--cache", default="", help="where the solved endings are kept")
    p.add_argument("--set", choices=SETS, default="dev")
    p.add_argument("--seed", type=int, default=0, help="added to the seed of the set")
    p.add_argument("--positions", type=int, default=0, help="starts for each material, instead of those of the set")
    p.add_argument("--only", default="", help="only these won endings, to try something quickly: no verdict")
    p.add_argument("--threads", type=int, default=4, help="all in all")
    a = p.parse_args()
    clock = time.time()
    won_sets = (a.only,) if a.only else WON
    jobs = [(m, "won") for m in won_sets] + ([] if a.only else [(m, "lost") for m in LOST])
    paid = {}
    for engine in (a.base, a.candidate):  # one after the other: together they would be more than --threads
        running = [(role, *exam(a, engine, m, role)) for m, role in jobs]
        paid[engine] = [(role, g) for role, kept, process in running for g in games_of(kept, process)]
    games = {"won": [], "lost": []}
    for (role, x), (_, y) in zip(paid[a.base], paid[a.candidate], strict=True):
        assert x[0] == y[0]
        games[role].append((x[0], x[1], x[2], y[1], y[2]))
    more_work = {}
    for name, positions in dict(endings=ENDINGS, middlegame=MIDDLE).items():
        x, y = work(a.base, a.champion, positions), work(a.candidate, a.champion, positions)
        more_work[name] = 100 * (y / x - 1)

    print(f"{'won endings':12} {'games':>5} {'base':>7} {'gave':>5} {'cand':>7} {'gave':>5}")
    for material in sorted({g[0] for g in games["won"]}):
        of = [g for g in games["won"] if g[0] == material]
        print(f"{material:12} {len(of):5} {mean([g[1] for g in of])[0]:7.2f} {sum(not g[2] for g in of):5} {mean([g[3] for g in of])[0]:7.2f} {sum(not g[4] for g in of):5}")
    won, lost = games["won"], games["lost"]
    more, error = mean([g[3] - g[1] for g in won])
    worse, spread = mean([g[3] - g[1] for g in lost])
    gave = sum(not g[2] for g in won), sum(not g[4] for g in won)
    light = all(more_work[name] <= most for name, most in MOST_WORK.items())
    better = more < -CLEAR * error and gave[1] <= gave[0] and worse <= CLEAR * spread and light
    print(f"---\nset: {a.set}\nbase_cost: {mean([g[1] for g in won])[0]:.3f}\ncost: {mean([g[3] for g in won])[0]:.3f}")
    print(f"difference: {more:+.3f} ± {1.96 * error:.3f}\ngiven_away: {gave[0]} -> {gave[1]} of {len(won)}")
    print(f"lost_endings: {worse:+.3f} ± {1.96 * spread:.3f} half-moves given up")
    print("more_work: " + ", ".join(f"{name} {more:+.1f}%" for name, more in more_work.items()))
    print(f"seconds: {time.time() - clock:.0f}\nverdict: {'none, only a part' if a.only else 'keep' if better else 'discard'}")


if __name__ == "__main__":
    main()
