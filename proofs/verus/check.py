#!/usr/bin/env python3
"""Checks that the proofs here are about the engine, and runs Verus on them.

    check.py            compare the text, then verify
    check.py --text     compare the text only
    check.py --bugs     plant bugs into the engine's functions and see that Verus rejects each

The files `game.rs`, `bitboard.rs`, `tables.rs`, `moves.rs`, `board.rs`, `movegen.rs` and `paths.rs` hold functions of the engine word
for word, with proof text between them. Marks tell the two apart:

    //@{ ... //@}       lines of proof text
    /*@*/ ... /*@*/     proof text within a line
    /*+ ... */          text of the engine that Verus cannot read

Without the first two and with the third put back, every function, constant and type has to be in the engine's file of the
same name, token by token. Only comments may differ. A change of the engine that is not repeated here is an error. So is
a change of the rules that has not been translated into Lean, see `to_lean.py`.

Verus is taken from $VERUS or the PATH.
"""

import os
import re
import shutil
import subprocess
import sys
import tempfile
from concurrent.futures import ThreadPoolExecutor
from pathlib import Path

import to_lean

HERE = Path(__file__).resolve().parent
ENGINE = HERE.parent.parent / "shashki" / "src"
VERSION = "0.2026.12.13.c2ee748"
SHARED = ["game.rs", "bitboard.rs", "tables.rs", "moves.rs", "board.rs", "movegen.rs", "paths.rs"]

HELP = """
What to do: the proofs hold the functions of these files word for word, so that an engine that changes takes its proof
with it. After a change in shashki/src/NAME.rs
  1. make the same change in proofs/verus/NAME.rs, and leave what stands between //@{ and //@} and between /*@*/ marks;
  2. run proofs/verus/check.py with Verus, which proofs/README.md tells how to get, and mend the proof if it fails.
If you cannot do the second, say so in the pull request."""

# What is taken on trust, as the number of times each word may occur. Anything new has to be added here by hand.
TRUSTED = {
    "external_body": {"tables.rs": 1, "moves.rs": 1},
    "assume_specification": {"tables.rs": 1, "moves.rs": 1},
    "uninterp": {"tables.rs": 1},
    "assume": {},
    "admit": {},
    "axiom": {},
    "external": {},
    "external_fn_specification": {},
    "external_type_specification": {},
    "exec_allows_no_decreases_clause": {},
    "assume_termination": {},
    "truncate": {},
}

# Functions of the engine's files that nothing is proved about: they print and convert. Without this list a function could
# lose its proof unnoticed. Anything new has to be added here by hand.
UNPROVED = {
    "game.rs: impl Draw, fn text",
    "game.rs: fn draw",
    "game.rs: fn result",
    "bitboard.rs: fn step",
    "bitboard.rs: fn square_name",
    "bitboard.rs: fn parse_square",
    "moves.rs: impl Move, fn is_capture",
    "moves.rs: impl Move, fn is_none",
    "moves.rs: impl Move, fn from_to",
    "moves.rs: impl core::fmt::Display for Move, fn fmt",
    "moves.rs: impl core::fmt::Debug for Move, fn fmt",
    "moves.rs: impl Default for MoveList, fn default",
    "moves.rs: impl core::fmt::Debug for MoveList, fn fmt",
    "board.rs: impl Board, fn piece_count",
    "board.rs: impl Board, fn flipped",
}

# The one place where the proof runs code of its own: it says that Rust stops at a full list.
RUNNING = ["moves.rs: if self . len > = MAX_MOVES { a_full_list_stops_here ( ) ;"]

TOKEN = re.compile(r"""\s+|//[^\n]*|/\*.*?\*/|r?"(?:\\.|[^"\\])*"|'(?:\\.|[^'\\])'|'?\w+|[^\w\s]""", re.S)
OPEN, CLOSE = "([{", ")]}"


def tokens(text):
    """Tokens without space and comments."""
    out = []
    for m in TOKEN.finditer(text):
        t = m.group()
        if not t.isspace() and not t.startswith(("//", "/*")):
            out.append(t)
    return out


def engine_text(text, name):
    """Takes the proof text out of a file of proofs."""
    lines, inside = [], False
    for number, line in enumerate(text.split("\n"), 1):
        mark = line.strip()
        # `exec//@}` ends a block in the middle of an item.
        if mark == "//@{":
            assert not inside, f"{name}:{number}: //@{{ within //@{{"
            inside = True
        elif mark.endswith("//@}"):
            assert inside, f"{name}:{number}: //@}} without //@{{"
            inside = False
        elif not inside:
            lines.append(line)
    assert not inside, f"{name}: a block is not closed"
    parts = "\n".join(lines).split("/*@*/")
    assert len(parts) % 2, f"{name}: odd number of /*@*/"
    text = "".join(parts[::2])
    return re.sub(r"/\*\+(.*?)\*/", r"\1", text, flags=re.S)


