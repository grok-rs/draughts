"""The drawings of research.ipynb. Each function takes its data as arguments and shows one picture, or returns the SVG of a film.

    from pictures import research
    research.ladder(charts.LADDER, charts.UNDER)

`data`, `candidates`, `experiments`, `screens`, `trials` and `work` are the lists of the same names in research-data.json, and `exams`
are the lines of lab/endings/results.tsv. Names of experiments and what each try was stand here, numbers in the notebook.
"""

import datetime as dt
import math
import textwrap
from collections import Counter

import look
import matplotlib.pyplot as plt
import numpy as np
import stats
from look import AXIS, BLUE, GRAY, INK, ORANGE, SOFT, signed, span

# What was new in each champion, for the flags of the timeline.
SHORT = {
    1: "the first network",
    2: "wider",
    3: "more games",
    4: "learns from inside the search",
    5: "deeper",
    6: "endings",
}

# The experiments of the lab by what they change, and what each one was.
FAMILIES = {
    "Which positions count": ["e0012", "e0013", "e0014", "e0015", "e0024", "e0025"],
    "What the target is": ["e0005", "e0006", "e0007", "e0016", "e0027", "e0028"],
    "Network and helper signals": [
        "e0017",
        "e0018",
        "e0019",
        "e0020",
        "e0021",
        "e0022",
        "e0023",
        "e0026",
    ],
    "Settings picked by loss": [
        "e0001",
        "e0002",
        "e0003",
        "e0004",
        "e0008",
        "e0009",
        "e0010",
        "e0011",
    ],
}
IDEAS = {
    "e0005": "Game result counts less (20%)", "e0006": "Game result counts more (60%)", "e0007": "Errors in sure wins count less",
    "e0012": "Search positions, 20% of the loss", "e0013": "Search positions, 50% of the loss",
    "e0014": "Search positions 50%, sure wins less", "e0015": "Repeated positions count once",
    "e0016": "Half cross-entropy, not squared error", "e0017": "Similar inputs share weights",
    "e0018": "A fixed counter for tempo", "e0019": "Helper signal: opposition", "e0020": "Helper signal: centre",
    "e0021": "Helper signal: bind", "e0022": "Helper signal: breakthrough", "e0023": "Helper signal: reserve",
    "e0024": "Close positions, 7–18 pieces, twice", "e0025": "One man up or down counts twice",
    "e0026": "Train with the engine’s rounding", "e0027": "Result counts more, 7–18 pieces",
    "e0028": "Score scale for each number of pieces", "e0029": "The deep design of champion 5",
}  # fmt: skip

WHO = {
    "a": "Principles in words",
    "b": "The search of the winner",
    "c": "The network for endings",
    "all": "Put together",
}
SAYS = {  # what each try was, in the order of results.tsv
    "a": [
        "Four pieces against a lone king count as won, and the score says how many half-moves are left",
        "Three kings against one: half-moves left by the roads that the lone king can still reach, instead of Petrov’s stages",
        "A lone king with at most two safe squares is searched deeper. Better, but one more win given away",
        "The same, and while the men run, roads held by the kings count too. Again one more win given away",
        "Both of these, but deeper only in searches that start with a lone king",
        "Four pieces: the leading man counts more, the second one a little. Numbers chosen among 30 on the same starts",
        "The deeper search also against a king with one man. Within luck",
        "While the men run, each square of the main road that the lone king can reach costs four half-moves. No gain",
        "Fewer rules for the same endings. Level, so a matter of taste",
    ],
    "b": [
        "A guide for two kings and a man against a king and one or two men. Weights chosen among 16",
        "The winner looks at every answer before it trusts an estimate. A little better, not clear",
        "The second network says whether the ending is still won. Fewer wins given away, but just short of the bar",
        "The same judge, but not where a rule in words already plays. Short of the bar, and 11% more work",
        "Judge and every answer together, the judge only where it could change the decision",
        "On the last half-move the defender’s empty gifts of a piece are left out",
    ],
    "c": [
        "The network for endings guides the winner too. Quicker everywhere, but in two endings it goes in circles, and one more win was given away",
        "On top of it quiet moves cost something. The best of four forms, no gain over the try before",
        "Seven forms of the search on top of the first try. The best is shown, none is clear",
        "The network guides the winner, and what the search learned about a position stays from move to move",
        "Three kings against one are guided by the network too, not by Petrov’s triangle",
        "At the end of a line the search asks its memory for a deeper value. Not clear",
        "Eleven forms of pruning and margins. The best is shown, none is clear",
        "Five rules for late quiet wins, forced moves and tempo. The best is shown, none helps",
        "It learns in the game: an estimate is corrected by how far the network was off with the hunted king and the men on the same squares",
        "Mirror images share the memory, and replies are looked at more closely than tries. Not clear on so few starts",
        "The same change on three times the starts, and now it is clear",
        "Eighteen forms of rounding, pruning and lessons. The best is shown, all are level or worse",
        "After every depth the end of the best line is searched deeper. Worse: only the favourite gets checked",
        "Near the end of a line the winner tries only his first moves. Worse in every form",
        "The search for moves without an alternative: more on the defender’s turn, less on the winner’s. Level",
        "Only depths of one parity, as the network errs less on the defender’s turn. Level",
        "A value of exactly 0, mostly from a repetition, is not remembered. Level",
    ],
    "all": [
        "Four pieces against a lone king count as won",
        "Three kings by the roads of the lone king",
        "A lone king that is nearly caught is searched deeper",
        "The leading man counts more",
        "The guide for two kings and a man",
        "The second judge. 11.7% more work",
        "No empty gifts on the last half-move. 19.6% more work",
        "The network guides the winner. The rules of the second agent are silent from here on, but the middlegame takes 2.2% more work",
        "Three kings by the network too",
        "It learns in the game. 2.3% more work in the middlegame",
        "Mirror images share the memory. 2.6% more work in the middlegame",
        "The silent rules of the second agent are taken out: the same moves in endings, and 0.9% more work in the middlegame than champion 6",
        "The engine of all three with fewer rules. 1.3% more work in the middlegame",
    ],
}  # fmt: skip

# What was taken out again: how results.tsv begins the line, the name in the chart, and what it is.
WHAT = {
    "keys without the clock": (
        "It remembers",
        "What the search found out about a position is kept from move to move, whatever the clock of quiet moves says",
    ),
    "the lessons": (
        "It learns in the game",
        "Where a win does not come nearer, the network was wrong, and so it is about every position with the hunted king and the men on the same squares",
    ),
    "the mirrors": (
        "A mirror image is the same position",
        "As long as there are only kings on the board",
    ),
    "three kings by the network": (
        "Three kings trust the network",
        "And no longer Petrov’s steps",
    ),
    "the look into the table": (
        "The horizon asks the memory first",
        "Before it trusts an estimate, the search looks whether it has met the position",
    ),
    "the one-sided reductions": (
        "Replies looked at more closely than tries",
        "Too small to be sure of. It was left out",
    ),
}

KINDS = {
    "self-play": ("Self-play", "The champion plays itself"), "gate": ("Matches of candidates", "80 candidates against the champion"), "experiment": ("Matches of experiments", "28 experiments against their twins"),
    "trial": ("Games to tune training", "112 settings, 200 games each"), "tune": ("Games to tune the search", "The first 8,400 games of 60,000"), "progress": ("Re-matches", "Three, nobody is selected by them"),
    "gpu screen": ("Tuning settings", "Groups of networks with other settings. No change was adopted"), "gpu train": ("Candidates", "Eight seeds at once"), "gpu experiment": ("Experiments", "Each beside its twins"),
}  # fmt: skip


