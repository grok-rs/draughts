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
[![CI](https://img.shields.io/github/actions/workflow/status/grok-rs/draughts/ci.yml?branch=main&label=CI)](https://github.com/grok-rs/draughts/actions/workflows/ci.yml)
[![Licence MIT](https://img.shields.io/badge/licence-MIT-lightgrey)](LICENSE)

<img src="assets/combination.gif" alt="White gives away three men, then one man takes five pieces in a single move and locks the last one" width="380">

*Composed by a program in this repository, which also proves that no other white move wins.*

</div>

## The report in short

Can a program learn a board game from nothing but its own games, on machines that cost nothing? And can we be sure that it
plays by the rules? This repository is an attempt at both, and this page is its report: what worked, what failed, and what
nobody knows yet.

| Question | Short answer |
|---|---|
| [**Can it teach itself?**](#how-it-learns) | Yes. The lab played over 900 million positions against itself, and six champions came out of it. The last one learned from 302 million of them, none by people, and takes 71 of 100 points from the hand-written rules it all began with (**+152 ± 14 Elo**) |
| [**Does it play by the rules?**](#can-we-trust-it) | That is **proved, not only tested**, for every position there can be. Of 32 bugs planted on purpose, none got through |
| [**Is it fast?**](#the-engine-in-numbers) | 20 half-moves ahead in 0.9 seconds, on one thread of a laptop, in a program of 1.2 MB without dependencies |
| [**Does predicting better mean playing better?**](#what-failed) | Not by itself. Eight settings cut the error on unseen positions by 5 to 7%, and **all eight scored below zero** in games |
| [**What did it have to be taught?**](#what-it-had-to-be-taught) | To catch a lone king with three. Without help it won 8 of 500 hard starts, and **798 of 800** with the method players use |
| [**Does it win won endings?**](#a-won-ending-is-not-over-either) | All of 312 hard ones at the website's depth, 92% of them by the shortest way. With 128 times fewer positions a move it still lets 22 of 3,120 go |
| [**Is it the best?**](#open-questions) | Nobody knows. It beat two engines of 2007 and 2008 by about 100 Elo, in [matches of a contributor](https://github.com/grok-rs/draughts/issues/23), and has not met the strongest of today |

<details>
<summary><b>New to Russian draughts? The rules in five lines</b></summary>
<br>

- Twelve men a side, on the dark squares of a chessboard. White begins. Who cannot move has lost.
- Men step forward, but they take backward too.
- Taking is compulsory, though not the longest capture, and a series has to be played to its end.
- A man that reaches the last row becomes a king. If it gets there while taking, it goes on taking as a king.
- A king flies: along a diagonal as far as it likes. That makes endings long, and one king surprisingly hard to catch.

</details>

## Try it

| | What you get | Needs |
|---|---|---|
| [**Play champion 6**](https://shashki-champion-4.vercel.app) | A board in the browser, with openings, handicaps and a position editor | nothing |
| [**Play online**](https://shashki-champion-4.vercel.app/online) | Games with a friend or a stranger, watching, and nine bots | nothing, not even an account |
| [**Quickstart on Kaggle**](https://www.kaggle.com/code/dromix/russian-draughts-engine-quickstart) | Ask the engine about positions, solve a puzzle, replay the climb below | a Kaggle account to run it |
| [**Train from zero on Kaggle**](https://www.kaggle.com/code/dromix/train-a-draughts-network-from-zero) | Your own network, from self-play to its first match, in about 35 minutes without a GPU | a Kaggle account to run it |
| [**Research log on Kaggle**](https://www.kaggle.com/code/dromix/russian-draughts-self-play-research-log) | What worked, what did not, and how we know | nothing |

On your own computer, with Rust 1.100 and Python 3.10 or newer:

```sh
git clone https://github.com/grok-rs/draughts && cd draughts
hub=https://huggingface.co/dromix/shashki/resolve/main
curl -L --create-dirs -o shashki/nets/champion.bin $hub/champion6.bin -o shashki/nets/champion-endings.bin $hub/champion6-endings.bin
(cd shashki && cargo build --release)
python3 play/play.py
```

Optional: endgame tables, the exact result of every position with up to six pieces, [worked out backwards from the
end](#an-ending-solved-backwards) (2.7 GB, takes minutes). The lab uses them for tests and for training; the website has none,
there the network plays the endings itself. In `shashki`: `target/release/shashki tables build --pieces 6 --out db`.
For seven pieces see [shashki](shashki).

## The engine in numbers

Champion 6 as you play it, on one thread of a laptop (Intel Core Ultra 7 155H):

| | |
|---|---|
| **Looks ahead**, from the start of a game | 10 half-moves in 0.01 s, 15 in 0.1 s, 20 in 0.9 s |
| **Is ready** to answer | 9 ms after it is started, both networks loaded |
| **Needs** | 54 MB of memory, 16 MB of it for the hash table |
| **Weighs** | 1.2 MB for the program, without debug information, and 4.8 MB for each of its two networks |
| **Is written in** | 6,600 lines of Rust, without the tests and comments |
| **Knows the moves** | counts all 110,917,189 ways to play the first 11 half-moves in 0.5 s, with the generator that is proved |
| **Solves puzzles** | finds the first move of 52 of [our 53](puzzles) in 25,000 positions, the quickest level of the website, and of all 53 in 500,000 |

Measured in December 2026. To try it on your own computer, in `shashki`: `target/release/shashki bench 12 --network nets/champion.bin`
for the speed and `target/release/shashki perft 11` for the moves. How these numbers were taken: [shashki](shashki#measured).

## How it sees the board

A draughts board has 32 dark squares, and a computer word has 32 bits. The engine numbers the squares in an odd-looking order,
chosen so that a step on the board is *the same rotation of the word* on every square. So it never asks a man where it can go. It
moves all of them at once and looks at who is still there:

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="assets/bits-dark.svg">
  <img src="assets/bits-light.svg" alt="A white position of nine men. All of them step up and to the left at once while the bits of the word turn by seven places. Four that would land on another piece disappear, then one that left the board. Four quiet moves remain" width="820">
</picture>

**Figure 1.** A line of [movegen.rs](shashki/src/movegen.rs) at work: `men.rotate_left(7) & empty & !FILE_H`. A rotation by 1 is
the step to the right, and turning the other way round goes down. `FILE_H` is a word with the bits of the four squares on the
h-file, and `& !FILE_H` keeps only the men who do not stand there. A step to the left never ends on the h-file, the right edge
of the board. So a man found there has stepped off on the left, and the rotation has brought him in again on the right. Jumps
are the same trick twice: an enemy next to you, and nothing behind it. That this holds on all 32 squares is [proved](proofs),
like the rest of the move generator.

<details>
<summary><b>Why one rotation fits every square, and why the mask has to stay</b></summary>
<br>

Let a square be $u$ steps up to the right and $v$ steps up to the left from a1, with $v$ below zero for steps down to the right.
Its bit is

$$b(u, v) = (28 + u + 7v) \bmod 32$$

A step up to the right adds 1 to that number and a step up to the left adds 7, wherever the man stands. To add the same to the
number of every bit, modulo 32, is to rotate the word.

**No two squares share a bit.** They would if $u + 7v$ differed by a multiple of 32. That happens 8 rows straight up, 8 files to
the right and 2 rows down, and at sums and differences of these two, and all of them are off the board. It is as if the same
board stood again behind each edge, on the left and right 2 rows higher or lower. So a man who leaves a3 to the left comes in on
h2.

**While a step is a rotation of 32 bits, the mask has to stay.** A rotation only shuffles the bits, and each of them is a
square. Who steps off the board has to land on one, whatever the numbering. Only 64 of the 1,024 pairs of steps $(a, b)$ give
each square a bit of its own, $(1, 7)$ among them.

**A wider word can do without.** Give the steps the numbers $a$ and $b$ again, but shift the word instead of turning it, so that
who steps off can fall into a bit that is no square. Of all layouts of this kind the smallest where that never fails has 35
bits, 3 of them unused, and steps of 4 and 5. Arthur Samuel's program had it [in 1959](https://doi.org/10.1147/rd.33.0210), on a
machine with words of 36 bits. [counts.py](lab/counts.py) tries them all.

</details>

## How it looks ahead

There are 2.7 billion ways to play the first 13 half-moves, and about five times as many with every half-move more. To look that far,
champion 6 visits 159,255 positions:

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="assets/tree-dark.svg">
  <img src="assets/tree-light.svg" alt="Ways to play and positions looked at, by half-moves ahead, on a logarithmic scale. At 13 half-moves there are 2.7 billion ways to play and 159,255 positions looked at. At 20 half-moves it looks at 2.9 million" width="820">
</picture>

**Figure 2.** The grey line counts every way to play, the blue one what the search needs. It looks at most lines less deeply than the
depth says, and at forced ones more.

Most of the difference is alpha-beta search and its descendants: a good answer to a move makes the others uninteresting, a
position met twice is searched once, and late moves get a shallower look first. What is particular to draughts:

- **A position with a capture is never judged.** Taking is compulsory, so the search goes on until the board is quiet.
- **Passing is never tried**, though chess engines save much time by it. In draughts having to move is often what loses.
- **Offering a man is not treated as special.** It sounds right to look at sacrifices more closely, as combinations begin with
  them. It cost 22 Elo: the search finds them anyway.

## How it judges

At the end of each line somebody has to say who stands better. That is the work of a small neural network. It sees the board twice,
as each side sees it, and a move changes only a few of its inputs, so the first layer is updated instead of computed again:

```mermaid
flowchart LR
    A["The board as<br>the mover sees it<br>128 inputs"] --> C["512 sums"]
    B["The board as<br>the opponent sees it<br>128 inputs"] --> D["512 sums"]
    C --> E["4 small layers<br>of 32 units"]
    D --> E
    C --> F
    D --> F
    E --> F["Score"]
```

The weights depend on the number of pieces, and those that read the sums also on which central squares the opponent holds.

The score $s$ is a chance, not a count of men. The points a side can expect are

```math
p = \frac{1}{1 + e^{-s/100}}
```

so 0 is an even game and +100 means 73%. Here is a game in which the network and the hand-written rules disagree for a long time. The
rules count men and kings and how far the men have come:

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="assets/opinions-dark.svg">
  <img src="assets/opinions-light.svg" alt="A whole game replayed on the board, with two curves beside it. Champion 6 expects 73 percent for White from half-move 9 on and rises to 100. The hand-written rules stay near 50 percent for 20 half-moves and are sure only when the first man is won" width="820">
</picture>

**Figure 3.** Not a typical game: of 16 it is the one in which champion 6 was ahead of the rules by most, and in 9 of them the rules were the
first to say 73% for good. Champion 6 won 15 and drew one. Here it gives White 73% or more from half-move 9 on, the rules only from
half-move 42, though nobody wins a man for good before half-move 49. The rules' score counts men, so to read it as a chance is rough: a
man more is taken for 73%.

A larger network takes longer over each position, so it has to judge better to be worth it. What each step costs in positions a second,
and what it brought at equal time ("512 wide" means 512 sums for each side):

| Evaluation | Kaggle, 2.2 GHz | Laptop | Elo |
|---|---:|---:|---:|
| Rules written by hand | 7.1 million | 17.5 million | 0 |
| Champion 4, 256 wide | 4.6 million | 11.8 million | +132 |
| Champion 5, with 4 small layers | 2.3 million | 7.3 million | +153 |
| Champion 6, 512 wide with 4 small layers | 1.7 million | 5.0 million | +152 |

Champion 6 looks at about a quarter of the positions that the hand-written rules get through in the same time, and still plays 152 Elo
better. Against champion 5 its double width brought nothing here. What it is good for comes [below](#a-lost-ending-is-not-over).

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

A new network must beat the champion over the board, in pairs of games from the same opening with colours changed. Champion 6 is the
exception: it was chosen for its [endings](#a-lost-ending-is-not-over). Endings of up to six pieces are not the network's own work, as
in self-play the engine looks them up in exact tables, computed once from the rules.

Any number of
Kaggle sessions work at once, and any of them can be killed at any moment: they share one storage repository where files are written
once, and every session works out from their names what to do next.

| Champion | Network | Learned from | What was new |
|---|---|---:|---|
| 1 | 128 wide | 14 million positions | the first network instead of rules written by hand |
| 2 | 256 wide | 46 million | wider, trained on a GPU, best of eight seeds |
| 3 | 256 wide | 150 million | more games |
| 4 | 256 wide | 152 million | half of the loss from positions *inside the search tree* |
| 5 | 256 wide + 4 small layers | 302 million | a deeper network, weights chosen by who holds the centre |
| 6 | 512 wide + 4 small layers | the same 302 million, then endings | twice as wide, taught how long lost endings last, and a second network for the weaker side of an ending |

**What it aims at.** For each position the network should say how many points $y$ it is worth. The result $r$ of the game knows the
truth but is one throw of the dice, and the score $s$ of a search is steady but biased. So the target is a mix:

```math
y = 0.4\,r + 0.6\,\frac{1}{1 + e^{-s/u}}
```

The unit $u$ is fitted to the games of each generation. A position from inside a search belongs to no game, so its score is all there is.

**When a match is over.** A fixed number of games wastes many of them. The lab uses Wald's [sequential test](lab/stats.py): again and
again it asks whether "8 Elo better" or "no better" explains the games so far, and it stops when one of them is clearly ahead. Each of the
two mistakes happens at most about one time in twenty. After 4,000 pairs without an answer the old champion stays. Details: [lab](lab).

<details>
<summary><b>The test as a formula</b></summary>
<br>

After $n$ pairs, each counted from 0 to 1, with the mean $m$ and the variance $v$ of their points:

$$\Lambda = \frac{n (p_1 - p_0) (2m - p_0 - p_1)}{2v}$$

Here $p_0 = 0.5$ stands for "no better" and $p_1 = 0.5115$ for "8 Elo better". The match ends when $\Lambda$ reaches $\ln 19$ on
either side of zero.

</details>

## How strong did it get?

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="assets/ladder-dark.svg">
  <img src="assets/ladder-light.svg" alt="Elo over the hand-written evaluation: champion 1 +117, champion 2 +128, champion 3 +119, champion 4 +132, champion 5 +153, champion 6 +152" width="820">
</picture>

**Figure 4.** The first network brought most of it, and the deeper one of champion 5 the next clear step: +21.4 ± 2.8 in 6,000 games
against champion 4. This figure alone cannot show it, as the margins of 1,000 games overlap from each champion to the next. The
[quickstart notebook](https://www.kaggle.com/code/dromix/russian-draughts-engine-quickstart) plays such a ladder, and you can run it
again.

A title match flatters its winner, because the winner was picked for winning. So the lab also plays re-matches that
nobody is picked by, mostly against the champion two generations back. They are longer, and do tell most champions apart:

| Re-match | Games | Elo |
|---|---:|---:|
| Champion 2 against the hand-written evaluation it began with | 4,200 | **+118.8 ± 6.4** |
| Champion 3 against champion 1 | 4,200 | **+16.1 ± 3.4** |
| Champion 4 against champion 2 | 3,000 | **+11.1 ± 3.1** |
| Champion 5 against champion 3 | 2,400 | **+23.9 ± 3.9** |
| Champion 6 against champion 4 | 3,000 | **+9.7 ± 2.9** |
| Champion 6 against champion 5 | 3,000 | **−1.0 ± 2.5** |

> [!NOTE]
> Elo turns points into a distance: 0 is an even match, +8 is 51 points of 100, +152 is 71. Both sides think 20 ms a move and use the
> same endgame tables, so these numbers say little about endings; "±" is a 95% margin here and everywhere on this page. This is Elo
> between versions of one program. What is known about other engines is [below](#open-questions).

### A lost ending is not over

By that measure champion 6 is no better than champion 5. It earned its title elsewhere. A lost ending can still be saved if the other side
has a long and hard way to go. So champion 6 learned from solved endings how long each one lasts, and the weaker side asks a second
network that knows only that. (By now the stronger side [asks it too](#a-won-ending-is-not-over-either).) The tables are used for the lessons and the exam, not in the game:

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="assets/endings-dark.svg">
  <img src="assets/endings-light.svg" alt="Half-moves lost a game against a perfect opponent: in lost endings 6.2 before and 1.1 with champion 6, in won endings 7.4 before and 5.2" width="820">
</picture>

**Figure 5.** Endings of three to five pieces, 100,000 positions a move. "Before" is champion 5 with some training on endings, as the website
had it. In a lost ending champion 6 gives away one half-move of resistance where that engine gave away six. In won endings the margins
overlap, and a win given away counts as 60 half-moves: that happened three times before and once with champion 6.

In whole games as on the website, without tables and at 500,000 positions a move, it won by **+5.2 ± 1.3** Elo in 6,000 games: of 3,000
pairs it won 113, lost 23 and drew the rest. That counts everything new in champion 6, two networks and some changes of the search, and it
took 14% more time.

## What failed

Most things did, and the [research log](https://www.kaggle.com/code/dromix/russian-draughts-self-play-research-log) has every number.
Three lessons cost a lot of machine time.

**A lower loss is not a stronger network.** An automatic tuner found eight settings that cut the loss by 5 to 7%, measured on positions
held back from training. All eight scored below zero in games, together −15.4 ± 2.1 Elo:

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="assets/experiments-dark.svg">
  <img src="assets/experiments-light.svg" alt="28 experiments, by how far they lowered the loss on positions held back and by Elo. Eight settings picked for a loss 5 to 7 percent lower all score below zero, down to minus 30. Three that learned from positions inside the search are above zero. 17 others are around zero" width="820">
</picture>

**Figure 6.** Two benchmarks share this axis. That of the eight held only positions from games, and a network is never asked about those. It
is asked about what the search finds behind them, mostly after bad moves: in 48% of these one side is two men or more ahead, in games in
15%. The blue three were measured on a later benchmark with both kinds, and there the lower loss did go with more Elo. Three cases are
few, so games still decide.

**More of the same games did not help.** Champion 3 stayed champion while 543 million more positions were played. 46 networks, trained on
the newest 150 million positions, as many as champion 3 had learned from, all failed to beat it. Whether a larger amount helps was not
tested. What did it was another kind of position: learning from those inside the search was the one change of the recipe that won, and it
made champion 4.

**A quick test can throw out the best idea.** The design of champion 5 was first tried like any other experiment, with five minutes of
training. It lost 18.8 ± 5.8 Elo. Given 300 million positions and 110,000 steps, all four seeds beat plain twins trained on the same
batches, by 15 to 19 Elo in 6,000 games each.

<details>
<summary><b>Ideas from papers that brought nothing here</b></summary>
<br>

| Paper | Its idea | Here |
|---|---|---|
| Ruoss et al., [Amortized Planning with Large-Scale Transformers](https://arxiv.org/abs/2402.04494), 2024 | Count repeated positions once; cross-entropy for the value | +0.6 ± 5.1 and −6.4 ± 7.2 Elo |
| Jaśkowski, [Mastering 2048](https://arxiv.org/abs/1604.05085), 2016 | Similar features share weights | −1.7 ± 6.9 Elo |
| Jacob et al., [Quantization and Training of Neural Networks](https://arxiv.org/abs/1712.05877), 2017 | Train with the rounding of the engine | −1.7 ± 3.9 Elo |
| Czech et al., [Representation Matters for Mastering Chess](https://arxiv.org/abs/2304.14918), 2023 | Better input features | Six kinds of draughts knowledge added to training: none passed |
| Neumann, Gros, [AlphaZero Neural Scaling and Zipf's Law](https://arxiv.org/abs/2412.11979), 2024 | Larger networks can get worse on late positions | Seen only up to six pieces |

</details>

## What it had to be taught

Three kings against one is won, but not easily: the lone king flies, and 15 moves without a catch are a draw. The network does not know
how. In self-play the tables play such endings for it, so it never had to find out, and the website has no tables. From 500 starts that
need five moves or more, champion 5 won 8.

Players have known the way for generations. It is named after Alexander Petrov, whose
[book of 1827](https://ludii.games/details.php?keyword=Shashki) was the first in Russian on this game. Written into the engine as
four stages, each worth more than the one before, it was all the search needed:

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="assets/triangle-dark.svg">
  <img src="assets/triangle-light.svg" alt="Three white kings catch a lone king in 21 half-moves. They take the main road from a1 to h8, cut the double roads, build a triangle on c5, f4 and f6, then give two kings so that the lone king has to take them and is taken" width="820">
</picture>

**Figure 7.** A catch in 21 half-moves, against a lone king that knows the exact tables. Between the second step and the third the engine
has one more stage, the roads from a3 to f8 and from c1 to h6. The two kings given at the end are the search's own idea.

| Three kings against one, 25,000 positions a move | Won |
|---|---:|
| Champion 5 alone | 8 of 500 |
| With Petrov's stages | 788 of 800 |
| And a small bonus for kings on c5, d6, e3 and f4 | **798 of 800** |

It then took 10.9 moves on average, where a perfect player needs 9.6. Since then the engine asks [where the lone king can still
go](shashki/src/eval/endgame.rs) and not on which roads its own kings stand, which is [quicker](#a-won-ending-is-not-over-either). The same ending is also solved in [Lean](proofs): White forces the end
within 26 half-moves, or the lone king is safe for ever.

### An ending solved backwards

How does one know what a perfect player needs? Not by searching ahead, but from the end. Let $d(p)$ be the number of half-moves
that position $p$ still lasts when both sides play their best, and let $p \to q$ be a move:

```math
d(p) = \begin{cases}
0 & \text{without a move} \\[4pt]
1 + \min\limits_{p \to q} d(q) & \text{over the winning moves} \\[4pt]
1 + \max\limits_{p \to q} d(q) & \text{if all moves lose}
\end{cases}
```

Who has no move has lost. Who has a move that wins takes the quickest, and who has only moves that lose takes the longest way.
First come all positions with $d = 0$, from them those with $d = 1$, and so on, until a step finds nothing new. What is left
then is a draw:

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="assets/wave-dark.svg">
  <img src="assets/wave-light.svg" alt="Three white kings stand on b2, d4 and f6. The other squares fill with the half-moves a lone king there can hold out: 1 where it is taken at once, 21 on most of the road from b8 to h2, 23 on a3 and c1. Beside it the number of solved positions of three kings against one grows from 56,848 to 132,240 of 143,840" width="820">
</picture>

**Figure 8.** With White to move the lone king is lost on every square, sooner or later. The columns count all positions with
White to move, so every number is odd. There are two kinds of win: 66% take 7 half-moves or less, mostly a single one, and 29%
take 15 or more. Only 5% are in between. In 10,704 of the 11,600 positions that are never won the lone king stands on the main
road, which is why the first step in figure 7 is to take it.

<details>
<summary><b>What a principle is, as a theorem</b></summary>
<br>

The numbers $d$ fill a table, and nobody carries a table in his head. A principle is a smaller thing: a whole number
$V(p) \ge 0$ that can be read off the board and says how much is still to do.

**Theorem.** Give each position of some set such a number, 0 only where the game is won. If from each with $V(p) > 0$ the winner
can force, within $k$ half-moves and whatever the other side does, one with a smaller $V$, then he wins, and

$$d(p) \le k \cdot V(p)$$

*Proof*, by induction on $V(p)$. For 0 the game is won. Otherwise he forces a position $q$ with $V(q) \le V(p) - 1$ within $k$
half-moves, and from there needs at most $k \cdot (V(p) - 1)$ more. ∎

He never has to look further ahead than $k$. The length $d$ itself is such a $V$, with $k = 1$. The art is to find one that fits
into a sentence. In other fields such a $V$ is called a ranking function or a Lyapunov function.

**Petrov's steps are such a principle.** Let $V$ be the number of steps in figure 7 that are still to do, from 4 to 1, where 1
also stands for a king already given. In all 194,792 won positions of up to three kings against one, the next step or a later
one can be forced: the first within 5 half-moves, then within 15, 11 and 10. Together that is a win within 41, where the best
play needs 26 at most. But 30 half-moves of kings without a capture are a draw. So the steps alone do not promise a win in time,
and the search has to find a short way through them.

**The best ladder is not the fastest player.** The [research on endings](#a-won-ending-is-not-over-either) replaced these steps
by a rule about the squares the lone king has left. With three kings it is worse as a $V$: the old one could be forced to improve
within 8 half-moves from 99.6% of the won positions, the new one from 90.2%. Yet with it, and without the second network, the
engine wins sooner. A search does not need a proof, only a good direction. For three or four pieces with a king
against a lone king the new rules reach 93.9% of 7.9 million won positions, the old ones 73.5%, mostly because
those had nothing to say about many of them.

</details>

<details>
<summary><b>Why the picture is its own mirror image</b></summary>
<br>

A king does not know up from down. So a position of kings may be mirrored in the main road, turned round, or both, and lasts as
long as before. The three kings of figure 8 all stand on the main road. The mirror leaves them where they are, and the numbers
on its two sides have to agree.

How many positions of three kings against one are really different, then? By Burnside's lemma as many as the four symmetries,
the one that does nothing included, leave unchanged on average:

$$\dfrac{143{,}840 + 952 + 0 + 0}{4} = 36{,}198$$

Only the mirror in the main road leaves any unchanged. The lone king then stands on one of the 8 squares of the road, and the
others are three more on it, or one and a pair of mirror images: $8 \cdot (35 + 7 \cdot 12) = 952$.

</details>

<details>
<summary><b>How many positions there are</b></summary>
<br>

Give each square a factor with a term for everything that can stand there: 1 for nothing, $x$ for a white piece, $y$ for a black
one. Most squares can hold a man or a king of either side, which makes $1 + 2x + 2y$. But a white man never stands on the last
row, where he is a king, nor a black one on the first. The product of all 32 is

$$(1 + 2x + y)^4 \thinspace (1 + 2x + 2y)^{24} \thinspace (1 + x + 2y)^4$$

Multiplied out, the number before $x^w y^b$ is that of all boards with $w$ white and $b$ black pieces. With both sides on the
board:

| Pieces | Boards |
|---:|---:|
| 2 | 3,488 |
| 3 | 196,032 |
| 4 | 6,209,316 |
| 5 | 139,450,808 |
| 6 | 2,426,085,676 |
| 7 | 34,243,113,624 |

The tables up to six pieces take a byte for each board, 2.7 GB with some gaps. They count to the next capture or move of a man
and not to the end, as the draw rule does. Black to move needs none of its own, as it is the same board turned round. Seven
pieces take 37 GB more, or 10 GB [packed](shashki). All boards with up to 12 pieces a side, one side alone included, are 500,995,484,682,338,672,639.
English draughts has the same board and men, and [Schaeffer et al.](https://doi.org/10.1126/science.1144079) give exactly this
number for it. A table of them all would fill 500 million disks of a terabyte. The network has 4.8 MB.

</details>

[counts.py](lab/counts.py) counts all this again, from the rules and without the engine, in about a minute.

### A won ending is not over either

Champion 6 won such endings, but too late, and now and then not at all. So a loop like
[karpathy/autoresearch](https://github.com/karpathy/autoresearch) went to work on them: AI agents change the engine, a perfect
opponent [examines every change](lab/endings/program.md), and one number decides what stays: the half-moves above the shortest win,
and 60 for a win given away. The exact tables are the examiner. The engine does not get them.

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="assets/race-dark.svg">
  <img src="assets/race-light.svg" alt="The same ending twice: two white kings and two men against a lone king that defends perfectly. The engine as it was needs 31 half-moves, the engine as it is now 15, the shortest way there is" width="820">
</picture>

**Figure 9.** 100,000 positions a move. This one was picked because so much went wrong in it. On average the difference is smaller:

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="assets/wins-dark.svg">
  <img src="assets/wins-light.svg" alt="Half-moves above the shortest win, before and after: 7.4 and 2.5 with 25,000 positions a move, 3.7 and 0.9 with 100,000, 2.5 and 0.2 with 3.2 million" width="820">
</picture>

**Figure 10.** Hard endings of four and five pieces with a king, none of them used to choose anything. The number of positions the website
takes here is 3.2 million; it does not play with this engine yet. There 92% were won by the shortest way, 60% before.

| Positions a move | Endings | Wins given away before | Now |
|---:|---:|---:|---:|
| 25,000 | 3,120 | 61 | **22** |
| 100,000 | 780 | 3 | **0** |
| 3.2 million | 312 | 1 | **0** |

None of 312 is not never: up to 1 in 100 would fit that as well. Most of the 22 are one ending, a king and two men against a king and a
man. What helped, by what the engine loses without it, at 25,000 positions a move:

| | Half-moves |
|---|---:|
| **It remembers.** What the search found out about a position is kept from move to move | 0.61&nbsp;±&nbsp;0.15 |
| **It learns in the game.** If a win does not come nearer, the network was wrong about it, and so it is about every position with the hunted king and the men on the same squares | 0.49&nbsp;±&nbsp;0.17 |
| **A mirror image is the same position**, as long as there are only kings | 0.35&nbsp;±&nbsp;0.08 |
| **Three kings trust the network**, no longer Petrov's steps | 0.30&nbsp;±&nbsp;0.03 |

All of them serve one change: the second network now also guides the side that wins. That had been tried before and failed.
The network was not the reason. At every move the winner went to the position that looked nearest to the end, and so to the network's
largest error, where it said "31 to go" again and again.

**And the principles?** With five pieces or fewer the network is better than any rule here, so they speak from six pieces on, or in an engine
without the second network. There, against a lone king, they cut the waste from 6.3 to 2.4 half-moves. In words:

1. **With four pieces, catch at once.** Do not wait for the main road. Where nothing hangs and it is your move, all but 115 of 3.9
   million such positions are won. With three pieces and the lone king on that road, 6 of 7 are not.
2. **With three kings, count where the lone king can still go**, not which roads you hold. Shut the two double roads to it, put kings on
   c5, d6, e3 and f4, then take its last two ways out.
3. **The leading man runs first**, and while he runs the kings take the double roads.
4. **The exception:** a single king and men on h4, g5 and h6 do not win against a lone king. The first version of rule 1 did not know that.
   It passed the exam, which ends at five pieces, and threw away 90 of 406 won positions of six. Another agent, told to refute
   the result, found it. Now it is 1 of 406, as before.

Not everything got better. With six pieces the new engine wins as often as the old one, and as fast. In lost endings it holds out as well
as before. A search takes about 7% more work in such endings. Whether it wins more whole games is not known: none were played.
More than half of the experiments failed, and [the log](lab/endings/results.tsv) has all of them.

## Can we trust it?

A move generator can be wrong in ways that no test meets: a king that takes a piece twice, a long series of captures listed
two times. So its Rust text is not only tested. [Verus](proofs) proves for *every* position that it gives exactly the legal moves, and
[Lean 4](proofs) proves that what Verus was told are the rules:

```mermaid
flowchart LR
    W["Rules in words<br>(Russian Wikipedia)"] -- "written down<br>sentence by sentence" --> L["Rules in Lean"]
    L <-- "proved to be<br>the same" --> V["Rules in Verus"]
    V -- "proved for<br>every position" --> R["Rust text of<br>the engine"]
    L -. "2,000,000 positions<br>compared" .-> R
```

Only the first arrow is a person's word, and the tools themselves are [taken on trust](proofs/README.md#what-is-taken-on-trust). A proof that accepts everything would be worthless, so `check.py --bugs` plants 32 bugs, one at a
time. Verus rejects them all:

<details>
<summary><b>Eight of the 32 bugs</b></summary>
<br>

| In | What was broken | What it would do |
|---|---|---|
| `movegen.rs` | `& !captured` left out | a man takes a piece twice |
| `movegen.rs` | `& !FILE_H` left out | quiet moves wrap around the board, see figure 1 |
| `movegen.rs` | `>= 4` made `>= 5` | a capture of four pieces is listed twice |
| `movegen.rs` | the capturing piece left on the board | it blocks its own way |
| `tables.rs` | one digit of a multiplier | a wrong look-up of a king's moves |
| `moves.rs` | a shift by 36 for one by 37 | two squares share a bit in a packed move |
| `board.rs` | `& keep` left out | a captured king leaves its mark |
| `game.rs` | `>= 3` made `>= 2` | a position seen twice is a draw |

</details>

Search, evaluation and endgame tables are tested, not proved, and no proof can say how strong a program is.
[What is not proved](proofs/README.md#what-is-not-proved).

## It composes, too

The combination at the top was found by [puzzles](puzzles), which starts from a beautiful end and plays backwards. Each of the
[53 puzzles](https://shashki-champion-4.vercel.app/puzzles) has one solution, and for every other white move the program proves that Black can
hold for ever.

## Open questions

Nobody has answered these yet. Each is a good way in:

- **Pattern tables with a second layer**, as in [Rapfi](https://arxiv.org/abs/2503.13178) for Gomoku. In training they cut
  the loss by 15%, which proves nothing (see above). The engine cannot play them yet. `patches+16` in
  [designs.py](lab/designs.py).
- **Games that start where the search was wrong.** [Tsai et al., 2026](https://arxiv.org/abs/2602.20809) report 77
  Elo over AlphaZero on average, in Go, Othello and Hex. It needs a change of [self-play](lab/selfplay).
- **How strong is it really?** Every Elo above is against other versions of itself. The first matches against others were
  [played by mglaezer](https://github.com/grok-rs/draughts/issues/23), 200 games each: champion 6 won by 94 ± 20 Elo against Kallisto 4
  and by 111 ± 23 against KestoG 1.4. It used less time than they did, and nobody had endgame tables. But those engines are from 2008
  and 2007. A match against a strong one of today, such as Edeon, Tornado or Aurora Borealis, would be the next step.
- **Is a game with a man less always lost?** Champion 4 lost 2,399 of 2,400 such games against itself, but for none of the
  24 possible starts has the [proof search](play/baseline.md) found an answer.
- **Is Russian draughts a draw?** English draughts [is](https://doi.org/10.1126/science.1144079) (Schaeffer et al., 2007). Flying kings make this one harder.

Found something, or have a stronger network? Open an issue. **If you like the idea of a small engine that proves its
rules and publishes its failures, a star helps others to find it.**

## Still playing

<a href="https://github.com/grok-rs/draughts/tree/stats"><picture>
  <source media="(prefers-color-scheme: dark)" srcset="https://raw.githubusercontent.com/grok-rs/draughts/stats/growth-dark.svg">
  <img src="https://raw.githubusercontent.com/grok-rs/draughts/stats/growth-light.svg" alt="How the number of positions collected from self-play grows" width="820">
</picture></a>

**Figure 11.** The engine plays itself around the clock on free Kaggle machines, and for a smaller part on Google Colab, for the
next champion. Whether billions of positions help a larger network is not known yet. The chart renews itself after every
finished job.

## What is where

What changed lately is in the [changelog](CHANGELOG.md).

| Folder | |
|---|---|
| [shashki](shashki) | The engine, in Rust without dependencies: bitboards, parallel search, neural network or hand-written evaluation, optional exact endgame tables up to seven pieces |
| [lab](lab) | Self-improvement: self-play, training, matches that decide which network is champion, automatic experiments |
| [proofs](proofs) | The rules, and proofs in Lean 4 and Verus that the move generator follows them. [What is not proved](proofs/README.md#what-is-not-proved) |
| [puzzles](puzzles) | Composes combinations with one proved solution |
| [collect](collect) | Keeps the machines playing for the next champion, and counts the positions |
| [play](play) | The board in the browser, on your own computer or as a website |

## Papers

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

More in [program.md](lab/program.md) and [notes.md](lab/notes.md). The method of the lab comes from
[karpathy/autoresearch](https://github.com/karpathy/autoresearch), the design of champion 5 is close to
[DarkHorse](https://github.com/CheckersGuy/DarkHorse) for English draughts.

The figures are drawn by [charts.py](lab/charts.py) and [films.py](lab/films.py), which hold their numbers and where they come
from. [counts.py](lab/counts.py) counts what is said about the board and the number of positions.

## Licence

[MIT](LICENSE), the networks too.
