"""Draws the moving pictures of the README into assets/, light and dark: python3 lab/films.py

Each is one SVG file moved by CSS alone. For readers who ask their system for less motion it stands still, on a position
worth looking at. The games stand here as they were played, so that a picture can be checked and drawn again.
"""

import math

from charts import ASSETS, FONT, THEMES

BOARD = dict(light="#d4b895", dark="#606c38", gold="#ffc668")
MONO = "ui-monospace,SFMono-Regular,Menlo,Consolas,Liberation Mono,monospace"
CROWN = "M-13.5 8.5L-16-8.5-7.4-2.4 0-13.5 7.4-2.4 16-8.5 13.5 8.5Z"

# Champion 6 (White, the options of the website) against the hand-written evaluation, 100,000 positions a move, 16 MB hash,
# no tables, 27 December 2026: one of 16 games, of which champion 6 won 15 and drew one. The scores are what each of them
# said about White in the position before the move, `9999` for a win it had found; both were asked in every position.
GAME = (
    "c3-b4 f6-g5 b4-a5 g5-h4 a3-b4 d6-c5 b4:d6 c7:e5 a5:c7 d8:b6 b2-c3 e7-d6 a1-b2 f8-e7 g3-f4 e5:g3 h2:f4 d6-c5 b2-a3 e7-d6 "
    "c3-b4 b6-a5 f4-e5 d6:f4 b4:d6 a7-b6 e3:g5 h4:f6 d2-e3 h6-g5 a3-b4 a5:c3 e3-f4 g5:e3 f2:d4:b2 b6-a5 c1-d2 g7-h6 b2-c3 h6-g5 "
    "d2-e3 g5-h4 e3-d4 h8-g7 g1-f2 f6-g5 d4-e5 g7-f6 e5:g7 g5-f4 g7-f8 b8-a7 d6-c7 a5-b4 c3:a5 f4-e3 f2:d4 h4-g3 f8-c5 a7-b6 "
    "c5:a7 g3-h2 a7-c5 h2-g1 e1-f2 g1:e3 d4:f2"
).split()
NETWORK = [
    None, None, -12, -7, 6, 3, 100, 98, 100, 116, 147, 143, 167, 145, 188, 129, 129, 196, 194, 194, 216, 187, 217, 236, 269, 228,
    192, 308, 225, 246, 308, 167, 301, 196, 196, 301, 355, 363, 378, 421, 418, 452, 452, 466, 474, 9999, 9999, 9999, 444, 9999,
    9999, 9999, 9999, 9999, 9999, 9999, 476, 9999, 9999, 9999, 9999, 9999, 9999, 9999, 9999, 9999, 9999,
]  # fmt: skip
BY_HAND = [
    None, None, 1, 0, -2, -2, 3, -1, -2, 1, 3, -1, 1, 2, 5, 14, 10, 6, 10, 10, 18, 6, 11, 70, 21, 84, 97, 97, 99, 80, 87, 9, 21,
    77, 85, 84, 104, 96, 116, 119, 97, 104, 115, 201, 312, 219, 308, 426, 521, 511, 641, 9999, 9999, 9999, 9999, 9999, 9999, 9999,
    9999, 9999, 9999, 9999, 9999, 9999, 9999, 9999, 9999,
]  # fmt: skip

# Champion 6 as above, without tables, against a lone king moved by the exact tables, 27 December 2026.
PETROV = (
    "d6-e5 f8-a3 d8-g5 a3-f8 a7-e3 f8-b4 g5-f4 b4-a5 e5-b2 a5-b4 b2-f6 b4-a5 e3-c5 a5-d8 f6-h4 d8-a5 f4-c7 a5:d8 c5-e7 d8:f6 h4:e7"
).split()

