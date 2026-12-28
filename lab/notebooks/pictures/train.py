"""The drawings of train.ipynb that are too long for a page: from pictures import train

Each function takes its data as arguments and shows a picture by `look`. Shares are parts of 1, errors are points of 100.
"""

import films
import look
import matplotlib.pyplot as plt
import numpy as np
from harness import sigmoid

PLACES = {
    bit: films.at(name) for bit, name in films.BITS.items()
}  # file and row of each of the 32 bits
BLUES = ("#eef4fd", "#8dbcf2", "#2878d8", "#0a3069")
WORTH = (
    "#e8590c",
    "#f9b490",
    "#f4f1ea",
    "#9cc5f5",
    "#1c6fd0",
)  # less than the average man, equal, more
PALE, EDITED = (
    "#e9e6dd",
    "#d98a00",
)  # an input that is off, and one that the last move has switched on


def apart(values, gap):
    """Heights for the labels of `values`, at least `gap` apart."""
    order, places = np.argsort(values), np.array(values, float)
    for a, b in zip(order, order[1:]):
        places[b] = max(places[b], places[a] + gap)
    return places


def cells(values, x, y, side, colour, label):
    """A board with a number on each dark square, as SVG. `values` go by bits; what is not finite stays empty."""
    parts = [
        f'<rect x="{x}" y="{y}" width="{8 * side}" height="{8 * side}" rx="4" fill="#efeadd"/>'
    ]
    for bit, (file, row) in PLACES.items():
        known = np.isfinite(values[bit])
        fill, left, top = (
            colour(values[bit]) if known else "#dcd6c6",
            x + file * side,
            y + (7 - row) * side,
        )
        parts.append(
            f'<rect x="{left + 0.5:g}" y="{top + 0.5:g}" width="{side - 1}" height="{side - 1}" rx="2" fill="{fill}"/>'
        )
        if known:
            light = sum(int(fill[k : k + 2], 16) for k in (1, 3, 5)) > 400
            parts.append(
                f'<text x="{left + side / 2:g}" y="{top + side * 0.64:.1f}" font-size="{side * 0.38:.1f}" text-anchor="middle" '
                f'fill="{look.INK if light else "#fff"}">{label(values[bit])}</text>'
            )
    return "".join(parts)


def where(stages):
    """A film: how often a man and a king stand on each square, stage by stage.

    `stages`: for each (fewest pieces, share of all positions, share with a man by bit, share with a king by bit).
    """
    f = look.Film(
        "light",
        486,
        "How often a man and a king of the side to move stand on each square, from a full board to a nearly empty one",
    )
    f.text(
        24,
        34,
        "Men leave the back row late, and kings come when the board is half empty",
        size=18,
        weight=600,
    )
    f.text(
        24,
        56,
        "In how many of 100 game positions the side to move has a man, or a king, on this square.",
        "soft",
    )
    hold, side, top = 2.4, 38, 104
    f.seconds = hold * len(stages)
    most = [max(max(stage[k].max() for stage in stages), 1e-9) for k in (2, 3)]
    for x, head in ((44, "Men"), (468, "Kings")):
        f.text(x, top - 14, head, size=15, weight=600)
        for i in range(8):
            f.text(
                x + (i + 0.5) * side,
                top + 8 * side + 16,
                "abcdefgh"[i],
                "soft",
                12,
                "middle",
            )
            f.text(x - 8, top + (7.5 - i) * side + 4, i + 1, "soft", 12, "end")
    wide = (772 - 44) / len(stages)
    for i, (low, share, men, kings) in enumerate(stages):
        span, still = [(i * hold, (i + 1) * hold)], i == len(stages) // 2
        for x, values, high in ((44, men, most[0]), (468, kings, most[1])):
            best = int(np.argmax(values))
            says = (
                f"most often on {films.BITS[best]}, in {100 * values[best]:.0f} of 100"
                if values[best] > 0.005
                else "none yet"
            )
            squares = cells(
                values,
                x,
                top,
                side,
                lambda v: look.between(v / high, *BLUES),
                lambda v: f"{100 * v:.0f}" if v >= 0.005 else "",
            )
            says = f'<text x="{x + 8 * side}" y="{top - 14}" font-size="13" text-anchor="end" fill="{look.SOFT}">{says}</text>'
            f.shows(span, squares + says, still=still, fade=0.3)
        x, y = 44 + i * wide, top + 8 * side + 30
        tab = f'<rect x="{x:.1f}" y="{y}" width="{wide - 6:.1f}" height="38" rx="6" '
        f.add(tab + 'fill="#f4f1e8"/>')
        f.shows(span, f'{tab}fill="{look.GOLD}" opacity=".55"/>', still=still, fade=0.3)
        f.text(
            x + wide / 2 - 3,
            y + 17,
            f"{low} to {low + 3} pieces",
            size=12.5,
            anchor="middle",
            weight=600,
        )
        f.text(x + wide / 2 - 3, y + 32, f"{share:.0%} of all", "soft", 12, "middle")
    look.film(f.svg())