def running_code(text, name):
    """Code in the `//@{` blocks of function bodies that would run; proof text does not."""
    out = []
    for block in re.findall(r"^[ \t]*//@\{\n(.*?)//@\}", text, re.S | re.M):
        t, i = tokens(block), 0
        while i < len(t):
            word = t[i]
            if word == "#":
                i = skip_group(t, i + 1)
            elif word in ("pub", "spec", "impl", "uninterp", "exec", "fn") or t[i : i + 2] == ["proof", "fn"]:
                break  # items of their own, which only run if something else calls them
            elif word in ("requires", "ensures", "invariant", "decreases"):
                break  # up to the body
            elif word == "proof":
                i = skip_group(t, i + 1)
            elif word in ("assert", "broadcast", "hide", "reveal") or t[i : i + 2] == ["let", "ghost"]:
                while t[i] != ";" and t[i : i + 2] != ["by", "{"]:
                    i = skip_group(t, i) if t[i] in OPEN else i + 1
                i = skip_group(t, i + 1) if t[i] == "by" else i + 1
            else:
                out.append(f"{name}: {' '.join(t[i:i + 12])}")
                break
    return out


def skip_group(t, i):
    """The index after the group of brackets that starts at `i`."""
    depth = 0
    while True:
        depth += (t[i] in OPEN) - (t[i] in CLOSE)
        i += 1
        if depth == 0:
            return i


def items(t, where=()):
    """Items as (path, tokens). Those of `impl`, `trait` and `mod` blocks are listed one by one."""
    out, i = [], 0
    while i < len(t):
        start = i
        while t[i] == "#":
            i = skip_group(t, i + 1 + (t[i + 1] == "!"))
        head = i
        is_value = any(w in ("const", "static", "use") for w in t[i : i + 3]) and "fn" not in t[i : i + 4]
        while t[i] != ";" and (t[i] != "{" or is_value):
            i = skip_group(t, i) if t[i] in OPEN else i + 1
        if t[i] == "{" and t[head] in ("impl", "trait", "mod") or t[head : head + 2] == ["pub", "trait"]:
            end = skip_group(t, i)
            path = where + (" ".join(t[start:i]),)
            out.append((path, ()))
            out += items(t[i + 1 : end - 1], path)
            i = end
        else:
            i = skip_group(t, i) if t[i] == "{" else i + 1
            out.append((where, tuple(t[start:i])))
    return out


def short(item):
    path, body = item
    words = " ".join(body or (path[-1],))
    name = re.search(r"\b(?:(?:fn|static|struct|enum|type) \w+|const (?!fn)\w+)", words)
    return (f"{path[-1]}, " if path and body else "").replace(" : : ", "::") + (name.group() if name else words[:60])


def difference(mine, theirs):
    """The first place where two items differ, with some words around it."""
    at = next((i for i, (a, b) in enumerate(zip(mine, theirs)) if a != b), min(len(mine), len(theirs)))
    return "".join(f"\n    {who} ... {' '.join(t[max(at - 8, 0):at + 8])} ..." for who, t in (("engine:", theirs), ("proofs:", mine)))


def compare(files):
    """Compares with the engine; returns the functions of the engine that have no proof here."""
    bad, uncovered, covered = [], [], 0
    for name in SHARED:
        here = engine_text(files[name], name)
        body = re.search(r"\bverus!\s*\{(.*)\}\s*// verus!\s*$", here, re.S)
        outside = tokens(here[: body.start()])
        if outside and [x for x in items(outside) if x[1][0] != "use"]:
            bad.append(f"{name}: text before `verus!`")
        mine = items(tokens(body.group(1)))
        theirs = items(tokens((ENGINE / name).read_text()))
        known, named, differs = set(theirs), {short(x): x for x in theirs}, set()
        for item in mine:
            if item not in known:
                other = named.get(short(item))
                if other:
                    differs.add(other)
                    bad.append(f"{name}: not as in the engine: {short(item)}{difference(item[1], other[1])}")
                else:
                    bad.append(f"{name}: not in the engine: {short(item)}")
        covered += sum("fn" in body for _, body in mine)
        seen = set(mine) | differs
        for path, body in theirs:
            if "fn" in body and (path, body) not in seen and not any("mod tests" in p for p in path):
                uncovered.append(f"{name}: {short((path, body))}")
    for name in SHARED:
        bad += [f"code that runs in a proof block: {x}" for x in running_code(files[name], name) if x not in RUNNING]
    for word, places in TRUSTED.items():
        for name, text in files.items():
            n = tokens(text).count(word)
            if n != places.get(name, 0):
                bad.append(f"{name}: `{word}` occurs {n} times, not {places.get(name, 0)}")
    return bad, uncovered, covered