# Two kings and two men against a lone king moved by the exact tables, W:WKc1,Kd2,g3,f4:BKa3, 100,000 positions a move, 28 December
# 2026: champion 6 before the research on endings and after it. The shortest win takes 15. Picked out of 360 as an example of what
# went wrong; on average the difference is much smaller (`lab/endings`).
RACE = [
    (
        "f4-g5 a3-d6 g5-f6 d6:h2 f6-g7 h2-b8 d2-e3 b8-a7 e3-g1 a7-b8 c1-e3 b8-e5 g7-h8 e5-h2 h8-b2 h2-c7 g1-h2 c7-d8 h2-f4 d8-a5 f4-d6 "
        "a5-d8 b2-c3 d8-a5 d6-b4 a5-c7 e3-b6 c7:a5 c3-e1 a5:c3 e1:b4"
    ).split(),
    "d2-c3 a3-c5 f4-g5 c5-b6 c3-f6 b6-c7 c1-f4 c7-d8 g3-h4 d8-a5 f4-c7 a5:d8 g5-h6 d8:g5 h4:f6".split(),
]

# Three white kings on b2, d4 and f6, White to move: the squares where a lone king has lost after so many half-moves, both
# sides at their best. And of all 143,840 positions of three kings against one with White to move, how many end after so many;
# the other 11,600 never do. Counted from the rules by `python3 lab/counts.py`, 28 December 2026, and the same in the tables.
WAVE = {
    1: "a1 b6 c5 e3 e7 f2 g5 g7", 3: "h8", 5: "a7 c3 e5 g1", 7: "f8 h6", 11: "a5 e1", 17: "b4 d2 d8 h4",
    21: "b8 c7 d6 f4 g3 h2", 23: "a3 c1",
}  # fmt: skip
ENDS = {1: 56848, 3: 17402, 5: 6602, 7: 6000, 9: 2092, 11: 2528, 13: 2012, 15: 4720, 17: 7272, 19: 8164, 21: 10468, 23: 7264, 25: 868}
EVERY = 143840

# Squares by the number of their bit, as in shashki/src/bitboard.rs.
BITS = {
    21: "b8", 15: "d8", 9: "f8", 3: "h8", 20: "a7", 14: "c7", 8: "e7", 2: "g7", 13: "b6", 7: "d6", 1: "f6", 27: "h6",
    12: "a5", 6: "c5", 0: "e5", 26: "g5", 5: "b4", 31: "d4", 25: "f4", 19: "h4", 4: "a3", 30: "c3", 24: "e3", 18: "g3",
    29: "b2", 23: "d2", 17: "f2", 11: "h2", 28: "a1", 22: "c1", 16: "e1", 10: "g1",
}  # fmt: skip


def at(square):
    return ord(square[0]) - 97, int(square[1]) - 1


def start():
    rows = {"W": range(3), "B": range(5, 8)}
    return {((r & 1) + 2 * i, r): c + "m" for c, rs in rows.items() for r in rs for i in range(4)}


def step(board, move):
    """Plays a move. Returns the squares it passes, the pieces taken, and at which of the squares a man is crowned."""
    way = [at(s) for s in move.replace("-", ":").split(":")]
    piece, taken, crowned = board.pop(way[0]), [], None
    for i, (a, z) in enumerate(zip(way, way[1:])):
        dx, dy = (1 if z[k] > a[k] else -1 for k in (0, 1))
        between = [(a[0] + dx * n, a[1] + dy * n) for n in range(1, abs(z[0] - a[0]))]
        taken += [s for s in between if s in board and s not in taken]
        if piece[1] == "m" and z[1] == (7 if piece[0] == "W" else 0):
            piece, crowned = piece[0] + "k", i + 1
    for s in taken:
        del board[s]
    board[way[-1]] = piece
    return way, taken, crowned


