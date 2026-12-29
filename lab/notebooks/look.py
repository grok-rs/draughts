"""The look of the public notebooks: colours, the style of charts, headline numbers, and boards that move.

    import look
    look.use()                                  one style for all charts of matplotlib
    look.hero("Title", "What it is about", [("+152", "Elo over the rules", "± 15")])
    look.show(fig, [(ax, x, y, "what the pointer reads there")])
    look.film(look.game(fen, moves, "Title", "What to look at", scores=[...]))
    look.glance([("Question", "..."), ("Answer", "...")])           the table at the top
    look.finding("Champion 6 wins 71 of 100 points, +152 ± 14 Elo", but="Both sides had endgame tables.")

The charts of matches are here too: `chart` (finding as the title), `dots`, `key`, `even`, `forest`.

Everything is one piece of HTML without scripts and without files from elsewhere, so it looks the same on Kaggle, in Jupyter and
in a saved page. Pictures that move are SVG with CSS, as in films.py, and stand still for readers who ask for less motion.
"""

import base64
import html
import io
import sys
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parents[1]))
from charts import FONT, THEMES
from films import BOARD, Film, at, points, start

# Blue for what the text is about, orange for what went wrong or is compared with it, grey for the rest. Blue and orange stay
# apart for colour-blind readers; orange is too light for text, so words are always in INK or SOFT.
BLUE, ORANGE, GRAY = THEMES["light"]["bar"], THEMES["light"]["bad"], THEMES["light"]["old"]
INK, SOFT, GRID, AXIS = (THEMES["light"][k] for k in ("ink", "soft", "grid", "axis"))
GREEN, SAND, GOLD, NIGHT = BOARD["dark"], BOARD["light"], BOARD["gold"], "#272f21"
WIDE = 900  # pixels; what a notebook on Kaggle has room for

