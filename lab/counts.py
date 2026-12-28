"""Counts again what the README says about the board, the positions and three kings against one: python3 lab/counts.py

From the rules alone, without the engine and its tables, in about a minute. Nothing but Python is needed.
"""

from collections import Counter, defaultdict
from itertools import combinations
from math import prod

import films

# Steps up to the right and up to the left from a1, as (u, v).
SQUARES = [((f + r) // 2, (r - f) // 2) for r in range(8) for f in range(r % 2, 8, 2)]
STEPS = {"up-right": (1, 0), "up-left": (0, 1), "down-left": (-1, 0), "down-right": (0, -1)}


def name(square):
    u, v = square
    return "abcdefgh"[u - v] + str(u + v + 1)


def at(names):
    return frozenset(s for s in SQUARES if name(s) in names.split())


def off(square, step):
    return (square[0] + step[0], square[1] + step[1]) not in SQUARES


def turning():
    """The layouts of figure 1: a step up-right adds a, one up-left adds b, and a word of 32 bits is turned."""
    good = [(a, b) for a in range(32) for b in range(32) if len({(a * u + b * v) % 32 for u, v in SQUARES}) == 32]
    assert (1, 7) in good and all(a % 2 and b % 2 for a, b in good)
    # Who is off the board comes in on the other side: eight rows further, or eight files further and two rows back.
    assert all((u + 7 * v) % 32 == 0 for u, v in ((4, 4), (3, -5))) and abs(4 * -5 - 4 * 3) == 32
    home = {(28 + u + 7 * v) % 32: (u, v) for u, v in SQUARES}
    left = [(s, home[(28 + s[0] + 7 * s[1] + 7) % 32]) for s in SQUARES if off(s, STEPS["up-left"]) and name(s)[1] != "8"]
    print(f"turning 32 bits: {len(good)} of 1,024 pairs (a, b) give each square its own bit")
    print("  up-left and off the board:", ", ".join(f"{name(a)} comes in on {name(b)}" for a, b in left))


def shifting():
    """The same without turning: how wide the word is, and how many steps off the board still meet a square.

    a1 and h8 are 7a apart, g1 and a7 are 6b. So below 36 bits a is at most 4 and b at most 5, and nothing is left out here.
    """
    found = []
    for a in range(-6, 7):
        for b in range(-6, 7):
            bits = {(u, v): a * u + b * v for u, v in SQUARES}
            used = set(bits.values())
            if len(used) == 32:
                stray = sum(bits[s] + a * du + b * dv in used for s in SQUARES for du, dv in STEPS.values() if off(s, (du, dv)))
                found.append((max(used) - min(used) + 1, stray, abs(a), abs(b)))
    print(f"shifting: the narrowest layout has {min(found)[0]} bits and {min(found)[1]} stray steps,")
    clean = min(f for f in found if not f[1])
    print(f"  the narrowest without a stray step {clean[0]} bits, with steps of {clean[2]} and {clean[3]}")


def positions(most=12):
    """How many boards there are by the pieces of each side: the product of one factor for each square."""
    total = Counter({(0, 0): 1})
    # Nothing, white, black. A white man never stands on the last row, a black one never on the first.
    for squares, white, black in ((4, 2, 1), (24, 2, 2), (4, 1, 2)):
        for _ in range(squares):
            more = Counter()
            for (w, b), n in total.items():
                for key, ways in (((w, b), 1), ((w + 1, b), white), ((w, b + 1), black)):
                    if max(key) <= most:
                        more[key] += n * ways
            total = more
    by_hand = Counter()
    for n in (1, 2, 3):
        for squares in combinations(SQUARES, n):
            by_hand[n] += prod(3 if u + v in (0, 7) else 4 for u, v in squares)
    each = Counter()
    for (w, b), n in total.items():
        each[w + b] += n
    assert all(each[n] == by_hand[n] for n in by_hand)
    both = {n: sum(k for (w, b), k in total.items() if w and b and w + b == n) for n in range(2, 25)}
    print(f"positions with 1 to 24 pieces, up to 12 a side: {sum(each.values()) - 1:,}")
    print("  with both sides on the board:", ", ".join(f"{n} pieces {both[n]:,}" for n in range(2, 8)))
    print(f"  up to six pieces together {sum(both[n] for n in range(2, 7)):,}, all {sum(both.values()):,}")


RAYS = {s: [[(s[0] + du * n, s[1] + dv * n) for n in range(1, 8) if (s[0] + du * n, s[1] + dv * n) in SQUARES] for du, dv in STEPS.values()] for s in SQUARES}


def takes(at, own, other, taken=()):
    """Where a king on `at` can end a capture, and what it has taken. Who is taken stays until the end and blocks."""
    ends = set()
    for ray in RAYS[at]:
        hit = next((i for i, s in enumerate(ray) if s in own or s in other), None)
        if hit is None or ray[hit] in own or ray[hit] in taken:
            continue
        more, free = taken + (ray[hit],), []
        for s in ray[hit + 1 :]:
            if s in own or s in other:
                break
            free.append(s)
        # Where it can go on taking, it has to.
        further = [takes(s, own, other, more) for s in free]
        ends |= set().union(*further) if any(further) else {(s, frozenset(more)) for s in free}
    return ends


def moves(own, other):
    """The positions after each move of the side with the kings `own`, as (kings of the side to move, kings of the other)."""
    after = {(other - gone, own - {k} | {to}) for k in own for to, gone in takes(k, own - {k}, other)}
    if not after:
        for k in own:
            for ray in RAYS[k]:
                for s in ray:
                    if s in own or s in other:
                        break
                    after.add((other, own - {k} | {s}))
    return after


def solve():
    """The half-moves to the end with best play, backwards from the end, for up to three kings against one. Also the
    positions before each, and how many moves each has."""
    pairs = [(frozenset(k), frozenset((lone,))) for n in (1, 2, 3) for k in combinations(SQUARES, n) for lone in SQUARES if lone not in k]
    before, left, length = defaultdict(list), {}, {}
    for p in {p[::turn] for p in pairs for turn in (1, -1)}:
        after = moves(*p)
        left[p] = len(after)
        for q in after:
            before[q].append(p)
            if not q[0]:
                left[q] = 0  # taken
    ways = dict(left)
    d, new = 0, [p for p, n in left.items() if n == 0]
    while new:
        length |= dict.fromkeys(new, d)
        last, d, new = new, d + 1, []
        for q in last:
            for p in before[q]:
                left[p] -= 1
                # One move to a lost position wins. A position is lost when its last move leads to a won one.
                if p not in length and (length[q] % 2 == 0 or left[p] == 0):
                    length[p] = d
                    new.append(p)
    return length, before, ways


def three_kings(length):
    every = [(frozenset(k), frozenset((lone,))) for k in combinations(SQUARES, 3) for lone in SQUARES if lone not in k]
    for says, turn in (("the kings", 1), ("the lone king", -1)):
        found = Counter(length.get(p[::turn]) for p in every)
        print(f"three kings against one, {says} to move: {len(every):,} positions, {found.pop(None):,} never decided")
        print("  after so many half-moves:", dict(sorted(found.items())))
        if turn == 1:
            assert dict(sorted(found.items())) == films.ENDS and len(every) == films.EVERY
    drawn = [p for p in every if p not in length]
    print(f"  the kings to move and never won: {len(drawn):,}, with the lone king on the main road {sum(p[1] <= ROAD for p in drawn):,}")
    wave = {n: at(squares) for n, squares in films.WAVE.items()}
    kings = at("b2 d4 f6")
    assert set().union(*wave.values()) == set(SQUARES) - kings
    assert all(length[kings, frozenset((s,))] == n for n, squares in wave.items() for s in squares)
    # Kings do not know up from down: mirrored in the main road or turned round, a position is the same.
    ways = [lambda s: s, lambda s: (s[0], -s[1]), lambda s: (7 - s[0], -s[1]), lambda s: (7 - s[0], s[1])]
    look = lambda p, way: tuple(frozenset(map(way, side)) for side in p)
    assert all(length.get(look(p, way)[::turn]) == length.get(p[::turn]) for p in every for way in ways for turn in (1, -1))
    still = [sum(look(p, way) == p for p in every) for way in ways]
    print(f"  the four symmetries leave {still} positions as they are, so {sum(still) // 4:,} are really different")
    assert len({frozenset(look(p, way) for way in ways) for p in every}) * 4 == sum(still)


ROAD = at("a1 b2 c3 d4 e5 f6 g7 h8")
DOUBLE = at("a7 b6 c5 d4 e3 f2 g1"), at("b8 c7 d6 e5 f4 g3 h2")
TRIPLE = at("a3 b4 c5 d6 e7 f8"), at("c1 d2 e3 f4 g5 h6")
TRIANGLES = [at(squares) for squares in ("c5 f4 f6", "d6 e3 f6", "c5 f4 c3", "d6 e3 c3")]


def steps_left(kings, lone):
    """Petrov's steps still to go, as in figure 7. After the triangle, or with a king given, it is one."""
    held = lambda *lines: all(kings & line and not lone & line for line in lines)
    if len(kings) < 3 or kings in TRIANGLES and held(ROAD, *DOUBLE, *TRIPLE):
        return 1
    return 2 if held(ROAD, *DOUBLE) else 3 if held(ROAD) else 4


def principle(length, before, ways):
    """In how many half-moves the kings can force the next of Petrov's steps, or a later one, from every won position."""
    todo = {}
    for (own, other), d in length.items():
        kings, lone = (own, other) if d % 2 else (other, own)
        if len(lone) < 2:  # the kings are the side that wins
            todo[own, other] = steps_left(kings, lone) if d else 0
    most = {}
    for step in (4, 3, 2, 1):
        reached = {p for p, n in todo.items() if n < step}
        left, new, d = {}, list(reached), 0
        while new:
            last, new, d = new, [], d + 1
            for q in last:
                for p in before[q]:
                    if p in todo and p not in reached:
                        left[p] = left.get(p, ways[p]) - 1
                        if length[p] % 2 or left[p] == 0:
                            reached.add(p)
                            new.append(p)
                            if todo[p] == step:
                                most[step] = d
        assert len(reached) == len(todo)
    print(f"Petrov's steps in all {sum(map(bool, todo.values())):,} won positions with up to three kings against one:")
    print(f"  the next one can be forced within {list(most.values())} half-moves, together {sum(most.values())}; the longest win has {max(length.values())}")


if __name__ == "__main__":
    turning()
    shifting()
    positions()
    length, before, ways = solve()
    three_kings(length)
    principle(length, before, ways)
