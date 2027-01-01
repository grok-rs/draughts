# men: tables with men only, for 10 pieces and more

The published endgame tables end at 9 pieces. With men only, more is within reach of four free processors: every move goes forward, so
one pass from the most advanced positions to the least is enough, and nothing is ever done twice.

```sh
cargo build --release --locked
men build 5v5 6v4 --tables DIR --men OUT --plies 4      # 10 pieces; then 6v5 and 6v6 with --plies 2, each on top of the ones before
men check 5v5 6v4 --tables DIR --men OUT --plies 4      # does the value of a random position follow from its moves?
men rows --tables DIR --men OUT < records               # how many of our own rows have an exact value now
men time 6v6 --tables DIR --men OUT                     # hours on this machine, from a sample
python job.py 5v5 6v4 --name shashki-men-10 --out FOLDER      # the same as a private Kaggle job; sends nothing
```

`men help` lists everything. The files have the compact format of the published ones, `5m0k.5m0k.eq2` and so on, side to move first, so
`stream draw --men OUT` and `stream mark --men OUT` read them like any other.

The published tables are by V. Naumik and V. Naumik, [arXiv 2612.47009](https://arxiv.org/abs/2612.47009), CC BY 4.0. Ours are made from
them: whoever passes them on, or rows and marks made with them, gives that credit and says so.

## What the values mean

A value is a lower and an upper bound: lost, drawn, won, "draw or win", "loss or draw", or open. All bounds are proven, given the published
tables. They are not all exact, because a man can become a king while 10 or more pieces are left, and no table knows those positions. There
the program searches `--plies` moves without a capture, and every capture, and then says "open". Files for more pieces take over what the
smaller ones leave open. As in the published tables there are no distances, and the rule of 15 moves is not known.

## How it works

- The level of a position is the sum of the rows that all its men have come. A move without a capture leads one level up, in the class
  with the sides exchanged. So both classes go level by level, and between two levels the pass can be stopped and written to a `*.pass`.
- Only positions with a move and without a capture are worked out, 20% of 5 against 5 and about 13% of 6 against 6. Captures are played out
  when they are met.
- While a class is being built it takes three bits for each position: 1.5 GB for 5v5, 2.5 for 6v4, 9.5 for 6v5, 14.2 for 6v6.
- The search after a promotion stops as soon as its result can no longer matter (`Cut`), which made a pass 1.2 to 2 times as fast, and more with more pieces.
- `pack.rs` writes the file: short codes whose bits are the solution of linear equations, so that positions with a capture take no room.

## A session that goes on

`build --hours` stops before a level that would not be done in time (the largest has 6% of a class), writes the pass down and ends with
status 3. A job made with `--after` the one before finds the `*.pass` that has come furthest and goes on, with the same `--plies`. Classes
with more than about 60 billion positions do not fit into 30 GB in this way. They would have to be split by the men on the first and the
last row, which a move can only make fewer: then a part needs only itself in memory and everything before it as finished files, 14 GB for
7v6 and 16 for 7v7. This is not written, as it is not worth it.

## Is it worth it?

The share of exact values is measured by search (`men ask`) on real rows of our collection with men only and no capture, in one shard of
recipe 1 and one of recipe 3. The search gives what the table would give. Hours are estimated for the free Kaggle machine: two to three times
what a sample took with four threads of a laptop (`men time`). Sizes are estimated from smaller classes.

| Class | Positions, billions | Hours | Files, GB | Exact, real rows | Part of all our rows | Labels that move |
|---|---|---|---|---|---|---|
| 5v5 (`--plies 4`) | 4.0 | 1 to 2 | 0.2 | 96%, 92% | 4.7%, 4.3% | 17%, 16% |
| 6v4 (`--plies 4`) | 6.5 | 1.5 to 3 | 0.2 | 98%, 95% | 2.4%, 2.1% | 0.3%, 1.7% |
| 6v5 | 24.8 | 5 to 7 | 1 | 94%, 88% | 5.9%, 4.6% | 4%, 6% |
| 6v6 | 37.3 | 8 to 12 | 1.2 | 73%, 62% | 4.9%, 5.7% | 18%, 13% |
| 7v6, after 7v2 to 7v5 | 181.5 and 85.1 | 70 to 110 | 7 | 52%, 49% | 5.5%, 4.1% | |
| 7v7, after 7v6 | 210.3 | 60 to 95 | 5 | 41%, 22% (37 rows each) | 4.7%, 6.0% | |
| for comparison: 7 to 9 pieces, published | | | | 94%, 90% | 42%, 41% | 8%, 10% |

"Labels that move": rows, half from games and half from searches, whose target changes by more than 0.05 when the exact value puts a fence
around it (`fenced` in `train.py`). It is what a table can teach through our own rows. With a man more the side is nearly always known to win
already, so **6v4 and 6v5 teach next to nothing themselves; they are the way to 6v6.**

- **10 pieces: yes.** One session, and 15 to 18% of what the published tables correct in our labels (sum of the squared changes); nearly all of it is 5v5.
- **11 and 12 pieces: only together, and only after a match has shown that exact values on our own rows win anything.** Two or three
  sessions for another 18 to 24%. All four classes make 13 to 16% more of all rows exact.
- **13 and more: no.** 6 to 10 sessions for 2 to 3% of the rows. With 15 to 18 pieces a class has 700 to 2,200 billion positions.

Most labels are right without any table: with 10 to 12 pieces the target is nearer to another result in 0.1 to 4% of the exact rows.

Above the last table a search is the better way: one piece above it takes about a millisecond of a thread a row, two pieces 30 to 50.

More moves after a promotion cost more than they bring, except with 10 pieces, where they are cheap and every larger class gains from them.
The times are from samples of an earlier version, in which threads waited for each other, and only show the order of size:

| `--plies` | 10 pieces | 11 pieces | 12 pieces | Time of 5v5, 6v5, 6v6 against `0` |
|---|---|---|---|---|
| 0 | 92%, 86% | 81%, 74% | 47%, 41% | 1, 1, 1 |
| 1 | 94%, 88% | 83%, 77% | the same within the margin | 1.2, 1.5, 1.9 |
| 2 | 95%, 91% | 93%, 87% | 71%, 68% | 1.5, 1.7, 1.7 |
| 3 | 96%, 92% | 95%, 90% | | 2.1, 3.5, 7 |
| 4 | 96%, 93% | | | 3.4, 7, 14 |

2,000 rows or more each with 10 pieces, 1,250 or more with 11, 330 to 870 with 12: margins of about 1, 2 and 5 points.

Tables with up to one king a side for 10 pieces would be 468 billion positions, more than all published tables with 8 pieces, and with kings one
pass is not enough. They are out of reach.