CSS = f"""<style>
.lk{{max-width:{WIDE}px;font-family:{FONT};color:{INK};line-height:1.45;margin:6px 0 14px}}
.lk *{{box-sizing:border-box}}
.lk-hero{{display:flex;flex-wrap:wrap;align-items:center;gap:8px 28px;background:{NIGHT};color:#f8f4e8;border-radius:14px;padding:26px 30px}}
.lk-hero>div{{flex:1 1 380px}}
.lk-hero .lk-head{{font-size:30px;line-height:1.2;margin:0 0 10px;color:#fff!important;font-weight:700}}
.lk-hero .lk-under{{font-size:15.5px;margin:0;color:#e6dfcb!important}}
.lk-hero img{{flex:0 0 232px;width:232px}}
.lk-tiles{{display:grid;grid-template-columns:repeat(auto-fit,minmax(150px,1fr));gap:10px;margin-top:10px}}
.lk-tile{{background:#fff;border:1px solid {GRID};border-top:3px solid {GREEN};border-radius:8px;padding:12px 14px 11px}}
.lk-tile b{{display:block;font-size:27px;line-height:1.15;font-weight:650;color:{INK}}}
.lk-tile span{{display:block;font-size:13.5px;color:{INK};margin-top:3px}}
.lk-tile i{{display:block;font-style:normal;font-size:12.5px;color:{SOFT}}}
.lk-card{{background:#fff;border:1px solid {GRID};border-radius:10px;padding:10px 12px}}
.lk-card img{{display:block;width:100%;height:auto}}
.lk-say{{background:#fbf7ec;border-left:4px solid {GOLD};border-radius:0 8px 8px 0;padding:11px 16px;font-size:15px;color:{INK}}}
.lk-plot{{position:relative}}
.lk-dot{{position:absolute;width:18px;height:18px;margin:-9px 0 0 -9px;border-radius:50%}}
.lk-dot:hover,.lk-dot:focus{{outline:2px solid {INK};z-index:5}}
.lk-dot span{{display:none;position:absolute;bottom:24px;left:9px;transform:translateX(-50%);background:{INK};color:#fff;font-size:12.5px;line-height:1.4;padding:6px 10px;border-radius:6px;width:max-content;max-width:260px;pointer-events:none;white-space:pre-line}}
.lk-dot.r span{{left:auto;right:-4px;transform:none}}
.lk-dot.l span{{left:-4px;transform:none}}
.lk-dot.t span{{bottom:auto;top:24px}}
.lk-dot:hover span,.lk-dot:focus span{{display:block}}
.lk .lk-card table{{border-collapse:collapse;table-layout:auto;font-size:13.5px;width:100%;margin:0}}
.lk .lk-card tr :is(th,td){{text-align:left;vertical-align:top;white-space:normal}}
.lk .lk-card tr :is(th,td).n{{text-align:right;white-space:nowrap;font-variant-numeric:tabular-nums}}
.lk .lk-card table,.lk .lk-card tr,.lk .lk-card tr :is(th,td){{border-width:0!important;background:#fff!important}}
.lk .lk-card tr td{{border-bottom:1px solid {GRID}!important}}
.lk .lk-card tr th{{border-bottom:1px solid {AXIS}!important}}
.lk .lk-card table b{{font-weight:700!important}}
.lk .lk-glance tr td:first-child{{width:118px;color:{SOFT};font-weight:600}}
.lk .lk-glance tr:last-child td{{border-bottom:0!important}}
.lk-say b:first-child{{font-weight:650}}
.lk-but{{display:block;margin-top:5px;font-size:13.5px;color:{SOFT}}}
.lk th{{text-align:left;color:{SOFT};font-weight:600;border-bottom:1px solid {AXIS};padding:6px 10px}}
.lk td{{text-align:left;border-bottom:1px solid {GRID};padding:6px 10px;color:{INK};background:#fff}}
.lk-hint{{font-size:12.5px;color:{SOFT};margin:6px 2px 0}}
@media(max-width:560px){{.lk-hero{{padding:20px}}.lk-hero .lk-head{{font-size:24px}}
.lk-card{{overflow-x:auto}}.lk-card.wide table{{min-width:600px}}
.lk-plot,.lk-card>img{{width:720px!important;max-width:none!important}}
.lk-card:has(>.lk-plot,>img)::after{{content:"Move the picture sideways to see all of it.";position:sticky;left:0;display:block;font-size:12.5px;color:{SOFT};margin-top:6px}}}}
</style>"""


# Kaggle shows a notebook in a theme of its own, which colours headings and paragraphs, draws a grid in tables and makes b in them thin.
# So the headline has no h1 and no p (an h1 would also stand in the table of contents), and tables say what they want with weight.


def put(inside, plain="", name=None, update=False):
    """Shows a piece of HTML. `plain` is for places that show no HTML. What has a `name` can be shown again in its place with `update`."""
    from IPython.display import display

    more = {"display_id": name, "update": update} if name else {}
    display({"text/html": f'{CSS}<div class="lk">{inside}</div>', "text/plain": plain or "(a picture)"}, raw=True, **more)


def data(content, kind="svg+xml"):
    content = content.encode() if isinstance(content, str) else content
    return f"data:image/{kind};base64,{base64.b64encode(content).decode()}"


def picture(svg):
    """An SVG as an image of its own: its names and styles cannot meet those of another one on the same page."""
    label = html.escape(svg.split("<title>")[1].split("</title>")[0]) if "<title>" in svg else ""
    return f'<img src="{data(svg)}" alt="{label}">'


