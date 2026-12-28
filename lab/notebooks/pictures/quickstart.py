"""The drawings of quickstart.ipynb: boards that move, charts and the scoreboard. Each takes its data as arguments."""

import math

import counts
import films
import look
import matplotlib.pyplot as plt
import stats
from films import points
from matplotlib.offsetbox import AnnotationBbox, TextArea, VPacker
from matplotlib.patches import FancyBboxPatch
from matplotlib.transforms import Bbox

PALE = look.tint(look.BLUE, 0.42)
DASHED = dict(linestyle=(0, (5, 4)), linewidth=1.2, zorder=1)


def count(number, _=None):
    """A label of a logarithmic scale."""
    return f"{number / 1e6:g} million" if number >= 1e6 else f"{number:,.0f}"


def area(ax, spots, pad=3):
    """The box around some places of a chart, in pixels."""
    spots = ax.transData.transform(spots)
    return Bbox([spots.min(axis=0) - pad, spots.max(axis=0) + pad])


def words(ax, lines, places, taken):
    """Puts words beside a mark: at the first of `places`, (x, y, points to the right, points up), where they meet nothing that is
    `taken`. Far from the mark they get a thin line to it. If there is no place they stay away. The chart must have its final layout."""
    draws = ax.figure.canvas.get_renderer()
    for x, y, right, up in places:
        side = [0.5 if d == 0 else 0 if d > 0 else 1 for d in (right, up)]
        rows = [TextArea(says, textprops=style) for says, style in lines]
        packed = VPacker(
            children=rows,
            pad=0,
            sep=2,
            align={0: "left", 0.5: "center", 1: "right"}[side[0]],
        )
        line = (
            dict(arrowstyle="-", color=look.SOFT, linewidth=0.8, shrinkA=0, shrinkB=1)
            if abs(up) > 16
            else None
        )
        box = AnnotationBbox(
            packed,
            (x, y),
            xybox=(right, up),
            boxcoords="offset points",
            box_alignment=side,
            frameon=False,
            pad=0,
            arrowprops=line,
        )
        ax.add_artist(box)
        box.update_positions(draws)
        here = packed.get_window_extent(draws)
        if not any(here.overlaps(t) for t in taken) and all(
            ax.bbox.contains(*corner) for corner in (here.min, here.max)
        ):
            taken.append(here)
            return
        box.remove()


def place(fig, top, low, left=0.09, right=0.98):
    """The layout that look.chart will give the figure, for words that have to know their room before."""
    high = fig.get_figheight()
    fig.subplots_adjust(left=left, right=right, top=1 - top / high, bottom=low / high)
    fig.canvas.draw()
    return dict(top=top, low=low, left=left, right=right)


def rules(fen, moves, title, laws):
    """A line of play with the rules beside it. `laws` are (what the rule says, the half-moves that show it); it is on gold while they are played."""
    f, n = (
        films.Film("light", 500, f"{title}. " + " ".join(says for says, _ in laws)),
        len(moves),
    )
    f.text(24, 34, title, size=18, weight=600)
    f.text(24, 56, "The rule at work is on gold.", "soft")
    f.board(40, 80, 46)
    begins, last = f.play(
        look.pieces(fen), moves, 1.6, 1.9, still=n, glide=0.6, hop=0.6, end=3.5
    )
    ends = [*begins[1:], f.seconds]
    for i, (says, when) in enumerate(laws):
        y = 86 + 44 * i
        spans = []
        for k in when:  # n + 1 is the end of the line
            a, z = (last, f.seconds) if k > n else (begins[k - 1], ends[k - 1])
            spans = (
                [*spans[:-1], (spans[-1][0], z)]
                if spans and spans[-1][1] == a
                else [*spans, (a, z)]
            )
        f.shows(
            spans,
            f'<rect x="462" y="{y}" width="340" height="36" rx="6" fill="{f.c["gold"]}" opacity=".45"/>',
            still=n + 1 in when,
        )
        f.text(474, y + 23, i + 1, "soft", 13.5, weight=600)
        f.text(496, y + 23, says, size=13.5)
    f.text(462, 458, "Half-move", "soft", 13)
    for i, (move, a, z) in enumerate(zip(moves, begins, ends)):
        side = "White" if (i % 2 == 0) == (fen[0] == "W") else "Black"
        f.shows(
            [(a, z)],
            f'<text x="534" y="458" font-size="13.5" fill="{f.c["ink"]}">{i + 1}, {side}: <tspan font-weight="600">{move}</tspan></text>',
            still=i == n - 1,
            fade=0.01,
        )
    return f.svg()


