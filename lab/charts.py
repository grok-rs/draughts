"""Draws the charts of the README into assets/, light and dark: python3 lab/charts.py

The numbers stand here, each with where it comes from, so that a chart can be checked and drawn again.
"""

import datetime
import json
import math
from pathlib import Path

import stats

LAB = Path(__file__).resolve().parent
ASSETS = LAB.parent / "assets"
THEMES = {
    "light": dict(paper="#ffffff", ink="#191919", soft="#666666", grid="#e7e7e7", axis="#9a9a9a", bar="#257de0", old="#b4b4b4", other="#8c8c8c", bad="#f47230"),
    "dark": dict(paper="#0d1117", ink="#efefef", soft="#a3a3a3", grid="#262c36", axis="#6b7280", bar="#338ced", old="#6b7280", other="#7d8590", bad="#e76624"),
}
FONT = "-apple-system,BlinkMacSystemFont,Segoe UI,Noto Sans,Helvetica,Arial,sans-serif"

# Games of each champion against the hand-written evaluation: pairs by points (0, 0.5, 1, 1.5, 2). One Kaggle session of
# 24 December 2026, 20 ms a move, tables of six pieces on both sides, all with the engine of champion 6.
LADDER = {
    1: [0, 2, 251, 168, 79],
    2: [0, 6, 226, 178, 90],
    3: [0, 6, 239, 174, 81],
    4: [0, 2, 227, 178, 93],
    5: [0, 1, 200, 182, 117],
    6: [0, 1, 204, 177, 118],
}
UNDER = {1: "14 M positions", 2: "46 M", 3: "150 M", 4: "152 M", 5: "302 M, deeper", 6: "302 M, wider"}

# Endings of three to five pieces against a perfect opponent, 100,000 nodes a move, 120 games each, 23 December 2026: half-moves
# lost against perfect play, a win given away counting as 60, with the 95% margin. The website's engine of 22 December, champion 6.
ENDINGS = {"Lost endings: given up too early": ((6.22, 1.38), (1.08, 0.47)), "Won endings: won too late": ((7.38, 2.69), (5.25, 1.60))}

# Won endings with kings, four and five pieces, at least 15 half-moves from the end (17 for the last), against a perfect opponent, 28
# December 2026: positions a move, endings, half-moves above the shortest win with the 95% margin, a win given away counting as 60,
# champion 6 before the research on endings and after it. `lab/endings/judge.py`: dev seed 9000 with 240 starts, check seed 3000,
# deep seeds 3 to 6. None of these starts was used to choose anything.
WINS = {"25,000": (3120, (7.40, 0.37), (2.46, 0.21)), "100,000": (780, (3.669, 0.426), (0.851, 0.122)), "3.2 million": (312, (2.47, 0.61), (0.19, 0.08))}

# Ways to play the first half-moves, `shashki perft 13`.
WAYS = [7, 49, 302, 1469, 7482, 37986, 190146, 929899, 4570586, 22444032, 110917189, 544770444, 2673979569]
# Positions champion 6 looks at from the start until a search of 1, 2, ... half-moves is done: the options of the website,
# 16 MB hash, one thread, no tables, 27 December 2026.
LOOKED = [
    9, 60, 238, 614, 1262, 2441, 3772, 7703, 11177, 44493, 85544, 100613, 159255, 258419, 370461, 544302, 941723, 1334086, 2036041,
    2920220, 5091230, 6762604, 9136015, 12091839,
]  # fmt: skip