def verus():
    path = os.environ.get("VERUS") or shutil.which("verus")
    if not path:
        sys.exit("No Verus: set VERUS to the program or add it to the PATH, see ../README.md")
    version = subprocess.run([path, "--version"], capture_output=True, text=True).stdout
    if VERSION not in version:
        print(f"Warning: the proofs are written for Verus {VERSION}. This is another version:\n{version}")
    return path


def verify(program, folder):
    run = subprocess.run([program, "main.rs"], cwd=folder, capture_output=True, text=True)
    text = run.stdout + run.stderr
    found = re.search(r"verification results:: (\d+) verified, (\d+) errors", text)
    return run.returncode == 0 and bool(found) and found.group(2) == "0", found, text


# Bugs to plant: file, engine text, text with the bug.
BUGS = [
    ("tables.rs", "behind < 32 && occ & (1 << behind) == 0", "behind < 32", "a king jumps onto an occupied square"),
    ("tables.rs", "t = neighbour(t, dir);\n            //@{", "t = 32;\n            //@{", "kings slide one square only"),
    ("tables.rs", "offset: next as u32, magic", "offset: next as u32 + 1, magic", "a line reads the entries of the next one"),
    ("tables.rs", "0x01820504, 0x0300400D", "0x01820504, 0x0300400C", "a wrong multiplier"),
    ("bitboard.rs", "!(FILE_A | FILE_H | RANK_1 | RANK_8)", "!(FILE_A | RANK_1 | RANK_8)", "jumps wrap around the board"),
    ("moves.rs", "(to as u64) << 37", "(to as u64) << 36", "two squares share a bit in a packed move"),
    ("moves.rs", "unsafe { self.moves.get_unchecked(..self.len)", "unsafe { self.moves.get_unchecked(..self.len + 1)", "reading memory that was not written"),
    ("board.rs", "let kings = (self.kings & keep & !from)", "let kings = (self.kings & !from)", "a captured king leaves its mark"),
    ("movegen.rs", "let targets = self.enemy & INNER & !captured;", "let targets = self.enemy & INNER;", "a man takes a piece twice"),
    ("movegen.rs", "jump!(rotate_right, 1, 1);\n        //@{", "\n        //@{", "a man forgets one direction in a series"),
    ("movegen.rs", "if land & S::PROMOTION != 0 {", "if land & S::PROMOTION == 1 {", "a man does not go on as a king"),
    ("movegen.rs", "let other = line ^ 1;\n        let targets", "let other = line;\n        let targets", "a new king looks along the wrong line"),
    ("movegen.rs", "let free = self.enemy & !captured;", "let free = self.enemy;", "a king takes a piece twice"),
    ("movegen.rs", "if ahead != 0 {\n            stopped = false;", "if ahead != 0 {", "a king may stop before the next piece on its line"),
    ("movegen.rs", "occ: occ & !(1 << from), enemy, list", "occ, enemy, list", "the capturing piece blocks itself"),
    ("movegen.rs", "let continues = union(origins) | S::PROMOTION;", "let continues = union(origins);", "a single jump to the last rank makes no king"),
    ("movegen.rs", "[(25, 18), (31, 30), (7, 14), (1, 2)]", "[(25, 18), (31, 30), (7, 14), (1, 3)]", "a wrong origin in the table of jumps"),
    ("movegen.rs", "(men.rotate_left(7) & empty & !FILE_H,", "(men.rotate_left(7) & empty,", "quiet moves wrap around the board"),
    ("movegen.rs", "if captures::<S>(b, list) {\n        return true;\n    }", "captures::<S>(b, list);", "quiet moves although there is a capture"),
    ("movegen.rs", "has_quiet::<S>(b) || has_capture::<S>(b)", "has_quiet::<S>(b)", "no moves although there is a capture"),
    ("movegen.rs", "if captured.count_ones() >= 4 && self.list", "if captured.count_ones() >= 5 && self.list", "a capture of four pieces is listed twice"),
    ("movegen.rs", "return list.len() as u64 + counted as u64;", "return list.len() as u64;", "single jumps are not counted"),
    ("movegen.rs", "let mut n = l.count_ones() + r.count_ones();", "let mut n = l.count_ones() + l.count_ones();", "a wrong count of quiet moves"),
    ("paths.rs", "if !must_go_on || self.can_jump(crowned, after, land) {", "if self.can_jump(crowned, after, land) || true {", "a text ends where the king has to go on, as it once did"),
    ("paths.rs", "king == self.king_after && accept(path)", "accept(path)", "a text that leads to a man where the move makes a king"),
    ("game.rs", "if seen >= 3 {", "if seen >= 2 {", "a position seen twice is a draw"),
    ("game.rs", "material(&history[n - 2 - unchanged])", "material(&history[n - 1 - unchanged])", "the unchanged count starts at the last position"),
    ("game.rs", "if p.quiet_plies >= DRAW_PLIES {", "if p.quiet_plies > DRAW_PLIES {", "one king move too many"),
    ("game.rs", "moves_in(history, mover, true) >= 5", "moves_in(history, mover, true) >= 4", "four moves in the five-move ending"),
    ("game.rs", "total(&history[n - 1 - k]) == pieces", "total(&history[n - 1 - k]) >= pieces", "the moves before a capture count"),
    ("game.rs", "if history[n - 1 - k].side == side {", "if history[n - 1 - k].side != side {", "the lone king's moves are counted"),
    ("game.rs", "wk >= 3 && b == 1 && bk == 1", "wk >= 2 && b == 1 && bk == 1", "two kings count as three"),
    ("game.rs", "lone_limit(w, b, wk, bk, p.board.black & MAIN_ROAD != 0)", "lone_limit(w, b, wk, bk, p.board.white & MAIN_ROAD != 0)", "the long diagonal is looked for on the wrong side"),
    ("game.rs", "if three_kings(&p, mover) && moves_in", "if limit(&p, mover) != 5 && three_kings(&p, mover) && moves_in", "no 15-move count while the lone king is on the long diagonal"),
    ("game.rs", "if !legal_moves(p, &mut replies) {\n        return false;", "if !legal_moves(p, &mut replies) {\n        return true;", "a lone king that need not take counts as caught"),
]


