# Proofs

See [IDF coverage and limitations](IDF.md) for the article-by-article audit.

The rules of Russian draughts, and proofs that the [shashki](../shashki) engine follows them:

- in [Lean 4](https://lean-lang.org), that the rules say what they should and that the mathematics behind the engine's
  shortcuts is right;
- in [Verus](https://github.com/verus-lang/verus) (`verus/`), that the **Rust text of the move generator** does what
  the rules say, on every position.

`Shashki/Rules.lean` is the specification. It follows the section «Правила игры» of
[the Russian Wikipedia article](https://ru.wikipedia.org/wiki/Русские_шашки) sentence by sentence, on plain
coordinates, and knows nothing about the engine.

## What is proved in Lean

| File | |
|---|---|
| `RulesProofs` | Captures are compulsory, take only enemy pieces, each once, and go on as long as possible. A side without pieces has lost. The recursion of the specification is never cut short. Twelve pieces have at most 156 quiet moves |
| `Geometry` | One diagonal step is the same bit rotation on every square. The formulas for quiet moves and first jumps of men agree with the rules on **every** board, and so does the shortcut for "can this jump go on?" |
| `Lines` | King moves and king captures read from the tables are those of the rules, for every occupancy. No two occupancies of a line share a slot, and no lookup leaves its block |
| `Link` | The rules that the Rust text is proved to follow are those of `Rules.lean`: the same legal moves, the same positions after them, the same start |
| `Arithmetic` | Packed moves and hash entries lose nothing. Network sums fit 16 and 32 bits under the limits the loader checks, also when updates wrap around on the way |

The proofs found one unwritten assumption: the formulas for men are wrong for a man on its own last rank. The rules
never leave one there, and `Board::is_valid` rejects such positions.

## What is proved about the Rust text

For every board without two pieces on one square or a man on its own last rank, which `Board::is_valid` makes sure of:

- `generate` and `legal_moves` list exactly the legal moves, series of captures and promotions on the way included.
  `has_move` and `has_capture` give the right answer.
- No move is listed twice, and `count_moves` gives the number of legal moves. Two different series of captures can end
  alike, on the same square with the same pieces taken, only if they take at least four pieces, which is why the engine
  looks for doubles only from four on. `once.rs` proves this from the geometry of the board.
- `make` gives the position after a legal move, and that is such a board again. So is the one the game starts from.
- The tables hold the right entries, with `pext` and with multipliers alike. The unchecked read in `line_entry` stays
  within the table, and `MoveList` never reads memory it has not written.
- None of these functions overflows, reads outside an array or runs forever.
- `verdict` in `game.rs` gives a draw exactly when the rules 7.2.3 to 7.2.8 say so, read from the history of the game,
  and gives the right reason. `game.rs` states the rules the way an arbiter counts: the same position three times;
  15 moves each of kings that take nothing; 30 or 60 moves with the same pieces and kings on both sides; five moves of
  the stronger side in the endings of 7.2.7 and 7.2.8, counted from the first position of the ending; fifteen moves with
  three kings or more against a lone king, wherever that king stands. A forced recapture saves the five-move ending,
  see `IDF.md`. `fifteen_moves_of_kings` proves that `quiet_plies` reaches 30 just when the last 30 plies were king moves
  without captures, in a game started with a fresh clock.

The files `bitboard.rs`, `tables.rs`, `moves.rs`, `board.rs` and `movegen.rs` in `verus/` hold the engine's functions
word for word, with proof text in marked places. `check.py` takes the marked text out and compares the rest with
`../shashki/src`, token by token, so the engine cannot change without the proof noticing. The engine itself knows
nothing of Verus and has no dependencies. `generate` in `movegen.rs` is the main theorem.

Verus cannot read Lean, so `rules.rs` states the rules a second time. `to_lean.py` translates that file into
`Shashki/VerusRules.lean`, and `Shashki/Link.lean` proves that both say the same for all positions with at most twelve
pieces a side, which `is_valid` also makes sure of and moves keep. Together: the engine's Rust text follows `Rules.lean`.

`check.py --bugs` plants 32 bugs into these functions, one at a time, such as a king that takes a piece twice. Verus
accepts none of the results.

## What is taken on trust

- Verus, the solver Z3 and the Rust compiler. `bv_decide` proofs in Lean rely on its compiler besides its kernel;
  `#print axioms` shows which ones do.
- `to_lean.py`, some 500 lines that translate the rules from Verus to Lean, and `act` in `moves.rs`, which says what the
  bits of a move mean. The translator stops at anything it does not know, and what Verus leaves undefined becomes a value
  of which nothing is known. The comparison of positions below does not depend on either.
- What the standard library and the processor's `pext` do. Verus brings most of these descriptions; two are added here,
  for `isolate_lowest_one` and `assume_init_ref`, along with that of `pext`.
- A few spots of engine text that Verus cannot read are marked `/*+ ... */`: the type `Side::Opp`, the choice of `pext`
  at compile time, and constants that are calculated by functions. The last are written as numbers and proved equal.

## What is not proved

- That 256 places are enough for all captures. Rust checks the index, so a longer list would stop the program, not
  corrupt it. The most a search for such positions found is 68. For quiet moves the bound is proved in Lean.
- The wording of `draw` and `result`, which only turn the proved verdict into words.
- Search, evaluation and endgame tables, with the `unsafe` code they contain. Proofs cannot say how strong a program is.

## Run

```
lake build                                              # checks the Lean proofs, half a minute
cd compare && cargo run --release 2000000 99 > /tmp/positions.txt && cd ..
lake exe compare /tmp/positions.txt                     # the rules against the engine
```

With these arguments 2,000,000 positions, 879,431 of them with captures, gave the same moves in both.

The Rust proofs need Verus 0.2026.12.13.c2ee748, which uses the same Rust as the engine:

```
curl -LO https://github.com/verus-lang/verus/releases/download/release%2F0.2026.12.13.c2ee748/verus-0.2026.12.13.c2ee748-x86-linux.zip
echo 89abcab3d7c28414c3f6b8a438e67a5d1f45d4432e67a6f565130be60d76e865 verus-0.2026.12.13.c2ee748-x86-linux.zip | sha256sum -c
unzip verus-0.2026.12.13.c2ee748-x86-linux.zip
export VERUS=$PWD/verus-x86-linux/verus

verus/check.py                                          # compares the text and checks the proofs, half a minute
verus/to_lean.py                                        # after a change of rules.rs, then `lake build`
verus/check.py --bugs                                   # plants the bugs, five minutes
```