def when(t):
    """The time of a record, which counts seconds, in UTC."""
    return dt.datetime.fromtimestamp(t, dt.timezone.utc)


def day(d, hour=12):
    """A day of December 2026 as seconds, for what is known by its day only."""
    return dt.datetime(2026, 12, d, hour, tzinfo=dt.timezone.utc).timestamp()


def games(pairs):
    """Games in a count of pairs."""
    return 2 * sum(pairs)


def pool(rows):
    """Elo and margin of several matches taken together."""
    return stats.elo(stats.add(*[r["pairs"] for r in rows]))


def difference(exam):
    """The difference of an exam and its margin. A last digit of 5 is rounded away from zero, as in the notes."""
    value, margin = map(float, exam["difference"].split("±"))
    return value + math.copysign(1e-9, value), margin


def lower(e):
    """By how many percent the loss of an experiment is lower than that of its twins."""
    return 100 * e["gain"] / e["base"]


def name(e):
    """An experiment in words."""
    return IDEAS.get(e["id"]) or (
        f"Automatic, learning rate {e['set']['LR']:.4f}" if e["automatic"] else e["id"]
    )


def colour(e):
    """Blue: learned from positions inside the search. Orange: picked for a lower loss."""
    return (
        ORANGE
        if e["automatic"]
        else BLUE
        if e["id"] in ("e0012", "e0013", "e0014")
        else GRAY
    )


def families(experiments):
    """The experiments by family. New ones stand by themselves until somebody sorts them into FAMILIES."""
    new = sorted({e["id"] for e in experiments} - set(sum(FAMILIES.values(), [])))
    return FAMILIES | ({"New since then": new} if new else {})


def about_experiment(e):
    """What the pointer reads on the mark of an experiment."""
    elo, margin = stats.elo(e["pairs"])
    how = (
        "as that of its twins"
        if abs(lower(e)) < 0.05
        else f"{abs(lower(e)):.1f}% {'lower' if lower(e) > 0 else 'higher'} than its twins"
    )
    more = (
        "\nIt set " + ", ".join(f"{k} {v:g}" for k, v in e["set"].items())
        if e["automatic"]
        else ""
    )
    return f"{e['id']}: {name(e)}\n{span(elo, margin)} Elo in {games(e['pairs']):,} games, {'passed' if e['verdict'] == 'better' else 'did not pass'}\nLoss {how}, benchmark {e['bench']}{more}"


