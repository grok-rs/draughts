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