def use():
    """One style for all charts of matplotlib."""
    import matplotlib.pyplot as plt
    from matplotlib import font_manager

    here = {f.name for f in font_manager.fontManager.ttflist}
    fonts = [f for f in ("Noto Sans", "Open Sans", "Roboto", "DejaVu Sans") if f in here]
    plt.rcParams.update({
        "figure.dpi": 110, "savefig.dpi": 200, "figure.facecolor": "white", "font.size": 10.5,
        "font.sans-serif": fonts or ["DejaVu Sans"],
        "font.family": fonts or ["sans-serif"],  # all of them by name: a sign that the first one lacks comes from the next
        "axes.unicode_minus": True, "ytick.alignment": "center",
        "text.color": INK, "axes.labelcolor": SOFT, "xtick.color": SOFT, "ytick.color": SOFT, "axes.edgecolor": AXIS,
        "axes.spines.top": False, "axes.spines.right": False, "axes.spines.left": False, "axes.grid": True,
        "grid.color": GRID, "grid.linewidth": 0.8, "axes.axisbelow": True, "xtick.major.size": 0, "ytick.major.size": 0,
        "lines.linewidth": 2, "lines.solid_capstyle": "round", "legend.frameon": False, "legend.labelcolor": INK,
        "axes.titlesize": 13, "axes.titleweight": "bold", "axes.titlelocation": "left", "axes.titlepad": 14,
    })  # fmt: skip


def fit(fig):
    """Makes words smaller that would end outside the picture or in the next chart: how wide they are depends on the fonts of the machine."""
    fig.canvas.draw()
    pen = fig.canvas.get_renderer()
    for ax in [None, *fig.axes]:
        end = fig.bbox.x1 if ax is None else min([a.bbox.x0 for a in fig.axes if a.bbox.x0 > ax.bbox.x1] + [fig.bbox.x1])
        for text in fig.texts if ax is None else (ax.title, ax._left_title, ax._right_title):
            while text.get_text() and text.get_window_extent(pen).x1 > end - 8 and text.get_fontsize() > 7:
                text.set_fontsize(text.get_fontsize() - 0.25)


def show(fig, tips=(), alt="", hint=""):
    """Shows a chart on a card. `tips` are places in it, (axes, x, y, text), that say more when the pointer is on them."""
    import matplotlib.pyplot as plt

    fit(fig)
    fig.canvas.draw()
    wide, high = fig.canvas.get_width_height()
    dots = []
    for ax, x, y, text in tips:
        px, py = ax.transData.transform((x, y)) if not hasattr(x, "year") else ax.transData.transform((ax.convert_xunits(x), y))
        left, top = px / wide, 1 - py / high
        if ax.bbox.expanded(1.01, 1.02).contains(px, py):
            side = (" l" if left < 0.18 else " r" if left > 0.82 else "") + (" t" if top < 0.25 else "")
            dots.append(f'<a class="lk-dot{side}" tabindex="0" style="left:{100 * left:.2f}%;top:{100 * top:.2f}%"><span>{html.escape(text)}</span></a>')
    file = io.BytesIO()
    fig.savefig(file, format="png")  # no bbox_inches="tight": the places of the tips are those of the whole figure
    alt = alt or next((ax.get_title(loc="left") for ax in fig.axes if ax.get_title(loc="left")), "chart")
    plt.close(fig)
    hint = hint or ("Point at a mark, or tap it, to read more." if dots else "")
    put(f'<div class="lk-card"><div class="lk-plot"><img src="{data(file.getvalue(), "png")}" alt="{html.escape(alt)}">{"".join(dots)}</div>'
        + (f'<div class="lk-hint">{hint}</div>' if hint else "") + "</div>", alt)  # fmt: skip


def film(svg):
    """Shows a moving picture on a card."""
    put(f'<div class="lk-card">{picture(svg)}</div>')


def tiles(facts):
    """Headline numbers: (number, what it is, a remark)."""
    cell = lambda big, what, more="": f'<div class="lk-tile"><b>{big}</b><span>{what}</span><i>{more}</i></div>'
    return f'<div class="lk-tiles">{"".join(cell(*f) for f in facts)}</div>'


def hero(title, says, facts=(), svg=None):
    put(f'<div class="lk-hero"><div><div class="lk-head">{title}</div><div class="lk-under">{says}</div></div>{picture(svg or emblem())}</div>{tiles(facts) if facts else ""}', title)


