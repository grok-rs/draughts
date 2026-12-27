<div align="center">

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="assets/banner-dark.svg">
  <img src="assets/banner-light.svg" alt="shashki: Russian draughts that teaches itself" width="560">
</picture>

**A Rust engine for Russian draughts (шашки) that learned the game by playing itself on free Kaggle machines,<br>with machine-checked proofs that its move generator follows the rules.**

[![Play in the browser](https://img.shields.io/badge/play-in_the_browser-606c38)](https://shashki-champion-4.vercel.app)
[![Networks on Hugging Face](https://img.shields.io/badge/Hugging_Face-6_champions-ffc668)](https://huggingface.co/dromix/shashki)
[![Notebooks on Kaggle](https://img.shields.io/badge/Kaggle-3_notebooks-20beff)](#try-it)
[![Positions collected](https://img.shields.io/badge/dynamic/json?url=https%3A%2F%2Fraw.githubusercontent.com%2Fgrok-rs%2Fdraughts%2Fstats%2Fgrowth.json&query=%24.label&label=positions&color=257de0)](https://github.com/grok-rs/draughts/tree/stats)
[![Rust, no dependencies](https://img.shields.io/badge/Rust-no_dependencies-b7410e)](shashki)
[![Licence MIT](https://img.shields.io/badge/licence-MIT-lightgrey)](LICENSE)

<img src="assets/combination.gif" alt="White gives away three men, then one man takes five pieces in a single move and locks the last one" width="380">

*Composed by a program in this repository, which also proves that no other white move wins.*

</div>

## Why look inside

- **It taught itself.** Over 900 million positions of its own games, no human ones, and six champions, each of which had
  to beat the one before over the board. All six are [public](https://huggingface.co/dromix/shashki).
- **Its rules are proved, not only tested.** [Verus](proofs) checks the Rust text of the move generator on *every*
  position, and [Lean 4](proofs) checks that what it proves are the rules. Of 20 bugs planted on purpose, none got through.
- **It writes down what failed.** 29 experiments, two winners. The
  [research log](https://www.kaggle.com/code/dromix/russian-draughts-self-play-research-log) has every number.
- **It is fast and small.** 7.3 million positions a second on one thread of a Kaggle processor, exact endgames up to six
  pieces, no dependencies, and it runs as WebAssembly.
- **It composes puzzles** with one proved solution, like the one above: [53 of them](puzzles), with ideas such as the
  Turkish strike.

## Still playing

<a href="https://github.com/grok-rs/draughts/tree/stats"><picture>
  <source media="(prefers-color-scheme: dark)" srcset="https://raw.githubusercontent.com/grok-rs/draughts/stats/growth-dark.svg">
  <img src="https://raw.githubusercontent.com/grok-rs/draughts/stats/growth-light.svg" alt="How the number of positions collected from self-play grows" width="820">
</picture></a>

The engine plays itself around the clock on free Kaggle machines, for the next champion. The chart renews itself after every
finished job.

## Try it

| | What you get | Needs |
|---|---|---|
| [**Play champion 6**](https://shashki-champion-4.vercel.app) | A board in the browser, with openings, handicaps and a position editor | nothing |
| [**Play online**](https://shashki-champion-4.vercel.app/online) | Games with a friend or a stranger, watching, and nine bots | nothing, not even an account |
| [**Quickstart on Kaggle**](https://www.kaggle.com/code/dromix/russian-draughts-engine-quickstart) | Ask the engine about positions, solve a puzzle, replay the climb below | a Kaggle account to run it |
| [**Train from zero on Kaggle**](https://www.kaggle.com/code/dromix/train-a-draughts-network-from-zero) | Your own network, from self-play to its first match, in about half an hour without a GPU | a Kaggle account to run it |
| [**Research log on Kaggle**](https://www.kaggle.com/code/dromix/russian-draughts-self-play-research-log) | What worked, what did not, and how we know | nothing |

On your own computer, with Rust 1.100 and Python 3.10 or newer:

```sh
git clone https://github.com/grok-rs/draughts && cd draughts
hub=https://huggingface.co/dromix/shashki/resolve/main
curl -L --create-dirs -o shashki/nets/champion.bin $hub/champion6.bin -o shashki/nets/champion-endings.bin $hub/champion6-endings.bin
(cd shashki && cargo build --release)
python3 play/play.py
```

Optional, for exact endgames (2.6 GB, takes minutes), in `shashki`: `target/release/shashki tables build --pieces 6 --out db`. For seven pieces see [shashki](shashki).

## How strong did it get?

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="assets/ladder-dark.svg">
  <img src="assets/ladder-light.svg" alt="Elo over the hand-written evaluation: champion 1 +117, champion 2 +128, champion 3 +119, champion 4 +132, champion 5 +153, champion 6 +152" width="820">
</picture>

The first network brought most of it, and the deeper one of champion 5 the next clear step. Champion 6 is no stronger here, where
tables play the endings for both sides; [its gain is elsewhere](#a-lost-ending-is-not-over). Between champions 1 and 5 the steps are
too small for 1,000 games: the margins of champions 1 to 4 overlap. The
[quickstart notebook](https://www.kaggle.com/code/dromix/russian-draughts-engine-quickstart) plays such a ladder, and you
can run it again. Longer matches do tell them apart.

A title match flatters its winner, because the winner was picked for winning. So the lab also plays re-matches that
nobody is picked by, mostly against the champion two generations back:

| Re-match | Games | Elo |
|---|---:|---:|
| Champion 2 against the hand-written evaluation it began with | 4,200 | **+118.8 ± 6.4** |
| Champion 3 against champion 1 | 4,200 | **+16.1 ± 3.4** |
| Champion 4 against champion 2 | 3,000 | **+11.1 ± 3.1** |
| Champion 5 against champion 3 | 2,400 | **+23.9 ± 3.9** |
| Champion 6 against champion 4 | 3,000 | **+9.7 ± 2.9** |
| Champion 6 against champion 5 | 3,000 | **-1.0 ± 2.5** |

Both sides think 20 ms a move and use the same endgame tables; "±" is a 95% margin. This is Elo between versions of one
program. It says nothing yet about other engines, see [open questions](#open-questions).

### A lost ending is not over

Champion 6 was not picked for Elo alone. A lost ending can still be saved if the other side has a long and hard way to go. So champion 6
learned from solved endings how long each one lasts, and the weaker side asks a second network that knows only that. The tables
are used for the lessons and the exam, not in the game:

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="assets/endings-dark.svg">
  <img src="assets/endings-light.svg" alt="Half-moves lost a game against a perfect opponent: in lost endings 6.2 before and 1.1 with champion 6, in won endings 7.4 before and 5.2" width="820">
</picture>

In whole games as on the website, without tables, it beat the engine before it by **+5.2 ± 1.3** Elo in 6,000 games: of 3,000 pairs it won
113, lost 23 and drew the rest.

## How it learns

```mermaid
flowchart LR
    A["Self-play<br>5,000 nodes a move<br>(CPU)"] --> B["Positions<br>from games and from<br>inside the searches"]
    B --> C["Training<br>several seeds at once<br>(GPU)"]
    C --> D{"Match against<br>the champion"}
    D -- "wins" --> E["New champion"]
    E --> A
    D -- "loses: the old one plays on" --> A
```

Any number of Kaggle sessions share one storage repository, and any of them can be killed at any moment: files are
written once, and every session works out from their names what to do next.

| Champion | Network | Learned from | What was new |
|---|---|---:|---|
| 1 | 128 wide | 14 million positions | the first network instead of rules written by hand |
| 2 | 256 wide | 46 million | wider, trained on a GPU, best of eight seeds |
| 3 | 256 wide | 150 million | more games |
| 4 | 256 wide | 152 million | half of the loss from positions *inside the search tree* |
| 5 | 256 wide + 4 small layers | 302 million | a deeper network, weights chosen by who holds the centre |
| 6 | 512 wide + 4 small layers | the same 302 million, then endings | twice as wide, taught how long lost endings last, and a second network for the weaker side of an ending |

The target is 40% the result of the game and 60% the score of the search. A candidate must win a sequential test,
"8 Elo better" against "no better" with 5% errors, in pairs of games at 20 ms a move. Details: [lab](lab).

### Two lessons that cost a lot of machine time

**A lower loss is not a stronger network.** An automatic tuner found eight settings that cut the training loss by 5 to
7%. All eight scored below zero in matches. Its benchmark held only positions from games, and a network is never asked
about those: it is asked about what the search finds behind them, mostly after bad moves.

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="assets/loss-trap-dark.svg">
  <img src="assets/loss-trap-light.svg" alt="Elo of eight settings picked for a lower loss, all below zero, and of three trained on positions inside the search, all above zero" width="820">
</picture>

**A quick test can throw out the best idea.** The design of champion 5 was first tried like any other experiment, with
five minutes of training. It lost 18.8 ± 5.8 Elo. Given 300 million positions and 110,000 steps, all four seeds beat
plain twins trained on the same batches, by 15 to 19 Elo in 6,000 games each.

## Papers, and what became of their ideas here

Used in the engine, the lab and the proofs:

| Paper | Here |
|---|---|
| Samuel, [Some Studies in Machine Learning Using the Game of Checkers](https://doi.org/10.1147/rd.33.0210), 1959 | Where learning a game by self-play began, on this very board |
| Knuth, Moore, [An Analysis of Alpha-Beta Pruning](https://doi.org/10.1016/0004-3702%2875%2990019-3), 1975 | The [search](shashki/src/search.rs), as principal variation search |
| Nasu, [Efficiently Updatable Neural-Network-based Evaluation Functions for Computer Shogi](https://github.com/ynasu87/nnue), 2018 | The [network](shashki/src/eval/nnue.rs): a move updates the first layer instead of computing it again |
| Silver et al., [Mastering Chess and Shogi by Self-Play](https://arxiv.org/abs/1712.01815), 2017 | Learning from nothing but one's own games, here with alpha-beta and a small network |
| Veness, Silver, Uther, Blair, [Bootstrapping from Game Tree Search](https://papers.nips.cc/paper/3722-bootstrapping-from-game-tree-search), 2009 | Learning from positions inside the search. **The one change of the recipe that won**: +5.8 ± 3.9 and +6.5 ± 3.5 Elo |
| Wald, [Sequential Tests of Statistical Hypotheses](https://doi.org/10.1214/aoms/1177731118), 1945 | When a [match](lab/stats.py) may stop |
| Spall, [Simultaneous Perturbation Stochastic Approximation](https://doi.org/10.1109/9.119632), 1992 | [Tuning](lab/tuning.py) ten numbers of the search at once. 60,000 games, no gain so far |
| de Moura, Ullrich, [The Lean 4 Theorem Prover](https://doi.org/10.1007/978-3-030-79876-5_37), 2021; Lattuada et al., [Verus](https://arxiv.org/abs/2303.05491), 2023 | The [proofs](proofs) |

Tried, with less luck. "±" is a 95% margin:

| Paper | Its idea | Here |
|---|---|---|
| Ruoss et al., [Amortized Planning with Large-Scale Transformers](https://arxiv.org/abs/2402.04494), 2024 | Count repeated positions once; cross-entropy for the value | +0.6 ± 5.1 and −6.4 ± 7.2 Elo |
| Jaśkowski, [Mastering 2048](https://arxiv.org/abs/1604.05085), 2016 | Similar features share weights | −1.7 ± 6.9 Elo |
| Jacob et al., [Quantization and Training of Neural Networks](https://arxiv.org/abs/1712.05877), 2017 | Train with the rounding of the engine | −1.7 ± 3.9 Elo |
| Czech et al., [Representation Matters for Mastering Chess](https://arxiv.org/abs/2304.14918), 2023 | Better input features | Six kinds of draughts knowledge added to training: none passed |
| Neumann, Gros, [AlphaZero Neural Scaling and Zipf's Law](https://arxiv.org/abs/2412.11979), 2024 | Larger networks can get worse on late positions | Seen only up to six pieces, which the tables play anyway |

More in [program.md](lab/program.md) and [notes.md](lab/notes.md). The method of the lab comes from
[karpathy/autoresearch](https://github.com/karpathy/autoresearch), the design of champion 5 is close to
[DarkHorse](https://github.com/CheckersGuy/DarkHorse) for English draughts.

## Open questions

Nobody has answered these yet. Each is a good way in:

- **Pattern tables with a second layer**, as in [Rapfi](https://arxiv.org/abs/2503.13178) for Gomoku. In training they cut
  the loss by 15%, which proves nothing (see above). The engine cannot play them yet. `patches+16` in
  [designs.py](lab/designs.py).
- **Games that start where the search was wrong.** [Tsai et al., 2026](https://arxiv.org/abs/2602.20809) report 77
  Elo over AlphaZero on average, in Go, Othello and Hex. It needs a change of [self-play](lab/selfplay).
- **How strong is it really?** Every Elo here is against other versions of itself. A match against another strong
  engine for Russian draughts would be the first.
- **Is a game with a man less always lost?** Champion 4 lost 2,399 of 2,400 such games against itself, but for none of the
  24 possible starts has the [proof search](play/baseline.md) found an answer.
- **Is Russian draughts a draw?** English draughts [is](https://doi.org/10.1126/science.1144079) (Schaeffer et al., 2007). Flying kings make this one harder.

Found something, or have a stronger network? Open an issue. **If you like the idea of a small engine that proves its
rules and publishes its failures, a star helps others to find it.**

## What is where

| Folder | |
|---|---|
| [shashki](shashki) | The engine, in Rust without dependencies: bitboards, parallel search, neural network or hand-written evaluation, exact endgame tables up to seven pieces |
| [lab](lab) | Self-improvement: self-play, training, matches that decide which network is champion, automatic experiments |
| [proofs](proofs) | The rules, and proofs in Lean 4 and Verus that the move generator follows them. [What is not proved](proofs/README.md#what-is-not-proved) |
| [puzzles](puzzles) | Composes combinations with one proved solution |
| [play](play) | The board in the browser, on your own computer or as a website |

## Licence

[MIT](LICENSE), the networks too.