class Film:
    """An SVG with a clock. What moves gets a list of (second, css), held between equal entries."""

    def __init__(self, theme, height, label):
        self.c, self.height, self.label = THEMES[theme] | BOARD, height, label
        self.parts, self.css, self.names, self.seconds = [], [], 0, 0
        self.add(f'<rect width="820" height="{height}" rx="8" fill="{self.c["paper"]}"/>')

    def add(self, *parts):
        self.parts += parts

    def text(self, x, y, text, color="ink", size=13, anchor="start", weight=400, font=""):
        family = f' font-family="{MONO}" xml:space="preserve"' if font else ""
        self.add(f'<text x="{x:g}" y="{y:g}" fill="{self.c.get(color, color)}" font-size="{size}" text-anchor="{anchor}" font-weight="{weight}"{family}>{text}</text>')

    def moves(self, frames, still, inside, extra=""):
        """`inside` in a group that follows `frames`, or stands at `still`."""
        self.names += 1
        name = f"a{self.names}"
        shown = []
        for t, css in frames:
            line = f"{100 * t / self.seconds:.2f}%{{{css}}}"
            if not shown or shown[-1] != line:
                shown.append(line)
        self.css.append(f"@keyframes {name}{{{''.join(shown)}}}#{name}{{{still};animation-name:{name}}}")
        return f'<g id="{name}" class="m"{extra}>{inside}</g>'

    def shows(self, spans, inside, still=False, fade=0.25):
        """Visible only during `spans` of seconds."""
        frames = [(0, "opacity:0")] if not any(a <= 0 for a, _ in spans) else [(0, "opacity:1")]
        for a, z in spans:
            if a > 0:
                frames += [(a, "opacity:0"), (a + fade, "opacity:1")]
            if z < self.seconds:
                frames += [(z, "opacity:1"), (z + fade, "opacity:0")]
        frames.append((self.seconds, frames[-1][1]))
        self.add(self.moves(frames, f"opacity:{int(still)}", inside))

    def board(self, x, y, side):
        self.side, self.x, self.y = side, x, y
        light = "".join(f"M{c * side} {(7 - r) * side}h{side}v{side}h-{side}z" for r in range(8) for c in range(8) if (c + r) % 2)
        self.add(f'<g transform="translate({x} {y})"><rect width="{8 * side}" height="{8 * side}" rx="4" fill="{self.c["dark"]}"/><path d="{light}" fill="{self.c["light"]}"/></g>')
        for i in range(8):
            self.text(x + (i + 0.5) * side, y + 8 * side + 16, "abcdefgh"[i], "soft", 11, "middle")
            self.text(x - 8, y + (7.5 - i) * side + 4, i + 1, "soft", 11, "end")
        big = side / 60
        self.add(
            "<defs>",
            *(
                f'<g id="{name}"><circle cy="{3 * big:.1f}" r="{24 * big:.1f}" opacity=".25"/><circle r="{24 * big:.1f}" fill="{fill}"/>'
                f'<circle r="{18 * big:.1f}" fill="none" stroke="{ring}" stroke-width="{2 * big:.1f}"/></g>'
                for name, fill, ring in (("W", "#f8f4e8", "#d4b895"), ("B", "#2a2725", "#8a7a55"))
            ),
            f'<path id="k" d="{CROWN}" transform="scale({big:.2f})" fill="#b9780f" stroke="#b9780f" stroke-width="2" stroke-linejoin="round"/></defs>',
        )

    def centre(self, square):
        return self.x + (square[0] + 0.5) * self.side, self.y + (7.5 - square[1]) * self.side

    def play(self, board, moves, begin, slot, still, glide=0.34, hop=0.26, end=4.0, pace=None):
        """Plays `moves` on the board. Returns when each of them begins and the end of the last. `still` is the number of
        moves already played in the picture without motion."""
        times, t = [], begin
        for i, m in enumerate(moves):
            times.append(t)
            t += (pace or {}).get(i, slot) + hop * (m.count(":") - 1 if ":" in m else 0)
        self.seconds = t + end
        pieces = {s: dict(kind=k, at=[(0, s)], still=s, gone=None, crown=None) for s, k in board.items()}
        every = list(pieces.values())
        for i, (m, t0) in enumerate(zip(moves, times)):
            way, taken, crowned = step(board, m)
            p, one = pieces.pop(way[0]), glide if len(way) == 2 else hop
            for n, (a, z) in enumerate(zip(way, way[1:])):
                p["at"] += [(t0 + n * one, a), (t0 + (n + 1) * one, z)]
            if crowned:
                p["crown"] = (t0 + crowned * one, i)
            for s in taken:
                pieces.pop(s)["gone"] = (t0 + (len(way) - 1) * one, i)
            pieces[way[-1]] = p
            if i < still:
                p["still"] = way[-1]
        place = lambda s: "transform:translate({:g}px,{:g}px)".format(*self.centre(s))
        # In the order in which they are taken, so that a piece that takes lies above.
        for p in sorted(every, key=lambda p: p["gone"] or (self.seconds, 0)):
            crown = '<use href="#k"/>' if p["kind"][1] == "k" else ""
            if p["crown"]:
                t0, i = p["crown"]
                crown = self.moves([(0, "opacity:0"), (t0, "opacity:0"), (t0 + 0.15, "opacity:1"), (self.seconds, "opacity:1")], f"opacity:{int(i < still)}", '<use href="#k"/>')
            inside = f'<use href="#{p["kind"][0]}"/>{crown}'
            if p["gone"]:
                t0, i = p["gone"]
                inside = self.moves([(0, "opacity:1"), (t0, "opacity:1"), (t0 + 0.2, "opacity:0"), (self.seconds, "opacity:0")], f"opacity:{int(i >= still)}", inside)
            path = p["at"] + [(self.seconds, p["at"][-1][1])]
            self.add(self.moves([(t, place(s)) for t, s in path], place(p["still"]), inside))
        return times, t

    def svg(self):
        style = (
            f".m{{animation:{self.seconds:.2f}s ease-in-out infinite}}{''.join(self.css)}"
            "@media(prefers-reduced-motion:reduce){.m{animation:none!important}}"
        )
        # An id outranks a class: the name set for `#a1` holds beside the `animation` of `.m`, and only `!important` stops it.
        head = (
            f'<svg xmlns="http://www.w3.org/2000/svg" width="820" height="{self.height}" viewBox="0 0 820 {self.height}" role="img" '
            f'aria-label="{self.label}" font-family="{FONT}"><title>{self.label}</title><style>{style}</style>'
        )
        return head + "".join(self.parts) + "</svg>\n"

    def save(self, name):
        (ASSETS / name).write_text(self.svg())