def two_kinds(pieces, ahead, inside):
    """How positions from inside the searches differ from those of the games: pieces on the board, and men ahead.

    `inside` says which ones are from inside a search. Returns the share two or more men ahead or behind, (searches, games).
    """
    fig, axes = plt.subplots(1, 2, figsize=(9, 3.9))
    uneven, tips = (
        [float(np.mean(np.abs(ahead[part]) >= 2)) for part in (inside, ~inside)],
        [],
    )
    for ax, values, bins in (
        (axes[0], pieces, np.arange(2, 25)),
        (axes[1], np.clip(ahead, -7, 7), np.arange(-7, 8)),
    ):
        for part, colour, name in (
            (~inside, look.GRAY, "In the games"),
            (inside, look.BLUE, "Inside the searches"),
        ):
            share = np.array([100 * np.mean(values[part] == b) for b in bins])
            ax.step(
                np.append(bins - 0.5, bins[-1] + 0.5),
                np.append(share, share[-1]),
                where="post",
                color=colour,
                label=name,
            )
            what = lambda b: (
                look.signed(b, 0) + " men" if ax is axes[1] else f"{b} pieces"
            )
            tips += [
                (ax, b, s, f"{name}: {what(b)}, {s:.1f}%")
                for b, s in zip(bins, share)
                if part is inside
            ]
        ax.set_ylim(0)
        ax.yaxis.set_major_locator(plt.MaxNLocator(4))
        ax.yaxis.set_major_formatter("{x:g}%")
        ax.grid(axis="x", visible=False)
    axes[0].set_xlabel("Pieces on the board")
    axes[1].set_xlabel("Men ahead of the opponent, a king as three")
    axes[1].set_xticks(range(-6, 7, 2), [look.signed(x, 0) for x in range(-6, 7, 2)])
    axes[0].legend(loc="upper right", fontsize=9.5)
    title = f"Inside the searches {uneven[0]:.0%} of the boards are uneven, in the games {uneven[1]:.0%}"
    look.chart(
        fig,
        title,
        "Share of the positions of each kind. Uneven: two or more men ahead or behind",
        tips,
        top=0.9,
        left=0.07,
    )
    return uneven


def calibration(score, made, game, unit, groups=12):
    """Points expected from a score against points made, for equal groups of positions sorted by score.

    `made` are points from 0 to 1, `game` the number of the game of each position, `unit` the fitted unit of the score.
    Returns the mean distance with the fitted unit and with 100.
    """
    fig, ax = plt.subplots(figsize=(9, 4.9))
    ax.plot([0, 100], [0, 100], color=look.SOFT, lw=1.4, ls=(0, (4, 2.7)))
    ax.annotate(
        "as many as expected",
        (16, 16),
        (3, -5),
        textcoords="offset points",
        va="top",
        color=look.SOFT,
        size=9.5,
    )
    tips, seen = [], []
    for part in np.array_split(np.argsort(score, kind="stable"), groups):
        n, mean = len(part), made[part].mean()
        # Positions of one game share its result, so the margin counts games and not positions.
        margin = (
            1.96 * np.sqrt(np.sum(np.bincount(game[part], made[part] - mean) ** 2)) / n
        )
        plain, fitted = (100 * sigmoid(score[part] / u).mean() for u in (100, unit))
        seen.append((plain, fitted, 100 * mean, 100 * margin))
        lines = (
            f"{n:,} positions",
            f"scores from {score[part].min():.0f} to {score[part].max():.0f}",
            f"expected {fitted:.0f} points of 100",
        )
        tips.append(
            (
                ax,
                fitted,
                100 * mean,
                "\n".join([*lines, f"made {100 * mean:.0f} ± {100 * margin:.1f}"]),
            )
        )
    plain, fitted, real, margin = np.array(seen).T
    ax.plot(plain, real, "o", color=look.ORANGE, ms=8, mec="white")
    look.dots(ax, fitted, real, margin, look.BLUE, across=False)
    look.key(
        ax,
        [
            (look.BLUE, f"with the fitted unit, +{unit:.0f} is 73%"),
            (look.ORANGE, "on the scale of the networks, +100 is 73%"),
        ],
        x=-0.01,
    )
    ax.set(
        xlim=(-2, 102),
        ylim=(-2, 102),
        xlabel="Points expected from the score, of 100",
        ylabel="Points really made, of 100",
    )
    off = float(np.abs(fitted - real).mean()), float(np.abs(plain - real).mean())
    better = round(off[1]) > round(off[0])
    title = (
        f"Its own unit cuts the error of the score from {off[1]:.0f} to {off[0]:.0f} points"
        if better
        else f"The score is off by {off[0]:.0f} points on average"
    )
    look.chart(
        fig,
        title,
        f"Game positions in {groups} groups of equal size, sorted by score, with 95% margins",
        tips,
        top=1.15,
        left=0.08,
    )
    return off