def timeline(data, typed, crowned, events):
    """A film: positions from self-play over time with the champions on the curve. `typed` are later counts (time, positions), `crowned` the
    time of each champion, `events` (time, words)."""
    files = sorted(data, key=lambda p: p["time"])
    later = [
        (t, n) for t, n in typed if t > files[-1]["time"]
    ]  # newer records take the place of the typed counts
    times = [p["time"] for p in files] + [t for t, _ in later]
    counts = [
        *np.cumsum([p["positions"] for p in files]).tolist(),
        *(n for _, n in later),
    ]
    have = lambda t: float(np.interp(t, times, counts))
    f = look.Film(
        "light",
        570,
        "Positions from self-play from 16 to 28 December 2026, with the six champions on the curve. Champion 6 came at 1.2 billion positions, by 28 December there were 5.7 billion",
    )
    begin, slot = 0.8, 1.5
    f.seconds = begin + slot * len(events) + 3
    at_ = [begin + slot * i for i in range(len(events))]
    f.text(
        24,
        34,
        "Six champions came out of the first 1.2 billion positions",
        size=18,
        weight=600,
    )
    f.text(
        24,
        56,
        "All positions from self-play. Since 24 December free machines collect them for the next champion.",
        "soft",
    )
    left, right, top, base = 78, 796, 96, 338
    x = lambda t: left + (right - left) * (t - day(16)) / (day(28) - day(16))
    y = lambda n: base - (base - top) * n / 6e9
    for n in (0, 2, 4, 6):
        f.add(
            f'<path d="M{left} {y(n * 1e9):.1f}H{right}" stroke="{f.c["grid" if n else "axis"]}"/>'
        )
        f.text(left - 8, y(n * 1e9) + 4, f"{n} billion" if n else 0, "soft", 12, "end")
    for d in range(17, 29, 2):
        f.text(x(day(d, 0)), base + 18, f"{d} Dec", "soft", 12, "middle")
    # Of the records every sixth file is enough for the eye.
    way = [
        (x(t), y(n))
        for t, n in [*zip(times, counts)][: len(files) : 6]
        + [*zip(times, counts)][len(files) - 1 :]
    ]
    line = "L".join(f"{a:.1f} {b:.1f}" for a, b in way)
    f.add(
        f'<path d="M{way[0][0]:.1f} {base}L{line}V{base}z" fill="{f.c["bar"]}" opacity=".12"/><path d="M{line}" fill="none" stroke="{f.c["bar"]}" stroke-width="2.5" stroke-linejoin="round"/>'
    )
    shift = lambda t: f"transform:translate({x(t) - left:.1f}px,0)"
    frames = (
        [(0, shift(events[0][0]))]
        + [
            w
            for i, (t, _) in enumerate(events)
            for w in ((at_[i], shift(t)), (at_[i] + slot * 0.55, shift(t)))
        ]
        + [(f.seconds, shift(events[-1][0]))]
    )
    sheet = f'<rect width="{right - left + 8}" height="{base - top + 6}" fill="{f.c["paper"]}" opacity=".8"/><path d="M0 0V{base - top + 6}" stroke="{f.c["ink"]}"/>'
    f.add(
        f'<svg x="{left}" y="{top - 6}" width="{right - left + 4}" height="{base - top + 6}">',
        f.moves(frames, shift(events[-1][0] + 1e5), sheet),
        "</svg>",
    )
    heights = {1: 108, 2: 131, 3: 154, 4: 177, 5: 226, 6: 177}
    for n, high in heights.items():
        t, i = crowned[n], next(i for i, e in enumerate(events) if e[0] == crowned[n])
        flag = f'<path d="M{x(t):.1f} {y(have(t)):.1f}V{high}" stroke="{f.c["ink"]}" stroke-width="1.2"/><circle cx="{x(t):.1f}" cy="{y(have(t)):.1f}" r="4.5" fill="{f.c["bar"]}" stroke="{f.c["paper"]}" stroke-width="1.5"/>'
        flag += f'<circle cx="{x(t):.1f}" cy="{high}" r="10.5" fill="{f.c["gold"]}" stroke="{f.c["paper"]}" stroke-width="1.5"/><text x="{x(t):.1f}" y="{high + 4.5}" font-size="13" font-weight="700" text-anchor="middle" fill="{f.c["ink"]}">{n}</text>'
        flag += f'<text x="{x(t) + 16:.1f}" y="{high + 4.5}" font-size="13" fill="{f.c["ink"]}">{SHORT[n]}</text>'
        f.add(f'<g opacity=".22">{flag}</g>')
        f.shows([(at_[i], f.seconds)], flag, still=True)
    for i, (t, says) in enumerate(events):
        cx, cy = 24 + 392 * (i // 6), 392 + 30 * (i % 6)
        f.shows(
            [(at_[i], at_[i] + slot if i + 1 < len(events) else f.seconds)],
            f'<rect x="{cx}" y="{cy - 18}" width="380" height="27" rx="5" fill="{f.c["gold"]}" opacity=".45"/>',
            still=i + 1 == len(events),
            fade=0.1,
        )
        f.text(cx + 10, cy, f"{when(t):%-d %b}", "soft", 13)
        f.text(cx + 66, cy, says, size=13.5)
        n = have(t)
        shown = f"{n / 1e9:.2f} billion" if n >= 1e9 else f"{n / 1e6:.0f} million"
        f.shows(
            [(at_[i], at_[i] + slot if i + 1 < len(events) else f.seconds)],
            f'<text x="796" y="40" font-size="24" font-weight="600" text-anchor="end" fill="{f.c["ink"]}">{shown}</text>',
            still=i + 1 == len(events),
            fade=0.01,
        )
    return f.svg()


def ladder(results, under):
    """Bars: Elo over the hand-written rules by champion. `results` has pairs of games, `under` the words below."""
    fig, ax = plt.subplots(figsize=(9, 3.9))
    tips = []
    for n, pairs in results.items():
        elo, margin = stats.elo(pairs)
        ax.bar(n, elo, width=0.175, color=BLUE, zorder=2)
        ax.errorbar(n, elo, yerr=margin, color=INK, elinewidth=1.4, zorder=3)
        ax.annotate(
            signed(elo, 0),
            (n, elo + margin),
            (0, 5),
            textcoords="offset points",
            ha="center",
            weight="bold",
            size=12,
            bbox=dict(fc="white", ec="none", pad=1),
        )
        won, lost = pairs[3] + pairs[4], pairs[0] + pairs[1]
        tips.append(
            (
                ax,
                n,
                elo,
                f"Champion {n}: {span(elo, margin)} Elo\n{100 * stats.moments(pairs)[1]:.0f} of 100 points in 1,000 games\nOf 500 pairs of games it won {won}, lost {lost}",
            )
        )
    ax.set_xticks([*under], [f"Champion {n}\n{text}" for n, text in under.items()])
    ax.tick_params(axis="x", labelsize=10)
    for label in ax.get_xticklabels():
        label.set_color(INK)
    ax.set_ylim(0, 188)
    ax.set_xlim(0.5, len(under) + 0.5)
    ax.set_yticks(range(0, 151, 50))
    ax.grid(axis="x", visible=False)
    look.chart(
        fig,
        "The first network brought most of it",
        "Elo over the hand-written rules, 1,000 games each on 24 December, with 95% margins. Below: what it learned from",
        tips,
        left=0.065,
        low=0.7,
    )


def matches(met, winners):
    """Every candidate against the champion of its time. `winners` gives the number of a champion by the name of its network."""
    fig, ax = plt.subplots(figsize=(9, 4.3))
    tips, start = [], 0
    for won in (False, True):
        x = [i for i, c in enumerate(met) if (c["name"] in winners) == won]
        elo, margin = zip(*[stats.elo(met[i]["pairs"]) for i in x])
        look.dots(
            ax,
            x,
            elo,
            margin,
            BLUE if won else GRAY,
            9 if won else 7,
            across=False,
            zorder=4 if won else 3,
        )
    for i, c in enumerate(met):
        elo, margin = stats.elo(c["pairs"])
        if c["name"] in winners:
            ax.annotate(
                f"Champion {winners[c['name']]}",
                (i, elo + margin),
                (0, 5),
                textcoords="offset points",
                ha="center",
                weight="bold",
                size=10,
                bbox=dict(fc="white", ec="none", pad=1),
                zorder=5,
            )
        trained = "best of 8 on a GPU" if c["gpu"] else "one, on a processor"
        late = (
            ",\nwith those that came in after the verdict"
            if c["name"] in winners
            else ""
        )
        tips.append(
            (
                ax,
                i,
                elo,
                f"{c['name']}, {when(c['time']):%-d Dec %H:%M}\n{span(elo, margin)} Elo against champion {c['against']}, {games(c['pairs']):,} games{late}\n{c['width']} wide, recipe {c['recipe']}, {trained}\n{c['positions'] / 1e6:.0f} million positions, {c['epochs']:.0f} times through them",
            )
        )
    look.even(ax, across=False, says="level")
    for n in range(2, max(c["against"] for c in met) + 1):
        last = max(i for i, c in enumerate(met) if c["against"] <= n)
        ax.annotate(
            f"against champion {n}" if n > 2 else "against 1 and 2",
            ((start + last) / 2, -30),
            ha="center",
            color=SOFT,
            size=10,
        )
        if last < len(met) - 1:
            ax.axvline(last + 0.5, color=AXIS, lw=1)
        start = last + 1
    ax.set_ylim(-32, 24)
    ax.set_xlim(-4, len(met) + 4)
    ax.set_xticks([])
    ax.grid(axis="x", visible=False)
    ax.yaxis.set_major_formatter(lambda v, _: signed(v, 0))
    ax.set_xlabel(
        f"Candidates in the order in which they were trained, {when(met[0]['time']):%-d} to {when(met[-1]['time']):%-d %B}"
    )
    look.key(ax, [(BLUE, "Became champion"), (GRAY, "Did not win")])
    look.chart(
        fig,
        f"{len(met)} candidates met a champion that was a network, {sum(c['name'] in winners for c in met)} won",
        "Elo against the champion of the time, with 95% margins",
        tips,
        top=1.15,
        low=0.45,
        left=0.065,
    )


def walks(matches_, passes, runs, most):
    """A film of simulated matches as paths between two bounds, and how many of `runs` pass for each true gain. `matches_` are
    (true gain, path), the path as (pairs, likelihood ratio); `most` pairs are the end of a match."""
    f = look.Film(
        "light",
        430,
        f"Simulated matches as paths between two bounds. Of candidates that are 2 Elo better {passes[2]:.0%} pass, of those 8 Elo better {passes[8]:.0%}",
    )
    f.seconds, begin, end = 13.0, 0.8, 10.0
    f.text(
        24,
        34,
        "The match finds a gain of 8 Elo and misses one of 2",
        size=18,
        weight=600,
    )
    f.text(
        24,
        56,
        f"Left: {len(matches_)} simulated matches. Each path is what the games say so far, and it ends at one of the two bounds.",
        "soft",
    )
    left, right, top, base = 40, 470, 92, 368
    x = lambda n: left + (right - left) * n / most
    y = lambda v: (top + base) / 2 - (base - top) / 2 * max(-5.2, min(5.2, v)) / 5.4
    up, down = y(stats.BOUND), y(-stats.BOUND)
    f.add(
        f'<rect x="{left}" y="{top}" width="{right - left}" height="{up - top:.1f}" fill="{f.c["bar"]}" opacity=".08"/><rect x="{left}" y="{down:.1f}" width="{right - left}" height="{base - down:.1f}" fill="{f.c["grid"]}" opacity=".6"/>'
    )
    for v in (up, down):
        f.add(
            f'<path d="M{left} {v:.1f}H{right}" stroke="{f.c["soft"]}" stroke-dasharray="6 4"/>'
        )
    f.add(f'<path d="M{left} {y(0):.1f}H{right}" stroke="{f.c["axis"]}"/>')
    ends = []
    f.add(
        f'<svg x="{left}" y="{top}" width="{right - left + 8}" height="{base - top}"><g transform="translate({-left} {-top})">'
    )
    for true, way in matches_:
        color = "bad" if true < 4 else "bar"
        f.add(
            f'<path d="M{"L".join(f"{x(min(n, most)):.1f} {y(v):.1f}" for n, v in way)}" fill="none" stroke="{f.c[color]}" stroke-width="1.8" stroke-linejoin="round" opacity=".75"/>'
        )
        ends.append((*way[-1], color))
    shift = lambda n: f"transform:translate({x(n) - left:.1f}px,0)"
    sheet = f'<rect x="{left}" y="{top}" width="{right - left + 8}" height="{base - top}" fill="{f.c["paper"]}" opacity=".86"/><path d="M{left} {top}V{base}" stroke="{f.c["ink"]}"/>'
    f.add(
        f.moves(
            [
                (0, shift(0)),
                (begin, shift(0)),
                (end, shift(most * 1.05)),
                (f.seconds, shift(most * 1.05)),
            ],
            shift(most * 1.05),
            sheet,
            ' style="animation-timing-function:linear"',
        ),
        "</g></svg>",
    )
    for n, v, color in ends:
        reached = begin + (end - begin) * min(n, most) / most / 1.05
        f.shows(
            [(reached, f.seconds)],
            f'<circle cx="{x(min(n, most)):.1f}" cy="{y(v):.1f}" r="4.5" fill="{f.c[color]}" stroke="{f.c["paper"]}" stroke-width="1.5"/>',
            still=True,
        )
    f.text(right - 6, top + 18, "New champion", size=13, anchor="end", weight=600)
    f.text(right - 6, base - 9, "Dropped", size=13, anchor="end", weight=600)
    for n in (0, 1000, 2000, 3000, 4000):
        f.text(x(n), base + 18, f"{n:,}", "soft", 12, "middle")
    f.text((left + right) / 2, base + 38, "pairs of games", "soft", 12, "middle")

    left, right, top = 552, 790, 128
    x = lambda e: left + (right - left) * (e + 2) / 12
    y = lambda p: base - (base - top) * p
    f.text(left - 34, 100, f"How many pass, of {runs} for each true gain", "soft", 13)
    for p in (0, 0.5, 1):
        f.add(
            f'<path d="M{left} {y(p):.1f}H{right}" stroke="{f.c["grid" if p else "axis"]}"/>'
        )
        f.text(left - 8, y(p) + 4, f"{p:.0%}", "soft", 12, "end")
    f.add(
        f'<path d="M{"L".join(f"{x(e):.1f} {y(p):.1f}" for e, p in passes.items())}" fill="none" stroke="{f.c["soft"]}" stroke-width="2" stroke-linejoin="round"/>'
    )
    for e, color, dx, dy, anchor in (
        (0, "other", -4, -12, "middle"),
        (2, "bad", *((10, 14, "start") if passes[2] > 0.07 else (-2, -12, "middle"))),
        (4, "other", 11, 5, "start"),
        (8, "bar", 2, 26, "start"),
    ):
        f.add(
            f'<circle cx="{x(e):.1f}" cy="{y(passes[e]):.1f}" r="6" fill="{f.c[color]}" stroke="{f.c["paper"]}" stroke-width="2"/>'
        )
        f.text(
            x(e) + dx,
            y(passes[e]) + dy,
            f"{passes[e]:.0%}",
            size=14,
            weight=600,
            anchor=anchor,
        )
    for e in range(-2, 11, 2):
        f.text(x(e), base + 18, signed(e, 0), "soft", 12, "middle")
    f.text(
        (left + right) / 2,
        base + 38,
        "true gain of the candidate, Elo",
        "soft",
        12,
        "middle",
    )
    for cx, color, says in (
        (40, "bad", "truly 2 Elo better"),
        (190, "bar", "truly 8 Elo better"),
    ):
        f.add(f'<circle cx="{cx + 6}" cy="78" r="5" fill="{f.c[color]}"/>')
        f.text(cx + 17, 82, says, size=12.5)
    return f.svg()


def widths(candidates):
    """Candidates by width, trained on a GPU and on a processor."""
    WIDTHS = (128, 256, 384, 512)
    fig, ax = plt.subplots(figsize=(9, 3.7))
    tips = []
    for gpu, color, off in ((True, BLUE, -0.12), (False, ORANGE, 0.12)):
        for i, width in enumerate(WIDTHS):
            group = [
                c
                for c in candidates
                if c["against"] and c["width"] == width and c["gpu"] == gpu
            ]
            elo, margin = pool(group)
            look.dots(ax, [i + off], [elo], [margin], color, 10, across=False)
            ax.annotate(
                signed(elo),
                (i + off, elo),
                (-9 if gpu else 9, 0),
                textcoords="offset points",
                ha="right" if gpu else "left",
                va="center",
            )
            times = [c["epochs"] for c in group]
            tips.append(
                (
                    ax,
                    i + off,
                    elo,
                    f"{width} wide, trained on a {'GPU, the best of 8 each time' if gpu else 'processor, one at a time'}\n{len(group)} networks, {sum(games(c['pairs']) for c in group):,} games: {span(elo, margin)} Elo\nEach saw its data {min(times):.0f} to {max(times):.0f} times",
                )
            )
    look.even(ax, across=False, says="level")
    ax.set_xticks(range(4), [f"{w} wide" for w in WIDTHS], color=INK)
    ax.set_xlim(-0.5, 3.5)
    ax.set_ylim(-11.5, 4)
    ax.set_yticks([-10, -5, 0])
    ax.yaxis.set_major_formatter(lambda v, _: signed(v, 0))
    ax.grid(axis="x", visible=False)
    look.key(
        ax,
        [
            (BLUE, "Trained on a GPU, best of 8"),
            (ORANGE, "Trained on a processor, a single one"),
        ],
    )
    look.chart(
        fig,
        "Wide networks need the GPU",
        "Elo against the champion of the time, all matches together, with 95% margins. Until 20 December",
        tips,
        top=1.15,
        low=0.4,
        left=0.065,
    )


def experiments_by_family(experiments):
    """Every experiment with its margin, in families."""
    byid, groups = {e["id"]: e for e in experiments}, families(experiments)
    fig, ax = plt.subplots(figsize=(9, 1.75 + 0.2485 * (len(byid) + 1.5 * len(groups))))
    y, ticks, tips = 0, [], []
    for family, ids in groups.items():
        ax.annotate(
            family,
            (0, y),
            (-4, 0),
            xycoords=("axes fraction", "data"),
            textcoords="offset points",
            ha="right",
            va="center",
            weight="bold",
            size=11,
        )
        y += 1
        for i in sorted(ids, key=lambda i: -stats.elo(byid[i]["pairs"])[0]):
            elo, margin = stats.elo(byid[i]["pairs"])
            passed = byid[i]["verdict"] == "better"
            look.dots(ax, [elo], [y], [margin], colour(byid[i]))
            ax.annotate(
                span(elo, margin) + ("  passed" if passed else ""),
                (1, y),
                (8, 0),
                xycoords=("axes fraction", "data"),
                textcoords="offset points",
                va="center",
                size=10,
                weight="bold" if passed else "normal",
            )
            ticks.append((y, name(byid[i])))
            tips.append((ax, elo, y, about_experiment(byid[i])))
            y += 1
        y += 0.5
    look.even(ax)
    ax.set_yticks(*zip(*ticks), color=INK)
    ax.set_ylim(y - 0.6, -0.9)
    ax.set_xlim(-37, 14)
    ax.xaxis.set_major_formatter(lambda v, _: signed(v, 0))
    ax.grid(axis="y", visible=False)
    ax.set_xlabel(
        "Elo against networks trained with the recipe of the time. Dashed: level"
    )
    look.key(
        ax,
        [
            (BLUE, "Learned from search positions"),
            (ORANGE, "Picked for a lower loss"),
            (GRAY, "Other ideas"),
        ],
        x=-0.35,
    )
    passed = sum(e["verdict"] == "better" for e in experiments)
    look.chart(
        fig,
        f"{ {2: 'Two'}.get(passed, passed) } of {len(experiments)} experiments passed, with the same idea",
        "Elo with 95% margins, 600 to 5,400 games each, 17 to 20 December",
        tips,
        top=1.15,
        left=0.35,
        right=0.81,
    )


def loss_misleads(screens, experiments):
    """Two charts over the learning rate: what the loss said of the settings, and what the games said of those that were picked."""
    screens = [s for s in screens if s["loss"]]
    less = lambda row: 100 * (1 - row["loss"] / row["base"])
    auto = [e for e in experiments if e["automatic"]]
    fig, axes = plt.subplots(1, 2, figsize=(9, 4.4))
    tips = []
    axes[0].plot(
        [s["lr"] for s in screens],
        [less(s) for s in screens],
        "o",
        color=GRAY,
        ms=4,
        alpha=0.45,
        mew=0,
    )
    edges = np.geomspace(0.0003, 0.03, 11)
    side = lambda v: f"{abs(v):.1f}% {'lower' if v > 0 else 'higher'}"
    for low_, high_ in zip(edges, edges[1:]):
        part = [
            less(s)
            for s in screens
            if low_ <= s["lr"] < high_ or s["lr"] == high_ == edges[-1]
        ]
        middle = math.sqrt(low_ * high_)
        axes[0].plot(
            middle,
            np.median(part),
            "o",
            color=BLUE,
            ms=9,
            mec="white",
            mew=1.4,
            zorder=4,
        )
        tips.append(
            (
                axes[0],
                middle,
                np.median(part),
                f"Learning rate {low_:.4f} to {high_:.4f}\n{len(part)} networks\nLoss of the median {side(np.median(part))}, of the best {side(max(part))}",
            )
        )
    axes[0].set_ylim(-18, 10)
    axes[0].set_title(
        "What the loss said: lower by, in percent", size=11, weight="normal", pad=10
    )
    for e in auto:
        elo, margin = stats.elo(e["pairs"])
        look.dots(axes[1], [e["set"]["LR"]], [elo], [margin], ORANGE, across=False)
        tips.append((axes[1], e["set"]["LR"], elo, about_experiment(e)))
    axes[1].set_ylim(-38, 8)
    axes[1].set_title(
        "What the games said: Elo of eight of the best",
        size=11,
        weight="normal",
        pad=10,
    )
    for ax in axes:
        look.even(ax, across=False, says="as in use", end=0)
        ax.axvline(0.002, color=AXIS, lw=1)
        ax.annotate(
            "in use",
            (0.002, 0),
            (4, 4),
            xycoords=("data", "axes fraction"),
            textcoords="offset points",
            color=SOFT,
            size=9.5,
        )
        ax.set_xscale("log")
        ax.set_xlim(0.00025, 0.035)
        ax.set_xticks(
            [0.0005, 0.002, 0.008, 0.03], ["0.0005", "0.002", "0.008", "0.03"]
        )
        ax.minorticks_off()
        ax.set_xlabel("Learning rate")
        ax.yaxis.set_major_formatter(lambda v, _: signed(v, 0))
    look.chart(
        fig,
        "The loss and the games point in opposite directions",
        f"Left: {len(screens):,} networks, blue is the median of a group. Right: matches with 95% margins. 17 December",
        tips,
        top=1.25,
        left=0.06,
    )


def loss_and_games(experiments):
    """Every experiment by its loss and its Elo."""
    fig, ax = plt.subplots(figsize=(9, 4.9))
    tips = []
    # Dots that cover each other share one text.
    crowd = [e for e in experiments if abs(lower(e)) < 0.4]
    each = [f"{e['id']} {signed(stats.elo(e['pairs'])[0])}" for e in crowd]
    spot = (
        f"{len(crowd)} experiments stand here, with the loss of their twins within 0.4%. Their Elo:\n"
        + "\n".join(" · ".join(each[i : i + 3]) for i in range(0, len(each), 3))
        + "\nWhat they were stands in the appendix"
    )
    for e in experiments:
        elo, margin = stats.elo(e["pairs"])
        look.dots(
            ax,
            [lower(e)],
            [elo],
            [margin],
            colour(e),
            across=False,
            zorder=3 if colour(e) == GRAY else 4,
        )
        tips.append((ax, lower(e), elo, spot if e in crowd else about_experiment(e)))
    look.even(ax, across=False, says="level")
    ax.annotate("Picked because the loss fell", (7.6, -21), weight="bold", size=11)
    ax.annotate(
        "Benchmark 1, positions from games only.\nAll eight are below zero",
        (7.6, -22.5),
        color=SOFT,
        va="top",
        size=10,
    )
    ax.annotate(
        "Learned from positions inside the search",
        (18.3, -5.5),
        weight="bold",
        ha="right",
        size=11,
    )
    ax.annotate(
        "Benchmark 2, from games and searches.\nTwo of three passed",
        (18.3, -7),
        color=SOFT,
        ha="right",
        va="top",
        size=10,
    )
    ax.annotate("17 other ideas", (-4.3, -21), weight="bold", size=11)
    ax.annotate("None passed", (-4.3, -22.5), color=SOFT, va="top", size=10)
    ax.set_xlim(-4.8, 18.8)
    ax.set_ylim(-37, 12)
    ax.set_xticks([0, 5, 10, 15], ["the same", "5% lower", "10% lower", "15% lower"])
    ax.yaxis.set_major_formatter(lambda v, _: signed(v, 0))
    ax.set_xlabel("Loss on positions held back, compared with the twins")
    look.chart(
        fig,
        "A lower loss is not a stronger network",
        "All 28 experiments. Up: more Elo, with 95% margins. To the right: a lower loss",
        tips,
        left=0.065,
    )


def settings_by_games(trials):
    """Settings judged by games, beside the spread that luck alone gives. Returns recipe, settings, spread and luck."""
    found = []
    fig, axes = plt.subplots(1, 2, figsize=(9, 4.1), sharey=True)
    tips = []
    for ax, new, recipe in zip(axes, (False, True), (3, 4)):
        part = [t for t in trials if (t["set"]["VISITED_WEIGHT"] is not None) == new]
        elo, margin = map(np.array, zip(*[stats.elo(t["pairs"]) for t in part]))
        luck = math.sqrt(np.mean((margin / 1.96) ** 2))
        column = Counter()
        for i in np.argsort(elo):
            place = 2.5 * round(elo[i] / 2.5)
            column[place] += 1
            ax.plot(
                place,
                column[place],
                "o",
                color=GRAY if abs(elo[i] - elo.mean()) < 2 * luck else ORANGE,
                ms=9.5,
                mec="white",
                mew=1.2,
                zorder=3,
            )
            chosen = ", ".join(
                f"{k} {v:g}" for k, v in part[i]["set"].items() if v is not None
            )
            tips.append(
                (
                    ax,
                    place,
                    column[place],
                    f"{span(elo[i], margin[i])} Elo in 200 games\n{chosen}",
                )
            )
        found.append((recipe, len(part), elo.std(ddof=1), luck))
        x = np.linspace(-36, 31, 200)
        ax.plot(
            x,
            len(part)
            * 2.5
            * np.exp(-((x - elo.mean()) ** 2) / 2 / luck**2)
            / luck
            / math.sqrt(2 * math.pi),
            color=BLUE,
            lw=2,
            zorder=2,
        )
        ax.set_title(
            f"Recipe {recipe}, {len(part)} settings: spread {elo.std(ddof=1):.1f}, by luck {luck:.1f}",
            size=11,
            weight="normal",
            pad=8,
        )
        ax.set_xlabel("Elo against the recipe in use")
        ax.xaxis.set_major_formatter(lambda v, _: signed(v, 0))
        ax.set_xlim(-36, 31)
        ax.set_ylim(0, 17)
        ax.set_yticks(range(0, 16, 5))
        ax.grid(axis="x", visible=False)
    marks = [
        plt.Line2D([], [], color=c, marker="o", ls="", ms=8, mec="white", label=says)
        for c, says in (
            (GRAY, "One setting"),
            (ORANGE, "More than two standard errors from the mean"),
        )
    ]
    marks.append(plt.Line2D([], [], color=BLUE, lw=2, label="Luck alone"))
    fig.legend(
        handles=marks,
        loc="center left",
        bbox_to_anchor=(0.02, 1 - 0.88 / 4.1),
        ncols=3,
        handletextpad=0.4,
        columnspacing=1.6,
    )
    look.chart(
        fig,
        "What was left to tune is about as large as luck",
        "Each dot is a setting, judged by 100 pairs of games, 18 and 19 December. Spread is the standard deviation in Elo",
        tips,
        top=1.42,
        left=0.05,
    )
    return found


def label_errors(labels):
    """Errors of the labels in use and of new searches. `labels`: kind of position, then label, then (value, low, high)."""
    fig, axes = plt.subplots(1, 2, figsize=(9, 3.7), sharey=True)
    tips = []
    for ax, (which, found) in zip(axes, labels.items()):
        for i, (label, (value, low_, high_)) in enumerate(found.items()):
            ax.bar(i, value, width=0.24, color=BLUE if i else GRAY)
            ax.plot([i, i], [low_, high_], color=INK, lw=1.4)
            ax.annotate(
                f"{value:,}",
                (i, high_),
                (0, 4),
                textcoords="offset points",
                ha="center",
                weight="bold",
            )
            tips.append(
                (
                    ax,
                    i,
                    value,
                    f"{'The labels in use' if not i else f'A new search of {label} positions'}\nError {value:,}, 95% range {low_:,} to {high_:,}",
                )
            )
        ax.set_xticks(
            range(4),
            ["labels\nin use", *(f"{k}\npositions" for k in list(found)[1:])],
            color=INK,
        )
        ax.set_title(which, size=11, weight="normal", pad=8)
        ax.set_xlim(-0.5, 3.5)
        ax.set_ylim(0, 13200)
        ax.yaxis.set_major_formatter(lambda v, _: f"{v:,.0f}")
        ax.grid(axis="x", visible=False)
    look.chart(
        fig,
        "A search of 20,000 positions makes much better labels",
        "Squared error of the expected points against a search of 400,000 positions, in millionths, with 95% ranges",
        tips,
        top=1.15,
        low=0.62,
        left=0.075,
        wspace=0.08,
    )


def two_networks():
    """A film: the plain network of champion 4 and the deep one of champion 5, given the same time."""
    # Positions a second: README.md, "How it judges", and lab/notes.md
    f = look.Film(
        "light",
        318,
        "The plain network of champion 4 and the deep one of champion 5. In the time in which the deep one judges one position, the plain one judges two",
    )
    f.seconds, run = (
        11.5,
        8.0,
    )  # the networks work for `run` seconds, and then the count stands still
    f.text(
        24, 34, "One deep judgement in the time of two plain ones", size=18, weight=600
    )
    f.text(
        24,
        56,
        "On Kaggle champion 4 looks at 4.6 million positions a second and champion 5 at 2.3 million. On a laptop it is 11.8 and 7.3.",
        "soft",
    )
    box = lambda x, y, w, h=52: (
        f'<rect x="{x}" y="{y}" width="{w}" height="{h}" rx="8" fill="{f.c["paper"]}" stroke="{f.c["axis"]}" stroke-width="1.3"/>'
    )
    arrow = lambda x, y, w: (
        f'<path d="M{x} {y}h{w}m-5 -5l5 5l-5 5" fill="none" stroke="{f.c["axis"]}" stroke-width="1.6" stroke-linecap="round" stroke-linejoin="round"/>'
    )
    for y, who, what, deep in (
        (92, "Champion 4", "plain", False),
        (212, "Champion 5", "deep", True),
    ):
        f.text(24, y + 22, who, size=14, weight=600)
        f.text(24, y + 41, what, "soft", 13)
        parts = [
            (130, 118),
            (284, 118),
            *([(438 + 27 * k, 19) for k in range(4)] if deep else []),
            (576, 90),
        ]
        f.add(arrow(252, y + 26, 28), arrow(406, y + 26, 28 if deep else 166))
        if deep:
            f.add(
                arrow(544, y + 26, 28),
                f'<path d="M343 {y - 3}V{y - 20}H621V{y - 5}m-5 -6l5 6l5 -6" fill="none" stroke="{f.c["axis"]}" stroke-width="1.6" stroke-linecap="round" stroke-linejoin="round"/>',
            )
        # A dot runs through the network, twice as often through the plain one. It lights each part and leaves a mark for the position judged.
        turns, begin, end = 2 if deep else 4, 118, 666
        long_ = run / turns
        place = lambda x, seen=1: (
            f"transform:translate({x}px,{y + 26}px);opacity:{seen}"
        )
        frames = [
            w
            for k in range(turns)
            for w in (
                (k * long_, place(begin)),
                ((k + 0.92) * long_, place(end)),
                ((k + 0.92) * long_ + 0.01, place(begin, 0)),
                ((k + 1) * long_ - 0.01, place(begin, 0)),
            )
        ]
        frames.append((f.seconds, place(begin, 0)))
        f.add(
            f.moves(
                frames,
                place(420),
                f'<circle r="7" fill="{f.c["bar" if deep else "other"]}"/>',
                ' style="animation-timing-function:linear"',
            )
        )
        for x, w in parts:
            high = 60 if w == 19 else 52
            top = y + 26 - high // 2
            f.add(box(x, top, w, high))
            spans = [
                (
                    (k + 0.92 * (x - begin) / (end - begin)) * long_,
                    (k + 0.92 * (x + w - begin) / (end - begin)) * long_,
                )
                for k in range(turns)
            ]
            f.shows(
                spans,
                f'<rect x="{x}" y="{top}" width="{w}" height="{high}" rx="8" fill="{f.c["gold"]}" opacity=".5"/>',
                fade=0.12,
            )
        for x, big, small in (
            (189, "128 inputs", "for each side"),
            (343, "256 sums", "for each side"),
        ):
            f.text(x, y + 23, big, size=13, anchor="middle", weight=600)
            f.text(x, y + 41, small, "soft", 12, "middle")
        f.text(621, y + 31, "Score", size=13, anchor="middle", weight=600)
        if deep:
            f.text(488, y + 76, "4 small layers of 32 units", size=12, anchor="middle")
        for k in range(turns):
            f.shows(
                [((k + 0.92) * long_, f.seconds - 0.2)],
                f'<rect x="{690 + 26 * k}" y="{y + 12}" width="20" height="20" rx="4" fill="{f.c["bar" if deep else "old"]}"/>',
                still=True,
                fade=0.1,
            )
        f.shows(
            [(run, f.seconds - 0.2)],
            f'<text x="690" y="{y + 52}" font-size="14" font-weight="600" fill="{f.c["ink"]}">{turns} positions</text>',
            still=True,
            fade=0.1,
        )
    f.text(690, 84, "Judged so far", "soft", 12)
    return f.svg()


def endings_held(results):
    """Half-moves lost in endings by the engine before and by champion 6. `results` is charts.ENDINGS."""
    fig, ax = plt.subplots(figsize=(9, 3.4))
    tips = []
    for i, (which, both) in enumerate(results.items()):
        (old, m0), (new, m1) = both
        for value, margin, color, who, off in (
            (old, m0, GRAY, "The engine of the website before", -0.14),
            (new, m1, BLUE, "Champion 6", 0.14),
        ):
            look.dots(ax, [value], [i + off], [margin], color, 10)
            ax.annotate(
                f"{value:.1f}",
                (value, i + off),
                (0, 7 if off < 0 else -7),
                textcoords="offset points",
                ha="center",
                va="bottom" if off < 0 else "top",
                weight="bold",
            )
            tips.append(
                (
                    ax,
                    value,
                    i + off,
                    f"{who}\n{which}: {value} ± {margin} half-moves a game\n120 games against a perfect opponent",
                )
            )
    ax.set_yticks(range(2), [w.replace(": ", "\n") for w in results], color=INK)
    ax.set_ylim(1.6, -0.55)
    ax.set_xlim(0, 10.6)
    ax.grid(axis="y", visible=False)
    ax.set_xlabel("Half-moves lost a game against perfect play. Less is better")
    look.key(
        ax, [(GRAY, "The website’s engine before"), (BLUE, "Champion 6")], x=-0.005
    )
    look.chart(
        fig,
        "Champion 6 holds lost endings much longer",
        "Endings of 3 to 5 pieces against a perfect opponent, 100,000 positions a move, 120 games each, 95% margins",
        tips,
        top=1.15,
        left=0.2,
    )


def pairs_of_games(pairs):
    """A match as squares, one for each pair of games. `pairs` counts them by the points of the first player."""
    fig, ax = plt.subplots(figsize=(9, 3.5))
    colors = [BLUE] * pairs[3] + ["#e3e3e3"] * pairs[2] + [ORANGE] * pairs[1]
    ax.scatter(
        [i // 25 for i in range(3000)],
        [i % 25 for i in range(3000)],
        c=colors,
        marker="s",
        s=17,
        linewidths=0,
    )
    ax.set_xlim(-1, 120)
    ax.set_ylim(25, -1.2)
    ax.axis("off")
    for x, says, more, side in (
        (-0.4, f"{pairs[3]} won by champion 6", "", "left"),
        (60, f"{pairs[2]:,} shared, one point each", "", "center"),
        (119.4, f"{pairs[1]} lost", "", "right"),
    ):
        ax.annotate(
            says + (f" {more}" if more else ""),
            (x, 0),
            (0, 12),
            textcoords="offset points",
            ha=side,
            weight="bold",
            size=11,
        )
    look.chart(
        fig,
        "What +5.2 Elo looks like: 3,000 pairs of games",
        "Each square is a pair of games from the same opening, with colours changed. Sorted, not in the order played",
        top=1.05,
        low=0.15,
        left=0.025,
        right=0.975,
    )


def tries_on_endings(exams, start):
    """Every try of the research on endings with its margin. `start` is the cost of champion 6 before it."""
    tried = {
        who: [
            r
            for r in exams
            if r["branch"] == who
            and r["set"] in ("dev", "dev, 240 starts each")
            and r["cost"]
        ]
        for who in WHO
    }
    tried["all"] = [
        r for r in tried["all"] if r["commit"] != "-"
    ]  # the steps from champion 6 to the final engine
    fig, ax = plt.subplots(figsize=(9, 5.2))
    tips, x = [], 0
    for who, rows in tried.items():
        first, best = x, start
        ways = [(x - 0.7, best)]
        for i, r in enumerate(rows):
            cost, base, passed = (
                float(r["cost"]),
                float(r["base_cost"]),
                r["status"] == "keep",
            )
            change, margin = difference(r)
            ways.append((x, best))
            if (
                passed or who == "all"
            ):  # put together, every step stands on the one before
                best = cost
                ways.append((x, best))
            if who == "all":
                what = f"Step {i + 1}, everything so far against champion 6"
                hollow = {} if passed else dict(mfc="white", mec=BLUE, mew=1.6)
                look.dots(
                    ax,
                    [x],
                    [cost],
                    [margin],
                    BLUE,
                    9 if passed else 8,
                    across=False,
                    zorder=4,
                    **hollow,
                )
            else:
                what = f"{WHO[who]}, try {i + 1}: {'kept' if passed else 'thrown away'}"
                look.dots(
                    ax,
                    [x],
                    [cost],
                    [margin],
                    BLUE if passed else GRAY,
                    9 if passed else 7.5,
                    across=False,
                    zorder=4 if passed else 3,
                )
            says = (
                SAYS[who][i]
                if i < len(SAYS[who])
                else textwrap.shorten(r["description"], 150, placeholder=" …")
            )
            many = 3120 if "240" in r["set"] else 1040
            tips.append(
                (
                    ax,
                    x,
                    cost,
                    f"{what}\n{says}\n{base:.2f} → {cost:.2f} ({signed(change, 2)} ± {margin:.2f})\nWins given away: {r['given_away'].replace('->', '→')} of {many:,}",
                )
            )
            x += 1
        ways.append((x - 0.3, best))
        ax.plot(
            *zip(*ways),
            color=BLUE,
            lw=1.6,
            alpha=0.45,
            zorder=2,
            solid_joinstyle="round",
        )
        ax.annotate(
            textwrap.fill(WHO[who], 13),
            ((first + x - 1) / 2, 9.35),
            ha="center",
            va="top",
            weight="bold",
            size=10,
        )
        ax.annotate(
            f"{len(rows)} {'steps' if who == 'all' else 'tries'}",
            ((first + x - 1) / 2, 0.25),
            ha="center",
            color=SOFT,
            size=10,
        )
        if who != "all":
            ax.axvline(x + 0.1, color=AXIS, lw=1)
        x += 1.2
    ax.axhline(start, color=SOFT, lw=1.3, ls=(0, (4, 2.7)), zorder=1)
    ax.annotate(
        "champion 6",
        (x - 1.3, start),
        (0, -4),
        textcoords="offset points",
        ha="right",
        va="top",
        color=SOFT,
        size=10,
    )
    ax.set_xlim(-1.2, x - 0.8)
    ax.set_ylim(0, 9.5)
    ax.set_xticks([])
    ax.grid(axis="x", visible=False)
    marks = [
        ax.plot([], [], "o", color=c, mfc=inside, ms=8, mec=edge, mew=1.6, label=says)[
            0
        ]
        for c, inside, edge, says in (
            (BLUE, BLUE, "white", "Kept"),
            (GRAY, GRAY, "white", "Thrown away"),
            (BLUE, "white", BLUE, "Step with too much work"),
        )
    ]
    ax.legend(
        handles=marks,
        loc="lower left",
        bbox_to_anchor=(-0.005, 1.0),
        ncols=3,
        borderaxespad=0.2,
        handletextpad=0.2,
        columnspacing=1.4,
    )
    kept = [sum(r["status"] == "keep" for r in tried[who]) for who in "abc"]
    look.chart(
        fig,
        f"Three agents made {sum(len(tried[who]) for who in 'abc')} tries and kept {sum(kept)}",
        "Half-moves above the shortest win at 25,000 positions a move, with the 95% margin of each change",
        tips,
        top=1.15,
        low=0.25,
        left=0.05,
    )


def what_helped(exams):
    """What the engine loses when one of the changes is taken out again."""
    rows = []
    for r in exams:
        what = next(
            (
                v
                for k, v in WHAT.items()
                if r["description"].startswith(f"taken out: {k}")
            ),
            None,
        )
        if what and r["set"].startswith("fresh"):
            value, margin = difference(r)
            rows.append(
                (
                    what[0],
                    value,
                    margin,
                    BLUE if r["status"] == "stays" else GRAY,
                    f"{what[1]}\nWithout it: {signed(value, 2)} ± {margin:.2f} half-moves",
                )
            )
    look.forest(sorted(rows, key=lambda r: -r[1]), "What helped, by what the engine loses without it", "Half-moves added without it, at 25,000 positions a move on 6,240 to 18,720 endings, with 95% margins",
           "Half-moves a game. Dashed: no difference", (-0.05, 0.85), 3.8, left=0.38, digits=2, marks=[(BLUE, "Stays in the engine"), (GRAY, "Left out")])  # fmt: skip


def wins_sooner(results):
    """Half-moves above the shortest win before and after the research on endings. `results` is charts.WINS."""
    fig, ax = plt.subplots(figsize=(9, 3.9))
    tips = []
    for i, (looked, (count, old, new)) in enumerate(results.items()):
        for off, (value, margin), color, who in (
            (-0.12, old, GRAY, "Champion 6 before"),
            (0.12, new, BLUE, "Now"),
        ):
            ax.bar(i + off, value, width=0.09, color=color)
            ax.errorbar(i + off, value, yerr=margin, color=INK, elinewidth=1.4)
            ax.annotate(
                f"{value:.1f}",
                (i + off, value + margin),
                (0, 4),
                textcoords="offset points",
                ha="center",
                weight="bold",
                size=12,
                bbox=dict(fc="white", ec="none", pad=1),
            )
            tips.append(
                (
                    ax,
                    i + off,
                    value,
                    f"{who}, {looked} positions a move\n{value:.2f} ± {margin:.2f} half-moves above the shortest win\n{count:,} won endings",
                )
            )
    ax.set_xticks(
        range(3),
        [
            f"{looked} positions a move\n{count:,} endings"
            for looked, (count, *_) in results.items()
        ],
        color=INK,
    )
    ax.set_xlim(-0.55, 2.55)
    ax.set_ylim(0, 8.9)
    ax.grid(axis="x", visible=False)
    look.key(ax, [(GRAY, "Champion 6 before"), (BLUE, "Now")], x=-0.005)
    look.chart(
        fig,
        "Won endings are won sooner",
        "Half-moves above the shortest win against a perfect opponent, with 95% margins. 0 is perfect",
        tips,
        top=1.15,
        low=0.62,
        left=0.05,
    )


def hours_by_kind(work):
    """Hours of processors and of GPUs. Returns both sums and the hours by kind."""
    hours = Counter()
    for w in work:
        hours[w["kind"]] += w["seconds"] / 3600

    spent = {
        gpu: sum(h for k, h in hours.items() if k.startswith("gpu") == gpu)
        for gpu in (False, True)
    }
    fig, axes = plt.subplots(1, 2, figsize=(9, 3.3), width_ratios=[1.15, 1])
    tips = []
    for ax, gpu, what in (
        (axes[0], False, "Processors, hours of one session"),
        (axes[1], True, "GPUs, hours of one GPU"),
    ):
        part = sorted(
            (h, *KINDS[k], k)
            for k, h in hours.items()
            if k.startswith("gpu") == gpu and k in KINDS
        )
        for i, (h, label, more, kind) in enumerate(part):
            ax.barh(
                i,
                h,
                height=0.45 if not gpu else 0.225,
                color=ORANGE if kind == "gpu screen" else BLUE,
            )
            ax.annotate(
                f"{h:.1f}",
                (h, i),
                (6, 0),
                textcoords="offset points",
                va="center",
                weight="bold",
            )
            tips.append(
                (
                    ax,
                    h,
                    i,
                    f"{label}: {h:.1f} hours, {h / spent[gpu]:.0%} of all\n{more}",
                )
            )
        ax.set_yticks(range(len(part)), [p[1] for p in part], color=INK)
        ax.set_title(what, size=11, weight="normal", pad=6)
        ax.set_xlim(0, part[-1][0] * 1.18)
        ax.set_ylim(-0.6, len(part) - 0.4)
        ax.grid(axis="y", visible=False)
    look.chart(
        fig,
        "Most GPU time went into tuning that led to nothing",
        f"{spent[False]:.0f} hours of processors and {spent[True]:.0f} hours of GPUs, 16 to 20 December, as far as they were recorded",
        tips,
        top=1.12,
        low=0.35,
        left=0.225,
        wspace=0.52,
    )
    return spent, hours


def every_experiment(experiments):
    """The table of all experiments."""
    byid, groups = {e["id"]: e for e in experiments}, families(experiments)
    KIND = dict(zip(groups, ("positions", "target", "network", "settings", "new")))
    rows = []
    for family, ids in groups.items():
        for i in ids:
            e, (elo, margin) = byid[i], stats.elo(byid[i]["pairs"])
            rows.append(
                (
                    i,
                    KIND[family],
                    name(e),
                    f"{when(e['time']):%-d&nbsp;Dec}",
                    signed(lower(e)) + "%",
                    span(elo, margin),
                    f"{games(e['pairs']):,}",
                    "<b>passed</b>" if e["verdict"] == "better" else "no",
                )
            )
    if "e0029" not in byid:  # README.md, "What failed"
        rows.append(
            (
                "e0029",
                "network",
                IDEAS["e0029"],
                "by&nbsp;21&nbsp;Dec",
                "",
                "−18.8 ± 5.8",
                "1,200",
                "no",
            )
        )
    look.table(
        ["", "Kind", "Change", "Begun", "Loss lower by", "Elo", "Games", "Passed"],
        sorted(rows),
        right=(4, 5, 6),
    )
