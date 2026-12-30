"""How often does a network lose? Lost games per 1,000, from openings that are level (issue 44).

    python lostgames.py starts --net FOLDER/champion6.bin --count 2000 --out FILE    level openings, of a seed
    python netmatch.py notebook --plan lost --starts FILE --part 1/8 --out FILE      the games, for Kaggle's processors
    python lostgames.py count GAMES...                                               lost games per 1,000, with margins
    python lostgames.py blame GAMES... --net FILE --tables FOLDER --out FILE         the move that lost each of them

GAMES are the files `games.jsonl` that the notebooks leave. `--program` names the engine, else it is the one that
`cargo build --release` makes in ../shashki. A network with a file for endings beside it plays with both, as on the website.
"""

import argparse
import hashlib
import json
import os
import subprocess
import sys
import tempfile
from collections import Counter, defaultdict
from concurrent.futures import ThreadPoolExecutor
from pathlib import Path

import stats

SHASHKI = Path(__file__).resolve().parent.parent / "shashki"
# In points, where 100 leave the side that is behind 27 of 100 points. Measured for LEVEL: champion 6 at 10,000 positions a move against
# itself at 40,000, from openings with a score at 100,000 positions. Within 30 points the weaker player lost 13 of 254 games, and
# from 21 to 30 no more often than below; from 31 to 60 17 of 150, above that 37 of 106. (At 25,000 against 100,000 all 178 games
# from above 120 were decided.)
LEVEL, BEHIND, LOST = 30, 50, 100


# Openings.


def endings(net):
    return net.with_name(f"{net.stem}-endings.bin")


def starts(a):
    rule = {"count": a.count, "seed": a.seed, "random-plies": a.plies, "nodes": a.nodes, "within": a.within}
    options = [str(x) for name, value in rule.items() for x in (f"--{name}", value)]
    command = [a.program, "starts", "--champion", a.net, "--threads", str(a.threads), *options]
    lines = subprocess.run(command, stdout=subprocess.PIPE, text=True, check=True).stdout
    files = {net.name: hashlib.sha256(net.read_bytes()).hexdigest() for net in (a.net, endings(a.net))}
    about = "Positions after random moves that the network calls level, with the score of the side to move. Made by lab/lostgames.py"
    a.out.write_text(json.dumps({"about": about, **rule, "networks": files}) + "\n" + lines)
    print(f"{lines.count(chr(10))} openings in {a.out}")


# Games.


def read(paths):
    """Every game with `lost`: whether `player` lost it. The same game twice says nothing new, and the margin would count it."""
    games, seen = [], set()
    for path in paths:
        for file in sorted(path.rglob("games.jsonl")) if path.is_dir() else [path]:
            for line in file.read_text().splitlines():
                game = json.loads(line)
                if game["fault"]:
                    raise SystemExit(f"{file}: an engine failed in pair {game['pair']}: {game['reason']}")
                key = game["player"], game["opponent"], game["nodes"], game["against"], game["white"], game["start"]
                if key in seen:
                    raise SystemExit(f"{file}: pair {game['pair']} of {game['player']} against {game['opponent']} is there twice")
                seen.add(key)
                game["lost"] = game["result"] == ("0-1" if game["white"] == 1 else "1-0")
                games.append(game)
    return games


def by_start(games):
    """{start: [lost, games]}"""
    found = defaultdict(lambda: [0, 0])
    for game in games:
        found[game["start"]][0] += game["lost"]
        found[game["start"]][1] += 1
    return found


def table(games):
    """The report as lines."""
    lines, players = [], defaultdict(list)
    for game in games:
        players[game["player"]].append(game)
    for player, own in sorted(players.items()):
        for opponent in [*sorted({g["opponent"] for g in own}), None]:
            some = [g for g in own if opponent in (None, g["opponent"])]
            rate, low, high = stats.share(by_start(some).values())
            against = f"against {opponent}" if opponent else "in all"
            lines.append(f"{player} {against}: lost {sum(g['lost'] for g in some)} of {len(some)}, {rate:.1f} in 1,000 ({low:.1f} to {high:.1f})")
    names = sorted(players)
    for i, a in enumerate(names):
        for b in names[i + 1 :]:
            gap, margin = stats.share_gap(by_start(players[b]), by_start(players[a]))
            lines.append(f"{b} against {a}: {gap:+.1f} ± {margin:.1f} lost games in 1,000")
    return lines


def count(a):
    print("\n".join(table(read(a.games))))


# The move that lost.


class Judge:
    """An engine that is asked about positions of a game."""

    def __init__(self, program, net, tables, nodes):
        self.nodes, self.pieces = nodes, max(int(f.stem) for f in tables.glob("*.tbl")) if tables else 0
        self.engine = subprocess.Popen([program], stdin=subprocess.PIPE, stdout=subprocess.PIPE, text=True, bufsize=1)
        options = {"Champion" if endings(net).exists() else "EvalFile": net, "pace": 0, "Hash": 256}
        for name, value in (options | ({"Tables": tables} if tables else {})).items():
            self.say(f"setoption name {name} value {value}")

    def say(self, line):
        self.engine.stdin.write(line + "\n")

    def new_game(self):
        self.say("ucinewgame")

    def ask(self, start, moves):
        """The FEN, the score for the side to move, whether it is a proved result, and the best move."""
        self.say(f"position fen {start} moves {' '.join(moves)}\nd\ngo nodes {self.nodes}")
        fen, score = None, None
        for line in self.engine.stdout:
            words = line.split()
            if line.startswith("info string error"):
                raise RuntimeError(line)
            if line.startswith(("W:W", "B:W")):
                fen = line.strip()
            if words[:1] == ["info"] and "score" in words:
                at = words.index("score")
                score = int(words[at + 2]), words[at + 1] == "win"
            if words[:1] == ["bestmove"]:
                return fen, *score, words[1]
        raise RuntimeError("the engine is gone")

    def close(self):
        self.engine.communicate("quit\n")