def points(score):
    """Expected points in percent, as shashki/src/score.rs defines the scale."""
    return 100 / (1 + math.exp(-score / 100))


def two_opinions(theme):
    f = Film(theme, 500, "A game on the board, and beside it how sure champion 6 and the hand-written rules are that White wins")
    f.text(24, 34, "One game, two opinions", size=18, weight=600)
    f.text(24, 56, "White: champion 6. Black: the hand-written rules it all began with. Each looks at 100,000 positions a move.", "soft")
    f.board(40, 80, 46)
    slot = 0.72
    times, last = f.play(start(), GAME, 1.2, slot, still=6)

    left, right, top, base = 486, 790, 112, 430
    x = lambda i: left + (right - left) * i / (len(GAME) - 1)
    y = lambda p: base - (base - top) * (p - 40) / 60
    line = lambda scores: "M" + "L".join(f"{x(i):.1f} {y(points(s)):.1f}" for i, s in enumerate(scores) if s is not None)
    f.text(left - 34, 92, "Points White can expect, in percent", "soft", 12)
    grid = lambda x0, x1, up: "".join(f'<path d="M{x0} {y(p) - up:.1f}H{x1}" stroke="{f.c["axis" if p == 50 else "grid"]}"/>' for p in (50, 75, 100))
    f.add(grid(left, right, 0))
    f.add(f'<path d="{line(BY_HAND)}" fill="none" stroke="{f.c["other"]}" stroke-width="2" stroke-linejoin="round"/>')
    f.add(f'<path d="{line(NETWORK)}" fill="none" stroke="{f.c["bar"]}" stroke-width="2.5" stroke-linejoin="round"/>')
    # A sheet of paper over what is still to come. The graph shows through it, so the picture is whole at every moment.
    sheet = f'<rect x="0" y="0" width="{right - left + 8}" height="{base - top + 8}" fill="{f.c["paper"]}" opacity=".82"/>{grid(0, right - left, top - 4)}<path d="M0 0V{base - top + 4}" stroke="{f.c["ink"]}" stroke-width="1"/>'
    shift = lambda i: f"transform:translate({x(i) - left:.1f}px,0)"
    frames = [(0, shift(0))] + [(t, shift(i)) for i, t in enumerate(times)] + [(last, shift(len(GAME) - 1)), (f.seconds, shift(len(GAME) - 1))]
    f.add(f'<svg x="{left}" y="{top - 4}" width="{right - left + 6}" height="{base - top + 8}">')
    f.add(f.moves(frames, shift(len(GAME) - 1), sheet, ' style="animation-timing-function:linear"'))
    f.add("</svg>")
    for p in (50, 75, 100):
        f.text(left - 8, y(p) + 4, p, "soft", 12, "end")
    for i in (1, 20, 40, 60):
        f.text(x(i - 1), base + 18, i, "soft", 12, "middle")
    f.text(right, base + 36, "half-moves", "soft", 12, "end")
    f.text(x(20), y(97.5), "Champion 6", size=13, anchor="middle", weight=600)
    f.text(x(17), y(45.5), "Hand-written rules", size=13, anchor="middle", weight=600)
    f.add(f'<path d="M{x(49):.1f} {y(100):.1f}V{y(40):.1f}" stroke="{f.c["soft"]}" stroke-dasharray="6 4"/>')
    f.text(x(49) - 6, y(41.5), "a man is won for good", "soft", 12, "end")

    # The moves as a reel behind a slit.
    f.text(40, 480, "Half-move", "soft", 13)
    f.add('<svg x="108" y="462" width="300" height="26">')
    row = 26
    reel = "".join(f'<text x="0" y="{i * row + 18}" fill="{f.c["ink"]}" font-size="13" font-weight="600">{i + 1}<tspan x="30" font-weight="400">{m}</tspan></text>' for i, m in enumerate(GAME))
    up = lambda i: f"transform:translate(0,{-i * row}px)"
    frames = [(0, up(0))] + [f_ for i, t in enumerate(times[1:]) for f_ in ((t - 0.01, up(i)), (t, up(i + 1)))] + [(f.seconds, up(len(GAME) - 1))]
    f.add(f.moves(frames, up(5), reel))
    f.add("</svg>")
    f.save(f"opinions-{theme}.svg")


