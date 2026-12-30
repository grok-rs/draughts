"""The puzzles as the page /puzzles reads them, from puzzles/collection.jsonl and its parts: `index` has in short columns what the filters
and the small boards need of all of them, and each part has the solutions of PART puzzles, for when one is opened.
play.py serves what `files` gives, and wasm/build.py writes it down."""

import base64
import json
from array import array
from pathlib import Path
import sys

PUZZLES = Path(__file__).resolve().parent.parent / "puzzles"
PART = 50  # library.js divides by it, too
ENDS = ["taken", "locked", "zugzwang"]
SQUARES = ["abcdefgh"[x] + str(y + 1) for y in range(8) for x in range(8) if (x + y) % 2 == 0]
BIT = {square: 1 << i for i, square in enumerate(SQUARES)}
# What the first collection calls differently.
OLD = {"pull": "lure", "quiet wait": "quiet move", "big final strike": "big strike"}


def sources(folder=PUZZLES):
    """collection.jsonl, then collection-2.jsonl, collection-3.jsonl and so on by their numbers: no file in git may have more than
    2 MB. While there is none of them, puzzles.json."""
    whole, parts = folder / "collection.jsonl", sorted(folder.glob("collection-*.jsonl"), key=lambda file: int(file.stem.partition("-")[2]))
    return [whole] * whole.exists() + parts or [folder / "puzzles.json"]


def read(files):
    """The puzzles in the order of their numbers."""
    found = []
    for file in files:
        text = file.read_text()
        if file.suffix == ".jsonl":
            found += [json.loads(line) for line in text.splitlines()]
        else:
            found += [p | {"id": str(p["id"]), "end": "locked" if p["locked"] else "taken", "types": [OLD.get(i, i) for i in p["ideas"]]} for p in json.loads(text)]
    found.sort(key=lambda p: int(p["id"]))
    for a, b in zip(found, found[1:]):
        if int(a["id"]) == int(b["id"]):
            raise ValueError(f"two puzzles have the number {a['id']}")
    return found


def pieces(fen):
    """{square: (side, whether it is a king)}"""
    return {item[-2:]: (field[0], len(item) == 3) for field in fen.split(":")[1:] for item in field[1:].split(",") if item}


