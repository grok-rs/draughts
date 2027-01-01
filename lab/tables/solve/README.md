# truth: exact values for the truth set

What `judge.py truth` asks about the positions of the truth set:

```sh
cargo build --release --locked
truth solve --tables DIR --threads 4 < records > codes                 # what the published tables say
truth solve --tables DIR --threads 4 --seconds 1 < records > codes     # and a search above them where they say nothing exact
```

The tables are read by the crate [`stream`](../stream), which has the credit for them: V. Naumik and V. Naumik, [arXiv 2612.47009](https://arxiv.org/abs/2612.47009),
CC BY 4.0. `solve.rs` is a depth-first proof-number search of our own. Every "cannot win" and "at least draws" of it is gone over once
more at the end, as such an answer may rest on a repetition.

Neither knows the rules that end a game as a draw, such as the 15 moves of kings, so a few positions called won are draws in a game.