def all_at_once(theme):
    f = Film(theme, 548, "All white men step up and to the left at once, because one rotation of a 32-bit word moves every bit to the next square")
    f.text(24, 34, "Every man at once", size=18, weight=600)
    f.text(24, 56, "The dark squares are numbered so that one rotation of a 32-bit word is one step on the board.", "soft")
    f.board(40, 80, 38)
    side = f.side
    board = start()
    for m in GAME[:20]:
        step(board, m)
    number = {at(s): b for b, s in BITS.items()}
    men = [s for s, k in board.items() if k == "Wm"]
    goal = lambda s: at(BITS[(number[s] + 7) % 32])
    off = [s for s in men if goal(s)[0] == 7]
    shut = [s for s in men if s not in off and goal(s) in board]
    good = [s for s in men if s not in off and s not in shut]
    f.seconds = 13.0
    slide, clear, edge, found, back = 2.0, 4.4, 6.4, 8.2, 12.2
    dropped = {**{s: clear for s in shut}, **{s: edge for s in off}}

    def walk(s, inside, away):
        """A man or his bit goes `away` and comes back. Who is dropped on the way fades, and goes home unseen."""
        gone, home = dropped.get(s), "transform:translate(0,0)"
        if gone:
            fade = [(0, 1), (gone, 1), (gone + 0.4, 0), (back, 0), (back + 0.4, 1), (f.seconds, 1)]
            inside = f.moves([(t, f"opacity:{o}") for t, o in fade], "opacity:1", inside)
        way = [(0, home), (slide, home), (slide + 0.9, away), (back - 0.2, away), (back - 0.15 if gone else back + 0.4, home), (f.seconds, home)]
        f.add(f.moves(way, home, inside))

    for s in good:
        x, y = f.centre(goal(s))
        f.shows([(found, back)], f'<circle cx="{x}" cy="{y}" r="16.5" fill="none" stroke="{f.c["gold"]}" stroke-width="4"/>', still=True)
    for s, k in board.items():
        if k[0] == "B":
            f.add('<use href="#B" x="{:g}" y="{:g}"/>'.format(*f.centre(s)))
    f.add(f'<svg x="{f.x}" y="{f.y}" width="{8 * side}" height="{8 * side}"><g transform="translate({-f.x} {-f.y})">')
    man = lambda x, y, more="": f'<use href="#W" x="{x:g}" y="{y:g}"{more}/>'
    for s in men:
        f.shows([(slide, back)], man(*f.centre(s), ' opacity=".35"'))
    for s in men:
        x, y = f.centre(s)
        # Who leaves on the left comes in on the right, one row lower than he would have stood.
        walk(s, man(x, y) + (man(x + 8 * side, y + 2 * side) if s in off else ""), f"transform:translate(-{side}px,-{side}px)")
    f.add("</g></svg>")

    # The line of the engine, a part for each step.
    left = 388
    parts = ((0, "men", f"one bit for each of the {len(men)} white men"), (slide, ".rotate_left(7)", "all of them step up and to the left"),
             (clear, "&amp; empty", f"{len(shut)} would land on another piece"), (edge, "&amp; !FILE_H", f"{len(off)} left the board and came in on the h-file"))  # fmt: skip
    ends = [slide, clear, edge, found]
    for i, ((t0, code, says), t1) in enumerate(zip(parts, ends)):
        y = 118 + i * 46
        f.shows([(t0, t1)], f'<rect x="{left - 12}" y="{y - 22}" width="420" height="44" rx="6" fill="{f.c["bar"]}" opacity=".16"/>')
        f.text(left + (0 if i == 0 else 16), y - 2, code, size=15, weight=600, font="mono")
        f.text(left + 16, y + 15, says, "soft", 12.5)
    f.shows([(found, back)], f'<rect x="{left - 12}" y="{118 + 4 * 46 - 22}" width="420" height="44" rx="6" fill="{f.c["gold"]}" opacity=".3"/>', still=True)
    f.text(left, 118 + 4 * 46 + 5, f"{len(good)} quiet moves to the left, by one rotation and two ANDs", size=14, weight=600)

    # The same on the word itself. A bit and its copy one word to the left, so that what leaves on one side comes in on the other.
    wide, x0, y0 = 22, 92, 436
    rows = (("men", None), ("empty", {b for b, s in BITS.items() if at(s) not in board}), ("!FILE_H", {b for b, s in BITS.items() if s[0] != "h"}))
    for r, (name, bits) in enumerate(rows):
        y = y0 + r * 26
        f.text(x0 - 10, y + 14, name, "soft", 11.5, "end", font="mono")
        for b in range(32):
            full = bits is not None and b in bits
            f.add(f'<rect x="{x0 + b * wide + 1}" y="{y}" width="{wide - 2}" height="18" rx="3" fill="{f.c["other"] if full else f.c["grid"]}" opacity="{0.75 if full else 1}"/>')
    f.add(f'<svg x="{x0}" y="{y0}" width="{32 * wide}" height="18">')
    for s in men:
        rect = "".join(f'<rect x="{b * wide + 1}" y="0" width="{wide - 2}" height="18" rx="3" fill="{f.c["bar"]}"/>' for b in (number[s], number[s] - 32))
        walk(s, rect, f"transform:translate({7 * wide}px,0)")
    f.add("</svg>")
    for b in (0, 7, 15, 23, 31):
        f.text(x0 + (b + 0.5) * wide, y0 + 90, f"bit {b}" if b == 0 else b, "soft", 11, "middle")
    f.save(f"bits-{theme}.svg")