def between(a, b):
    x, y = ord(b[0]) - ord(a[0]), int(b[1]) - int(a[1])
    return [chr(ord(a[0]) + i * x // abs(x)) + str(int(a[1]) + i * y // abs(y)) for i in range(1, abs(x))]


def threatens(board, side):
    """Whether this side could capture something if it had the move."""
    for square, (own, king) in board.items():
        for x, y in (1, 1), (1, -1), (-1, 1), (-1, -1):
            way = [chr(ord(square[0]) + i * x) + str(int(square[1]) + i * y) for i in range(1, 8)]
            way = [s for s in way if s in BIT]
            first = next((i for i, s in enumerate(way) if s in board), 9)
            if own == side and (king or first == 0) and first + 1 < len(way) and board[way[first]][0] != side and way[first + 1] not in board:
                return True
    return False


class Ply:
    """One move of a solution, with what tells the moment of a type from the others."""

    def __init__(self, at, move, board):
        self.at, self.move, self.before, self.white = at, move, board, at % 2 == 0
        path = move.replace("-", ":").split(":")
        side, self.king = board[path[0]]
        over = [s for a, b in zip(path, path[1:]) for s in between(a, b) if s in board and s != path[0]] if ":" in move else []
        self.takes, self.over, self.to = len(over), over, path[-1]
        self.crowned = not self.king and any(s[1] == ("8" if side == "W" else "1") for s in path)
        self.after = {s: p for s, p in board.items() if s != path[0] and s not in over} | {path[-1]: (side, self.king or self.crowned)}


def moment(kind, line):
    """The move in which a type can be seen, or None if that is the position at the end. Not exact, so an example may have none."""
    white, black = [p for p in line if p.white], [p for p in line if not p.white]
    most = max(p.takes for p in white)
    strike = [p for p in white if p.takes == most][-1]
    early, calm = [p for p in white if p.at < strike.at], [p for p in white if not p.takes]
    lost = [p for p in black if p.takes and p.at < strike.at]  # what Black takes before the strike
    if kind in ("lock", "own jailer", "walled-in king", "zugzwang", "zugzwang finish", "one against one"):
        return None
    if kind in ("quiet move", "quiet threat", "two quiet moves", "chase", "line shut", "fork (lyubki)"):
        return next(p for p in calm if p.at + 1 < len(line) and not line[p.at + 1].takes)
    if kind == "counter-combination":  # the quiet move of Black that offers a piece
        return next(p for p in black if not p.takes and [q.takes > 0 for q in line[p.at + 1:p.at + 3]] == [True, True])
    if kind == "free tempo":  # Black could make his capture before White's move, too
        return next(p for p in calm if p.at + 1 < len(line) and (then := line[p.at + 1]).takes and Ply(1, then.move, p.before).takes == then.takes and threatens(p.before, "B"))
    if kind in ("staircase of kings", "barrier"):  # the capture of the king that is taken at once
        return next(p for p in black if p.king and p.takes and p.at + 1 < len(line) and p.to in line[p.at + 1].over)
    if kind in ("tempo kept", "two tempi", "choice removed", "counter-blow", "arch"):
        return next(p for p in calm if threatens(p.before, "B"))
    if kind in ("new king", "phoenix", "two men crowned", "three men crowned", "crown delayed"):
        return [p for p in white if p.crowned][-1]
    if kind in ("king on a leash", "Turkish strike", "line opened to a king"):
        return [p for p in lost if p.king][-1]
    if kind in ("lure", "take away", "bridge", "recall", "there and back", "walk", "open hatch", "heel strike", "hole left by a gift", "two takers", "either way"):
        return lost[-1]
    if kind in ("firing square", "ambush", "king as bait"):
        return [p for p in early if p.king and not p.takes][-1]
    if kind in ("smaller capture", "capture in between"):
        return [p for p in early if p.takes][-1]
    if kind in ("crown refused", "not yet"):
        return early[0]
    single = {
        "breakthrough": lambda p: p.white and p.crowned and not p.takes,
        "king in mid-capture": lambda p: p.white and p.crowned and p.takes,
        "exact landing": lambda p: p.white and p.takes,
        "crowned and caught": lambda p: not p.white and p.crowned,
        "free crowning": lambda p: not p.white and p.crowned and not p.takes,
        "big gift": lambda p: not p.white and p.takes >= 3,
    }
    return next(filter(single[kind], line)) if kind in single else strike


def write(board):
    lists = (",".join(("K" if board[s][1] else "") + s for s in SQUARES if s in board and board[s][0] == side) for side in "WB")
    return "W:W{}:B{}".format(*lists)


def example(kind, puzzles):
    """A puzzle that shows the type: the position, the move, and where in the solution that is, as far as one can tell."""
    for p in puzzles[:12]:
        line, board = [], pieces(p["fen"])
        for at, move in enumerate(p["moves"]):
            line.append(Ply(at, move, board))
            board = line[-1].after
        try:
            # A zugzwang in the middle of a solution comes after a quiet move.
            x = moment("quiet move" if kind == "zugzwang" and p["end"] != "zugzwang" else kind, line)
        except (StopIteration, IndexError):
            continue
        return {"id": p["id"], "at": x.at, "fen": write(x.before), "move": x.move} if x else {"id": p["id"], "at": len(line), "fen": write(board)}
    return {"id": puzzles[0]["id"], "fen": puzzles[0]["fen"]}


def index(puzzles):
    def column(form, values):
        numbers = array(form, values)
        if sys.byteorder == "big":
            numbers.byteswap()
        return base64.b64encode(numbers.tobytes()).decode()

    # The numbers as runs, [first, last]: hardly any is missing.
    runs = []
    for number in (int(p["id"]) for p in puzzles):
        if runs and number == runs[-1][1] + 1:
            runs[-1][1] = number
        else:
            runs.append([number, number])
    boards = {p["id"]: pieces(p["fen"]) for p in puzzles}
    having = {}
    for p in sorted(puzzles, key=lambda p: (len(boards[p["id"]]) + 2 * p["length"], int(p["id"]))):  # the simplest ones first
        for kind in p["types"]:
            having.setdefault(kind, []).append(p)
    types = sorted(having)
    place, wide = {kind: i for i, kind in enumerate(types)}, len(types) + 31 >> 5
    white, black, kings, words = [], [], [], []
    for p in puzzles:
        board = boards[p["id"]]
        white.append(sum(BIT[s] for s, (side, _) in board.items() if side == "W"))
        black.append(sum(BIT[s] for s, (side, _) in board.items() if side == "B"))
        kings.append(sum(BIT[s] for s, (_, king) in board.items() if king))
        its = sum(1 << place[kind] for kind in p["types"])
        words += [its >> 32 * i & 0xFFFFFFFF for i in range(wide)]
    return {
        "runs": runs, "types": types, "examples": {kind: example(kind, having[kind]) for kind in types},
        "white": column("I", white), "black": column("I", black), "kings": column("I", kings), "words": column("I", words),
        "length": column("B", [p["length"] for p in puzzles]), "end": column("B", [ENDS.index(p["end"]) for p in puzzles]),
        "best": column("B", [bool(p.get("best")) for p in puzzles]),
        # 0 where nobody has estimated it.
        "rating": column("H", [p.get("rating", 0) for p in puzzles]),
        "score": column("H", [min(max(round(10 * p.get("score", 0)), 0), 65535) for p in puzzles]),
    }


def files(sources):
    """{name: content}: "index", "first" with the easiest puzzle, for who comes for the first time, and the parts "0", "1", ..."""
    puzzles, parts = read(sources), {}
    for p in puzzles:
        parts.setdefault(str(int(p["id"]) // PART), {})[p["id"]] = {k: p[k] for k in ("fen", "moves", "end", "answers", "rating", "by") if k in p}
    # The order "easiest first" of library.js begins with the same one.
    first = min(puzzles, key=lambda p: (p.get("rating") or 9999, p["length"], len(pieces(p["fen"])), int(p["id"])))["id"]
    return {"index": index(puzzles), "first": {first: parts[str(int(first) // PART)][first]}, **parts}