def function_at(folder, name, line):
    """The function around a line of a file."""
    path = Path(folder) / Path(name).name
    if not path.exists():
        return name
    names = re.findall(r"\b(?:fn|static) (\w+)", "\n".join(path.read_text().split("\n")[: int(line)]))
    return f"{path.name}, {names[-1]}"


def plant(files, program):
    def one(bug):
        name, right, wrong, what = bug
        if files[name].count(right) != 1:
            return f"NOT PLANTED {what}: its place occurs {files[name].count(right)} times", False
        with tempfile.TemporaryDirectory() as folder:
            for other, text in files.items():
                (Path(folder) / other).write_text(text.replace(right, wrong) if other == name else text)
            fine, found, text = verify(program, folder)
            if fine:
                return f"NOT FOUND   {what}", False
            reason = re.search(r"^error: (.*)\n +--> (.*?):(\d+)", text, re.M)
            if not reason or not (found or "simplifies to" in reason.group(1)):
                return f"NOT CHECKED {what}: {re.search(r'error.*', text).group()}", False
            return f"rejected    {what}: {reason.group(1)} ({function_at(folder, *reason.groups()[1:])})", True

    with ThreadPoolExecutor(3) as pool:
        results = list(pool.map(one, BUGS))
    for line, _ in results:
        print(line)
    good = sum(ok for _, ok in results)
    print(f"{good} of {len(BUGS)} bugs rejected")
    return good == len(BUGS)


def main():
    files = {p.name: p.read_text() for p in sorted(HERE.glob("*.rs"))}
    bad, uncovered, covered = compare(files)
    if not to_lean.is_current():
        bad.append("../Shashki/VerusRules.lean is not the translation of rules.rs: run to_lean.py and `lake build`")
    bad += [f"{x} has no proof here: add one, or the function to UNPROVED in check.py" for x in uncovered if x not in UNPROVED]
    for name, right, _, what in BUGS:
        if (n := files[name].count(right)) != 1:
            bad.append(f"{name}: the text for a planted bug occurs {n} times, not once; correct it in BUGS in check.py: {what}")
    if bad:
        sys.exit("\n".join(bad) + "\n" + HELP)
    print(f"{covered} functions are those of the engine, token by token. Without a proof here:")
    for line in uncovered:
        print(f"  {line}")
    if "--text" in sys.argv:
        return
    program = verus()
    if "--bugs" in sys.argv:
        sys.exit(not plant(files, program))
    fine, found, text = verify(program, HERE)
    if not fine:
        sys.exit(text)
    print(found.group())


if __name__ == "__main__":
    main()