class Chart:
    def __init__(self, theme, title, under, label, height=340):
        self.c, self.label = THEMES[theme], label
        self.parts, self.height = [f'<rect width="820" height="{height}" rx="8" fill="{self.c["paper"]}"/>'], height
        self.text(24, 34, title, size=18, weight=600)
        self.text(24, 56, under, "soft", 13)

    def text(self, x, y, text, color="ink", size=12, anchor="start", weight=400):
        self.parts.append(f'<text x="{x:.1f}" y="{y:.1f}" fill="{self.c[color]}" font-size="{size}" text-anchor="{anchor}" font-weight="{weight}">{text}</text>')

    def scale(self, base, top, ticks):
        """A vertical scale from 0 at `base` to the last tick at `top`."""
        self.y = lambda v: base - (base - top) * v / ticks[-1]
        for v in ticks:
            self.parts.append(f'<line x1="60" x2="796" y1="{self.y(v):.1f}" y2="{self.y(v):.1f}" stroke="{self.c["grid" if v else "axis"]}"/>')
            self.text(50, self.y(v) + 4, v, "soft", 12, "end")

    def bar(self, x, value, margin, says, color="bar"):
        top, base = self.y(value), self.y(0)
        self.parts.append(f'<path d="M{x - 14:.1f} {base:.0f}V{top + 4:.1f}q0 -4 4 -4h20q4 0 4 4V{base:.0f}z" fill="{self.c[color]}"/>')
        self.parts.append(f'<line x1="{x:.1f}" x2="{x:.1f}" y1="{self.y(max(value - margin, 0)):.1f}" y2="{self.y(value + margin):.1f}" stroke="{self.c["ink"]}" stroke-width="1.5"/>')
        self.text(x, self.y(value + margin) - 8, says, size=14, anchor="middle", weight=600)

    def line(self, d, color, width=1.0, more=""):
        self.parts.append(f'<path d="{d}" fill="none" stroke="{self.c[color]}" stroke-width="{width}" stroke-linejoin="round" stroke-linecap="round"{more}/>')

    def dot(self, x, y, color, r=4.5):
        self.parts.append(f'<circle cx="{x:.1f}" cy="{y:.1f}" r="{r}" fill="{self.c[color]}" stroke="{self.c["paper"]}" stroke-width="2"/>')

    def save(self, path):
        head = f'<svg xmlns="http://www.w3.org/2000/svg" width="820" height="{self.height}" viewBox="0 0 820 {self.height}" role="img" aria-label="{self.label}" font-family="{FONT}"><title>{self.label}</title>'
        path.write_text(head + "".join(self.parts) + "</svg>\n")