def men(fen):
    """Pieces on the board: "W:Wa1,Kc3:Bh8:4" has three."""
    return sum(len([p for p in side[1:].split(",") if p]) for side in fen.split(":")[1:3])


def blame(game, judge):
    """The move that lost the game, looked for from its end: the last one of the loser in a position that was not lost, where the
    judge would play another. `by` says how sure that is:

    tables     both the position before it and the one after it are in the endgame tables
    search     before it the judge gives the loser at least -BEHIND, after it a proved loss or at most -LOST
    opening    the judge calls every position of the loser lost
    not known  the score fell little by little, or the judge would play that move, too
    """
    moves, white = game["moves"].split(), game["start"][0] == "W"
    loser = (game["result"] == "1-0") == white  # whether it has the second move of the game
    judge.new_game()
    after, proved = None, True  # at the end the loser has no move
    for at in reversed(range(int(loser), len(moves), 2)):
        # From the end on the judge remembers what comes later in the game, so it sees more than its limit.
        fen, score, sure, best = judge.ask(game["start"], moves[:at])
        exact = men(fen) <= judge.pieces
        if (sure and score < 0) or not exact and score < -BEHIND:
            after, proved = score, sure
            continue
        found = {"ply": at, "fen": fen, "played": moves[at], "better": best, "before": score, "after": after, "proved": proved}
        if best == moves[at] or not proved and after > -LOST:
            return found | {"by": "not known"}
        return found | {"by": "tables" if exact else "search"}
    return {"by": "opening"}


def held(program, fens, tables, seconds):
    """{fen: whether `prove` finds that the side to move does not lose}, without those that it cannot decide."""
    with tempfile.NamedTemporaryFile("w", suffix=".txt") as file:
        file.write("\n".join(fens))
        file.flush()
        command = [program, file.name, "--ms", str(1000 * seconds), "--tables", tables]
        lines = subprocess.run(command, stdout=subprocess.PIPE, text=True, check=True).stdout.splitlines()
    verdicts = {fen: json.loads(line)["verdict"] for fen, line in zip(fens, lines, strict=True)}
    return {fen: verdict != "loss" for fen, verdict in verdicts.items() if verdict != "unknown"}


def judged(a):
    games = [g for g in read(a.games) if g["lost"]]
    judges = [Judge(a.program, a.net, a.tables, a.nodes) for _ in range(a.threads)]

    def work(judge, i):
        for game in games[i :: a.threads]:
            game["blame"] = blame(game, judge)

    with ThreadPoolExecutor(a.threads) as pool:
        for job in [pool.submit(work, judge, i) for i, judge in enumerate(judges)]:
            job.result()
    [judge.close() for judge in judges]
    if a.prove:
        # `prove` says more than the search: that the loser still had a draw. It does so for few positions with many pieces.
        doubt = [g["blame"] for g in games if g["blame"]["by"] == "search" and g["blame"]["proved"]]
        sure = held(a.prove, [b["fen"] for b in doubt], a.tables, a.seconds) if doubt else {}
        for b in doubt:
            if b["fen"] in sure:
                b["by"] = "proof" if sure[b["fen"]] else "not known"
    a.out.write_text("".join(json.dumps(game) + "\n" for game in games))
    for player in sorted({g["player"] for g in games}):
        by = Counter(g["blame"]["by"] for g in games if g["player"] == player)
        print(f"{player}: {by.total()} lost games, {', '.join(f'{n} {name}' for name, n in by.most_common())}")


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    commands = parser.add_subparsers(dest="command", required=True)
    s, c, b = (commands.add_parser(name) for name in ("starts", "count", "blame"))
    for p in (s, b):
        p.add_argument("--net", type=Path, required=True, help="the network that judges")
        p.add_argument("--program", default=SHASHKI / "target/release/shashki")
        p.add_argument("--threads", type=int, default=len(os.sched_getaffinity(0)))
        p.add_argument("--out", type=Path, required=True)
    s.add_argument("--count", type=int, default=2000)
    s.add_argument("--seed", type=int, default=1)
    s.add_argument("--plies", type=int, default=10, help="random moves before each opening")
    s.add_argument("--nodes", type=int, default=1_000_000, help="positions for each search")
    s.add_argument("--within", type=int, default=LEVEL, help="points")
    for p in (c, b):
        p.add_argument("games", type=Path, nargs="+")
    b.add_argument("--tables", type=Path, help="endgame tables, of six pieces if there are")
    b.add_argument("--nodes", type=int, default=4_000_000, help="positions for each move of the loser")
    b.add_argument("--prove", type=Path, help="the program of ../puzzles, to prove that the loser still had a draw")
    b.add_argument("--seconds", type=int, default=20, help="for each such proof")
    args = parser.parse_args()
    if getattr(args, "prove", None) and not args.tables:
        sys.exit("--prove needs --tables")
    {"starts": starts, "count": count, "blame": judged}[args.command](args)
