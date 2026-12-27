# shashki

An engine for Russian draughts, written for speed. No dependencies; needs Rust 1.100 or newer.

```
cargo build --release
target/release/shashki                                   # play, with commands like those of UCI
target/release/shashki tables build --pieces 6 --out db  # exact endgames; 2.6 GB, takes minutes
target/release/shashki tables pack --pieces 6 --tables db # the same in 0.75 GB; db/6.tbl can go then
target/release/shashki help
```

Tables of seven pieces, in the same directory:

```
target/release/shashki tables build --pieces 7 --threads 16 --out db  # the smaller ones too, if missing; 38 GB of memory, 4 minutes
target/release/shashki tables pack --pieces 7 --tables db             # this size only: db/7.pak, 10 GB; 4 minutes
rm db/7.tbl                                                           # 37 GB; until here 50 GB of disk are in use
target/release/shashki tables probe W:WKa1,c3,e3,g3:Bb8,d8,f8 --tables db  # "Win(1)"; without seven pieces "the tables do not cover this position"
```

Times are from a laptop with 18 cores. Raw and packed files can stand side by side. The engine reads every size it
finds in the directory of its option `Tables`, from 2 pieces up to the first that is missing, so a new file needs no
other setting. `play/play.py` sets that option to `shashki/db` when the directory is there.

As a library: see the documentation of the crate (`cargo doc --open`) and [examples/analyse.rs](examples/analyse.rs).
It also runs as WebAssembly, where networks come from memory and time limits do nothing.

Useful options (`setoption name NAME value VALUE`): `Hash` (MB), `Threads`, `Tables` (directory), `EvalFile` (a network
made by the [lab](../lab)). Without a network it uses a hand-written evaluation.

Champion 6 is two networks and some settings: `EvalFile` champion6.bin, `EndFile` champion6-endings.bin, `EndCap` 110, `EndWeaker` true,
`Endgame` true, `pace` 1 and `soft_pieces` 24.

## Design

- **Board**: three 32-bit sets, numbered so that a diagonal step is the same rotation on every square.
- **Moves**: first jumps of all men at once; kings from a 20 KB table in the fastest cache.
- **Search**: principal variation search with a shared table of 8-byte entries, one cache line per lookup, requested
  while there is other work. Several threads share the table and nothing else.
- **Evaluation**: a small network updated from the nearest earlier position, or the hand-written one. What a network with
  more layers said is remembered, 2 MB for each thread.
- **Endgames**: exact tables up to seven pieces. A packed file is under a third of the raw one and reads as fast; seven
  pieces are 37 GB raw and 10 GB packed.

That the generator lists exactly the legal moves of every position is proved in [proofs](../proofs), from the text of the
Rust functions.

## Measured

On Kaggle's processor (Xeon, 2.2 GHz, 2 cores with 4 threads) with a width-128 network, before and after the pass of
December 2026. The same positions were searched in both, so only the cost differs.

| | before | after |
|---|---|---|
| positions per second, one thread, 16 MB table | 6.06 million | 7.3 million |
| self-play at 5,000 positions a move, 4 threads | 2,553 samples/s | 3,225 samples/s |
| building the six-piece tables | 275 s | 181 s |

Searching fewer plies without a table move and extending singular moves then gained 18.6 ± 2.5 Elo at 5,000 positions a
move (20,000 games) and 18.2 ± 3.1 at 50,000 (6,000 games).

A second pass, measured on an Intel Core Ultra 7 155H in games with a 16 MB table, the endgame tables and 30,000
positions a move, takes about 8% less time per position with a width-256 network and, at 50,000 a move, about 30% less
with a network with more layers. The same positions are searched.

Heap: a search makes a few dozen small allocations in total, none per position; in self-play the allocator takes 0.1%
of the time. Resident memory without endgame tables is 4 MB plus the hash table; a network with more layers adds about
2 MB for every search thread, for what it said.

To measure: `shashki bench`, whose position count changes only if the search does.

## Play against it

`python3 ../play/play.py` opens a board in the browser, with the lab's champion as the opponent. It needs the engine
built and `python lab.py pull` once, and again whenever there is a new champion.