def design(width, buckets):
    """The network as a row of boxes, with the number of weights of each step."""
    first, last = (128 + 1) * width, buckets * (2 * width + 1)
    f = look.Film(
        "light",
        262,
        f"Two views of the board with 128 inputs each, {width} sums for each view, clipped and squared, then one of {buckets} sets of output weights gives the score",
    )
    f.seconds = 1
    f.text(24, 34, f"The network has {first + last:,} weights", size=18, weight=600)
    f.text(
        24,
        56,
        "From the board to the score. Both views go through the same first layer.",
        "soft",
    )

    def box(x, y, wide, high, head, lines, colour=look.GRID):
        f.add(
            f'<rect x="{x}" y="{y}" width="{wide}" height="{high}" rx="10" fill="#fff" stroke="{colour}" stroke-width="1.8"/>'
        )
        middle = y + high / 2 - 9 * len(lines) + 5
        f.text(x + 14, middle, head, size=15, weight=600)
        for i, line in enumerate(lines):
            f.text(x + 14, middle + 19 + 17 * i, line, "soft", 12.5)

    def arrow(x, y, more=0):
        f.add(
            f'<path d="M{x} {y}l22 {more}m-7 -5l7 5l-7 5" fill="none" stroke="{look.AXIS}" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"/>'
        )

    for y, who in ((82, "Mover’s view"), (170, "Opponent’s view")):
        box(24, y, 168, 72, who, ["128 inputs, 0 or 1"])
        box(224, y, 168, 72, f"{width} sums", ["in 16-bit integers"], look.BLUE)
        box(424, y, 168, 72, f"{width} numbers", ["clipped to 0 to 1,", "then squared"])
        for x in (197, 397):
            arrow(x, y + 36)
        arrow(597, y + 36, 14 if y < 100 else -14)
    box(
        626,
        98,
        170,
        128,
        "The score",
        [
            "a weighted sum with",
            f"one of {buckets} sets of",
            "weights, chosen by",
            "the number of pieces",
        ],
        look.BLUE,
    )
    f.text(308, 258, f"{first:,} weights, once for both", "soft", 12.5, "middle")
    f.text(711, 246, f"{last:,} weights", "soft", 12.5, "middle")
    look.film(f.svg())


def learning(minutes, steps, learned, checked, error, names):
    """Typical errors during the training. `learned` and `checked` are on positions that it learns from and on those held back.

    `error` has the final error of each evaluation of `names`, {key: label}; "yours" is the network that is trained.
    """
    fig, ax = plt.subplots(figsize=(9, 4.7))
    end = minutes[-1]
    ax.plot(minutes[:-1], learned[:-1], "o-", color=look.GRAY, ms=8, mec="white")
    ax.plot(minutes, checked, "o-", color=look.BLUE, ms=9, mec="white")
    for name in names:
        if name != "yours":
            ax.plot(
                [0, end], [error[name]] * 2, color=look.SOFT, lw=1.2, ls=(0, (4, 2.7))
            )
    drawn = [*learned[:-1], *checked, *error.values()]
    low, high = min(drawn) - 1, max(drawn) + 1
    for (name, label), y in zip(
        names.items(), apart([error[name] for name in names], 0.075 * (high - low))
    ):
        ax.annotate(
            f"{error[name]:.1f}  {label}",
            (end, y),
            (12, 0),
            textcoords="offset points",
            va="center",
            weight="bold" if name == "yours" else "normal",
        )
    look.key(
        ax,
        [(look.GRAY, "on what it learns from"), (look.BLUE, "on positions held back")],
        x=-0.01,
    )
    ax.set(
        xlim=(-0.025 * end, 1.4 * end),
        ylim=(low, high),
        xlabel="Minutes of training",
        ylabel="Typical error, points of 100",
    )
    ax.set_xticks([m for m in ax.get_xticks() if 0 <= m <= end * 1.001])
    tips = [
        (
            ax,
            m,
            c,
            f"step {s:,.0f} of {steps[-1]:,.0f}\ntypical error {c:.1f} on positions held back",
        )
        for m, s, c in zip(minutes, steps, checked)
    ]
    title = f"The error on positions held back goes from {checked[0]:.1f} to {checked[-1]:.1f} points"
    look.chart(
        fig,
        title,
        "The scale does not begin at zero. Dashed: evaluations that do not learn here",
        tips,
        top=1.15,
        left=0.08,
    )