def triangle(theme):
    f = Film(theme, 468, "Three kings catch a lone king: they take the main road, cut the double roads, build a triangle, and give two kings to take the last one")
    f.text(24, 34, "Petrov’s triangle", size=18, weight=600)
    f.text(24, 56, "Champion 6 with three kings, without tables. The lone king has the exact tables and holds out as long as it can.", "soft")
    f.board(40, 80, 44)
    here = len(f.parts)
    board = {at("d8"): "Wk", at("d6"): "Wk", at("a7"): "Wk", at("f8"): "Bk"}
    pace = {0: 2.2, 6: 2.2, 12: 2.4}
    times, last = f.play(board, PETROV, 1.6, 1.15, still=13, glide=0.5, hop=0.5, end=3.0, pace=pace)
    pieces, f.parts = f.parts[here:], f.parts[:here]

    def road(*squares, close=False):
        way = "L".join("{:g} {:g}".format(*f.centre(at(s))) for s in squares)
        return f'<path d="M{way}{"Z" if close else ""}" fill="none" stroke="{f.c["gold"]}" stroke-width="5" stroke-linecap="round" stroke-linejoin="round" opacity=".9"/>'

    t = lambda i: times[i] + 0.5
    f.shows([(t(0), t(12))], road("a1", "h8"))
    f.shows([(t(6), t(12))], road("a7", "g1") + road("b8", "h2"))
    f.shows([(t(12), t(14) - 0.6)], road("c5", "f6", "f4", close=True), still=True)
    f.add(*pieces)

    left = 448
    steps = (
        (0, 6, "Take the main road", ("The diagonal from a1 to h8. A lone king that", "holds it cannot be caught.")),
        (6, 12, "Cut the double roads", ("From a7 to g1 and from b8 to h2. That leaves", "the lone king little room.")),
        (12, 14, "Build the triangle", ("Kings on c5, f4 and f6. Wherever the lone king", "goes now, it can be caught.")),
        (14, 21, "Give two, take the last", ("Two kings are offered. Taking is compulsory,", "and it leads the lone king to its end.")),
    )
    for n, (a, z, head, lines) in enumerate(steps):
        y = 112 + n * 84
        f.shows([(0 if a == 0 else t(a) - 0.6 * (a == 14), f.seconds if z == 21 else t(z) - 0.6 * (z == 14))], f'<rect x="{left - 16}" y="{y - 26}" width="364" height="76" rx="6" fill="{f.c["gold"]}" opacity=".26"/>', still=n == 2)
        f.text(left, y, f"{n + 1}", "soft", 15, weight=600)
        f.text(left + 22, y, head, size=15, weight=600)
        for k, says in enumerate(lines):
            f.text(left + 22, y + 20 + 17 * k, says, "soft", 13)
    f.save(f"triangle-{theme}.svg")


