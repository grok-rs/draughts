# Proofs

The rules of Russian draughts in [Lean 4](https://lean-lang.org), and proofs that the shortcuts of the
[shashki](../shashki) engine are exact.

`Shashki/Rules.lean` is the specification. It follows the section «Правила игры» of
[the Russian Wikipedia article](https://ru.wikipedia.org/wiki/Русские_шашки) sentence by sentence, on plain
coordinates, and knows nothing about the engine.

## What is proved

| File | |
|---|---|
| `RulesProofs` | Captures are compulsory, take only enemy pieces, each once, and go on as long as possible. A side without pieces has lost. The recursion of the specification is never cut short. Twelve pieces have at most 156 quiet moves |
| `Geometry` | One diagonal step is the same bit rotation on every square. The formulas for quiet moves and first jumps of men agree with the rules on **every** board, and so does the shortcut for "can this jump go on?" |
| `Lines` | King moves and king captures read from the tables are those of the rules, for every occupancy. No two occupancies of a line share a slot, and no lookup leaves its block |
| `Arithmetic` | Packed moves and hash entries lose nothing. Network sums fit 16 and 32 bits under the limits the loader checks, also when updates wrap around on the way |

The proofs found one unwritten assumption: the formulas for men are wrong for a man on its own last rank. The rules
never leave one there, and `Board::is_valid` rejects such positions.

## What is not proved

- Theorems are about Lean definitions that copy the Rust formulas by hand. Nothing checks the Rust text itself. The
  comparison below ties the two together by testing.
- The recursion for multiple captures (`Sequence` in `movegen.rs`) is only compared, not proved.
- Draws are not formalised. The article lists seven ways to draw; the engine uses one simpler rule, a draw after 30
  plies of king moves, as `damka` does, and counts repetitions inside the search.
- Search, evaluation and endgame tables. Proofs cannot say how strong a program is.
- `bv_decide` proofs rely on Lean's compiler besides its kernel. `#print axioms` shows which ones do.

## Run

```
lake build                                              # checks all proofs, half a minute
cd compare && cargo run --release 2000000 99 > /tmp/positions.txt && cd ..
lake exe compare /tmp/positions.txt                     # the rules against the engine
```

With these arguments 2,000,000 positions, 879,431 of them with captures, gave the same moves in both.