def by_group(groups, found, looks, finding, says, xlabel):
    """Errors of several evaluations side by side in groups of boards.

    `groups`: names with the number of boards. `found`: {evaluation: [(error, margin) for each group]}, `looks`: {evaluation: (colour, label)}.
    """
    fig, ax = plt.subplots(figsize=(9, 1.95 + 0.62 * len(groups)))
    tips, step = [], 0.6 / max(len(found) - 1, 1)
    for i, (name, errors) in enumerate(found.items()):
        colour, label = looks[name]
        y = np.arange(len(groups)) - 0.3 + i * step
        value, margin = np.array(errors).T
        look.dots(ax, value, y, margin, colour, size=8)
        tips += [
            (
                ax,
                v,
                a,
                f"{label}, {group.lower()}\n{v:.1f} ± {m:.1f} points of 100 on {n:,} boards",
            )
            for v, m, a, (group, n) in zip(value, margin, y, groups)
        ]
    for i in range(1, len(groups)):
        ax.axhline(i - 0.5, color=look.GRID, lw=1)
    ax.set_yticks(
        range(len(groups)),
        [f"{group}\n{n:,} boards" for group, n in groups],
        color=look.INK,
    )
    ax.set(xlim=(0, None), ylim=(len(groups) - 0.5, -0.5), xlabel=xlabel)
    ax.grid(axis="y", visible=False)
    look.key(ax, [looks[name] for name in found], x=-0.01)
    look.chart(fig, finding, says, tips, top=1.15, left=0.17)