def numbers(facts):
    put(tiles(facts), "\n".join(f"{f[1]}: {f[0]}" for f in facts))


def say(text, name=None, update=False):
    """One sentence that should not be missed."""
    put(f'<div class="lk-say">{text}</div>', text, name, update)


def finding(text, but=""):
    """What a result says, in one sentence with number and margin, and what speaks against it. For words that the run decides."""
    put(f'<div class="lk-say"><b>Finding:</b> {text}{f"<span class=lk-but><b>But:</b> {but}</span>" if but else ""}</div>', f"Finding: {text}" + (f" But: {but}" if but else ""))


def glance(rows):
    """The table at the top of a notebook: (what, answer)."""
    put(f'<div class="lk-card lk-glance"><table>{"".join(f"<tr><td>{a}</td><td>{b}</td></tr>" for a, b in rows)}</table></div>', "\n".join(f"{a}: {b}" for a, b in rows))


def table(heads, rows, right=()):
    """A small table. `right` are the columns of numbers."""
    of = lambda tag, i, v: f'<{tag}{" class=n" if i in right else ""}>{v}</{tag}>'
    line = lambda tag, row: "<tr>" + "".join(of(tag, i, v) for i, v in enumerate(row)) + "</tr>"
    put(f'<div class="lk-card{" wide" if len(heads) > 4 else ""}"><table>{line("th", heads)}{"".join(line("td", r) for r in rows)}</table></div>', "\n".join(" | ".join(map(str, r)) for r in rows))


def signed(value, digits=1):
    """+3.0 or −3.0, with a real minus."""
    return f"{value:+.{digits}f}".replace("-", "\N{MINUS SIGN}") if round(value, digits) else f"{0:.{digits}f}"


def span(value, margin, digits=1):
    return f"{signed(value, digits)} ± {margin:.{digits}f}"


def between(part, *colours):
    """A colour on the way through `colours`, for a part from 0 to 1."""
    part = min(max(part, 0), 1) * (len(colours) - 1)
    i = min(int(part), len(colours) - 2)
    a, b = ([int(c[k : k + 2], 16) for k in (1, 3, 5)] for c in colours[i : i + 2])
    return "#" + "".join(f"{round(x + (y - x) * (part - i)):02x}" for x, y in zip(a, b))


def tint(colour, share):
    """A colour mixed with white. Unlike a transparent one it hides the lines of the grid."""
    return between(share, "#ffffff", colour)


def chart(fig, finding, says, tips=(), top=0.95, low=0.6, left=0.09, right=0.98, wspace=0.2):
    """A chart with its finding as the title and, below it, what is drawn. `top` and `low` are the room above and below, in inches."""
    high = fig.get_figheight()
    fig.text(0.029, 1 - 0.3 / high, finding, size=14, weight="bold", va="center")
    fig.text(0.029, 1 - 0.57 / high, says, size=10.5, color=SOFT, va="center")
    fig.subplots_adjust(left=left, right=right, top=1 - top / high, bottom=low / high, wspace=wspace)
    show(fig, tips, alt=finding)


def dots(ax, x, y, margin, color, size=9, across=True, **more):
    """Estimates with their 95% margins, along x or, with `across` False, along y."""
    ax.errorbar(x, y, **{"xerr" if across else "yerr": margin}, fmt="o", color=color, ms=size, elinewidth=2, **{"mec": "white", "mew": 1.4, "zorder": 3, **more})


def key(ax, marks, x=0.0, **more):
    """A legend in one row above the chart: colour and name."""
    marks = [ax.plot([], [], "o", color=c, ms=8, mec="white", label=name)[0] for c, name in marks]
    ax.legend(handles=marks, loc="lower left", bbox_to_anchor=(x, 1.0), ncols=len(marks), borderaxespad=0.2, handletextpad=0.2, columnspacing=1.4, **more)