def wave(theme):
    f = Film(theme, 500, "Three white kings stand still. Square by square the board fills with the half-moves a lone king there can hold out, from 1 to 23, while beside it the count of all solved positions of three kings against one grows to 132,240 of 143,840")  # fmt: skip
    f.text(24, 34, "How long can a lone king hold out?", size=18, weight=600)
    f.text(24, 56, "Three white kings stand still, White to move. The number on a square: half-moves to the end for a black king there.", "soft")
    f.board(40, 80, 46)
    side, begin, slot, f.seconds = f.side, 1.0, 0.9, 17.0
    when = {n: begin + slot * i for i, n in enumerate(ENDS)}
    end = f.seconds - 0.8

    def blue(n):
        """From light for a quick end to dark for a long one."""
        ramp, part = ((219, 234, 253), (40, 120, 216), (10, 48, 105)), 2 * (n - 1) / 22
        low, high = ramp[int(part) : int(part) + 2] if part < 2 else ramp[1:]
        part -= min(int(part), 1)
        return "#" + "".join(f"{round(a + (b - a) * part):02x}" for a, b in zip(low, high))

    def cells(squares, n, fill, ink):
        return "".join(
            f'<rect x="{x - side / 2 + 1:g}" y="{y - side / 2 + 1:g}" width="{side - 2}" height="{side - 2}" rx="3" fill="{fill}"/>'
            f'<text x="{x:g}" y="{y + 6.5:g}" fill="{ink}" font-size="18" text-anchor="middle" font-weight="600">{n}</text>'
            for x, y in map(f.centre, map(at, squares.split()))
        )

    for n, squares in WAVE.items():
        f.shows([(when[n], end)], cells(squares, n, blue(n), "#12294a" if n < 9 else "#ffffff"), still=True)
        f.shows([(when[n], when[n] + 0.7)], cells(squares, n, f.c["gold"], "#191919"))
    for s in ("b2", "d4", "f6"):
        x, y = f.centre(at(s))
        f.add(f'<g transform="translate({x:g} {y:g})"><use href="#W"/><use href="#k"/></g>')

    left, right, top, base = 452, 796, 192, 410
    y = lambda v: base - (base - top) * v / EVERY
    pitch, wide = (right - left) / len(ENDS), 21
    f.text(left, 94, "All positions of three kings against one", "soft", 14)
    known = 0
    f.add(f'<path d="M{left} {y(EVERY):g}H{right}" stroke="{f.c["soft"]}" stroke-dasharray="6 4"/>')
    f.text(right, y(EVERY) - 8, f"all {EVERY:,}", "soft", 13, "end")
    f.text(left, y(EVERY) + 20, f"{EVERY - sum(ENDS.values()):,} are never won, most of", "soft")
    f.text(left, y(EVERY) + 37, "them with the lone king on a1–h8", "soft")
    for i, (n, new) in enumerate(ENDS.items()):
        x = left + pitch * (i + 0.5) - wide / 2
        low, high = y(known), y(known + new)
        column = f'<path d="M{x:.1f} {base}V{low:.1f}h{wide}V{base}z" fill="{f.c["bar"]}"/>' if known else ""
        r = min(3, low - high)
        column += f'<path d="M{x:.1f} {low - 1:.1f}V{high + r:.1f}q0 -{r:g} {r:g} -{r:g}h{wide - 2 * r:g}q{r:g} 0 {r:g} {r:g}V{low - 1:.1f}z" fill="{f.c["gold"]}"/>'
        f.add(f'<g opacity=".16">{column}</g>')
        f.shows([(when[n], end)], column, still=True, fade=0.35)
        f.text(x + wide / 2, base + 18, n, "soft", 13, "middle")
        known += new
        says = f'<text x="{left}" y="125" fill="{f.c["ink"]}" font-size="26" font-weight="600">{known:,} solved</text><text x="{left}" y="147" fill="{f.c["soft"]}" font-size="14">{f"won within {n} half-moves" if n > 1 else "won at once"}</text>'
        f.shows([(when[n], when[n] + slot if n < 25 else end)], says, still=n == 25, fade=0.01)
    f.add(f'<path d="M{left} {base}H{right}" stroke="{f.c["axis"]}"/>')
    f.text(right, base + 37, "half-moves to the end", "soft", 13, "end")
    for x, color, says in ((left, "gold", "new in this step"), (left + 148, "bar", "known before")):
        f.add(f'<rect x="{x}" y="{base + 52}" width="12" height="12" rx="2" fill="{f.c[color]}"/>')
        f.text(x + 18, base + 63, says, "soft", 13)
    f.save(f"wave-{theme}.svg")


