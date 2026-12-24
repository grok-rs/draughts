"""Draws the bar charts of the README into assets/, light and dark: python3 lab/charts.py

The numbers stand here, each with where it comes from, so that a chart can be checked and drawn again.
"""

from pathlib import Path

import stats

ASSETS = Path(__file__).resolve().parent.parent / "assets"
THEMES = {
    "light": dict(paper="#ffffff", ink="#191919", soft="#666666", grid="#e7e7e7", axis="#9a9a9a", bar="#257de0", old="#b4b4b4"),
    "dark": dict(paper="#0d1117", ink="#efefef", soft="#a3a3a3", grid="#262c36", axis="#6b7280", bar="#338ced", old="#6b7280"),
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
        self.parts.append(f'<path d="M{x - 23:.1f} {base:.0f}V{top + 4:.1f}q0 -4 4 -4h38q4 0 4 4V{base:.0f}z" fill="{self.c[color]}"/>')
        self.parts.append(f'<line x1="{x:.1f}" x2="{x:.1f}" y1="{self.y(max(value - margin, 0)):.1f}" y2="{self.y(value + margin):.1f}" stroke="{self.c["ink"]}" stroke-width="1.5"/>')
        self.text(x, self.y(value + margin) - 8, says, size=14, anchor="middle", weight=600)

    def save(self, path):
        head = f'<svg xmlns="http://www.w3.org/2000/svg" width="820" height="{self.height}" viewBox="0 0 820 {self.height}" role="img" aria-label="{self.label}" font-family="{FONT}"><title>{self.label}</title>'
        path.write_text(head + "".join(self.parts) + "</svg>\n")


def ladder(theme):
    c = Chart(theme, "Six generations of self-play", "Elo over the hand-written evaluation it began with, 1,000 games each, with 95% margins",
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
    c = Chart(theme, "Endings against a perfect opponent", "Half-moves lost a game against perfect play, 120 games each, with 95% margins. Lower is better",
              "Half-moves lost in endings: champion 6 against the engine before it")
    c.scale(276, 84, range(0, 13, 3))
    for i, (name, results) in enumerate(ENDINGS.items()):
        middle = 60 + 736 * (i + 0.5) / 2
        for side, color, (value, margin), says in ((-70, "old", results[0], "Before"), (70, "bar", results[1], "Champion 6")):
            c.bar(middle + side, value, margin, f"{value:.1f}", color)
            c.text(middle + side, 298, says, size=13, anchor="middle")
        c.text(middle, 318, name, "soft", 12, "middle")
    c.save(ASSETS / f"endings-{theme}.svg")


if __name__ == "__main__":
    for theme in THEMES:
        endings(theme)
        if LADDER:
            ladder(theme)
