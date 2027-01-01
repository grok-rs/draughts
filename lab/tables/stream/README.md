# stream: training positions from solved endgames

Exact values for training, from the endgame tables of "Russian draughts is a draw" and from our own tables with men only. Three commands:

```sh
cargo build --release --locked        # no dependencies; .cargo/config.toml asks for the processor it is built on

stream draw --tables DIR --how walk:SHARDS --rows 0 --seed 1 | trainer     # new positions with their values, for ever
stream mark --tables DIR big-00024-00.zst big-00024-00.codes               # exact values for the rows of our own shards
stream follow 8 20000 --tables DIR                                         # does every value follow from the next move?
```

`stream help` lists all options. DIR is a folder with the unpacked `*.eq2` files, in folders below it if you like; `--men DIR` adds one with
tables of our own for 10 pieces and more. Large classes lie there in parts, `7m0k.6m0k.012.eqm`; if one is missing nothing starts.

## The data are not ours

V. Naumik and V. Naumik, "Russian and Brazilian draughts are solved", [arXiv 2612.47009](https://arxiv.org/abs/2612.47009), data
[doi.org/10.5281/zenodo.25689544](https://doi.org/10.5281/zenodo.25689544), CC BY 4.0. The four files in `tests/tables` are from there, unchanged.
Whoever shares rows, marks or networks that were made with them has to give this credit and say what was changed. The program here is our own, written from the text of the paper.

The values are won, drawn or lost for the side to move, without distances and without our rule of 15 moves. Up to six pieces that rule turns
0.01% of the won and lost positions into draws. 2 to 8 pieces with at most six a side are complete. With 9 pieces there are only files with at
most two kings, and some values there are bounds: "draw or win", "loss or draw".

## What comes out

A chunk is 1,048,576 rows in 16 planes, as in the shards of the collection: first byte 0 of all rows, then byte 1 of all, and so on.

| Bytes | |
|---|---|
| 0 to 11 | `white`, `black`, `kings`, White to move, squares as in the engine |
| 12, 13 | 0, there is no score |
| 14 | -1 lost, 0 drawn, 1 won, 2 "draw or win", 3 "loss or draw" |
| 15 | 2, which marks a row of the tables |

No row has a capture, as the tables have no values there, and none is without a move or without any knowledge. The rows of a chunk are mixed.
Chunk n depends on the seed and the options and not on the number of threads, and `--skip 500` begins with chunk 500, so a training can go on
where it stopped. When nobody reads any more, the program ends without a word.

`mark` gives one byte a row: 0 nothing, 1 lost, 2 drawn, 3 won, 4 "draw or win", 5 "loss or draw". It plays out captures.

## Which positions

| `--how` | |
|---|---|
| `uniform` | every position of the tables has the same chance. Four kings with 8 pieces, where our games have one |
| `like:like.txt` | the kinds of material of our rows, and any places for them. `stream count` makes such a file |
| `walk:SHARDS` | begins with rows of our shards with 7 to 10 pieces and makes some random moves, most of which do not let the opponent capture. The rows from the second move on are given, four of a walk on average |

Shares of 42 million rows each, and the squared distance of a network of ours (600,000 steps, self-play only) from the truth:

| | Kings | Three or more pieces apart | Lost, drawn, won, not exact | Distance with 7, 8, 9 pieces | Repeated boards |
|---|---|---|---|---|---|
| Our rows from searches (recipe 3) | 1.7 | 24% | 31, 29, 30, 10% | 0.017, 0.018, 0.014 | |
| Our rows from games (recipe 3) | 1.4 | 8% | 25, 43, 22, 10% | 0.019, 0.016, 0.016 | 19% |
| `uniform` | 3.4 | 36% | 31, 25, 38, 7% | 0.016, 0.022, 0.021 | 0.02% |
| `like:` | 1.0 | 20% | 31, 33, 32, 5% | 0.024, 0.027, 0.029 | 1.4% |
| `walk:`, one shard of recipe 3 | 1.6 | 21% | 31, 33, 33, 4% | 0.018, 0.019, 0.018 | 6%; from a shard of recipe 1 18% |

So walks give positions as our searches see them, and the other two give patterns that play does not reach. Only about 4% of the rows of
a walk are in the shard that it began with.

Walks from the same file meet now and then. `--every N` says after how many chunks the next file comes: the rows wanted divided by the number of files
and by a million gives the fewest repeats, and 64, the default, the least unpacking.

Walks never begin with jobs that are held back for tests (`--held`), and `--avoid FILE` leaves out single boards, for example those of the truth set.

## Speed

Million rows a second with 4 threads of a laptop that did other things, too: `uniform` 11 to 15, `like:` 14 to 18, `walk:` 3 to 5.6, `mark` 50 (most rows have too many pieces).
Memory answers slowly, so 64 lookups are always on their way at once. `--memory huge` copies the tables into huge pages: 6 to 18% less work for the processor,
12.5 GB of memory for each program, and a longer start.

## Checks

- `cargo test`: every position of two pieces against the next move, numbering there and back, drawn moves against all legal ones.
- 12 million rows with 2 to 6 pieces had the value of our own tables, but for 0.01% that are draws by our rule of 15 moves. 26.6 million marks equal those of the first
  reader, which had passed the test of the paper with 2 to 9 pieces.