def race(theme):
    f = Film(theme, 486, "The same ending twice, two kings and two men against a lone king that defends perfectly. On the left the engine as it was wins after 31 half-moves. On the right the engine as it is now wins after 15, the shortest way there is")  # fmt: skip
    f.text(24, 34, "The same ending, before and after", size=18, weight=600)
    f.text(24, 56, "White: two kings and two men. Black: a lone king that has the exact tables and holds out as long as it can.", "soft")
    begin, slot, glide, whole = 1.2, 0.72, 0.4, 27.0
    best = len(RACE[1])
    for x, moves, name in zip((52, 480), RACE, ("Before", "Now")):
        f.text(x, 90, name, size=15, weight=600)
        f.board(x, 102, 36)
        pieces = {at("c1"): "Wk", at("d2"): "Wk", at("g3"): "Wm", at("f4"): "Wm", at("a3"): "Bk"}
        took = begin + slot * len(moves)
        times, last = f.play(pieces, moves, begin, slot, still=0, glide=glide, hop=0, end=whole - took)
        # A tick for each half-move, those beyond the shortest win in orange.
        pitch = 288 / len(RACE[0])
        for i, t in enumerate(times):
            tick = f'<rect x="{x + pitch * i + 1:.1f}" y="420" width="{pitch - 2:.1f}" height="14" rx="2" fill="{f.c["bar" if i < best else "bad"]}"/>'
            f.shows([(t, whole - 0.5)], tick, still=True, fade=0.1)
            if i + 1 < len(moves):
                f.shows([(t, times[i + 1])], f'<text x="{x}" y="460" fill="{f.c["ink"]}" font-size="15" font-weight="600">Half-move {i + 1}</text>', fade=0.01)
        says = f"Won after {len(moves)}" + (", the shortest way" if len(moves) == best else f", {len(moves) - best} more than needed")
        f.shows([(times[-1], whole - 0.5)], f'<text x="{x}" y="460" fill="{f.c["ink"]}" font-size="15" font-weight="600">{says}</text>', still=True, fade=0.01)
    f.save(f"race-{theme}.svg")


if __name__ == "__main__":
    for theme in THEMES:
        two_opinions(theme)
        all_at_once(theme)
        triangle(theme)
        wave(theme)
        race(theme)
