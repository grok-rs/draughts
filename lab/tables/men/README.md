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

men build 7v6 --parts 0-32 --tables DIR --men OUT       # some parts of a class that does not fit into memory, see "Classes in parts"
men parts 7v6 --men OUT                                 # its parts, what each needs, which are there
men plan 7v6 --ns 2800                                  # sessions for them
men time 7v6 --largest 2000 --tables DIR                # hours in parts, without any file of ours
python job.py 7v6 --parts 0-32 --name shashki-men-13-1 --after shashki-men-10 shashki-men-11 ... --out FOLDER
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
with more than about 60 billion positions do not fit into 30 GB in this way and are built in parts.

## Classes in parts

**What a part is.** A *cell* is all positions with the same set of men on the first row of each side and the same number of men on the
second row. A move without a capture stays in its cell, or takes a man from the first row to the second, or one from the second to the third.
There is no way back, so the cells have an order. They are put in this order, those with the same men on the first rows one after the
other, and cut into parts of about 2 billion positions (`--largest`). The largest cell of all, with its turned one, has 3.4 billion.
The numbers of the parts follow from the class and `--largest` alone, so all jobs of a class need the same value.

**What a part needs.**

- In memory: three bits for each of its own positions, 0.8 GB, 1.3 at most. So 9v9 takes no more than 7v6.
- From its own class: the finished parts that one move leads to. All have smaller numbers; `men parts` lists them. They are asked as files.
- From smaller classes: all of them have to be there. Memory has to hold only what is really looked at. **A man on the first row can never be
  captured**, and a capture moves one man, so a part asks a small piece of the smaller files: see the table. The system keeps what is asked
  often in memory and reads the rest from the scratch disk; the job copies the files there first.

| Part of 9v9 (17 pieces and fewer below it: 7,000 billion positions) | 99% of its lookups go to | all go to |
|---|---|---|
| 0 and 1, no men on the first rows: the worst | 420 to 435 billion positions, 16 GB | 605 billion, 23 GB |
| five others | 225 to 390 billion, 8 to 15 GB | 320 to 560 billion, 12 to 21 GB |
| the same for the middle part of 8v8, of 7v7 | 4.5 GB, 1.1 GB | 6.3 GB, 1.7 GB |

Counted in whole cells at 0.3 bits a position, in samples with invented values (`men time 9v9 --parts 0 --count-cells`). Our real files have
0.18 to 0.39 bits. With the 12.5 GB of published tables beside it not all of the worst parts fits. How much of those is asked was not
counted.

**Files.** A part gives one file for each side to move, `7m0k.6m0k.012.eqm`: a head with its cells, and behind it the values as in every
other file. `stream` and all commands of `men` read them like a class in one file. A class of which a part is missing is an error and not "open",
and so are parts made with another `--largest` or `--plies`. Only `build`, `check` and `parts` with `--parts` work with half a class.
`build` does not begin while a published table or any smaller class is missing, or a file of ours was cut off. It cannot see values that were
damaged inside a file. `job.py` can: it takes only files that are in the `men.json` of their job, which lists what passed the check, and
compares the sha256. So a data set with our files needs that `men.json` beside the folder `men`.

**Sessions.** `men plan` deals the parts out: sessions side by side see only what earlier rounds made, so a session gets a part only if
all that it needs is from before or in its own list. Everything stands on part 0, so the first round of a class is one session, and other
classes with as many pieces fill the other places: they do not need each other. Before 7v6 there have to be 5v5, 6v4, 6v5, 6v6, 7v1 to 7v4
(whole, one job) and 7v5 (in parts), all of them in `--after`.

**A session that is cut off.** Each part is written when it is done, and there is no `*.pass`. `--hours` ends before a part that would not be
done in time, or within it, with status 3. The same job with `--after` the one before passes over what is there. At most one part is
lost: about 25 minutes with 13 pieces, one to two hours with 18.

### How far it goes