def even(ax, across=True, says="", end=1):
    """The dashed line of an even match, with its name at the `end` of a horizontal one."""
    (ax.axvline if across else ax.axhline)(0, color=SOFT, lw=1.4, ls=(0, (4, 2.7)), zorder=1)
    if says:
        ax.annotate(says, (end, 0), (0, 4), xycoords=("axes fraction", "data"), textcoords="offset points", ha="right" if end else "left", color=SOFT, size=9.5)


def forest(rows, finding, says, xlabel, limits, high, left=0.36, marks=(), step=None, digits=1, tail=0.13):
    """Rows of (name, estimate, margin, colour, tip): one line each, the number in words at the right. None leaves a gap."""
    import matplotlib.pyplot as plt

    fig, ax = plt.subplots(figsize=(9, high))
    lines, y = [], 0
    for row in rows:
        if row is None:
            y += 0.5
        else:
            lines.append((y, *row))
            y += 1
    for place, _, value, margin, color, _ in lines:
        dots(ax, [value], [place], [margin], color)
        ax.annotate(span(value, margin, digits), (1, place), (6, 0), xycoords=("axes fraction", "data"), textcoords="offset points", va="center", size=10.5)
    even(ax)
    ax.set_yticks([r[0] for r in lines], [r[1] for r in lines], color=INK)
    ax.set_ylim(y - 0.5, -0.6)
    ax.set_xlim(*limits)
    if step:
        first = -int(-limits[0] // step)
        ax.set_xticks([step * k for k in range(first, int(limits[1] // step) + 1)])
    ax.xaxis.set_major_formatter(lambda v, _: signed(v, 0 if float(v).is_integer() else 1))
    ax.grid(axis="y", visible=False)
    ax.set_xlabel(xlabel)
    if marks:
        key(ax, marks, x=-0.01)
    chart(fig, finding, says, [(ax, r[2], r[0], r[5]) for r in lines if r[5]], top=1.15 if marks else 0.85, left=left, right=1 - tail)


def pieces(fen):
    """The board of a position such as W:Wc3,Kd4:Bf6, as films.py wants it."""
    found = {}
    for side in fen.split(":")[1:]:
        for item in filter(None, side[1:].split(",")):
            found[at(item[-2:])] = side[0] + ("k" if len(item) == 3 else "m")
    return found


def rings(f, squares, color="gold"):
    for s in squares:
        x, y = f.centre(at(s))
        f.add(f'<circle cx="{x:g}" cy="{y:g}" r="{0.44 * f.side:.1f}" fill="none" stroke="{f.c[color]}" stroke-width="4"/>')


def board(fen, title="", says="", marks=(), side=44):
    """A position that stands still, with a few words beside it."""
    f = Film("light", 8 * side + 60, title or "A position")
    f.seconds = 1
    f.board(40, 20, side)
    rings(f, marks)
    for s, kind in pieces(fen).items():
        x, y = f.centre(s)
        f.add(f'<g transform="translate({x:g} {y:g})"><use href="#{kind[0]}"/>{"<use href=%s/>" % chr(34).join(("", "#k", "")) if kind[1] == "k" else ""}</g>')
    left = 40 + 8 * side + 34
    f.text(left, 52, title, size=19, weight=600)
    for i, line in enumerate(says if isinstance(says, (list, tuple)) else [says]):
        f.text(left, 80 + 22 * i, line, "soft", 14)
    return f.svg()


def game(fen, moves, title, under="", scores=None, names=("White", "Black"), slot=0.9, glide=0.36, hop=0.3, end=3.5, still=None):
    """A game or a line of play that moves. `fen` may be "startpos". `scores` is what an engine said about White before each move, in
    hundredths of a man, None where it said nothing; they are drawn as the points White can expect, and appear with the moves."""
    side, n = 46, len(moves)
    still = n if still is None else still
    f = Film("light", 500, f"{title}. {under}")
    f.text(24, 34, html.escape(title), size=18, weight=600)
    f.text(24, 56, html.escape(under), "soft")
    f.board(40, 80, side)
    times, last = f.play(start() if fen == "startpos" else pieces(fen), moves, 1.2, slot, still=still, glide=glide, hop=hop, end=end)
    left, right = 470, 796

    if scores:
        top, base = 118, 330
        x = lambda i: left + 26 + (right - left - 26) * i / max(n - 1, 1)
        y = lambda p: base - (base - top) * p / 100
        f.text(left, 96, "Points White can expect, in percent", "soft", 13)
        for p in (0, 50, 100):
            f.add(f'<path d="M{left + 26} {y(p):.1f}H{right}" stroke="{f.c["axis" if p == 50 else "grid"]}"/>')
            f.text(left + 18, y(p) + 4, p, "soft", 12, "end")
        dots = [(x(i), y(points(s))) for i, s in enumerate(scores) if s is not None]
        f.add(f'<path d="M{"L".join(f"{a:.1f} {b:.1f}" for a, b in dots)}" fill="none" stroke="{f.c["bar"]}" stroke-width="2.5" stroke-linejoin="round"/>')
        # A sheet of paper over what is still to come; the line shows through it.
        shift = lambda i: f"transform:translate({x(i) - left - 26:.1f}px,0)"
        frames = [(0, shift(0))] + [(t, shift(i)) for i, t in enumerate(times)] + [(f.seconds, shift(n - 1))]
        sheet = f'<rect width="{right - left}" height="{base - top + 12}" fill="{f.c["paper"]}" opacity=".84"/><path d="M0 0V{base - top + 12}" stroke="{f.c["ink"]}"/>'
        f.add(f'<svg x="{left + 26}" y="{top - 6}" width="{right - left - 20}" height="{base - top + 12}">', f.moves(frames, shift(n - 1), sheet, ' style="animation-timing-function:linear"'), "</svg>")
        for i in sorted({0, (n - 1) // 2, n - 1}):
            f.text(x(i), base + 18, i + 1, "soft", 12, "middle")
        first = 376
    else:
        first = 104

    # The moves, the one that is played on gold. If there is no room for all, they run past the gold and not the gold past them.
    f.text(left, first, "Moves", "soft", 13)
    white = fen == "startpos" or fen[0] == "W"
    room = max(3, int((478 - first - 14) // 26))
    size = lambda m: 13 if len(m) < 22 else 11
    row = lambda i, m: f'<text x="10" y="{26 * i + 18}" fill="{f.c["ink"]}" font-size="{size(m)}"><tspan fill="{f.c["soft"]}">{i + 1}</tspan><tspan x="42" font-weight="600">{html.escape(m)}</tspan><tspan x="{right - left - 10}" text-anchor="end" fill="{f.c["soft"]}">{names[(i % 2 == 0) != white]}</tspan></text>'
    rows = "".join(row(i, m) for i, m in enumerate(moves))
    gold = lambda y: f'<rect y="{y}" width="{right - left}" height="26" rx="5" fill="{f.c["gold"]}" opacity=".45"/>'
    top_row = lambda i: min(max(i - room // 2, 0), max(n - room, 0))  # the first move that is seen while move `i` is played
    steps = lambda place: [(0, place(0))] + [w for i, t in enumerate(times[1:]) for w in ((t - 0.12, place(i)), (t, place(i + 1)))] + [(f.seconds, place(n - 1))]
    down, up = (lambda i: f"transform:translate(0,{26 * (i - top_row(i))}px)"), (lambda i: f"transform:translate(0,{-26 * top_row(i)}px)")
    now = max(0, min(still, n) - 1)
    f.add(f'<svg x="{left}" y="{first + 10}" width="{right - left}" height="{room * 26}">')
    f.add(f.moves(steps(down), down(now), gold(0)), f.moves(steps(up), up(now), rows), "</svg>")
    return f.svg()


def emblem():
    """The small board of the headline: the last move of the first puzzle in puzzles/puzzles.json, in which a man takes five."""
    f = Film("light", 0, "A man takes five in one move and becomes a king on the way")
    f.parts = []
    f.board(0, 0, 40)
    f.parts = [p for p in f.parts if not p.startswith("<text")]
    f.play(pieces("W:Wh6,c7:Bb2,d2,f2,h2,c5,g7"), ["h6:f8:a3:c1:e3:g1"], 1.6, 1.0, still=0, hop=0.62, end=2.4)
    return f.svg().replace('width="820" height="0" viewBox="0 0 820 0"', 'width="320" height="320" viewBox="0 0 320 320"')


def loop(numbers=("", "", "", "")):
    """How the lab learns, as a wheel that turns. `numbers` is a line under each of the four stations."""
    f = Film("light", 292, "The loop of the lab: self-play makes positions, positions train a network, the candidate plays a match against the champion. If it wins it becomes the champion and plays the next games, if not it is dropped")
    f.seconds = 12.0
    f.text(24, 34, "One turn of the wheel", size=18, weight=600)
    f.text(24, 56, "The champion makes the games that its own successor learns from.", "soft")
    spots = [(24, "1  Self-play", "The champion plays itself"), (222, "2  Positions", "With a score and a result"), (420, "3  Training", "A network learns both"), (618, "4  Match", "Candidate against champion")]
    y, w, h = 92, 178, 92
    lit = [(0.3, 2.8), (2.8, 5.3), (5.3, 7.8), (7.8, 9.6)]
    for (x, head, says), more, (a, z) in zip(spots, numbers, lit):
        f.add(f'<rect x="{x}" y="{y}" width="{w}" height="{h}" rx="10" fill="{f.c["paper"]}" stroke="{f.c["grid"]}" stroke-width="1.5"/>')
        f.shows([(a, z)], f'<rect x="{x}" y="{y}" width="{w}" height="{h}" rx="10" fill="{f.c["gold"]}" opacity=".3"/>', still=False)
        f.text(x + 14, y + 28, head, size=15, weight=600)
        f.text(x + 14, y + 50, says, "soft", 11.5)
        f.text(x + 14, y + 74, more, size=12.5, weight=600)
    arrow = lambda d, c: f'<path d="{d}" fill="none" stroke="{f.c[c]}" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"/>'
    for x in (202, 400, 598):
        f.add(arrow(f"M{x + 3} {y + 46}h13m-5 -5l5 5l-5 5", "axis"))
    low = 246
    f.add(arrow(f"M707 {y + h + 4}V{low}H113V{y + h + 6}m-6 7l6 -7l6 7", "bar"), arrow(f"M760 {y + h + 4}v64m-6 -7l6 7l6 -7", "axis"))
    f.text(410, low + 22, "Wins: the new champion plays the next games", size=13, anchor="middle", weight=600)
    f.text(796, y + h + 92, "Does not win: dropped", "soft", 13, "end")
    put_ = lambda x, y: f"transform:translate({x}px,{y}px)"
    way = [(0, put_(113, y + h)), (0.3, put_(113, y + h)), (2.6, put_(113, y + h)), (3.0, put_(311, y + h)), (5.1, put_(311, y + h)), (5.5, put_(509, y + h)), (7.6, put_(509, y + h)), (8.0, put_(707, y + h)),
           (9.4, put_(707, y + h)), (9.7, put_(707, low)), (11.2, put_(113, low)), (11.6, put_(113, y + h)), (12.0, put_(113, y + h))]  # fmt: skip
    f.add(f.moves(way, put_(707, y + h), f'<circle r="9" fill="{f.c["bar"]}" stroke="{f.c["paper"]}" stroke-width="3"/>'))
    return f.svg()
