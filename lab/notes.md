# Research log · 19 December 2026

## Positional features on recipe 4, benchmark 2

[Kaggle GPU v10](https://www.kaggle.com/code/dromix/shashki-lab-gpu) completed the five
requested comparisons. Each trained eight paired seeds. Holdout improvement is the relative
change in mean loss compared to the matching controls. Elo uses the paired game counts and
the lab's approximate 95% margins.

| Experiment | Training target | Loss improvement | Games | Elo | Verdict |
|---|---|---:|---:|---:|---|
| e0019 | Opposition with open forward squares | +0.083% | 600 | −3.5 ± 6.0 | Rejected |
| e0020 | Supported central men | −0.118% | 600 | −2.9 ± 5.7 | Rejected |
| e0021 | Two opposing men on adjacent forward diagonals | +0.100% | 1,200 | +0.6 ± 4.5 | Rejected |
| e0022 | Open promotion step | −0.029% | 600 | −3.5 ± 6.0 | Rejected |
| e0023 | Supported forward mobility | −0.031% | 600 | 0.0 ± 6.4 | Rejected |

No match faults. These are training signals, not exhaustive models of the tactical motifs.
In particular e0021 measures local contact, not whether both enemy men are immobilized.
None passed the existing sequential test. No change to recipe 4.

## Isolated handicap pilot

[Private pilot, version 1](https://www.kaggle.com/code/dromix/shashki-handicap-pilot)
trained eight width-256 seeds. The retained 1,200,000 records included 688,773 search
positions. The training sampler gave searches half of each batch. The input shards were
600,000 normal, 300,000 odds, 180,000 IDF starts and 120,000 defensive continuations
from 678 distinct setups after eight plies of earlier losses.

The best validation loss was 0.015460 (seed 2). The holdout is specific to this pilot.
Training ran 23,720 steps, about 327 epochs. Against frozen champion 4 on standard
openings, the pilot won 150, drew 277 and lost 173, for −13.3 ± 7.5 Elo with no faults.
The paired score counts were [0, 34, 255, 11, 0]. No promotion.

The small dataset was visited far more often than the dataset that produced champion 4.
A controlled follow-up would use equal numbers of distinct records, seeds, steps and
opening pairs for the mixed and ordinary distributions. The pilot alone cannot
separate the effect of the new distribution from data size or overfitting.

In the [handicap benchmark](../play/baseline.md) the reviewed pilot score was
0 wins, 3 draws and 2,397 losses. Two original draw calls had forced recaptures.
Both slower diagnostic sets yielded 24 losses each. Champion 4 remains active.

## Champion 5 research cycle

CPU version 9 started with the existing production bundle. Experiments e0024–e0027
use frozen r0004-b0002 with paired controls. Re-running `python decisions.py`
skips existing titles on that baseline. Run the tests with RECIPE4 pointing to
the frozen recipes/0004.py to include gradient and control-equivalence checks.

| Experiment | Independent change |
|---|---|
| e0024 | Double weight at 7–18 pieces and 25–75% search expectation |
| e0025 | Double weight for one fewer man with equal kings at 10–45%, and the inverse at 55–90% |
| e0026 | Simulate integer rounding in the forward pass |
| e0027 | Raise result share to 60% for game records with 7–18 pieces |

Weights are normalized within games and search samples. Search samples have
no final result. Promotion remains subject to the existing paired match test.

## Separate table-free lineage

[Private CPU version 1](https://www.kaggle.com/code/dromix/shashki-tablefree)
starts with the handwritten evaluator. The source-only job has no private hub
credentials, data files, opening book, network or ending databases. Each
generation plays with the preceding model, records two search samples per
eligible move and trains new random weights on accumulated records. The game
result comes from actual play with the local draw rules. Validation uses the
held-back tail of the new shard. The job writes lineage.json and three network
files to Kaggle outputs. No production promotion or change to the public site
is automatic.

| Generation | New records targeted | Nodes per move | Width | CPU training seconds |
|---|---:|---:|---:|---:|
| 1 | 4 million | 3,000 | 128 | 600 |
| 2 | 8 million | 4,000 | 256 | 900 |
| 3 | 12 million | 5,000 | 256 | 1,200 |

To start another independent lineage run `python tablefree.py --submit` from
the lab directory. No artifacts from earlier runs are imported.

## Endgame distillation

[Private Kaggle CPU version 1](https://www.kaggle.com/code/dromix/shashki-distill)
starts from the pinned champion 4 network. It runs separately from the
table-free bootstrap and the production lab. Reproduce from the lab folder
with `python distill.py --submit` and a local copy of champion4.bin.

The teacher samples 4,001,200 unique quiet, playable positions from 2–6
pieces. White represents the mover. Table win, draw and loss map directly
to expected points 1, 0.5 and 0 with a fresh 30-ply clock. The table model
omits repetition history and IDF material-specific deadlines. Results are
training labels, never certificates. Every twentieth position within each
piece count goes into a disjoint holdout (200,060 boards). This split
does not imply that champion 4 never encountered the same boards.

Both rounds generate ordinary self-play without tables. Keep only positions
above six pieces in the ordinary training buffer. The first round uses
2 million raw records from champion 4 and 25% teacher samples per batch.
The second adds 3 million raw records from student 1 and reduces the
teacher share to 12.5%. Both train for 600 seconds with simulated integer
rounding. The fixed candidate is student 2. No validation-based selection.

Kaggle outputs include student-1.bin, student-2.bin, metrics.json and
match.txt. Metrics cover static expected-score MSE and nearest-class
accuracy at 0.25 and 0.75 with confusion matrices in loss, draw, win
order. The match pairs colours over 600 openings, at 20 ms per move with
tables disabled for both players. Review faults and the paired score before
drawing conclusions. Compare the independent bootstrap separately once
its checkpoints are available. The experiment does not update the public site.

## Website champion selection · 20 December 2026

The website champion is selected separately from the table-enabled lab.
All matches below used a single search thread per side and a 16 MiB hash,
with no opening book or endgame tables. Games were paired by opening with
colours reversed. The 20 ms match against #4 came from the Kaggle experiment.
I ran the other fixed-length tests locally with the native engine to evaluate
the site release. These results are separate from the production lab gate.

| First player | Opponent | ms | Seed | W/D/L | Paired Elo ± approximate 95% margin |
|---|---|---:|---:|---|---:|
| Distilled | #4 | 20 | 71893 | 316/619/265 | +14.8 ± 5.6 |
| Distilled | Independent | 20 | 85501 | 288/646/266 | +6.4 ± 5.4 |
| Distilled | Independent | 100 | 85502 | 141/326/133 | +4.6 ± 6.4 |
| Distilled | #4 | 100 | 85502 | 144/322/134 | +5.8 ± 5.0 |
| Independent | #4 | 100 | 85502 | 172/291/137 | +20.3 ± 8.3 |

All five matches finished without reported faults. The independent network
had the best result against #4 at 100 ms. The distilled network finished ahead
in both direct matches. Its aggregate result across 900 opening pairs was
+5.8 ± 4.2 Elo. At 100 ms alone the direct comparison remains inconclusive.
The website uses fixed node limits and WebAssembly, so its actual advantage
can differ. The [release manifest](../play/wasm/release.json) pins the winner
and the opening book regenerated without tables. The independent opponent
was tablefree-3.bin, SHA-256
`ffc24d76f26d5e9b15b717eb7058928c54665a5960c74d9dfa24c9135fdf0b47`.

### Main lab diagnostics

On benchmark 2 above six pieces, using the lab score fit, the distilled
network's squared error rose 8.7% on game positions and 0.4% on search
positions relative to #4. The table-enabled comparison remains open.

An independent calibration check used 2,511,086 game records from three
champion 4 files (1c6ab38a-0035, 80222d7d-0022 and 879d57d6-0113).
A shared score unit fitted on every eighth game record was 75.96. For
7–9 pieces, predicted score exceeded actual points by 13.6, 14.9 and 8.1
percentage points in the 60–70%, 70–80% and 80–90% bins respectively.
Test a stage-specific scale on separate games before changing targets.

## Endgames by principle and the endgame exams · 22 December 2026

The website plays without tables, so endings must be played by method. Two exams, in `lab/exam`, use exact
knowledge only as the examiner and the defender; the engine never sees it.

- `exam`: three kings against a lone king, exact distance to the catch, perfect defence, the game rules.
- `men`: won endings with men up to five pieces, the defender plays by the tables, `--min-plies` keeps starts whose
  next capture or man move is that far away at best.

Three kings against one, starts needing five or more moves, 25,000 nodes (hand-written evaluation; the network is
never asked once the principle applies):

| | won |
|---|---|
| network, no principles | 8 of 500 |
| Petrov's stages (`eval/endgame.rs`) | 788 of 800 |
| + 30 for each king on a key square c5 d6 e3 f4 | 798 of 800, 10.9 moves against 11.3 (optimum 9.6) |
| the same at 5,000 nodes | 555 of 800 against 467 |

Counting the triple roads before both double roads are held lost (730 of 800): Petrov's order matters. The key-square
bonus of 15 is worse at 5,000 nodes, 60 the same as 30.

Endings with men, hard starts (7+ plies), website network, 25,000 nodes, 100 starts each: KKM-K 90, KMM-K 94,
KKM-KM 79, KMM-KM 60, KKK-KM 65; 388 of 500 with the principles on, 364 off; the hand-written evaluation 64 of 150.
The weak ones are the targets of the distance-labelled training (`endnet.py`, running on Kaggle).

### The clock of quiet king moves · 22 December 2026

Hypothesis: in won endings with men the engine shuffles kings until "15 king moves each without capture" draws,
because the network does not see that clock. Failures of KKK-KM all looked so: the defender keeps its man at home.
Change (with the Endgame option only): from 14 quiet plies on, a leaf evaluation shrinks by a fifth every 4 plies,
the steps in which `node_key` tells clocks apart; principle scores do not fade, they measure progress themselves.

| men exam, 500 hard starts, 25,000 nodes | seed 2 | seed 3 | seed 4 |
|---|---|---|---|
| no fading | 388 | 386 | 392 |
| fading | 405 | 409 | 409 |

Three kings against one unchanged (798 of 800). Fading principle scores too cost 51 of 800 there. Gains are in KKM-K
(90 to 98) and KMM-K (94 to 98); KMM-KM and KKK-KM stay near 60 to 66 of 100: they need a plan, not a clock.

### endnet, first full run · 22 December 2026

Champion 5 fine-tuned 40 minutes on a T4: 1.9M teacher boards of 2 to 5 pieces labelled by distance (900 at one ply
from conversion down to 300 at 30), a quarter of each batch, beside 2.7M ordinary positions of champion 5.

| | champion 5 | student |
|---|---|---|
| held-out MSE, all teacher boards | 0.0258 | 0.0097 |
| rank order of wins by distance | 0.192 | 0.158 |
| 3K-v-1K exam, 25k nodes, principles off / on | 2 / 299 of 300 | 7 / 299 of 300 |
| men exam 5 pieces (local), seeds 2 and 3 | 405, 409 of 500 | 444, 433 of 500 |
| men exam 6 pieces, outside the teacher (local) | 139 of 205 | 160 of 205 |
| match as on the website, 25k nodes, 1,000 pairs | | +2.3 ± 3.8 Elo |
| match, 100k nodes, 500 pairs | | +3.1 ± 4.7 Elo |

The student knows which endings are won (MSE, men exams, even on 6 pieces it never saw) and costs nothing elsewhere,
but it did not learn that a nearer win is worth more. Hypothesis: labels of 99.99% to 95% expected points are nearly
flat after the sigmoid. Next: one student per label shape, (600, 150) and (400, 100), with the men exam on Kaggle.

### Site check: the Endgame option in whole games · 22 December 2026

`sitecheck.py`, Kaggle CPU: champion 5 with Endgame on (principles with the key-square bonus, and the fading of scores
under the quiet-move clock) against itself with Endgame off, as on the website (4 MiB hash, no tables, fixed nodes).

| nodes | games | pairs (0 to 2 points) | Elo, on against off |
|---|---|---|---|
| 25,000 | 4,000 | 1, 37, 1798, 164, 0 | +10.9 ± 2.4 |
| 100,000 | 1,600 | 0, 9, 728, 63, 0 | +11.7 ± 3.5 |

Not a cost but a gain, clear at both speeds: games reach these endings often. Against the website as it is
(principles without the bonus and without fading) the gain is smaller and not measured.

Where the endnet student helps, 150 hard starts each, seed 7: KMM-KM 90 to 131 (champion 5 gave away men in won
endings; the student does not), KKK-KM 101 to 98 (no change). Three kings against king and man is a matter of
method, as three kings against one was: the next principle to write.

Against the engine now on the website (commit ea6192a, Endgame on both sides), `sitecheck.py --live`:
25,000 nodes, 4,000 games: +3.1 ± 2.1 Elo (pairs 1, 57, 1847, 95, 0); 100,000 nodes, 1,600 games: +1.3 ± 2.9.
So most of the +11 came from the principles already deployed; the bonus and the fading add a few Elo at fast play,
within the noise at 100k. Not a cost anywhere.

### endnet, second run: the shape of the labels · 22 December 2026

| student | order of wins | 3K exam, principles off, 25k / 100k | men exam, seeds 2 and 3 | match, 25k, 1,000 pairs |
|---|---|---|---|---|
| champion 5 | 0.192 | 2 / 4 | 405, 409 | |
| 900-300 (first run) | 0.158 | 7 / 27 | 444, 433 (local) | +2.3 ± 3.8 |
| 600-150 | 0.159 | 18 / 36 | 441, 446 | +4.0 ± 3.7 |
| 400-100 | 0.122 | 19 / 42 | 440, 442 | +7.8 ± 3.6 |

Lower labels gave more wins without principles and more Elo, though the static order of wins did not improve: the
search uses the differences, the rank correlation of single evaluations misses that. The 400-100 student is now
playing champion 5 on Kaggle as on the website, Endgame on both (`sitecheck.py --student`). Third run: the same
fine-tuning on the 63M table-free positions of the sitenet run instead of 2.7M played with tables, shapes 400-100
and 300-75.

The sitenet run (a plain width-256 network trained from zero on those 63M positions, CPU): against champion 5
−13.4 ± 3.9 Elo at 25k nodes, −1.9 ± 4.0 at 100k. Its games are kept in the kernel output for later training.

### Kings against a lone man, and the hunt for a king with men · 22 December 2026

The tables' own play (`MEN_PERFECT=1`) wins 984 of 1,000 men-exam starts within the rules (all 200 of KKK-KM in
9.5 moves): the exam is fair. The engine won 60% of KKK-KM. In every failure the strong side kept the win for a
while without shortening it, then the 15-move rule came near and it gave a king for the man (two kings against
one: drawn). The tables win by a catch: a few moves to hem the king in, then a king offered that the lone king
must take, and the recapture takes it. What the catch leaves, kings against a lone man, the network did not value.

`census` (lab/exam) counts every quiet position of a material by the tables. Two kings against a man: won in all
positions where the man has 3 rows to go (2 if the kings move); three or four kings: 2 rows (1 if the kings move).
That is now a principle, scored as a caught king: 0 errors in 1.2 million positions. In KKK-KM (and with two men)
Petrov's progress is added to the network's value as a guide (30 a stage, 4 a square of room).

| KKK-KM, 200 hard starts, 25k nodes | seed 9 | seed 10 |
|---|---|---|
| before | 120 | |
| guide alone | 125 | |
| lone-man principle, no guide | 121 | |
| lone-man principle and guide | 137 | 132 |
| the same with careful search | 122 | 120 |
| with the 400-100 student | 125 | |

The census also found that the Petrov principle calls won 896 of 87,664 positions of three kings against one with
the kings to move that the tables call drawn (two kings side by side on the main road, the lone king in a corner
of the kosyak): to be looked at.

The 944 positions of three kings against one (0.6%) where Petrov's score says won and the tables say drawn are
tactics: the lone king is about to take a king (often two at once) and leaves two kings against one. A static
score cannot see that, one more ply of search does; play is not affected. `census` with CENSUS_WRONG=1 lists them.

The 400-100 student against champion 5 as on the website, Endgame on both (`sitecheck.py --student`):
25,000 nodes, 4,000 games: +6.9 ± 2.5 Elo (pairs 0, 67, 1788, 143, 2); 100,000 nodes, 1,600 games: −0.0 ± 3.7.
A clear gain at the website's fast level, none at 100k, where the search finds the endings itself.

### Three kings against king and man on a3, a5, a7: how long the catch takes · 22 December 2026

`catch` (lab/exam) plays every quiet position out by the tables: White the quickest win (they count the 15-move
clock), Black the longest defence, until Black's king is taken. White has the kings, Black's man stands on the square.

| man | to move | positions | won | moves to take the king: mean, median, 90%, longest | a king given up first |
|---|---|---|---|---|---|
| a3 | White | 76,308 | 81.5% | 5.3, 6, 8, 14 | 96% |
| a3 | Black | 59,237 | 53.8% | 6.5, 7, 8, 14 | 97% |
| a5 | White | 76,300 | 85.6% | 4.5, 4, 7, 18 | 94% |
| a5 | Black | 59,215 | 63.7% | 5.7, 6, 8, 18 | 93% |
| a7 | White | 76,348 | 86.3% | 5.3, 5, 9, 18 | 84% |
| a7 | Black | 64,467 | 61.8% | 7.0, 7, 9, 17 | 76% |

Over 15 moves only where the defender moves its man (that resets the clock) or the man is taken first and a hunt of
three kings against one follows. The same with White's man on a3, a5, a7 (Black's man on h6, h4, h2 by symmetry),
kings to move: 88.1%, 83.9% and 18.3% won, longest 18, 17 and 10 moves; on a7 the man is one step from the crown.

## Three kings against king and man: lines and the shot (2026-12-22)

The engine kept the win in W:WKa3,Kd6,Ke3:BKa5,a7 for eight moves and never came nearer: the count ran out, it gave a king
for the man and drew (670 of 702 failures ended so). A player's principle fixed it: push the king off its lines. Men exam,
KKK-KM, hard starts (at least 7 plies), 25k nodes, champion 5; the forms were chosen on seed 9:

| Guide | won of 1000, seed 9 |
|---|---|
| Petrov's roads and room (before) | 645 |
| territory (squares reachable in any number of moves) | 633–638 |
| frozen man / safe edge squares / the guide times 3 | 594–645 / 670–701 / 536 |
| the shot alone | 656 |
| lines, weight 25 | 780 |
| lines and the shot | 820 |
| lines, room and the shot, without Petrov's roads (chosen) | 872 |

Unseen starts: 654 → 873 (seed 21), 646 → 856 (seed 33, before the quiet-end fix below); at 100k nodes 209 → 247 of 250;
the 30 lost starts 0 → 25. A line weight of 60 without a constant collapsed to 343: won endings scored below drawn ones.

The census found the first form of the shot unsound (72,989 wrong claims in KKK-KM): it must end in a quiet position. Now 0 of
189,391 wrong with the kings to move, 16 of 102,164 with the other side to move.

endnet run 3 (teacher plus the table-free sitenet games), 25k nodes against champion 5, 2,000 games each: 400-100 +6.3 ± 3.7,
300-75 +13.4 ± 4.0. With the new guide, men exam of 2,000 hard starts in five materials (seed 21): champion 5 1,706, 300-75
1,858. Matches on Kaggle: sitecheck-live v2 (new engine against 5c7bf76), sitecheck-student v2 (300-75 against champion 5).

## Winning every won ending: how much search, and a faster web engine (2026-12-22)

The exam `men` on hard starts (the next capture or man move at least 7 plies away), new engine, no tables, perfect
defender. Endings to 5 pieces where the win slips are only those with a king and a man, or two kings, on the weak
side; in all others 100,000 nodes won 200 of 200 from any won start, but for KMM-M (199) and MMM-KM (198), and the
long wins of KKM-K, KMM-K, KKMM-K, KMMM-K were won 60 of 60.

| Network | Nodes | Endings | Won |
|---|---|---|---|
| champion 5 | 1.6M | KKM-KM, KMM-KM | 189 of 200 |
| endnet-300-75 | 1.6M | KKK-KM, KKM-KM, KMM-KM | 298 of 300 |
| endnet-300-75 | 3.2M | the same | 173 of 175; both misses in KMM-KM (seed 64, 23 of 25) |

What is missed is not a trade but what stands after it: with one winning move, 4 or 5 plies from a trade, champion 5 and
the student both see the trade and rate the ending behind it as the drawn one beside it (+100 against +140). That is the
network's task: `endnet.py --finisher` trains one for endings alone. The one KKK-KM start missed at 1.6M was a search cut
short in its 16th iteration; it is won at 0.4M, 3.2M and 6.4M.

The website's engine was up to ten times slower than the native one on the same tree: WebAssembly's compiler makes no dot
products of the portable first layer. With `wasm::layer` (deep.rs) and relaxed SIMD: start position, 500,000 nodes,
2112 -> 395 ms; KMM-KM 1028 -> 240 ms; without the relaxed instruction 947 and 506. The same moves, depths and scores as
before and as the native engine in 97 of 97 positions at 60,000 nodes. Vercel runs Node 26, which has the instruction.
Prepared, not released: at 100,000 nodes or more the site searches 3.2M with up to 5 pieces and 1.6M with 6 or 7, about
a second a move here.

Matches on Kaggle under the site's conditions, 4,000 games at 25,000 and 1,600 at 100,000 nodes (2026-12-22): the new engine
against the live one (5c7bf76), both with champion 5: +0.6 ± 2.0 and +3.0 ± 2.9. endnet-300-75 against champion 5, both with
the new engine: +9.0 ± 2.4 and +4.3 ± 3.5.

Three kings against two (KKK-KK, hard starts, endnet-300-75): 193 of 200 at 100,000 nodes, 50 of 50 at 1.6M, 30 of 30 at 3.2M.
KMM-KM is what is left: two starts are missed even at 3.2M, W:Wf2,Ke3,f6:BKb8,d8 and W:We1,f6,Kd8:BKh6,h8.

## Crowning in won endings, and what a network adds (2026-12-22)

In endings of three pieces against a lone king the engine won, but late: the score stood still for many moves while the
men waited. The exam `pace` counts the moves above the shortest win. Two cures, on Kaggle, without tables:

- A rule (`eval/endgame.rs`, `escorted`): while a king of ours keeps the main road and nothing hangs, now and a move later,
  the rows to go are the score, and a win by method loses 16 points a ply (`score.rs`, `HURRY`), so later is worse.
- A network (`endnet.py`, shape `end`) whose lessons with up to three pieces against a lone king are the plies to the end.
  The shape `keep`, champion 5's judgement made at least a win, helped little: 6.0 / 4.4 / 7.2.

| 100,000 nodes, 300 starts each | KMM-K | KKM-K | MMM-K | KKK-K |
|---|---|---|---|---|
| before | 6.5 | 4.7 | 7.4 | 0.8 |
| network `end` | 3.5 | 2.7 | 3.8 | 0.8 |
| rule | 1.3 | 1.2 | 1.6 | 0.7 |
| both | 1.3 | 1.1 | 1.6 | 0.7 |

KMM-K at 3.2M nodes, 60 starts: 4.0 before, 2.6 with the rule. Whole games, rule against before: +1.0 +- 1.8 (4,000 at 25,000
nodes), +1.1 +- 2.5 (1,600 at 100,000). Networks `end` and `keep` against the website's: within 1 Elo, so not used.

KKK, KKM and KMM against king and man, won before / with the rule: 3,006 / 2,993 of 3,150 at 100,000 nodes, 709 / 716 of 720 at 3.2M.
With `end` 854 of 900 against 872, one more reason to leave it out. Cost: about 2% more work a node in openings and
middlegames, up to twice in the endings of the rule.

## Champion 6 (23 and 24 December 2026)

Network: `centre+deep` of width 512, 110,000 steps on the 302M positions of champion 5, then endings (`endnet.py`), then 0.7 h of a T4 on
how long lost endings last, with the boards labelled by the tables. In normal games that last step is level: -0.2 ± 1.4 (3,520 games at 500,000 nodes).
Second network for endings of up to 5 pieces, on 73.9M solved boards; its score is a length (`eval/ends.rs`). It is asked only by the weaker side
(`end_weaker`): for the stronger side it was quicker, but gave away 4 of 120 wins against 1.
Search: `pace` (fewer nodes for a clear move, up to 2.2 times for one in doubt), `soft_pieces` 24 (less pruning), and in lost endings every
move of the root is looked at properly.

Against the website of 22 December (c48d6f1), site conditions, 500,000 nodes, 6,000 games: **+5.2 ± 1.3**, pairs [0, 23, 2864, 113, 0], 14% more time.

| 100,000 nodes, 120 games, perfect opponent | before | champion 6 |
|---|---|---|
| lost endings, half-moves given away | 6.2 ± 1.4 | 1.1 ± 0.5 |
| won endings, half-moves too many (a win given away counts 60) | 7.4 ± 2.7 | 5.2 ± 1.6 |
| wins given away | 3 | 1 |

The openings were less level than they look: `--opening-bias 120` asks the hand-written evaluation. In 880 games against itself with four times the
nodes, 186 of 212 losses were lost right after the 8 random moves. Both colours play each opening, so matches stay fair, but such pairs say
nothing and make every difference look smaller. `--opening-edge NETWORK,0,40` picks openings that a network calls level too: 2 losses in 160 games.

At 20 ms a move with tables of six pieces on both sides, 3,000 games each: champion 6 against champion 4 +9.7 ± 2.9, against champion 5 -1.0 ± 2.5.
The ladder of the README, 1,000 games each against the hand-written evaluation: +116.8 ± 12.6, +127.8 ± 13.4, +119.1 ± 12.9, +131.7 ± 13.4, +153.4 ± 14.4, +152.2 ± 14.5.

## Principles for endings with kings, a research loop (28 December 2026)

The method of karpathy/autoresearch (`lab/endings/program.md`): one exam, one number, keep or discard. Three agents worked alone (a:
principles, b: the search of the winner, c: the network for endings), then their finds were put together. Nothing was trained and no whole
games were played. `cost` is the half-moves above the shortest win against a perfect opponent, 60 for a win given away; 25,000 nodes a move,
up to five pieces, starts of 15 plies or more. All experiments are in `lab/endings/results.tsv`; ± is two standard errors.

| won endings | champion 6 | now | wins given away |
|---|---|---|---|
| `dev`, 1,040 | 7.86 | 2.54 (-5.33 ± 0.61) | 30 -> 11 |
| fresh starts, 6,240 | 7.84 | 2.72 (-5.12 ± 0.27) | 161 -> 78 |
| 400,000 nodes, 156 | 2.69 ± 0.67 | 0.40 ± 0.16 | 0 -> 0 |
| `dev`, a new engine for every move | 9.24 ± 0.77 | 4.72 ± 0.63 | 35 -> 29 |

Lost endings hold no worse: -0.15 ± 0.11 half-moves given up (2,880). Work +6.5% in endings, +1.3% in the middlegame. So not every win is
won yet at 25,000 nodes: of the 78 given away, 72 are in KMM-KM, KKM-KM, KKM-MM and KKK-KM, 4 in KMM-K and 2 in KKK-MM.

What helped, each taken out again on 6,240 to 12,480 fresh starts:

| taken out | cost |
|---|---|
| what is learned about a position is kept whatever the clock says | +0.61 ± 0.15 |
| lessons: where a win does not come nearer, boards with the hunted king and the men on these squares look as far as they are | +0.49 ± 0.17 |
| mirror images of a board without men are one position | +0.35 ± 0.08 |
| three kings by the network and not by the triangle | +0.30 ± 0.03 |
| the horizon asks the table first | +0.23 ± 0.10 |
| a lone king with two ways left is searched a ply deeper | +0.08 ± 0.05 |

- The stronger side now asks the second network. What had made it fail was not the network but the walk after its largest error: at every
  move "31 to go". Memory cures that, so an engine has to be kept for the whole game.
- The principles in words (`eval/endgame.rs`) now speak from six pieces on, or without the second network. There they brought `dev` from
  7.86 to 5.13: four pieces catch at once and wait for no road; three kings are judged by where the lone king can go; the leading man goes
  first. With six pieces they are worth 0.31 ± 0.15 half-moves beside the network (3,900 endings).
- Counted offline: four pieces with a king, to move, win all but 115 of 3.9M quiet boards; three pieces with the lone king on the main road,
  1 of 7.

What failed or fell out:

- Two judges for the winner, all answers looked at, and no gifts on the last ply (b): 26 -> 15 wins given away without the network, silent
  beside it, and +0.00 ± 0.21 when made to speak there, for 9.6% more work. The guide for two kings and a man against a king and a man: 0.6
  half-moves without the network, +0.20 ± 0.30 with six pieces and it.
- Less reduction for the replies than for the tries of the winner (c): +0.09 ± 0.08 on 18,720 starts, under the 2.6 standard errors asked
  for.
- The deeper look for a king with one man too: -0.26 ± 0.18 on the first seed, a "keep", and -0.05 ± 0.08 over four. One seed is not enough.
- Bonuses for the triple roads, for both double roads at once and for the
  room of the lone king: nothing measurable. A row costs 4 half-moves with a single king and half as much with every king more, instead of
  four fitted numbers.

How many tries: 32 judged by the three agents, on top of about 350 settings that they tried on the way, and 39 lines here, steps and repeats
included. The `dev` starts are worn by that, so the row of the fresh starts is the one to believe. But those starts chose between the last
variants as well.

Then two agents tried to refute it, and what they found was mended. The final engine on starts that nobody had used:

| won endings | champion 6 | now | wins given away | shortest win |
|---|---|---|---|---|
| 25,000 nodes, `dev` seed 9000, 3,120 | 7.40 ± 0.37 | 2.46 ± 0.21 | 61 -> 22 | 20 -> 51% |
| 100,000, `check` seed 3000, 780 | 3.67 ± 0.43 | 0.85 ± 0.12 | 3 -> 0 | 37 -> 73% |
| 3.2M, `deep` seeds 3 to 6, 312 | 2.47 ± 0.61 | 0.19 ± 0.08 | 1 -> 0 | 60 -> 92% |

Lost endings, half-moves given up, below 0 is better: -0.17 ± 0.14 (1,440), +0.14 ± 0.16 (360), +0.17 ± 0.20 (144).

- **A fault that the exam could not see.** A single king with men on h4 g5 h6 against a lone king is a draw. The rule for four pieces said
  "won", as the exception had been taken out for changing no result. The exam starts with five pieces at most, where the network judges. From
  six pieces champion 6 walked into it in 90 of 406 won positions with such a move, and in 1 on main. It is 1 again. So a principle also needs
  the count over all boards, and its exceptions, before it is called done.
- A draw in the table may have been a repetition on another way, so `recall` no longer believes it. The test of exact play had been
  loosened for that; it now runs both with and without the memory of other endings. A lesson no longer mixes up a hunted man and a hunted
  king. Both changed nothing measurable: +0.08 ± 0.15.
- A king on d4 or e5 among three does not make the win longer, if anything 0.5 shorter. Yet without its price the engine without the second
  network wins three kings 0.23 half-moves later (1,000 starts), so the price stays, as steering.
- Six pieces: no gain. Of 368 hard won ones 164 were not won before and 169 now.
- A new engine for every move with the settings of `play/wasm` (no `EndStronger`): 9.24 -> 6.29 and 32 -> 29 given away; with those of
  `Champion` 4.06 and 19. The website has that to gain.
- No whole games were played here. The tests of the pull request then played 1,784 at 20 ms a move without tables: -0.8 ± 3.5, but with
  `EndStronger` not set, so without the main change.
- Checked again later that day, 25,000 nodes, by the exact tables: 800 starts of three kings against one, all won, 0.64 ± 0.07 half-moves above
  the shortest (before 796 and 3.09 ± 0.35). Principles alone, no second network, 480 starts against a lone king: 6.20 ± 0.65 before, 2.41 ± 0.29 now.
- The third middlegame position of `judge.py` was illegal until now, so the middlegame work of the log rests on two.

## 28 December 2026: training by cases, 1.8 times faster

A `centre+deep` network has 128 sets of weights before its small layers, one for each case of seven central squares held by the opponent.
Training multiplied every position by all of them and kept one. Now positions of one case are put together in chunks of 64, and each chunk
meets the weights of its case only (`by_case` in `designs.py`).

Measured on a T4 of Kaggle with two members of width 512, 16 bits and `torch.compile`, batches of 16,384 real positions:

| | before | now |
|---|---|---|
| steps a second, measured twice | 16.47, 16.43 | 30.33, 29.75 |
| memory of the training step | 1.32 GB | 0.99 GB |

It learns the same. Loss and gradients of one batch differ by 5e-7 in 32 bits and 2e-4 in 16 bits. Over 1,000 steps from equal seeds the
losses differ by at most 0.25%, on average by 0.07%. No games were played for it: the mathematics is the same. What an engine computes is
unchanged, as the rounded pass still multiplies by all cases.

## 30 December 2026: a training step on a T4, 15% faster

Issue 104. Three changes: the output weights by centre by cases, too; torch's fused AdamW in place of our own; and the first
weights by number of pieces by cases. Width 512, batch 16,384, compiled, 16 bits, all versions in turns of 100 steps on one
T4, made-up boards (Kaggle, `shashki-step-speed`, 8 minutes). Steps a second, with the slowest and the fastest turn:

| | One network | Two networks | Billion multiplications, two networks |
|---|---:|---:|---:|
| before | 57.6 (56.8 to 58.9) | 29.2 (28.5 to 29.5) | 49.9 |
| the first two changes | 66.5 (65.4 to 68.5), +16% | 33.5 (32.8 to 33.9), +15% | 37.1 |
| all three | 59.0 (58.0 to 60.3), +2% | 30.7 (29.9 to 31.1), +5% | 21.3 |

So the third is left out: it saves the most multiplications and costs more in copying than it saves. On a processor it was faster.

Same loss and gradients for one batch, within 4e-7 in 32 bits and 2.5e-4 in 16. Over 3,220 steps the losses of single batches
drift apart by 1.8% on average, as rounding differs; no run of the old version against itself with other rounding was made.

## More positions and longer training, in games (28 and 29 December 2026)

Issue 42. The network of champion 6 (`centre+deep`, 512 wide, recipe 4), trained by `bigtrain.py` on positions of recipe 1. The jobs 50111 and
50112 were held back. Loss on boards that are in no training file, mean of two seeds:

| Learned from | 110,000 steps | 330,000 steps |
|---|---:|---:|
| 300 million (`r75`) | 0.005932 | 0.005734 |
| 1.75 billion (`r437`) | 0.005737 | 0.005321 |
| Base of champion 6 (`w512`), 302 million older ones | 0.005872 | |

The rule, fixed before the first game: go on to #48 if the best pair wins at least 2 Elo against the base of champion 6 at 25,000 nodes a move,
and at 100,000 the margin does not lie wholly below 0. The match (`netmatch.py`, plan `ladder`, tables of six pieces on both sides, 44,000 games on
Kaggle), new seed against old seed:

| | Nodes | Games each | s0-s0 | s0-s1 | s1-s0 | s1-s1 | Mean |
|---|---:|---:|---:|---:|---:|---:|---:|
| r437-k330 against w512 | 25,000 | 5,000 | +11.5 | +5.8 | +9.6 | +8.6 | **+8.9 ± 1.1** |
| the same | 100,000 | 1,000 | +3.5 | +1.7 | +2.8 | +3.5 | **+2.9 ± 2.0** |
| more positions: r437-k330 against r75-k330 | 25,000 | 5,000 | +4.8 | | | +1.9 | +3.4 ± 1.6 |
| longer: r437-k330 against r437-k110 | 25,000 | 5,000 | +4.9 | | | +6.6 | +5.8 ± 1.5 |

**Go.** Then 3.6 billion positions, 600,000 steps, four seeds (`r901-k600`, 5.9 hours on two T4). On positions held back the loss of games fell by another
4.4% and that of searches by 4.8%. 40,000 games, 2,000 for each pairing at 25,000 nodes and 1,000 at 100,000:

| Mean of eight pairings | 25,000 | 100,000 |
|---|---:|---:|
| against w512 | +10.9 ± 1.3 (+8.3 to +13.9) | +5.0 ± 1.4 (+2.1 to +8.3) |
| against r437-k330 | +3.2 ± 1.1 (-0.2 to +4.9) | |

- **The margins are too small.** They are those of `shashki arena`, which then opened with 6 random moves and repeated many of them (#80). For 2,500 pairs
  they should be about 1.7 times as wide, for 1,000 less. The rule was met also then: +8.9 ± 1.9.
- The gain shrinks with more nodes, from 9 to 3 and from 11 to 5 Elo.
- On the older benchmark of the lab the best pair is 6% worse than `w512` on positions from games, and still wins. The reason is in the 6.6% of them with
  two to six pieces, which these networks never saw and the tables play. Without them the winner is the better one there, too, so
  `harness.score` leaves them out since 30 December. Losses from before that day are no longer comparable with new ones.
- These networks never saw fewer than seven pieces. Without tables they need the lessons on endings first (#46).
- Not done: positions scored again with 20,000 nodes (`rescore.py`).

## The lessons on endings of champion 6 as programs (30 December 2026)

Issue 46. `lessons.py` repeats them. For champion 6 the labels took 16 minutes on 4 processors, the first network 1.7 hours of a T4 (23,600 and 14,000
steps) and the second 49 minutes (14,400 steps, best state at 80%). For the second, the plies that a move wastes were tried as an extra loss and
not used. In miniature the programs agree with those of champion 6, but for the five-move rule: a capture begins it anew now, and 415 of 4,059,502
boards have another label. No network has been taught with them yet.

## Champion 6.1 (29 and 30 December 2026)

The best of the four networks of 600,000 steps, `r901-k600-s1`, took both lessons on endings of champion 6, beside positions of the big collection and older
games with 6 to 8 pieces. Fixed before: right order of two moves in lost endings at least 0.80, errors on endings at most 10% above champion 6, error in the
middlegame at most 5% above that before the lessons. It has 0.829 (champion 6: 0.834), +4.8% and +3.1%, and +3.8%, which is still 20% below champion 6. With
the older games alone the middlegame lost 7.9%, so that version failed.

Against champion 6, both with the second network of champion 6, 500,000 nodes, no tables, 6,000 games each time. Fixed before: won if the whole 95% range is
above 0 after all games.

| | Openings | Elo | Pairs |
|---|---|---:|---|
| First match | 1,519 different ones of 3,000 | +3.2 ± 1.4 as printed, about ± 2.7 corrected | 0, 53, 2839, 108, 0 |
| Second match | 3,000 different ones | **+1.4 ± 1.2** | 0, 40, 2896, 64, 0 |

In the second: official tables 0.0 ± 1.3 (874 pairs), flying men +2.4 ± 2.3 (1,000), ten random moves +1.5 ± 2.1 (1,126). 361 won, 5,302 drawn, 337 lost. In endings of up
to five pieces it plays the second network, so there nothing changed: `men`, 300 starts at 25,000 nodes, 292 won by both.

The owner chose to release it as 6.1 and to keep the number 7 for a clear step.

## Solved endgames and longer training (1 January 2027)

`tables/`, with the published tables of V. Naumik and V. Naumik (arXiv 2612.47009, doi 10.5281/zenodo.25689544, CC BY 4.0). Design of champion 6, one seed for
each arm. `today` learns from self-play alone, `only` from positions of the tables with 7 to 9 pieces alone, `mix` from half of each. Squared distance from
the truth on 280,000 real boards that no training has seen, minus is nearer. Above 14 pieces the judge is champion 6.1, which is no proof:

| | Steps | 7 to 9 pieces | 10 to 14 | 15 to 24 |
|---|---:|---:|---:|---:|
| `mix` against `only` | 300,000 | +1.9 ± 0.8% | −65.6 ± 1.1% | −84.7 ± 0.5% |
| `mix` against `today` | 1,800,000 | −2.3 ± 0.8% | +1.6 ± 1.9% | +0.1 ± 1.9% |

Matches of 10,000 games, 25,000 nodes, tables of six pieces on both sides, rules fixed before:

| | Elo | Pairs | |
|---|---:|---|---|
| `mix` against `today` | −1.8 ± 1.5 | 1, 277, 4497, 224, 1 | dropped |
| `today` against `r901-k600-s1` | +4.5 ± 1.6 | 0, 198, 4474, 328, 0 | base of the next candidate |

The second is no pure test of length: `today` had 6.96 billion positions of recipes 1 to 3 and 1,800,000 steps, `r901-k600-s1` 3.6 billion of recipe 1 and 600,000. That
network is champion 6.1 before its lessons on endings, so this is no result against champion 6.1.

## Exact values for our own positions (2 January 2027)

`marks` is `today` of the entry above, but where the solved tables know a position of our own, its label is held inside a fence around the exact result. They are the
published ones for 7 to 9 pieces and our own with men only for 10. 300,000 steps, two seeds of each. Distance from the truth, minus is nearer:

| `marks` against `today` | 7 to 9 pieces | 10 to 14 | 15 to 24 |
|---|---:|---:|---:|
| seed 0 | −7.1 ± 0.7% | −1.5 ± 1.8% | +0.2 ± 1.7% |
| seed 1 | −6.5 ± 0.7% | +1.6 ± 1.8% | +0.9 ± 1.7% |

Matches as above, 25,000 nodes, tables of six pieces on both sides. Fixed before: kept if the whole range is above 0, dropped if the mean is not, and in between a second
seed and a decision over all 20,000 games:

| | Elo | Pairs |
|---|---:|---|
| seed 0 | +0.8 ± 1.6 | 0, 271, 4437, 291, 1 |
| seed 1 | +2.0 ± 1.6 | 0, 233, 4478, 288, 1 |
| both | **+1.4 ± 1.1** | 0, 504, 8915, 579, 2 |

Kept. It is not tried with the settings of the website.

**The next candidate.** `today` with 1,800,000 steps took both lessons on endings of champion 6, rules as for 6.1: right order of two moves in lost endings 0.828,
errors on endings +4.1% and −0.8% against champion 6, error in the middlegame +3.7% over the base. The version with only the old games lost 8.3% there, so it failed.
First match against champion 6.1, 100,000 nodes, no tables, 20,000 games: **+1.6 ± 0.9**, pairs 0, 305, 9297, 398, 0. The second, with 500,000 nodes, is not over.
