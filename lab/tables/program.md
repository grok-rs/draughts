# Program: the strongest network from solved tables and self-play

Instructions for an AI agent that runs in a loop (`/loop` in Claude Code). The method is
[karpathy/autoresearch](https://github.com/karpathy/autoresearch): one thing changed at a time, a fixed budget, a score that cannot be
argued with, keep or discard, never idle. What differs: everything heavy runs on Kaggle, a turn of the loop is a look at jobs that take
hours, and a network counts only if it **wins games**.

## Goal

A network that beats champion 6.1, trained on exact values wherever they exist and on self-play where they do not. Released engines keep
playing without tables, so what the tables know has to end up in the network.

## Where exact values come from

| Source | Pieces on the board, both sides together | State |
|---|---|---|
| Published tables (Naumik & Naumik, arXiv 2612.47009, CC BY 4.0) | 2 to 8; 9 with at most two kings, partly bounds | complete, 613 billion positions |
| Tables with men only, which we build | 10 and more, up to nine a side | `men/`, 10 to 12 built on 1 January 2027 but for 9 against 1 to 3, 13 is being built. Every move goes forward, so one pass is enough |
| Self-play of the collection | 10 to 24 | 7 billion rows, labels by search and result |

A position of the first two kinds never runs out: draw new ones for every batch. Draw them so that they look like our games (pieces, kings,
difference in material): uniform ones have 3.4 kings, ours 1.4 to 1.7. Walks that begin with rows of our own do (`--how walk:`, see `stream/`).

## Permission

Ask the owner first what the loop may do by itself: sending jobs to Kaggle, opening and merging pull requests. Without a yes for that very thing
never publish data or models, release a champion, deploy the website, switch the collection off, stop jobs that the loop did not start,
spend money or write to other people. **Nothing is trained, generated in bulk or played in long matches on the owner's computer.** Tests of a
minute or two are fine.

## Files

| File | Who changes it |
|---|---|
| `train.py`, and the plans in `jobs.py` | **the agent**: what a batch is made of, labels, loss, schedule, width |
| `stream/`, `men/` | the agent, between two experiments: where the rows come from |
| `judge.py`, `solve/`, the truth set, the plans `twin` and `champion` in `../netmatch.py` | nobody while an experiment runs. They are the score |
| `results.tsv` | one line for each experiment, failures too |
| `state.md` in the work folder | what runs, since when, what comes next. Read first, written last, so that a new session can go on |

## The score, in three steps

1. **Truth**: distance from the exact value on real positions of jobs held back, after a rising curve is fitted for each number of pieces on
   the other half. The raw distance alone can fall by 5 to 18% without any change of a move. Reported for 7-9, 10-14 and 15-24 pieces.
   `SEAM` in the report: the numbers jump between numbers of pieces, which these curves hide and a search feels. Above 14 pieces the
   judge is champion 6.1. Older networks have met some of these boards: compare them only with `--unseen`, from `judge.py seen`.
2. **Twin match**: against a twin that differs in the one change, 25,000 nodes, 10,000 games or more, six-piece tables on both sides, because
   the rows have 7 pieces or more.
3. **Champion match**: against 6.1 with the settings of the website, no tables: at 100,000 nodes the whole 95% range above 0 in 20,000
   games, and at 500,000 nodes the mean above 0 and the lower end above -0.7 in 18,000. Only then is it a candidate. With 5 pieces or
   fewer both sides have the second network of champion 6, so before this match it takes the lessons on endings (`../lessons.py`).

A better step 1 never replaces step 2: eight earlier recipes had a loss 5 to 7% lower and lost 5 to 30 Elo.

## One turn of the loop

1. Read `state.md` and the last lines of `results.tsv`. Look at the quota and at every job in `state.md`.
2. Finished: fetch the output, check it, judge it, write the line in `results.tsv`: `keep`, `discard` or `crash`. Failed: read the log, mend
   the cause, send it once more. The same failure twice: note it and go on with something else.
3. Free card hours and an idea that is ready: send the next experiment. Two T4 count once, so give every session two arms.
4. While jobs run: build and test what comes next, in miniature.
5. Something finished that is worth keeping: a pull request, merged when every check is green.
6. Write `state.md`. Come back when the next job is due, and no sooner than makes sense.

## Rules for experiments

- One change for each arm, the same seeds and the same rows as its twin. The rule for keeping it is written down before it starts.
- A smoke run of a few minutes on a T4 before any run longer than an hour: speed, memory, a network file that the engine loads.
- Every long run saves its state every hour and can go on in the next session.
- The arm must be in every file name, or two arms with equal seeds overwrite each other.
- No position of the truth set, and no job held back, is ever trained on. `jobs.py` sees to both: every session draws the boards of the
  truth set itself and leaves them in `never.rec`. All boards of `truth.npz` have to be in there.
- Labels: won, lost and drawn alone make all wins equal. Keep the order inside a value with a score, held inside a fence: won at least 0.9,
  lost at most 0.1, drawn within 0.05 of 0.5.
- Exact rows are mostly decided. Do not drop the undecided ones: a network that sees only the former learns that everything is decided.
- Distrust a result that is too good. Look for a leak first.

## Order of the first experiments

1. `only`: nothing but table positions, new ones in every batch. The owner's idea in its pure form.
2. `mix`: half of a batch from the tables, half from self-play with 10 to 24 pieces.
3. `today`: the same length with the labels of today. Without this twin nobody can say what the tables brought.
4. `marks`: `today` with exact values on our own rows, also from tables with men only for 10 pieces. Nothing else uses those tables.
5. Then: share of table positions, how they are drawn, deeper labels above the tables, a wider network with whatever wins. A wider one has
   to win at equal **time**.

## When to stop

Stop and tell the owner when a candidate has passed step 3, when five experiments in a row brought nothing, when something needs a new yes,
or when the owner says so. Otherwise go on. A short report every morning: what ran, what won, what it cost, what comes next.