def ladder(theme):
    c = Chart(theme, "Six champions against the rules they began with", "Elo over the hand-written evaluation, 1,000 games each, with 95% margins",
              "Elo of champions 1 to 6 over the hand-written evaluation")
    found = {n: stats.elo(p) for n, p in LADDER.items()}
    top = 50 * (int(max(e + m for e, m in found.values())) // 50 + 1)
    c.scale(276, 84, range(0, top + 1, 50))
    for i, (n, (elo, margin)) in enumerate(found.items()):
        x = 60 + 736 * (i + 0.5) / len(found)
        c.bar(x, elo, margin, f"{elo:+.0f}")
        c.text(x, 298, f"Champion {n}", size=13, anchor="middle")
        c.text(x, 316, UNDER[n], "soft", 12, "middle")
    c.save(ASSETS / f"ladder-{theme}.svg")


def endings(theme):
    c = Chart(theme, "Lost endings: how much earlier than the longest defence", "Half-moves on average, against a perfect opponent, with 95% margins. Lower is better, 0 is perfect",
              "Half-moves given away in lost endings: 6.2 before, 1.1 with champion 6")
    c.scale(276, 84, range(0, 9, 2))
    lost = ENDINGS["Lost endings: given up too early"]  # the won ones are of 24 December, see WINS for later
    for side, color, name, (value, margin) in zip((-70, 70), ("old", "bar"), ("Before", "Champion 6"), lost):
        c.bar(428 + side, value, margin, f"{value:.1f}", color)
        c.text(428 + side, 298, name, size=13, anchor="middle")
    c.text(428, 318, "100,000 positions a move, 120 endings", "soft", 12, "middle")
    c.save(ASSETS / f"endings-{theme}.svg")


def wins(theme):
    c = Chart(theme, "Won endings: how much later than the shortest win", "Half-moves on average, against a perfect opponent, with 95% margins. Lower is better, 0 is perfect",
              "Half-moves above the shortest win, before and after the research on endings: 7.4 and 2.5 with 25,000 positions a move, 3.7 and 0.9 with 100,000, 2.5 and 0.2 with 3.2 million")
    c.scale(276, 84, range(0, 9, 2))
    for i, (nodes, (count, *results)) in enumerate(WINS.items()):
        middle = 60 + 736 * (i + 0.5) / 3
        for side, color, (value, margin), says in ((-46, "old", results[0], "Before"), (46, "bar", results[1], "Now")):
            c.bar(middle + side, value, margin, f"{value:.1f}", color)
            c.text(middle + side, 298, says, size=13, anchor="middle")
        c.text(middle, 318, f"{nodes} positions a move, {count:,} endings", "soft", 12, "middle")
    c.save(ASSETS / f"wins-{theme}.svg")


def tree(theme):
    c = Chart(theme, "What the engine does not look at", "From the start of a game, by half-moves ahead. Each line of the grid is a hundred times the one below",
              "Ways to play 13 half-moves: 2.7 billion. Positions champion 6 looks at for the same depth: 159 thousand", 440)  # fmt: skip
    left, right, top, base = 70, 780, 88, 384
    x = lambda n: left + (right - left) * n / 25
    y = lambda v: base - (base - top) * math.log10(v) / 10
    for power, says in ((0, "1"), (2, "100"), (4, "10,000"), (6, "1 million"), (8, "100 million"), (10, "10 billion")):
        c.line(f"M{left} {y(10**power):.1f}H{right}", "grid" if power else "axis")
        c.text(left + 2, y(10**power) - 6, says, "soft", 12)
    for n in (5, 10, 15, 20):
        c.text(x(n), base + 20, n, "soft", 12, "middle")
    c.text(right, base + 20, "half-moves ahead", "soft", 12, "end")
    for values, color, width in ((WAYS, "other", 2), (LOOKED, "bar", 2.5)):
        c.line("M" + "L".join(f"{x(n):.1f} {y(v):.1f}" for n, v in enumerate(values, 1)), color, width)
    n, ways, looked = len(WAYS), WAYS[-1], LOOKED[len(WAYS) - 1]
    c.line(f"M{x(n):.1f} {y(ways) + 9:.1f}V{y(looked) - 9:.1f}", "soft", 1.5, ' stroke-dasharray="6 4"')
    c.dot(x(n), y(ways), "other")
    c.dot(x(n), y(looked), "bar")
    c.text(x(n) + 12, y(ways) + 1, f"{ways / 1e9:.1f} billion ways to play {n} half-moves", size=14, weight=600)
    c.text(x(n) + 12, (y(ways) + y(looked)) / 2 + 4, f"one position for every {round(ways / looked, -2):,.0f} ways", "soft", 13)
    c.text(x(n) + 12, y(looked) + 24, f"{looked:,} positions looked at", size=14, weight=600)
    c.dot(x(20), y(LOOKED[19]), "bar")
    c.text(right, y(LOOKED[19]) + 28, "2.9 million for 20 half-moves, in 0.9 s", size=13, anchor="end")
    c.save(ASSETS / f"tree-{theme}.svg")


def experiments(theme):
    """Every experiment of the public research log that was judged by games."""
    found = json.loads((LAB / "notebooks" / "research-data.json").read_text())["experiments"]
    c = Chart(theme, "A lower loss is not a stronger network", f"The first {len(found)} experiments of the research log. Each is judged by 600 to 5,400 games, with 95% margins",
              "Elo of 28 experiments by how far they lowered the loss on positions held back: eight settings picked for a lower loss all lost, three that learned from positions inside the search gained", 480)  # fmt: skip
    left, right, top, base = 64, 784, 92, 412
    x = lambda v: left + (right - left) * (v + 4) / 24
    y = lambda v: top + (base - top) * (15 - v) / 55
    for v in range(-40, 11, 10):
        c.line(f"M{left} {y(v):.1f}H{right}", "grid" if v else "axis", 1 if v else 1.5)
        c.text(left - 10, y(v) + 4, f"{v:+d}".replace("-", "−") if v else "0", "soft", 12, "end")
    c.text(left - 40, 80, "Elo against the recipe in use", "soft", 12)
    for v in (0, 5, 10, 15, 20):
        c.text(x(v), base + 20, f"{v}%" if v else "same loss", "soft", 12, "middle")
    c.text(right, base + 40, "how much lower the loss on positions held back is than without the change", "soft", 12, "end")
    kinds = {"other": [], "bad": [], "bar": []}
    for e in found:
        kinds["bad" if e["automatic"] else "bar" if "positions from searches" in e["title"] else "other"].append(e)
    for color, some in kinds.items():
        for e in some:
            elo, margin = stats.elo(e["pairs"])
            at = x(100 * e["gain"] / e["base"])
            c.line(f"M{at:.1f} {y(elo - margin):.1f}V{y(elo + margin):.1f}", color, 1.5, ' opacity=".55"' if color == "other" else "")
            c.dot(at, y(elo), color, 5)
    c.text(x(7.6), y(-24), "Picked because the loss fell", size=14, weight=600)
    c.text(x(7.6), y(-24) + 18, f"All {len(kinds['bad'])} scored below zero", "soft", 13)
    c.text(right, y(-4), "Learned from positions inside the search", size=14, anchor="end", weight=600)
    c.text(right, y(-4) + 18, f"Two of the {len(kinds['bar'])} passed the test, the only ones of all {len(found)}", "soft", 13, "end")
    c.text(x(-3.6), y(-24), f"{len(kinds['other'])} other ideas", size=14, weight=600)
    c.text(x(-3.6), y(-24) + 18, "None passed", "soft", 13)
    c.save(ASSETS / f"experiments-{theme}.svg")


def status(theme, out=ASSETS):
    """The calendar of the README: what is done, what runs and what is planned. All of it stands in status.json."""
    s = json.loads((LAB / "status.json").read_text())
    day = datetime.date.fromisoformat
    first, last, now = day(s["from"]), day(s["to"]), day(s["as_of"])
    left, right, top, base, step = 24, 796, 84, 364, 92
    wide = (right - left) / (last - first).days
    x = lambda d: left + wide * (d - first).days
    c = Chart(theme, "What is done, what runs now, what comes next", "", f"What is done, what runs now and what comes next, state of {now.day} {now:%B %Y}", 412)
    bar, paper = c.c["bar"], c.c["paper"]
    # The state is told by the shape, not by the colour: filled, outlined, dashed.
    shape = {
        "done": f'fill="{bar}"',
        "running": f'fill="{bar}" fill-opacity=".25" stroke="{bar}" stroke-width="2"',
        "planned": f'fill="{paper}" stroke="{bar}" stroke-width="2" stroke-dasharray="5 4"',
    }

    def text(x, y, says, color="ink", size=15, anchor="start", weight=400):
        """With a rim in the colour of the paper, so that no line runs through a word."""
        c.parts.append(
            f'<text x="{x:.1f}" y="{y:.1f}" fill="{c.c[color]}" font-size="{size}" text-anchor="{anchor}" font-weight="{weight}" '
            f'stroke="{paper}" stroke-width="5" stroke-linejoin="round" paint-order="stroke">{says}</text>'
        )

    def box(x0, x1, y, high, kind):
        e = kind != "done"  # an outline lies half outside
        c.parts.append(f'<rect x="{x0 + e:.1f}" y="{y + e}" width="{x1 - x0 - 2 * e:.1f}" height="{high - 2 * e}" rx="4" {shape[kind]}/>')

    for week in range((last - first).days // 7 + 1):
        d = first + datetime.timedelta(7 * week)
        c.line(f"M{x(d):.1f} {top}V{base}", "grid")
        if abs((d - now).days) > 2:
            text(x(d), base + 24, f"{d.day} {d:%b}", "soft", anchor="middle" if week else "start")
    c.line(f"M{left} {base}H{right}", "axis")
    c.line(f"M{x(now):.1f} {top}V{base + 6}", "ink", 1.5)
    text(x(now), base + 24, f"{now.day} {now:%b}", anchor="middle", weight=600)
    text(right, 34, f"{now.day} {now:%B %Y}", "soft", anchor="end")
    at = left
    for kind, says in (("done", "done"), ("running", "running now"), ("planned", "planned, the dates are estimates")):
        box(at, at + 24, 50, 14, kind)
        text(at + 32, 62, says, "soft")
        at += 56 + 7.4 * len(says)
    for i, lane in enumerate(s["lanes"]):
        y = top + 24 + step * i
        text(left, y, f'{lane["name"]}<tspan dx="12" font-size="15" font-weight="400" fill="{c.c["soft"]}">{lane["says"]}</tspan>', size=17, weight=600)
        y += 14
        for begin, end, says, kind in lane.get("bars", []):
            x0, x1 = x(day(begin)) + 1, x(day(end)) + wide - 1  # the last day counts
            box(x0, x1, y, 16, kind)
            if x1 - x0 > 40:
                text(x0 + 6 * (kind == "running"), y + 35, says)
            else:
                text(x1 - 8, y + 35, says, anchor="end")
        for begin, says, kind in lane.get("dots", []):
            at = x(day(begin)) + wide / 2
            c.parts.append(f'<circle cx="{at:.1f}" cy="{y + 8}" r="7" {shape[kind]}/>')
            text(at if kind == "done" else at - 7, y + 35, says, anchor="middle" if kind == "done" else "start")
        if "after" in lane:
            text(x(now) + 12, y + 13, lane["after"], "soft")
    c.save(out / f"status-{theme}.svg")


if __name__ == "__main__":
    for theme in THEMES:
        status(theme)
        tree(theme)
        experiments(theme)
        endings(theme)
        wins(theme)
        if LADDER:
            ladder(theme)
