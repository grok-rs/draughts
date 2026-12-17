# Russian draughts

A fast engine for Russian draughts (шашки), a board to play against it, and a setup that makes it stronger by having it
play itself on free Kaggle machines.

| Folder | |
|---|---|
| [shashki](shashki) | The engine, in Rust without dependencies: bitboards, parallel search, a small neural network or a hand-written evaluation, exact endgame tables up to six pieces |
| [play](play) | A board in the browser, to play against the engine on your own computer |
| [puzzles](puzzles) | Composes combinations with one proved solution, to solve on the board |
| [lab](lab) | Self-improvement: self-play, training on GPUs, matches that decide which network is champion, automatic experiments |
| [proofs](proofs) | The rules, and proofs in Lean 4 and Verus that the engine's move generator follows them |

## Play

Needs Rust 1.100 or newer and Python 3.10 or newer.

```
cd shashki
cargo build --release
cd ..
python3 play/play.py
```

This uses the hand-written evaluation. A network made by the lab is used if it is at `shashki/nets/champion.bin`, or
with `--network FILE`. Trained networks are not in this repository.

Optional, for perfect endgames (2.6 GB, takes minutes), in `shashki`:

```
target/release/shashki tables build --pieces 6 --out db
```

## Train your own

See [lab/README.md](lab/README.md). It needs your own accounts on Kaggle and Hugging Face.

## License

[MIT](LICENSE)