def running(results, count, elo, finding, first=20):
    """The Elo of a match while it goes on, with its 95% band.

    `results`: {"against ...": points of each pair of games in the order they were finished}. `count` and `elo` turn pairs into
    counts and counts into (Elo, margin). `first`: pairs before the line begins.
    """
    fig, ax = plt.subplots(figsize=(9, 4.7))
    colours, tips, ends, last = (look.BLUE, look.ORANGE), [], [], []
    for (name, pairs), colour in zip(results.items(), colours):
        n = np.arange(min(first, len(pairs) // 2), len(pairs) + 1)
        gain, margin = np.array([elo(count(pairs[:k])) for k in n]).T
        ax.fill_between(
            2 * n, gain - margin, gain + margin, color=look.tint(colour, 0.18), lw=0
        )
        ax.plot(2 * n, gain, color=colour)
        ax.plot(2 * n[-1], gain[-1], "o", color=colour, ms=9, mec="white")
        last.append((gain[-1], margin[-1]))
        # All of the band is in the picture, unless a one-sided start makes it wider than anybody can read.
        reach = max(50, 12 * margin[-1])
        ends += [
            max((gain - margin).min(), gain[-1] - reach),
            min((gain + margin).max(), gain[-1] + reach),
        ]
        some = [*range(0, len(n) - 1, max(1, len(n) // 12)), len(n) - 1]
        tips += [
            (
                ax,
                2 * n[i],
                gain[i],
                f"{name} after {2 * n[i]} games\n{look.span(gain[i], margin[i], 0)} Elo",
            )
            for i in some
        ]
    low, high = min(-20, *ends), max(20, *ends)
    ax.set_ylim(low - 0.03 * (high - low), high + 0.03 * (high - low))
    ax.set_xlim(2 * n[0], 2 * n[-1] * 1.13)
    look.even(ax, across=False, says="equally strong", end=0)
    for one, y in zip(last, apart([gain for gain, _ in last], 0.07 * (high - low))):
        ax.annotate(
            look.span(*one, 0),
            (2 * n[-1], y),
            (9, 0),
            textcoords="offset points",
            va="center",
            weight="bold",
        )
    ax.set_xticks([t for t in ax.get_xticks() if 2 * n[0] <= t <= 2 * n[-1]])
    ax.yaxis.set_major_formatter(lambda v, _: look.signed(v, 0))
    ax.set(xlabel="Games played", ylabel="Elo")
    look.key(ax, list(zip(colours, results)), x=-0.01)
    look.chart(
        fig,
        finding,
        "Elo of your network while the games come in, with 95% margins",
        tips,
        top=1.15,
        left=0.09,
    )


def at_work(moves, line, views, hidden, value):
    """A film: a line of play, and beside it the inputs of the network, its sums and its score.

    `line`: the boards as records, White's view. `views` are the inputs, `hidden` the sums, both (White and Black, boards, ...),
    `value` the score for White on each board.
    """
    width, count = hidden.shape[2], len(moves)
    f = look.Film(
        "light",
        462,
        f"{count} moves on a board, and beside it the inputs of the network that change with each move, its {2 * width} sums, and the score",
    )
    f.text(24, 34, "A move changes only a few inputs", size=18, weight=600)
    f.text(
        24,
        56,
        "Your network plays both sides. Gold: the inputs that the last move has changed. Everything else in the first layer stays.",
        "soft",
    )
    f.board(40, 84, 37)
    times, _ = f.play(look.start(), moves, 1.6, 1.5, still=8, glide=0.45, end=2.5)
    path = lambda places, wide, fill: (
        f'<path d="{"".join(f"M{x:g} {y}h{wide:g}v8h-{wide:g}z" for x, y in places)}" fill="{fill}"/>'
        if places
        else ""
    )
    # An input is a kind of piece on a square, so each kind is a small board, squeezed to its 32 dark squares.
    place = lambda n, top: (
        374 + (n // 32) * 42 + PLACES[n % 32][0] // 2 * 9,
        top + (7 - PLACES[n % 32][1]) * 9,
    )
    across = width // 8  # the sums in eight lines, narrower if there are more of them
    sum_place = lambda n, top: (584 + n % across * 128 / across, top + n // across * 9)
    tops, arrow = (124, 286), f'fill="none" stroke="{look.AXIS}" stroke-width="1.5"/>'
    for top, who in zip(tops, ("White’s view", "Black’s view")):
        f.text(374, top - 12, who, size=14, weight=600)
        for k, (kind, more) in enumerate(
            (("own", "men"), ("own", "kings"), ("enemy", "men"), ("enemy", "kings"))
        ):
            f.text(374 + 42 * k, top + 87, kind, "soft", 11.5)
            f.text(374 + 42 * k, top + 100, more, "soft", 11.5)
        f.text(584, top + 87, f"{width} sums,", "soft", 11.5)
        f.text(584, top + 100, "blue where they are on", "soft", 11.5)
        f.add(
            path([place(n, top) for n in range(128)], 8, PALE),
            f'<path d="M548 {top + 36}h24m-6 -5l6 5l-6 5M724 {top + 36}h16" {arrow}',
        )
    f.add(
        f'<path d="M740 {tops[0] + 36}V{tops[1] + 36}M740 {sum(tops) // 2 + 36}h12m-6 -5l6 5l-6 5" {arrow}'
    )
    low, high = tops[1] + 72, tops[0]
    f.text(796, high - 12, "Points", size=14, weight=600, anchor="end")
    f.add(
        f'<rect x="764" y="{high}" width="14" height="{low - high}" rx="7" fill="{PALE}"/><path d="M758 {(low + high) / 2}h26" stroke="{look.AXIS}"/>'
    )
    f.text(771, low + 40, "for White", "soft", 11.5, "middle")
    changed = np.abs(np.diff(views, axis=1, prepend=views[:, :1])) > 0
    for i in range(len(line)):
        span = [
            (
                0 if i == 0 else times[i - 1] + 0.45,
                times[i] + 0.45 if i < count else f.seconds,
            )
        ]
        parts = []
        for v, top in enumerate(tops):
            on, new = views[v, i] > 0, changed[v, i]
            for part, fill in (
                (on & ~new, look.INK),
                (on & new, EDITED),
                (~on & new, look.GOLD),
            ):
                parts.append(
                    path([place(n, top) for n in np.flatnonzero(part)], 8, fill)
                )
            level = np.ceil(6 * hidden[v, i]).astype(int)
            shades = [look.between(k / 6, "#eceae4", *BLUES[1:]) for k in range(7)]
            parts += [
                path(
                    [sum_place(n, top) for n in np.flatnonzero(level == k)],
                    112 / across,
                    shades[k],
                )
                for k in range(7)
            ]
        chance = 100 * sigmoid(value[i] / 100)
        y = low - (low - high) * chance / 100
        parts.append(
            f'<circle cx="771" cy="{y:.1f}" r="9" fill="{look.BLUE}" stroke="#fff" stroke-width="3"/>'
        )
        parts.append(
            f'<text x="771" y="{low + 24}" text-anchor="middle" font-size="17" font-weight="600" fill="{look.INK}">{chance:.0f}</text>'
        )
        says = (
            f"{moves[i - 1]} changes {changed[0, i].sum()} of the 128 inputs of each view"
            if i
            else "The start of a game"
        )
        parts.append(
            f'<text x="374" y="{tops[1] + 138}" font-size="14" font-weight="600" fill="{look.INK}">{says}</text>'
        )
        f.shows(span, "".join(parts), still=i == 8, fade=0.12)
    look.film(f.svg())


def men(maps, hint):
    """What a man is worth on each square, one board for each evaluation: (title, line below it, worth by bit). The average man is 100."""

    def one(title, under, values):
        axes = "".join(
            f'<text x="{24 + (i + 0.5) * 36:g}" y="{54 + 8 * 36 + 16}" text-anchor="middle">{"abcdefgh"[i]}</text>'
            f'<text x="17" y="{54 + (7.5 - i) * 36 + 4:g}" text-anchor="end">{i + 1}</text>'
            for i in range(8)
        )
        squares = cells(
            values,
            24,
            54,
            36,
            lambda v: look.between((v - 60) / 80, *WORTH),
            lambda v: f"{v:.0f}",
        )
        return look.picture(
            f'<svg xmlns="http://www.w3.org/2000/svg" width="320" height="364" viewBox="0 0 320 364" font-family="{look.FONT}">'
            f"<title>What a man is worth on each square: {title}</title>"
            f'<text x="24" y="18" font-size="15" font-weight="600" fill="{look.INK}">{title}</text>'
            f'<text x="24" y="38" font-size="12.5" fill="{look.SOFT}">{under}</text>'
            f'<g font-size="12" fill="{look.SOFT}">{axes}</g>{squares}</svg>'
        )

    boards = "".join(
        f'<div style="flex:1 1 250px;max-width:340px">{one(*m)}</div>' for m in maps
    )
    row = f'<div style="display:flex;flex-wrap:wrap;gap:4px 14px;justify-content:center">{boards}</div>'
    look.put(
        f'<div class="lk-card">{row}<div class="lk-hint">{hint}</div></div>',
        "What a man is worth on each square",
    )


def misses(guess, truth, worst, says):
    """First sight against a long look, board by board, in points of 100. `worst`: which boards are drawn in orange. `says`: a tip for each."""
    fig, ax = plt.subplots(figsize=(9, 5.2))
    ax.plot([0, 100], [0, 100], color=look.SOFT, lw=1.4, ls=(0, (4, 2.7)), zorder=2.5)
    ax.plot(
        truth[~worst],
        guess[~worst],
        "o",
        color=look.tint(look.BLUE, 0.5),
        ms=5,
        mec="white",
        mew=0.6,
    )
    ax.plot(
        truth[worst], guess[worst], "o", color=look.ORANGE, ms=7, mec="white", mew=0.8
    )
    look.key(
        ax,
        [
            (look.tint(look.BLUE, 0.5), "nine boards of ten"),
            (look.ORANGE, "the tenth with the largest errors"),
        ],
        x=-0.01,
    )
    ax.set(
        xlim=(-2, 102),
        ylim=(-2, 102),
        xlabel="After a long look by champion 5, points of 100",
        ylabel="Your network at first sight, points of 100",
    )
    high = float(np.mean(guess[worst] > truth[worst]))
    title = f"Of its worst errors {high:.0%} are too hopeful, {1 - high:.0%} too gloomy"
    order = np.flatnonzero(worst)[np.argsort(-np.abs(guess - truth)[worst])][:15]
    look.chart(
        fig,
        title,
        "Each dot is a board from inside a search. On the dashed line both agree",
        [(ax, truth[i], guess[i], says[i]) for i in order],
        top=1.15,
        left=0.08,
    )
