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