def inside():
    """How a judge, by rules or by network, sits in the engine."""
    f = films.Film(
        "light",
        262,
        "A position goes into the search. The search asks a judge, the hand-written rules or a network, about positions many half-moves ahead, and gives back a move and a score",
    )
    f.seconds = 1
    box = lambda x, y, w, h, line="grid": f.add(
        f'<rect x="{x}" y="{y}" width="{w}" height="{h}" rx="10" fill="{f.c["paper"]}" stroke="{f.c[line]}" stroke-width="1.8"/>'
    )
    arrow = lambda d: f.add(
        f'<path d="{d}" fill="none" stroke="{f.c["soft"]}" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"/>'
    )

    def card(x, y, head, *lines):
        f.text(x + 14, y + 27, head, size=15, weight=600)
        for i, says in enumerate(lines):
            f.text(x + 14, y + 49 + 18 * i, says, "soft", 12.5)

    box(20, 30, 134, 84), card(20, 30, "Position", "What you ask", "about")
    (
        box(214, 30, 190, 202),
        card(
            214,
            30,
            "Search",
            "Tries moves, replies,",
            "replies to those, and so",
            "on, a half-move deeper",
            "each time. Then it takes",
            "the move that is best",
            "against best play.",
        ),
    )
    box(20, 148, 134, 84), card(20, 148, "Move", "and the points it", "expects")
    f.text(516, 22, "Judge: one of the two", "soft", 12.5)
    (
        box(516, 30, 284, 74, "bad"),
        card(516, 30, "Hand-written rules", "Men, kings, how far the men have come"),
    )
    (
        box(516, 122, 284, 110, "bar"),
        card(
            516,
            122,
            "Network of champion 6",
            "128 inputs for each side: man or king,",
            "own or other, on 32 squares",
            "2 × 512 sums, then 4 small layers",
        ),
    )
    arrow("M158 72h50m-7 -6l7 6l-7 6"), arrow("M210 190h-50m7 -6l-7 6l7 6")
    arrow("M408 92h102m-7 -6l7 6l-7 6"), arrow("M512 172h-102m7 -6l-7 6l7 6")
    f.text(459, 82, "a quiet position", "soft", 12, "middle")
    f.text(461, 194, "its score", "soft", 12, "middle")
    return f.svg()


def settles(seen, others, best):
    """What champion 6 (`seen`) and the rules (`others`) said at each depth; `best` is the move that was played in the end."""
    fig, (ax, strip, low) = plt.subplots(
        3,
        1,
        figsize=(9, 6.6),
        sharex=True,
        gridspec_kw=dict(height_ratios=[3.2, 0.42, 1.5], hspace=0.12),
    )
    tips = []
    ax.axhline(50, color=look.AXIS, **DASHED)
    for looks, color, who in (
        (others, look.ORANGE, "the rules"),
        (seen, look.BLUE, "champion 6"),
    ):
        depth = [s["depth"] for s in looks]
        for a, values in (
            (ax, [points(s["score"]) for s in looks]),
            (low, [s["nodes"] for s in looks]),
        ):
            a.plot(
                depth,
                values,
                "o-",
                color=color,
                markersize=7.5,
                markeredgecolor="white",
                markeredgewidth=1.3,
                zorder=3,
            )
            for s, v in zip(looks, values):
                line = " ".join(s["line"][:6])
                tips.append(
                    (
                        a,
                        s["depth"],
                        v,
                        f"{who} at depth {s['depth']}: {points(s['score']):.0f} points\n{s['nodes']:,} positions looked at\nexpects {line}",
                    )
                )
    ax.set(
        ylim=(-4, 104), yticks=[0, 25, 50, 75, 100], ylabel="Points White can expect"
    )
    tips += minds(strip, seen, best)
    low.set_yscale("log")
    low.yaxis.set_major_formatter(count)
    low.set(
        ylabel="Positions\nlooked at",
        xlabel="Depth, in half-moves ahead",
        xlim=(0.2, max(seen[-1]["depth"], others[-1]["depth"]) + 0.8),
    )
    low.xaxis.set_major_locator(plt.MaxNLocator(integer=True, nbins=12))
    fig.align_ylabels([ax, low])
    look.key(ax, [(look.BLUE, "Champion 6"), (look.ORANGE, "Hand-written rules")])
    look.chart(
        fig,
        agree(seen, others),
        "Points by depth, the move champion 6 would play, and the positions it cost. Dashed: an even game",
        tips,
        top=1.2,
        left=0.125,
    )


def minds(ax, seen, best):
    """The move that was meant at each depth, as one box for as long as it stays the same. Gives the tips."""
    first, tips = 0, []
    for i in range(1, len(seen) + 1):
        if i == len(seen) or seen[i]["line"][0] != seen[first]["line"][0]:
            a, z, move = (
                seen[first]["depth"],
                seen[i - 1]["depth"],
                seen[first]["line"][0],
            )
            color = look.tint(look.BLUE if move == best else look.GRAY, 0.3)
            ax.add_patch(
                FancyBboxPatch(
                    (a - 0.42, 0.08),
                    z - a + 0.84,
                    0.84,
                    boxstyle="round,pad=0,rounding_size=0.12",
                    facecolor=color,
                    linewidth=0,
                )
            )
            if z - a >= 2:
                ax.text((a + z) / 2, 0.47, move, ha="center", va="center", fontsize=9.5)
            tips.append(
                (
                    ax,
                    (a + z) / 2,
                    0.5,
                    f"depth {a} to {z}: {move}" if z > a else f"depth {a}: {move}",
                )
            )
            first = i
    ax.set(ylim=(0, 1), yticks=[], ylabel="Its\nmove")
    ax.yaxis.label.set(rotation=0, ha="right", va="center")
    ax.grid(False)
    ax.spines["bottom"].set_visible(False)
    return tips