Measured: on Kaggle whole 5v5 and 6v4 took 2,064 and 1,741 ns of a thread for a position. Samples of the same with `men time --largest` on a
laptop said 2,180 and 1,749, so the others are taken as they are. In 4v3 the parts cost 16% more cycles than the whole class (files included),
with the same values. **Estimated** from such samples, 12 parts each, 30% of the smaller classes open, files included, sessions of 11 hours:

| Class | Positions, billions | ns | Hours | Sessions by `men plan` | Rounds |
|---|---|---|---|---|---|
| 7v5 | 63 | 1,900 | 8 | 1 | 1 |
| 7v6 | 182 | 2,800 | 35 | 5 | 4 |
| 7v7 | 210 | 3,300 | 48 | 7 | 5 |
| 8v8 | 724 | 5,300 | 266 | 34 | 20 |
| 8v8, `--plies 0` | 724 | 1,200 | 60 | 8 | 6 |
| 9v9 | 1,528 | 8,300 | 881 | 104 | 43 |
| 9v9, `--plies 0` | 1,528 | 1,700 | 180 | 20 | 10 |

| Pieces | Hours with `--plies 2` | with `--plies 0` | Files at 0.3 bits, GB |
|---|---|---|---|
| 13 | 75 | 27 | 15 |
| 14 | 186 | 56 | 30 |
| 15 | 423 | 108 | 53 |
| 16 | 735 | 166 | 75 |
| 17 | 1,025 | 226 | 81 |
| 18 | 881 | 180 | 57 |

The numbers for 15 and 17 pieces, and with `--plies 0` for 13, are read off between the measured ones.

**Memory does not stop it at any number of pieces up to 18. Time does, and what the values are worth:**

- **13 and 14 pieces** are 260 hours, 35 sessions in 10 rounds. That is possible in a week or two with five places.
- **15 to 18** are 3,060 hours with two plies, 375 sessions in 117 rounds, two months of all
  five places. With none they are 680 hours, 98 sessions in 33 rounds, two to three weeks.
- Without a search after a promotion every new king above 9 pieces is open. With 12 pieces that made 47 and 41% of real rows exact instead of 71
  and 68%, and each class hands its open values to the next. Real rows with 14 pieces are exact in 41 and 22% even with the search. How many
  are left with 16 to 18 nobody has measured. The share in the log of every part says it: look at it after each number of pieces.
- All files together are about 310 GB. A notebook may leave 20 GB and a session has 4 processors, 30 GB and 12 hours; private data sets may have
  200 GB in all ([notebooks](https://www.kaggle.com/docs/notebooks), [data sets](https://www.kaggle.com/docs/datasets), January 2027). No limit
  for the outputs of notebooks or for the size of the input is written there. From 17 pieces on this has to be tried before it is relied on.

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
| 7v6, after 7v1 to 7v5 | 181.5 and 85.1 | 35 and 12, in parts | 7 | 52%, 49% | 5.5%, 4.1% | |
| 7v7, after 7v6 | 210.3 | 48, in parts | 5 | 41%, 22% (37 rows each) | 4.7%, 6.0% | |
| for comparison: 7 to 9 pieces, published | | | | 94%, 90% | 42%, 41% | 8%, 10% |

"Labels that move": rows, half from games and half from searches, whose target changes by more than 0.05 when the exact value puts a fence
around it (`fenced` in `train.py`). It is what a table can teach through our own rows. With a man more the side is nearly always known to win
already, so **6v4 and 6v5 teach next to nothing themselves; they are the way to 6v6.**

Since 1 January 2027 we build on all the same, up to 18 pieces if the time allows. What follows is the advice from before:

- **10 pieces: yes.** One session, and 15 to 18% of what the published tables correct in our labels (sum of the squared changes); nearly all of it is 5v5.
- **11 and 12 pieces: only together, and only after a match has shown that exact values on our own rows win anything.** Two or three
  sessions for another 18 to 24%. All four classes make 13 to 16% more of all rows exact.
- **13 and more: not for the rows alone.** 5 to 10 sessions for 2 to 3% of the rows with 13 pieces; for more see "How far it goes".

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
