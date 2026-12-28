# Endings: a research program

Instructions for an AI agent that improves how the engine plays endings with kings. The method is
[karpathy/autoresearch](https://github.com/karpathy/autoresearch), as for training in [lab/program.md](../program.md): few
files to edit, a fixed and short exam, one number, keep or discard. Nothing is trained here, so it runs on any computer.

## The goal

Win every won ending, and as fast as it can be won. `cost` is what a won ending costs on average against a perfect
opponent: the half-moves above the shortest win, and 60 for a win given away. 0 is perfect.

## The files

- `../../shashki/src/eval/endgame.rs`: the principles. **This is the file you edit.** `../../shashki/src/search.rs` and
  `../../shashki/src/eval/ends.rs` too, if the idea is about the search.
- `judge.py`: the exam. Do not edit it, nor `lab/exam`.
- `results.tsv`: a line for every experiment, also for those that failed.

## The rules

1. **No tables in the engine**, nor anything that is one in disguise, such as a list of positions or a function fitted square by
   square. A principle is something that a player can be told in a sentence. Tables may be used offline as much as
   you like: to find a principle, to count its exceptions, to refute it.
2. Commit every experiment, run the judge on the `dev` set, write a line to `results.tsv`. `keep` stays, `discard` is reverted.
3. The `check` and `deep` sets are for the end, once, on what was kept. A look at them to find ideas makes them worthless.
4. Many tries at such a risk find false winners. Say how many there were.
5. The exam ends at five pieces, and principles speak beyond. So count a new one over all solved boards as well: how often it says
   "won" of a draw, and what those boards have in common.
6. Simpler is better. A rule that can be taken out without loss is a success.
7. An exam takes less than a minute. Matches of thousands of games belong on Kaggle or in the tests of a pull request.

## The judge

```sh
(cd shashki && cargo build --release) && (cd lab/exam && cargo build --release --bin endings)
cp shashki/target/release/shashki /tmp/base        # the engine to beat
# an experiment
python3 lab/endings/judge.py shashki/target/release/shashki --base /tmp/base --tables shashki/db \
    --champion shashki/nets/champion.bin --cache /tmp/ends5.bin
```

The first run solves all endings of up to five pieces from the tables, in about two minutes and 2 GB of memory, and keeps them in
`--cache`. `--only KKKM-K --positions 200` looks at one ending more closely.

## A principle as mathematics

Let $d(p)$ be the half-moves to the end with best play. A principle is a function $V$ that a player can work out in his head. It
is a good one if the winner can always lower it within a few half-moves, whatever the other side does, and if it cannot be lowered for ever:
then the win needs no more than $k \cdot V(p)$ half-moves, without looking further than $k$ ahead. In other fields $V$ is a Lyapunov or a
ranking function. So a principle can be judged before a game is played, against the solved endings:

- how often the winner can force $V$ down within $k$ half-moves, and in which positions he cannot;
- how much of $d$ it explains, and how often it says "won" of a draw.