def agree(seen, others):
    """In words: from which depth on each of them gives the better side 65 points or more."""
    now, was = points(seen[-1]["score"]), points(others[-1]["score"])
    side, sign = ("White", 1) if now >= 50 else ("Black", -1)
    clear = [
        next(
            (
                s["depth"]
                for i, s in enumerate(looks)
                if all(points(sign * t["score"]) >= 65 for t in looks[i:])
            ),
            None,
        )
        for looks in (seen, others)
    ]
    if clear[0] and clear[1] != clear[0]:
        return f"Champion 6 prefers {side} from depth {clear[0]}, the rules " + (
            f"from depth {clear[1]}"
            if clear[1]
            else f"not up to depth {others[-1]['depth']}"
        )
    return f"Champion 6 gives White {now:.0f} points of 100, the rules give {was:.0f}"


def puzzle_chart(puzzles, solved, shown):
    """For each puzzle how many positions it took to see the win; `solved` are (what the engine said then, first move right), `shown` the id played before."""
    fig, ax = plt.subplots(figsize=(9, 4.8))
    tips, taken, found = (
        [],
        {},
        [(p, s) for p, (s, right) in zip(puzzles, solved) if s and right],
    )
    for p, s in sorted(found, key=lambda f: f[1]["nodes"]):
        # Puzzles of one length that would lie on each other move apart.
        x, row = math.log10(s["nodes"]), taken.setdefault(len(p["moves"]), [])
        shift = next(
            (
                d
                for d in (0, 0.55, -0.55, 1.1, -1.1, 1.65, -1.65)
                if all(abs(x - a) > 0.075 or d != b for a, b in row)
            ),
            0,
        )
        row.append((x, shift))
        y, here = len(p["moves"]) + shift * 0.8, p["id"] == shown
        edge = (
            dict(markeredgecolor=look.INK, markeredgewidth=1.6, zorder=4)
            if here
            else dict(markeredgecolor="white", markeredgewidth=1.2, zorder=3)
        )
        ax.plot(
            s["nodes"], y, "o", color=look.BLUE, markersize=11 if here else 8.5, **edge
        )
        tips.append(
            (
                ax,
                s["nodes"],
                y,
                f"puzzle {p['id']}: {s['nodes']:,} positions, {s['depth']} deep\n{p['moves'][0]} ... {p['moves'][-1]}\n{', '.join(p['ideas'][:3])}",
            )
        )
    looked = sorted(s["nodes"] for _, s in found)
    middle, (p, s) = looked[len(looked) // 2], max(found, key=lambda f: f[1]["nodes"])
    ax.set_xscale("log")
    ax.xaxis.set_major_formatter(count)
    ax.set(
        xlabel="Positions looked at until it sees the win",
        ylabel="Half-moves of the solution",
        yticks=sorted(taken),
        ylim=(min(taken) - 1.8, max(taken) + 2.4),
    )
    ax.axvline(middle, color=look.SOFT, **DASHED)
    ax.text(
        middle * 1.12,
        max(taken) + 1.9,
        f"half of them: up to {middle:,}",
        va="top",
        color=look.SOFT,
        fontsize=9.5,
    )
    ax.annotate(
        f"puzzle {p['id']}: {s['nodes']:,}",
        (s["nodes"], len(p["moves"])),
        xytext=(0, 14),
        textcoords="offset points",
        ha="right",
        fontsize=9.5,
    )
    says = "Each mark is a puzzle. The one with the dark edge was played above"
    look.chart(
        fig,
        f"{sum(n <= 1000 for n in looked)} of {len(puzzles)} puzzles are seen through within 1,000 positions",
        says,
        tips,
        top=0.85,
    )


def opinions(moves, ours, theirs):
    """What champion 6 (`ours`) and the rules (`theirs`) thought before each move, and who was ahead in pieces. Gives the half-moves
    from which on each of them held White for as good as a man ahead, and White was a piece ahead."""
    board, ahead = films.start(), []
    for i, m in enumerate(moves):
        films.step(board, m)
        now = sum(1 if k[0] == "W" else -1 for k in board.values())
        quiet = (
            i + 1 == len(moves) or ":" not in moves[i + 1]
        )  # an exchange that is not over yet is no win of a man
        ahead.append(now if quiet else ahead[-1] if ahead else 0)
    since = lambda values, level: next(
        (
            i + 1
            for i in range(len(values))
            if all(v is None or v >= level for v in values[i:])
        ),
        None,
    )
    when = [since(ours, 100), since(theirs, 100), since(ahead, 1)]
    fig, (ax, low) = plt.subplots(
        2,
        1,
        figsize=(9, 5.8),
        sharex=True,
        gridspec_kw=dict(height_ratios=[3, 1.05], hspace=0.14),
    )
    x, tips = range(1, len(moves) + 1), []
    ax.axhline(73, color=look.AXIS, **DASHED)
    for values, color in ((theirs, look.ORANGE), (ours, look.BLUE)):
        ax.plot(x, [math.nan if v is None else points(v) for v in values], color=color)
    for i, m in enumerate(moves):
        if ours[i] is not None:
            tips.append(
                (
                    ax,
                    i + 1,
                    points(ours[i]),
                    f"half-move {i + 1}: {m}\nchampion 6: {points(ours[i]):.0f} points for White\nthe rules: {points(theirs[i]):.0f}",
                )
            )
    ax.set(
        ylim=(-4, 106), yticks=[0, 25, 50, 75, 100], ylabel="Points White can expect"
    )
    low.bar(
        x, ahead, color=[look.BLUE if a > 0 else look.ORANGE for a in ahead], width=0.72
    )
    low.axhline(0, color=look.AXIS, linewidth=1)
    edge = max(2, *(abs(a) for a in ahead)) + 0.5
    low.set(
        ylim=(-edge if min(ahead) < 0 else -0.5, edge),
        ylabel="Pieces\nWhite is ahead",
        xlabel="Half-moves played",
        xlim=(0, len(moves) + 1),
    )
    low.yaxis.set_major_locator(plt.MaxNLocator(integer=True, nbins=4))
    fig.align_ylabels([ax, low])
    look.key(ax, [(look.BLUE, "Champion 6"), (look.ORANGE, "Hand-written rules")])
    room = place(fig, top=1.2, low=0.6)
    turning(ax, ours, theirs, when)
    gap = when[1] - when[0] if when[0] and when[1] else None
    if gap is None:
        title = "What the two thought of the game"
    else:
        first, last = (
            ("Champion 6", "the rules") if gap > 0 else ("The rules", "champion 6")
        )
        title = (
            f"{first} saw the advantage {abs(gap)} half-moves before {last}"
            if gap
            else "Both saw the advantage at the same half-move"
        )
    look.chart(
        fig,
        title,
        "Above, the points both expected for White. Dashed: 73, as good as a man more. Below, who had more pieces",
        tips,
        **room,
    )
    return when


def turning(ax, ours, theirs, when):
    """Marks the half-moves from which on the two were sure. The words keep clear of the curves, of the dashed line and of each other."""
    marks = [
        (at, points(values[at - 1]), color, way)
        for values, color, at, way in (
            (ours, look.BLUE, when[0], -1),
            (theirs, look.ORANGE, when[1], 1),
        )
        if at and values[at - 1] is not None
    ]
    for at, score, color, _ in marks:
        ax.plot(
            at,
            score,
            "o",
            color=color,
            markersize=10,
            markeredgecolor="white",
            markeredgewidth=1.6,
            zorder=4,
        )
    curve = lambda values: [
        (i + 1, points(v)) for i, v in enumerate(values) if v is not None
    ]
    taken = [
        area(ax, pair)
        for values in (ours, theirs)
        for pair in zip(curve(values), curve(values)[1:])
    ]
    taken += [area(ax, [(0, 73), (len(ours), 73)], 5)] + [
        area(ax, [(at, score)], 8) for at, score, *_ in marks
    ]
    for at, score, _, way in marks:
        near = [
            (at, score, 9 * a, b)
            for b in (6 * -way, 6 * way, 18 * -way, 18 * way, 30 * -way, 30 * way)
            for a in (way, -way)
        ]
        words(ax, [(f"from {at} on", dict(fontsize=9.5))], near, taken)


def roads(fen, moves):
    """For the position before each half-move and the last one: whether the kings hold the main road, and the double roads too, and which of Petrov's four steps is next."""
    square = lambda s: ((s[0] + s[1]) // 2, (s[1] - s[0]) // 2)
    board, main, double, step = look.pieces(fen), [], [], []
    for move in [*moves, None]:
        kings, lone = (
            {square(s) for s, k in board.items() if k[0] == side} for side in "WB"
        )
        held = lambda *lines: (
            len(kings) == 3 and all(kings & line and not lone & line for line in lines)
        )
        main.append(held(counts.ROAD))
        double.append(held(counts.ROAD, *counts.DOUBLE))
        # To give kings is the last step itself, so it lasts to the end.
        step.append(
            4
            if step and step[-1] == 4
            else 5 - counts.steps_left(frozenset(kings), frozenset(lone))
        )
        if move:
            films.step(board, move)
    return main, double, step


def catch(fen, moves, far, title, under):
    """The hunt for a lone king as a film: the board with the roads that the kings hold, how far the end is, and Petrov's steps.
    `far` are the half-moves to the end with best play, before each half-move and after the last."""
    f, n, glide = films.Film("light", 512, f"{title}. {under}"), len(moves), 0.42
    f.text(24, 34, title, size=18, weight=600)
    f.text(24, 56, under, "soft")
    f.board(40, 80, 46)
    here = len(f.parts)
    times, _ = f.play(
        look.pieces(fen), moves, 1.6, 1.05, still=n, glide=glide, hop=0.45, end=3.5
    )
    pieces, f.parts = f.parts[here:], f.parts[:here]
    starts = [0] + [t + glide for t in times] + [f.seconds]
    main, double, step = roads(fen, moves)

    def spans(flags):
        edges = [
            i for i in range(n + 1) if flags[i] != (flags[i - 1] if i else False)
        ] + [n + 1]
        return [(starts[a], starts[z]) for a, z in zip(edges[::2], edges[1::2])]

    def road(a, z):
        (x, y), (u, v) = f.centre(films.at(a)), f.centre(films.at(z))
        return f'<path d="M{x:g} {y:g}L{u:g} {v:g}" stroke="{f.c["gold"]}" stroke-width="6" stroke-linecap="round" opacity=".85"/>'

    f.shows(spans(main), road("a1", "h8"), still=main[-1])
    f.shows(spans(double), road("a7", "g1") + road("b8", "h2"), still=double[-1])
    f.add(*pieces)
    distance(f, far, times, glide)

    f.text(470, 318, "Petrov’s steps, as an onlooker counts them", "soft", 13)
    for i, says in enumerate(
        (
            "Take the main road, a1 to h8",
            "Cut the double roads",
            "Build the triangle",
            "Give kings, take the last one",
        ),
        1,
    ):
        row = 330 + 32 * (i - 1)
        f.shows(
            spans([s == i for s in step]),
            f'<rect x="470" y="{row}" width="326" height="28" rx="5" fill="{f.c["gold"]}" opacity=".45"/>',
            still=i == step[-1],
        )
        f.text(482, row + 19, i, "soft", 14, weight=600)
        f.text(504, row + 19, says, size=14, weight=600)

    # The moves as a reel behind a slit.
    f.text(40, 496, "Half-move", "soft", 13)
    f.add('<svg x="110" y="478" width="298" height="26">')
    who = lambda i: (
        f'<tspan x="112" font-weight="400" fill="{f.c["soft"]}">{"the lone king" if i % 2 else "three kings"}</tspan>'
    )
    reel = "".join(
        f'<text y="{26 * i + 18}" fill="{f.c["ink"]}" font-size="13.5" font-weight="600">{i + 1}<tspan x="30">{m}</tspan>{who(i)}</text>'
        for i, m in enumerate(moves)
    )
    up = lambda i: f"transform:translate(0,{-26 * i}px)"
    frames = (
        [(0, up(0))]
        + [
            w
            for i, t in enumerate(times[1:])
            for w in ((t - 0.02, up(i)), (t, up(i + 1)))
        ]
        + [(f.seconds, up(n - 1))]
    )
    f.add(f.moves(frames, up(n - 1), reel), "</svg>")
    return f.svg()


def distance(f, far, times, glide):
    """The curve in the film of a hunt: how far the end is, uncovered with the moves."""
    left, right, top, base, n = 502, 790, 118, 262, len(times)
    high = max((d for d in far if d < math.inf), default=1)
    x, y = (
        (lambda i: left + (right - left) * i / n),
        (lambda d: base - (base - top) * min(d, high) / high),
    )
    f.text(470, 98, "Half-moves to the end, if both play their best", "soft", 13)
    for d in (0, high):
        f.add(
            f'<path d="M{left} {y(d):.1f}H{right}" stroke="{f.c["axis" if d == 0 else "grid"]}"/>'
        )
        f.text(left - 9, y(d) + 4, d, "soft", 12, "end")
    line = "L".join(f"{x(i):.1f} {y(d):.1f}" for i, d in enumerate(far))
    f.add(
        f'<path d="M{line}" fill="none" stroke="{f.c["bar"]}" stroke-width="2.5" stroke-linejoin="round"/>'
    )
    put = lambda i: f"transform:translate({x(i) - left:.1f}px,0)"
    frames = (
        [(0, put(0))]
        + [
            w
            for i, t in enumerate(times)
            for w in ((t, put(i)), (t + glide, put(i + 1)))
        ]
        + [(f.seconds, put(n))]
    )
    sheet = f'<rect x="1" width="{right - left}" height="{base - top + 14}" fill="{f.c["paper"]}" opacity=".82"/><path d="M1 0V{base - top + 14}" stroke="{f.c["ink"]}"/>'
    f.add(
        f'<svg x="{left - 1}" y="{top - 8}" width="{right - left + 10}" height="{base - top + 14}">',
        f.moves(frames, put(n), sheet),
        "</svg>",
    )
    slip = next(
        (i for i, d in enumerate(far) if d > far[0] - i), None
    )  # the first half-move that brought the end no nearer
    if slip and far[0] <= n:
        f.add(
            f'<path d="M{x(slip - 1):.1f} {y(far[slip - 1]):.1f}L{x(far[0]):.1f} {base}" stroke="{f.c["soft"]}" stroke-width="1.5" stroke-dasharray="5 4"/>'
        )
        f.text(
            (left + right) / 2 - 8,
            base + 18,
            "dashed: shortest way",
            "soft",
            12,
            "middle",
        )
    f.text(left, base + 18, "start", "soft", 12)
    f.text(right, base + 18, f"half-move {n}", "soft", 12, "end")


def exam_chart(exams):
    """How the starts of the exam ended. `exams` has for each engine a list of half-moves above the shortest win, None where the king got away."""
    fig, ax = plt.subplots(figsize=(9, 3.9))
    kinds = (
        (look.BLUE, "the shortest way", lambda e: e == 0),
        (PALE, "won, but later", lambda e: e),
        (look.ORANGE, "the lone king got away", lambda e: e is None),
    )
    tips, n = [], len(next(iter(exams.values())))
    for row, (name, late) in enumerate(exams.items()):
        at = 0
        for color, says, test in kinds:
            number = sum(bool(test(e)) for e in late)
            share = 100 * number / n
            ax.barh(
                row,
                share,
                left=at,
                height=0.36,
                color=color,
                edgecolor="white",
                linewidth=2,
            )
            if share:
                tips.append(
                    (ax, at + share / 2, row, f"{name}: {says} in {number} of {n}")
                )
            if share >= 6:
                ax.text(
                    at + share / 2,
                    row - 0.23,
                    f"{share:.0f}%",
                    ha="center",
                    va="bottom",
                    fontsize=11,
                    fontweight="bold",
                )
            at += share
    won = [sum(e is not None for e in late) for late in exams.values()]
    ax.set_yticks(
        range(len(exams)),
        [name.replace(" with", "\nwith").replace(", ", ",\n") for name in exams],
        color=look.INK,
        fontsize=11,
    )
    ax.set(
        xlim=(0, 100),
        ylim=(len(exams) - 0.6, -0.62),
        xticks=[0, 25, 50, 75, 100],
        xticklabels=["0", "25", "50", "75", "100%"],
    )
    ax.grid(axis="y", visible=False)
    look.key(ax, [(color, says) for color, says, _ in kinds])
    look.chart(
        fig,
        f"Champion 6 wins {won[0]} of {n}, champion 5 wins {won[1]} with written rules and {won[2]} without",
        "Three kings against one, the lone king defends perfectly. Share of the starts by how they ended",
        tips,
        top=1.2,
        low=0.4,
        left=0.17,
        right=0.97,
    )


def scoreboard(results, networks, games):
    """All matches in one table, as far as they have come. A bar is full when all games are played. Gives HTML for look.put."""
    cell = lambda inside, side="", tag="td", more="": (
        f'<{tag} class="{side}" style="vertical-align:middle;{more}">{inside}</{tag}>'
    )
    rows = ""
    for n, (network, learned) in networks.items():
        r = results.get(n)
        ended = [r["won"], r["drawn"], r["lost"]] if r else [0, 0, 0]
        parts = "".join(
            f'<div style="width:{100 * k / games:.2f}%;background:{c}"></div>'
            for k, c in zip(ended, (look.BLUE, look.GRID, look.ORANGE))
        )
        bar = f'<div style="display:flex;gap:1px;height:12px;border-radius:3px;overflow:hidden;box-shadow:inset 0 0 0 1px {look.GRID}">{parts}</div>'
        rows += "<tr>" + cell(
            f'<b>Champion {n}</b><br><span style="color:{look.SOFT};font-size:12.5px">{network}</span>',
            more="white-space:nowrap",
        )
        rows += cell(
            f"<b>{look.span(*stats.elo(r['pairs']), 0) if r else 'waits'}</b>", "n"
        ) + cell(f"{r['points']:.1f}" if r else "", "n")
        rows += cell(bar, more="width:30%;min-width:130px") + "".join(
            cell(k if r else "", "n") for k in ended
        )
        rows += (
            cell(
                f'<span style="font-size:12.5px">{learned}</span>',
                more="min-width:130px",
            )
            + "</tr>"
        )
    heads = (
        ("Network", ""),
        ("Elo", "n"),
        ("Points", "n"),
        ("Its games: won, drawn, lost", ""),
        ("Won", "n"),
        ("Drawn", "n"),
        ("Lost", "n"),
        ("Learned from", ""),
    )
    return f'<div class="lk-card wide"><table><tr>{"".join(cell(says, side, "th") for says, side in heads)}</tr>{rows}</table></div>'


def ladder(results):
    """Elo of each champion over the hand-written rules, and how its pairs of games ended."""
    fig, (ax, bars) = plt.subplots(
        1, 2, figsize=(9, 5), sharey=True, width_ratios=[1, 1.32]
    )
    tips, found = [], {n: stats.elo(r["pairs"]) for n, r in results.items()}
    kinds = (
        (look.BLUE, "won both"),
        (PALE, "won one, drew one"),
        (look.tint(look.GRAY, 0.75), "level"),
        (look.tint(look.ORANGE, 0.5), "drew one, lost one"),
        (look.ORANGE, "lost both"),
    )
    for n, (elo, margin) in found.items():
        r, at = results[n], 0
        look.dots(ax, [elo], [n], [margin], look.BLUE)
        ax.text(
            elo,
            n - 0.2,
            look.signed(elo, 0),
            ha="center",
            va="bottom",
            fontsize=11,
            fontweight="bold",
        )
        tips.append(
            (
                ax,
                elo,
                n,
                f"champion {n}: {look.span(elo, margin)} Elo\n{r['points']:.1f} of 100 points\n{r['won']} won, {r['drawn']} drawn, {r['lost']} lost",
            )
        )
        for (color, says), number in zip(kinds, r["pairs"][::-1]):
            share = 100 * number / sum(r["pairs"])
            bars.barh(
                n,
                share,
                left=at,
                height=0.44,
                color=color,
                edgecolor="white",
                linewidth=1.5,
            )
            if share >= 9:
                bars.text(
                    at + share / 2,
                    n - 0.24,
                    f"{share:.0f}%",
                    ha="center",
                    va="bottom",
                    fontsize=9.5,
                )
            if share:
                tips.append(
                    (
                        bars,
                        at + share / 2,
                        n,
                        f"champion {n} {says}: {number} of {sum(r['pairs'])} pairs",
                    )
                )
            at += share
    look.even(ax, across=True)
    least, most = (
        min(0, *(e - m for e, m in found.values())),
        max(e + m for e, m in found.values()),
    )
    ax.set(
        ylim=(max(found) + 0.7, 0.35),
        xlim=(least - 8, most + 14),
        xlabel="Elo over the hand-written rules",
    )
    ax.set_yticks(
        list(found), [f"Champion {n}" for n in found], color=look.INK, fontsize=11
    )
    bars.set(
        xlim=(0, 100),
        xticks=[0, 25, 50, 75, 100],
        xticklabels=["0", "25", "50", "75", "100%"],
        xlabel="How its pairs of games ended",
    )
    for a in (ax, bars):
        a.grid(axis="y", visible=False)
    bars.tick_params(axis="y", labelleft=False)
    look.key(bars, kinds, x=-0.6, fontsize=9.5)
    sure = all(elo - margin > 0 for elo, margin in found.values())
    title = (
        f"All six beat the rules, and champion 6 takes {results[6]['points']:.0f} of 100 points"
        if sure
        else "Six champions against the rules they began with"
    )
    look.chart(
        fig,
        title,
        "Left: Elo with 95% margins. Right: two games from one opening are a pair",
        tips,
        top=1.2,
        left=0.125,
        right=0.97,
        wspace=0.08,
    )


def costs(results, networks):
    """Points against positions a move at equal time. The names keep clear of the marks, of the dashed line and of each other."""
    fig, ax = plt.subplots(figsize=(9, 4.8))
    them = sum(r["them"]["nodes"] for r in results.values()) / len(results)
    ax.plot(
        them / 1000,
        50,
        "o",
        color=look.ORANGE,
        markersize=11,
        markeredgecolor="white",
        markeredgewidth=1.6,
        zorder=3,
    )
    tips, placed = (
        [(ax, them / 1000, 50, f"hand-written rules: {them:,.0f} positions a move")],
        [],
    )
    ax.axhline(50, color=look.AXIS, **DASHED)
    for n, r in sorted(results.items(), key=lambda item: -item[1]["points"]):
        mean, margin, x = (
            r["points"],
            100 * 1.96 * math.sqrt(stats.moments(r["pairs"])[2] / sum(r["pairs"])),
            r["us"]["nodes"] / 1000,
        )
        look.dots(ax, [x], [mean], [margin], look.BLUE, size=11, across=False)
        tips.append(
            (
                ax,
                x,
                mean,
                f"champion {n}, {networks[n][0]}\n{mean:.1f} ± {margin:.1f} of 100 points\n{r['us']['nodes']:,} positions a move",
            )
        )
        placed.append((x, mean - margin, mean, mean + margin, n))
    wide = 1.1 * max(them / 1000, *(p[0] for p in placed))
    ax.set(
        xlim=(0, wide),
        ylim=(min(46, *(p[1] for p in placed)) - 3, max(p[3] for p in placed) + 7),
        xlabel="Positions a move, thousands",
        ylabel="Points of 100",
    )
    room = place(fig, top=0.85, low=0.6)
    taken = [
        area(ax, [(x, least), (x, most)], 6) for x, least, _, most, _ in placed
    ] + [area(ax, [(0, 50), (wide, 50)], 1), area(ax, [(them / 1000, 50)], 8)]
    words(
        ax,
        [("an even match", dict(fontsize=9.5, color=look.SOFT))],
        [(0, 50, 6, -4), (0, 50, 6, 4)],
        taken,
    )
    words(
        ax,
        [("Hand-written rules", dict(fontsize=10.5))],
        [(them / 1000, 50, a, b) for b in (8, -8) for a in (0, -1)],
        taken,
    )
    names(ax, placed, networks, wide, taken)
    share = results[6]["us"]["nodes"] / results[6]["them"]["nodes"]
    look.chart(
        fig,
        f"With {share:.0%} of the rules' positions champion 6 takes {results[6]['points']:.0f} of 100 points",
        "Points against the rules, with 95% margins, by how many positions fit into the time for a move",
        tips,
        **room,
    )


def names(ax, placed, networks, wide, taken):
    """The names in `costs`. Networks of one size share one if they stand together."""
    groups = []
    for p in sorted(placed):
        size = networks[p[4]][0]
        near = next(
            (
                group
                for of, group in groups
                if of == size and p[0] - group[-1][0] < 0.1 * wide
            ),
            None,
        )
        near.append(p) if near else groups.append((size, [p]))
    for i, (size, group) in enumerate(groups):
        x, least, mean, most, _ = zip(*group)
        middle, level = sum(x) / len(x), sum(mean) / len(mean)
        left, right = (min(x), level, -11, 0), (max(x), level, 11, 0)
        above, below = (middle, max(most), 0, 4), (middle, min(least), 0, -4)
        ends = lambda b: (
            (most, most.index(max(most)), b),
            (least, least.index(min(least)), -b),
        )
        far = [
            (x[k], end[k], 14 * way, up)
            for b in (22, 36, 50)
            for way in (0, 1, -1)
            for end, k, up in ends(b)
        ]
        places = (
            [left, below, above, right]
            if i == 0
            else [right, above, below, left]
            if i == len(groups) - 1
            else [below, above, left, right]
        )
        says = f"Champion{'s' * (len(group) > 1)} {', '.join(str(n) for n in sorted(p[4] for p in group))}"
        soft = dict(fontsize=9.5, color=look.SOFT)
        words(
            ax,
            [(says, dict(fontsize=10.5, fontweight="bold"))]
            + [(line, soft) for line in size.split(", ")],
            places + far,
            taken,
        )


def again(results, published, games, protocol):
    """This run beside an earlier one. `published` has the pairs of the earlier one, `protocol` says how its settings compare.
    Gives how many champions agree, and the mean difference of all with its margin."""
    fig, ax = plt.subplots(figsize=(9, 5.2))
    tips, fits, rows = [], 0, []
    for n, r in results.items():
        (new, a), (old, b) = stats.elo(r["pairs"]), stats.elo(published[n])
        gap, margin = new - old, math.hypot(a, b)
        fits += abs(gap) <= margin
        rows.append((n, f"champion {n}", new, a, old, b))
    six, last = len(rows), max(results) + 1.2
    mean = lambda k: sum(r[k] for r in rows) / six
    error = lambda k: math.hypot(*(r[k] for r in rows)) / six
    rows.append((last, "mean of all", mean(2), error(3), mean(4), error(5)))
    for n, who, new, a, old, b in rows:
        gap, margin = new - old, math.hypot(a, b)
        look.dots(ax, [old], [n + 0.16], [b], look.GRAY)
        look.dots(ax, [new], [n - 0.16], [a], look.BLUE)
        tips += [
            (ax, new, n - 0.16, f"{who}, this run\n{look.span(new, a)} Elo"),
            (ax, old, n + 0.16, f"{who}, README\n{look.span(old, b)} Elo"),
        ]
        ax.annotate(
            look.span(gap, margin, 0),
            (1, n),
            (8, 0),
            xycoords=("axes fraction", "data"),
            textcoords="offset points",
            va="center",
        )
    ax.annotate(
        "Difference",
        (1, 0.42),
        (8, 0),
        xycoords=("axes fraction", "data"),
        textcoords="offset points",
        va="center",
        color=look.SOFT,
    )
    ax.set_yticks(
        [*results, last],
        [*(f"Champion {n}" for n in results), "Mean of all"],
        color=look.INK,
        fontsize=11,
    )
    ax.axhline(last - 0.6, color=look.GRID, linewidth=1)
    ax.set(ylim=(last + 0.6, 0.3), xlabel="Elo over the hand-written rules")
    ax.grid(axis="y", visible=False)
    look.key(
        ax,
        [(look.BLUE, f"this run, {games:,} games"), (look.GRAY, "README, 1,000 games")],
    )
    look.chart(
        fig,
        f"{fits} of {six} agree with the README, and the mean "
        + ("does not" if abs(gap) > margin else "does too"),
        f"Elo with 95% margins. {protocol}",
        tips,
        top=1.2,
        left=0.125,
        right=0.87,
    )
    return fits, gap, margin
