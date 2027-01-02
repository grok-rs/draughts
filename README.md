<div align="center">

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="assets/banner-dark.svg">
  <img src="assets/banner-light.svg" alt="shashki: Russian draughts that teaches itself" width="560">
</picture>

**A Rust engine for Russian draughts (Russian checkers, шашки) that learned the game by playing itself on free Kaggle machines,<br>with machine-checked proofs that its move generator follows the rules.**

[![Play in the browser](https://img.shields.io/badge/play-in_the_browser-606c38)](https://shashki-champion-4.vercel.app)
[![Networks on Hugging Face](https://img.shields.io/badge/Hugging_Face-6_champions-ffc668)](https://huggingface.co/dromix/shashki)
[![Notebooks on Kaggle](https://img.shields.io/badge/Kaggle-3_notebooks-20beff)](#try-it)
[![Positions collected](https://img.shields.io/badge/dynamic/json?url=https%3A%2F%2Fraw.githubusercontent.com%2Fgrok-rs%2Fdraughts%2Fstats%2Fgrowth.json&query=%24.label&label=positions&color=257de0)](https://github.com/grok-rs/draughts/tree/stats)
[![Rust, no dependencies](https://img.shields.io/badge/Rust-no_dependencies-b7410e)](shashki)
[![CI](https://img.shields.io/github/actions/workflow/status/grok-rs/draughts/ci.yml?branch=main&label=CI)](https://github.com/grok-rs/draughts/actions/workflows/ci.yml)
[![Licence MIT](https://img.shields.io/badge/licence-MIT-lightgrey)](LICENSE)

<img src="assets/combination.gif" alt="White gives away three men, then one man takes five pieces in a single move and locks the last one" width="380">

*Composed by a program in this repository, which also proves that no other white move wins.*

**[Status](#where-it-stands) · [Play and analyse](https://shashki-champion-4.vercel.app) · [Puzzles](https://shashki-champion-4.vercel.app/puzzles) · [Play online](https://shashki-champion-4.vercel.app/online) · [Networks](https://huggingface.co/dromix/shashki) · [Positions](https://www.kaggle.com/datasets/dromix/russian-draughts-self-play-positions) · [Notebooks](#try-it) · [How to help](#how-to-help)**

</div>

## The report in short

Can a program learn a board game from nothing but its rules and its own games, on machines that cost nothing? And can we be sure
that it plays by the rules? This repository is an attempt at both, and this page is its report: what worked, what failed, and what
nobody knows yet.

| Question | Short answer |
|---|---|
| [**Can it teach itself?**](#how-it-learns) | Yes. Six networks became champion one after the other, from 16 to 24 December 2026. The last one learned from 302 million positions, none from games of people, and takes 71 of 100 points from the same engine with the hand-written evaluation it all began with (**+152 ± 14 Elo**) |
| [**Does it play by the rules?**](#can-we-trust-it) | That is **proved, not only tested**, for every position there can be. Of 34 bugs planted on purpose, none got through |
| [**Is it fast?**](#the-engine-in-numbers) | 20 half-moves ahead in 0.9 seconds, on one thread of a laptop, in a program of 1.2 MB without dependencies |
| [**Does predicting better mean playing better?**](#what-failed) | Not by itself. Eight settings cut the error on unseen positions by 5 to 7%, and **all eight scored below zero** in games |
| [**Can it play endings?**](#endings-what-it-had-to-be-taught) | Not from its own games alone: champion 5 caught a lone king with three in 8 of 500 hard starts. Today the engine wins **all of 312** hard won endings of four and five pieces with 3.2 million positions a move, 92% of them by the shortest way. With 25,000 it still lets 22 of 3,120 go |
| [**Is it the best?**](#against-other-engines) | No. EdeonAI, a strong engine of today, is about 10 Elo ahead. Two engines of 2007 and 2008 are about 100 behind |
| [**What comes next?**](#where-it-stands) | Endgame tables for 13 pieces and more, and a match of a longer trained network against champion 6.1. Self-play is paused since 1 January 2027 |

**Elo** turns points into a distance: 0 is an even match, +8 is 51 points of 100, +152 is 71. **±** is a 95% margin, here and everywhere
on this page. A **half-move** is a move of one side. **Positions a move** says how long the engine may think: on a laptop the
website's engine needs 0.02 to 0.07 seconds for 25,000 and 0.2 to 1 second for 500,000.

<details>
<summary><b>New to Russian draughts? The rules in six lines</b></summary>
<br>

In the USA the game is called Russian checkers. It is not the American one: there men do not take backward, and a king goes one square at a time.

- Twelve men a side, on the dark squares of a chessboard. White begins. Who cannot move has lost.
- Men step forward, but they take backward too.
- Taking is compulsory, though not the longest capture, and a series has to be played to its end.
- A man that reaches the last row becomes a king. If it gets there while taking, it goes on taking as a king.
- A king flies: along a diagonal as far as it likes. That makes endings long, and one king surprisingly hard to catch.
- It is a draw when a position comes for the third time, or when both sides make 15 moves with kings and nothing is taken.
  Some endings have limits of their own.

</details>

## Where it stands

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="assets/status-dark.svg">
  <img src="assets/status-light.svg" alt="Calendar from 16 December 2026 to 20 January 2027, state of 2 January. Done: champions 1 to 6.1 between 16 and 30 December, 9.6 billion positions from self-play, paused since 1 January, and endgame tables with men only for 10 to 12 pieces, 225 billion positions. Running: tables for 13 pieces, until about 5 January, and the second of two matches of the next network against champion 6.1. Planned, dates are estimates: tables for 14 pieces from about 6 to 10 January and for 15 pieces from about 11 to 20 January, then 16 to 18" width="820">
</picture>

**As of 2 January 2027:**

- **Running now, until about 5 January:** free Kaggle machines build endgame tables for 13 pieces, men only. Those for 10 to 12
  pieces are built. Where a table is certain, it says win, draw or loss, worked out backwards from the end, not guessed. Self-play is
  paused, as it needs the same machines.
- **Also running:** a network with three times the training of champion 6.1 plays against it. It won the first match, by 1.6 ± 0.9 Elo. It has to pass a second
  one with more time to think, or 6.1 stays.
- **New on 2 January:** solved endgames can make a network a little stronger, by 1.4 ± 1.1 Elo in quick games, if they correct the positions of our own
  games. Whether the larger tables add to that, nobody knows yet.

[What we tried, what we plan, and what we collected](#what-comes-next) · [How to help](#how-to-help)

## Try it

| | What you get | Needs |
|---|---|---|
| [**Play and analyse**](https://shashki-champion-4.vercel.app) | Champion 6.1 in the browser: openings, handicaps, a position editor, an estimate for every move, games as PDN and GIF. In English, Ukrainian and Russian | nothing |
| [**Puzzles**](https://shashki-champion-4.vercel.app/puzzles) | 3,616 combinations in 73 types to solve, each with one solution, with filters and a search | nothing |
| [**Play online**](https://shashki-champion-4.vercel.app/online) | Games with a friend or a stranger, watching, and nine bots | nothing, not even an account |
| [**Quickstart on Kaggle**](https://www.kaggle.com/code/dromix/russian-draughts-engine-quickstart) | Ask the engine about positions, solve puzzles, and measure the six champions yourself | a Kaggle account to run it |
| [**Train from zero on Kaggle**](https://www.kaggle.com/code/dromix/train-a-draughts-network-from-zero) | Your own network, from self-play to its first match, in about half an hour without a GPU | a Kaggle account to run it |
| [**Research log on Kaggle**](https://www.kaggle.com/code/dromix/russian-draughts-self-play-research-log) | What worked, what did not, and how we know | nothing |

On your own computer, with Rust 1.100 and Python 3.10 or newer:

```sh
git clone https://github.com/grok-rs/draughts && cd draughts
hub=https://huggingface.co/dromix/shashki/resolve/main
curl -L --create-dirs \
  -o shashki/nets/champion.bin $hub/champion6.1.bin \
  -o shashki/nets/champion-endings.bin $hub/champion6-endings.bin
(cd shashki && cargo build --release)
python3 play/play.py
```

- **In your own program:** the engine is a Rust library and also speaks a protocol like UCI. One option, `Champion`, loads both networks
  with their settings. [shashki](shashki#protocol) has the commands and an example.
- **Endgame tables** are optional: the exact result of every position with up to six pieces, 2.7 GB, or 0.75 GB packed. In `shashki`:
  `target/release/shashki tables build --pieces 6 --out db`.

## The engine in numbers

Champion 6 with both networks, on one thread of a laptop (Intel Core Ultra 7 155H), December 2026:

| What | How much |
|---|---|
| **Looks ahead**, from the start of a game | 10 half-moves in 0.01 s, 15 in 0.1 s, 20 in 0.9 s |
| **Is ready** to answer | 9 ms after it is started |
| **Needs** | 54 MB of memory, 16 MB of it for the hash table |
| **Weighs** | 1.2 MB for the program, after `strip`, and 4.8 MB for each of its two networks |
| **Is written in** | about 7,000 lines of Rust, without tests and comments |
| **Knows the moves** | counts all 110,917,189 ways to play the first 11 half-moves in 0.5 s, with the generator that is proved |
| **Solves puzzles** | finds the first move of 52 of [our first 53](puzzles) in 25,000 positions, the quickest level of the website, and of all 53 in 500,000 |

How these numbers were taken, and how to repeat them: [shashki](shashki#measured).

## How it works

Three things make an engine: it knows the moves, it looks ahead, and it judges what it finds there.

### How it sees the board

A draughts board has 32 dark squares, and a computer word has 32 bits. The engine numbers the squares in an odd-looking order,
chosen so that a step on the board is *the same rotation of the word* on every square. So it never asks a man where it can go. It
moves all of them at once and looks at who is still there:

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="assets/bits-dark.svg">
  <img src="assets/bits-light.svg" alt="A white position of nine men. All of them step up and to the left at once while the bits of the word turn by seven places. Four that would land on another piece disappear, then one that left the board. Four quiet moves remain" width="820">
</picture>

**Figure 1.** A line of [movegen.rs](shashki/src/movegen.rs) at work: `men.rotate_left(7) & empty & !FILE_H`. The last part keeps
only the men who do not stand on the h-file. A step to the left never ends there, on the right edge of the board. So a man found there
has stepped off on the left, and the rotation has brought him in again on the right. Jumps are the same trick twice: an enemy next to
you, and nothing behind it.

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

### How it looks ahead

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

### How it judges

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

The weights depend on the number of pieces, and those that read the sums also on which central squares the opponent holds. The score $s$
is a chance and not a count of men. The points a side can expect are

```math
p = \frac{1}{1 + e^{-s/100}}
```

so 0 is an even game and +100 means 73%. Here is a game in which the network disagrees for a long time with the *hand-written rules*, the
evaluation it all began with. Those count men and kings and how far the men have come:

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="assets/opinions-dark.svg">
  <img src="assets/opinions-light.svg" alt="A whole game replayed on the board, with two curves beside it. Champion 6 expects 73 percent for White from half-move 9 on and rises to 100. The hand-written rules stay near 50 percent for 20 half-moves and are sure only when the first man is won" width="820">
</picture>

**Figure 3.** Champion 6 gives White 73% or more from half-move 9 on, the hand-written rules only from half-move 42, though nobody wins a
man for good before half-move 49. Not a typical game: of 16 it is the one in which champion 6 was ahead by most, and in 9 of them the
hand-written rules were the first to say 73% for good. Champion 6 won 15 and drew one. To read their score as a chance is rough: a man more
is taken for 73%.

<details>
<summary><b>What a larger network costs</b></summary>
<br>

A larger network takes longer over each position, so it has to judge better to be worth it. Positions a second, and the strength at equal
time ("512 wide" means 512 sums for each side):

| Evaluation | Kaggle, 2.2 GHz | Laptop | Elo |
|---|---:|---:|---:|
| Hand-written rules | 7.1 million | 17.5 million | 0 |
| Champion 4, 256 wide | 4.6 million | 11.8 million | +132 |
| Champion 5, with 4 small layers | 2.3 million | 7.3 million | +153 |
| Champion 6, 512 wide with 4 small layers | 1.7 million | 5.0 million | +152 |

Champion 6 looks at a quarter to a third of the positions that the hand-written rules get through, and is far stronger.  The speeds are from `shashki bench`, which searches a set of positions; from the start of a game,
with the settings of the website, it is about 3 million a second on the laptop.

</details>

## Can we trust it?

A move generator can be wrong in ways that no test meets: a king that takes a piece twice, a long series of captures listed
two times. So its Rust text is not only tested. [Verus](proofs) proves for *every* position that it gives exactly the legal moves, and
[Lean 4](proofs) proves that what Verus was told are the rules of the game:

```mermaid
flowchart LR
    W["Rules in words<br>(Russian Wikipedia)"] -- "written down<br>sentence by sentence" --> L["Rules in Lean"]
    L <-- "proved to be<br>the same" --> V["Rules in Verus"]
    V -- "proved for<br>every position" --> R["Rust text of<br>the engine"]
    L -. "2,000,000 positions<br>compared" .-> R
```

Only the first arrow is a person's word, and the tools themselves are [taken on trust](proofs/README.md#what-is-taken-on-trust).
A proof that accepts everything would be worthless, so `check.py --bugs` plants 34 bugs, one at a time. Verus rejects them all.

<details>
<summary><b>Eight of the 34 bugs</b></summary>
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

## How it learns

```mermaid
flowchart LR
    A["Self-play<br>5,000 positions a move<br>(CPU)"] --> B["Positions<br>from games and from<br>inside the searches"]
    B --> C["Training<br>several seeds at once<br>(GPU)"]
    C --> D{"Match against<br>the champion"}
    D -- "wins" --> E["New champion"]
    E --> A
    D -- "loses: the old one plays on" --> A
```

A new network must beat the champion over the board, in pairs of games from the same opening with colours changed. Any number of Kaggle
sessions work at once, and any of them can be killed at any moment: they share one storage repository where files are written once, and every
session works out from their names what to do next.

| No. | Network | Learned from | What was new |
|---|---|---:|---|
| 1 | 128 wide | 14 million positions | a network instead of hand-written rules |
| 2 | 256 wide | 46 million | wider, trained on a GPU, best of eight |
| 3 | 256 wide | 150 million | more games |
| 4 | 256 wide | 152 million | half of the training error from positions *inside the search* |
| 5 | 256 wide + 4 small layers | 302 million | deeper, weights chosen by who holds the centre |
| 6 | 512 wide + 4 small layers | the same, then endings | wider, and a second network for [endings](#endings-what-it-had-to-be-taught) |

One thing is not learned from its own play: endings of up to six pieces are looked up in exact tables during self-play. The tables are
computed from the rules of the game alone.

<details>
<summary><b>What it aims at, and when a match is over: two formulas</b></summary>
<br>

**The target.** For each position the network should say how many points $y$ it is worth. The result $r$ of the game knows the
truth but is one throw of the dice, and the score $s$ of a search is steady but biased. So the target is a mix:

$$y = 0.4\thinspace r + 0.6\thinspace\frac{1}{1 + e^{-s/u}}$$

The unit $u$ is fitted anew to the games of each round of self-play. A position from inside a search belongs to no game, so its score is all there is.

**The match.** A fixed number of games wastes many of them. The lab uses Wald's [sequential test](lab/stats.py): again and
again it asks whether "8 Elo better" or "no better" explains the games so far, and it stops when one of them is clearly ahead. After $n$ pairs,
each counted from 0 to 1, with the mean $m$ and the variance $v$ of their points:

$$\Lambda = \frac{n (p_1 - p_0) (2m - p_0 - p_1)}{2v}$$

Here $p_0 = 0.5$ stands for "no better" and $p_1 = 0.5115$ for "8 Elo better". The match ends when $\Lambda$ reaches $\ln 19$ on
either side of zero, so each of the two mistakes happens at most about one time in twenty. After 4,000 pairs without an answer the old champion
stays. Details: [lab](lab).

</details>

## How strong did it get?

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="assets/ladder-dark.svg">
  <img src="assets/ladder-light.svg" alt="Elo over the hand-written evaluation: champion 1 +117, champion 2 +128, champion 3 +119, champion 4 +132, champion 5 +153, champion 6 +152" width="820">
</picture>

**Figure 4.** Both sides think 20 ms a move and use the same endgame tables, here and in the re-matches below, so these numbers say
little about endings. The first network brought most of it. The margins of 1,000 games
overlap from each champion to the next, so it takes longer matches to tell them apart. You can play this ladder again in the
[quickstart notebook](https://www.kaggle.com/code/dromix/russian-draughts-engine-quickstart).

The next clear step was the deeper network of champion 5: **+21.4 ± 2.8** in 6,000 games against champion 4. Champion 6 is no stronger
in such fast games, **−1.0 ± 2.5** against champion 5 in 3,000. It is the one champion that did not win its title in this kind of match. It was chosen
for its [endings](#a-lost-ending-is-not-over), and for games as the website plays them, without tables and with 500,000 positions a move.
There it beat the engine that the website had on 22 December, champion 5 with some training on endings, by **+5.2 ± 1.3** in 6,000 games, for 14% more time.
That counts everything new, both networks and some changes of the search.

**Champion 6.1** plays on the website since the end of December. It is the same design and the same second network for endings, but the main network
learned from 3.6 billion positions instead of 302 million, and more than five times as long. Under the conditions of the website it won twice against champion 6, by a little: by
**+3.2 ± 1.4**, where openings repeated and the true margin is about twice that, and by **+1.4 ± 1.2** in 6,000 games from 3,000 different openings. There 88 of 100 games were draws. Too small a step for a new number, so
champion 7 is still to come. The other numbers of this page are those of champion 6.

<details>
<summary><b>Re-matches: longer, and nobody is picked by them</b></summary>
<br>

A title match can flatter its winner, because the winner was picked for winning. So the lab also plays re-matches that decide nothing:

| Re-match | Games | Elo |
|---|---:|---:|
| Champion 2 against the hand-written rules | 4,200 | **+118.8 ± 6.4** |
| Champion 3 against champion 1 | 4,200 | **+16.1 ± 3.4** |
| Champion 4 against champion 2 | 3,000 | **+11.1 ± 3.1** |
| Champion 5 against champion 3 | 2,400 | **+23.9 ± 3.9** |
| Champion 6 against champion 4 | 3,000 | **+9.7 ± 2.9** |
| Champion 6 against champion 5 | 3,000 | **−1.0 ± 2.5** |
| Champion 6.1 against champion 6, 500,000 positions a move, no tables | 6,000 | **+1.4 ± 1.2** |

They do not add up. Champion 5 is 21.4 above champion 4 and level with champion 6, which is only 9.7 above champion 4. That is more than
luck explains, and we do not know the reason. A margin covers luck and nothing else.

</details>

### Against other engines

All of the above is Elo between versions of one program. The first matches against others were
[played by mglaezer](https://github.com/grok-rs/draughts/issues/23), 200 games each, without
endgame tables, with champion 6 as it was before the work on won endings:

| Champion 6 against | Of | Elo |
|---|---|---:|
| Kallisto 4 | 2008 | **+94 ± 20** |
| KestoG 1.4 | 2007 | **+111 ± 23** |

It used less time than they did. But both are old.

**EdeonAI, a strong engine of today, is better.** It is sold, and mglaezer [played champion 6.1 against a copy of their own](https://github.com/grok-rs/draughts/issues/167).
With about 0.3 s a move, one core and tables up to seven pieces for both, EdeonAI was about 10 Elo ahead (95% range 4 to 16, 650 games). These
games began from uneven positions, so that there was something to win: 80 other games, from level openings, were all draws. We have not
repeated the match.

Other strong engines, such as Tornado, are out of reach for now: they are sold, or we know no way to drive them from another program. A next
opponent could be Skifi 0.39, first in the championship of 2019.

## What failed

Most things did. The [research log](https://www.kaggle.com/code/dromix/russian-draughts-self-play-research-log) has the experiments of the
training up to 20 December and the main results since. Three lessons cost a lot of machine time.

**A lower loss is not a stronger network.** The loss is the error of the predictions, measured on positions held back from training. An
automatic tuner found eight settings that cut it by 5 to 7%. In games they lost 15.4 ± 2.1 Elo together:

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="assets/experiments-dark.svg">
  <img src="assets/experiments-light.svg" alt="28 experiments, by how far they lowered the loss on positions held back and by Elo. Eight settings picked for a loss 5 to 7 percent lower all score below zero, down to minus 30. Three that learned from positions inside the search are above zero. 17 others are around zero" width="820">
</picture>

**Figure 5.** Two benchmarks share this axis. That of the eight held only positions from games, and a network is never asked about those. It
is asked about what the search finds behind them, mostly after bad moves: in 48% of these one side is two men or more ahead, in games in
15%. The blue three were measured on a later benchmark with both kinds, and there the lower loss did go with more Elo. Three cases are
few, so games still decide.

**Newer games of the same kind did not help.** Champion 3 stayed champion while 543 million more positions were played. 46 networks, trained on
the newest 150 million positions, as many as champion 3 had learned from, all failed to beat it. Most of them were trained on processors and less
thoroughly, but the 12 from a GPU failed too. What did it was another kind of position: learning from those *inside the search* was the one change of the
recipe that won, by 5.8 ± 3.9 and 6.5 ± 3.5 Elo, and it made champion 4.

**A quick test can throw out the best idea.** The design of champion 5 was first tried like any other experiment, with five minutes of
training. It lost 18.8 ± 5.8 Elo. Given 300 million positions and 110,000 steps, all four networks of this design beat plain ones trained on the same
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
| Neumann, Gros, [AlphaZero Neural Scaling and Zipf's Law](https://arxiv.org/abs/2412.11979), 2024 | Larger networks can play worse: they learn the many late positions at the cost of the early ones | Not seen. 512 wide predicts better from seven pieces on, and worse only up to six |

</details>

<a id="what-it-had-to-be-taught"></a>

## Endings: what it had to be taught

In self-play the tables play the endings, so the network never had to find out how they go. But whoever plays on the website, or
without the tables, needs an engine that knows them itself. What plays there today:

- **With five pieces or fewer** a second network, which has learned from 73.9 million solved boards how long an ending lasts. It says a length and
  not a chance, and both sides ask it.
- **With six pieces** the side that is winning goes by a few [principles](#a-won-ending-is-not-over-either) and the first network. The other
  side asks the second one what comes after a capture.

On the website the exact tables never play. They were the teacher, and they are the examiner. The exam is a game against a perfect opponent, and its measure is the
number of half-moves above the shortest win, or below the longest defence. A win given away counts as 60.

### An ending solved backwards

How does one know what perfect play is? Not by searching ahead, but from the end. Let $d(p)$ be the number of half-moves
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

**Figure 6.** With White to move the lone king is lost on every square, sooner or later. The columns count all positions with
White to move, so every number is odd. There are two kinds of win: 66% take 7 half-moves or less, mostly a single one, and 29%
take 15 or more, at most 25. In 10,704 of the 11,600 positions that are never won the lone king stands on the main road from a1 to h8. With Black to move the longest win
takes one half-move more, 26, and [Lean](proofs) proves that none takes longer.

<details>
<summary><b>Why the picture is its own mirror image</b></summary>
<br>

A king does not know up from down. So a position of kings may be mirrored in the main road, turned round, or both, and lasts as
long as before. The three kings of figure 6 all stand on the main road. The mirror leaves them where they are, and the numbers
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

The tables up to six pieces take a byte for each board, 2.7 GB with some gaps. They count to the next capture or move of a
man, as the draw rule does, and not to the end. Black to move needs none of its own, as it is the
same board turned round. All boards with up to 12 pieces a side, one side alone included, are 500,995,484,682,338,672,639.
English draughts has the same board and men, and [Schaeffer et al.](https://doi.org/10.1126/science.1144079) give exactly this
number for it. A table of them all would fill 500 million disks of a terabyte. The network has 4.8 MB.

</details>

### Three kings against one

The most famous of these endings is won, but not easily: 15 moves without a catch are a draw. Players have known the
way for generations. It is called Petrov's triangle, after Alexander Petrov, whose [book of 1827](https://ludii.games/details.php?keyword=Shashki) was the first in
Russian on this game. Written into the engine, it was all the search needed:

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="assets/triangle-dark.svg">
  <img src="assets/triangle-light.svg" alt="Three white kings catch a lone king in 21 half-moves. They take the main road from a1 to h8, cut the double roads, build a triangle on c5, f4 and f6, then give two kings so that the lone king has to take them and is taken" width="820">
</picture>

**Figure 7.** Champion 6 on 27 December, still by Petrov's steps: a catch in 21 half-moves against a lone king that knows the exact tables. The two kings given
at the end are the search's own idea.

| Starts that need five moves or more, 25,000 positions a move, 22 December | Won |
|---|---:|
| Champion 5 alone | 8 of 500 |
| With Petrov's steps | 788 of 800 |
| And a small bonus for kings on c5, d6, e3 and f4 | **798 of 800** |

It pays in whole games as well. Champion 5 with such principles, and with a score that fades as the draw comes nearer, beat itself without them by
10.9 ± 2.4 Elo in 4,000 games without tables, at 25,000 positions a move.

Today the second network plays this ending without the steps. It won all of 800 new starts, on average 0.6 half-moves later than the
shortest way. The engine before it won 796 of them, 3.1 later.

<details>
<summary><b>What a principle is, as a theorem</b></summary>
<br>

The numbers $d$ fill a table, and nobody carries a table in his head. A principle is a smaller thing: a whole number
$V(p) \ge 0$ that can be read off the board and says how much is still to do.

**Theorem.** Give each position of some set such a number, 0 only where the game is over and won. If from each with $V(p) > 0$ the winner
can force, within $k$ half-moves and whatever the other side does, a position of the set with a smaller $V$, then he wins, and

$$d(p) \le k \cdot V(p)$$

*Proof*, by induction on $V(p)$. For 0 the game is won. Otherwise he forces a position $q$ with $V(q) \le V(p) - 1$ within $k$
half-moves, and from there needs at most $k \cdot (V(p) - 1)$ more. ∎

He never has to look further ahead than $k$. The length $d$ itself is such a $V$, with $k = 1$. The art is to find one that fits
into a sentence. In other fields such a $V$ is called a ranking function or a Lyapunov function.

**Petrov's steps are such a principle.** Let $V$ be the number of steps in figure 7 that are still to do, from 4 to 1, where 1
also stands for a king already given. In all 194,792 won positions of up to three kings against one, the next step or a later
one can be forced: the first within 5 half-moves, then within 15, 11 and 10. With a $k$ of its own for each step the same proof gives
their sum, a win within 41, where the best play needs 26 at most. But 30 half-moves of kings without a capture are a draw. So the steps alone do
not promise a win in time, and the search has to find a short way through them.

</details>

### A lost ending is not over

A lost ending can still be saved if the other side has a long and hard way to go. So champion 6 learned from solved endings how long each one
lasts, and it holds out:

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="assets/endings-dark.svg">
  <img src="assets/endings-light.svg" alt="Half-moves of resistance given away in a lost ending against a perfect opponent, with 100,000 positions a move: 6.2 before, 1.1 with champion 6" width="820">
</picture>

**Figure 8.** 120 lost endings of three to five pieces, 23 and 24 December 2026. "Before" is champion 5 with some training on endings, as the
website had it.

### A won ending is not over either

Champion 6 won most endings, but too late, and now and then not at all. So on 28 December AI agents went to work on them in a loop: they change the engine, a perfect opponent [examines every change](lab/endings/program.md), and one number decides what stays.

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="assets/race-dark.svg">
  <img src="assets/race-light.svg" alt="The same ending twice: two white kings and two men against a lone king that defends perfectly. The engine as it was needs 31 half-moves, the engine as it is now 15, the shortest way there is" width="820">
</picture>

**Figure 9.** 100,000 positions a move. This one was picked because so much went wrong in it. On average the difference is smaller:

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="assets/wins-dark.svg">
  <img src="assets/wins-light.svg" alt="Half-moves above the shortest win, before and after: 7.4 and 2.5 with 25,000 positions a move, 3.7 and 0.9 with 100,000, 2.5 and 0.2 with 3.2 million" width="820">
</picture>

**Figure 10.** Hard endings of four and five pieces with a king, at least 15 half-moves from the end. None of them was used to choose anything.

| Positions a move | Endings | Wins given away | Won by the shortest way |
|---:|---:|---:|---:|
| 25,000 | 3,120 | 61 → **22** | 20 → **51%** |
| 100,000 | 780 | 3 → **0** | 37 → **73%** |
| 3.2 million | 312 | 1 → **0** | 60 → **92%** |

What did most of it: the second network now also guides the side that wins, the engine remembers from move to move what it found out, and when a win
does not come nearer it concludes that the network was wrong. [How that was found](lab/endings), and what each part is worth.

The website plays with this engine since the same day. From its level of 100,000 positions on it takes 3.2 million in such endings, and with its own
code it won all of 143, 135 by the shortest way. It starts afresh for every move, so at the quick level it gains less.

<details>
<summary><b>The principles in words, for players</b></summary>
<br>

They speak from six pieces on, and in an engine without the second network. Without that network a win
against a lone king comes 2.4 half-moves later than the shortest one, and 6.2 before. With six pieces, beside the network, they are worth about 0.3.

1. **With four pieces, catch at once.** Do not wait for the main road. Where nothing hangs and it is your move, all but 115 of 3.9
   million such positions are won. With three pieces and the lone king on that road, 6 of 7 are not.
2. **With three kings, count where the lone king can still go**, not which roads you hold. Shut the two double roads to it, a7 to g1 and b8 to h2, put kings on
   c5, d6, e3 and f4, then take its last two ways out.
3. **The leading man runs first**, and while he runs the kings take the double roads.
4. **The exception:** a single king with men on h4, g5 and h6 mostly cannot win while the lone king holds the main road.

</details>

**What is still weak**

- **Six pieces.** Of 368 hard won endings 169 are not won at 25,000 positions a move, about as many as before. [Lessons with six
  pieces](https://github.com/grok-rs/draughts/issues/46) are planned.
- **In a hurry**, a king and two men against a king and a man: most of the 22 wins given away are this ending.
- **Nobody knows whether it wins more whole games.** The automatic tests played 1,784, level at −0.8 ± 3.5 Elo, but in them
  the second network did not yet guide the winning side. And none of 312 is not never: up to 1 in 100 would fit that as well.

## It composes, too

The combination at the top was found by [puzzles](puzzles), which starts from a beautiful end and plays backwards. For every other white
move it proves that Black can hold for ever, here and in all of the [puzzles to solve](https://shashki-champion-4.vercel.app/puzzles).

<a id="still-playing"></a>
<a id="what-comes-next-more-positions-then-champion-7"></a>

## What comes next

State of 2 January 2027. Every date ahead is an estimate.

### What we tried last

A change stays only if it wins games. How many, and by how much, is written down before the first one.

| Date | Question | Answer | Games |
|---|---|---|---:|
| 2&nbsp;Jan | Is the network with three times the training better than champion 6.1? | **First of two matches won**, +1.6&nbsp;±&nbsp;0.9 with 100,000 positions a move. The second is running | 20,000 |
| 2&nbsp;Jan | Does it help to correct our own positions with 7 to 10 pieces by solved endgames? | **Yes, a little**, +1.4&nbsp;±&nbsp;1.1 over [two trainings of each kind](lab/notes.md#exact-values-for-our-own-positions-2-january-2027) | 20,000 |
| 1&nbsp;Jan | Do [three times the training](lab/notes.md#solved-endgames-and-longer-training-1-january-2027) and twice the positions help? | **Yes**, +4.5&nbsp;±&nbsp;1.6 against the network that became champion 6.1 | 10,000 |
| 1&nbsp;Jan | Do solved endgames help, as half of the training? | **No**, −1.8&nbsp;±&nbsp;1.5. It judged 7 to 9 pieces better and played worse | 10,000 |
| 1&nbsp;Jan | Are solved endgames enough to learn from? | **No.** From 10 pieces on it was 3 to 6 times as far from the truth as one that also had self-play. No match was planned, as it never saw an opening | none |
| 31&nbsp;Dec | Does a [second look](https://github.com/grok-rs/draughts/pull/164) for sacrifices help? | **Yes**, +2.1&nbsp;±&nbsp;1.2. The website has it | 6,000 |
| 30&nbsp;Dec | Is a network from 3.6 billion positions better than champion 6? | **Yes, a little.** It is [champion 6.1](#how-strong-did-it-get) | 12,000 |
| 29&nbsp;Dec | Do [more positions and longer training](lab/notes.md#more-positions-and-longer-training-in-games-28-and-29-december-2026) win games? | **Yes.** Against the base of champion 6 the first networks won by 9 Elo, and those trained longer still by 11. More positions brought about 3 of the 9, longer training more | 84,000 |
| 29&nbsp;Dec | Does a [search](https://github.com/grok-rs/draughts/pull/66) that did better in an exam win games? | **Not shown**, +0.6&nbsp;±&nbsp;1.3. Dropped | 6,000 |

The matches of 1 January, the one about corrected positions, and most games of the 84,000, were quick ones: 25,000 positions a move, with endgame tables. With four times as many
positions the 9 Elo became 3, and the 11 became 5. And ± covers the luck of the games, not that of a training: on 1 January there was one of each kind.

### The next champion

The network with three times the training has learned endings, as champion 6.1 did. Now it plays 6.1 under the conditions of the website. In
20,000 games with 100,000 positions a move the whole margin has to be above 0: **passed on 2 January**. In 18,000 with 500,000 it has to be ahead, and the margin must not reach
below −0.7 Elo: running, **until about 3 January** ([the rules](lab/tables/program.md#the-score-in-three-steps)).

The number 7 is kept for a clear step. [Its rules](https://github.com/grok-rs/draughts/issues/48) ask for more, such as how often it loses, and it has
no date.

### Endgame tables for 10 pieces and more

Victor and Vasily Naumik have [solved](https://arxiv.org/abs/2612.47009) the endgames up to 8 pieces and a small part of those with 9, and share
[their tables](https://doi.org/10.5281/zenodo.25689544) (CC BY 4.0). On top of them we build [our own](lab/tables/men) for more pieces, as long as all
are men, at most nine a side:

| Pieces | Positions | Exact | State on 2 January |
|---:|---:|---:|---|
| 10 | 16 billion | 84% | built |
| 11 | 54 billion | 75% | built |
| 12 | 156 billion | 66% | built |
| 13 | 388 billion | not known | 33% built, the rest is running, until about 5 January |
| 14 | 813 billion | not known | planned, about 6 to 10 January |
| 15 | 1,415 billion | not known | planned, about 11 to 20 January, uncertain |
| 16 to 18 | 5,697 billion | not known | no date, about two months of machines |

"Exact" is the share of positions without a capture where win, draw or loss is certain. It falls, because a man who becomes a king leaves these
tables. Those for 10 to 12 pieces took one day and 21 hours of free machines with four processors. We picked 179 million of their positions at random: each
agrees with those one move later.

The engine will go on without tables. They are meant as a teacher. Exact values for our own positions with 7 to 10 pieces passed their test on 2 January, so
the next long training has them from the start. It runs since that day. Tables for 11 pieces and more are not in it yet.

### Positions from self-play

<a href="https://github.com/grok-rs/draughts/tree/stats"><picture>
  <source media="(prefers-color-scheme: dark)" srcset="https://raw.githubusercontent.com/grok-rs/draughts/stats/growth-dark.svg">
  <img src="https://raw.githubusercontent.com/grok-rs/draughts/stats/growth-light.svg" alt="How the number of positions collected from self-play grew from 16 December 2026 to 1 January 2027, when the collection was paused" width="820">
</picture></a>

**Figure 11.** Champion 5 played itself on free Kaggle machines, and for a smaller part on Google Colab. **Paused since 1 January 2027**: the
Kaggle machines build tables, and the hours on Colab are kept for training. Boards that came up again are counted again: 13% of the first 48
million, and [more later](https://github.com/grok-rs/draughts/issues/41), as the collection grew.

| Played | Positions | Where they are |
|---|---:|---|
| 16 to 22 December | 1.18 billion | in the lab: champions 1 to 6 learned from parts of them |
| 24 December to 1 January | 4.59 billion | [public](https://www.kaggle.com/datasets/dromix/russian-draughts-self-play-positions), in nine data sets |
| 26 December to 1 January, more varied openings | 3.86 billion | not public yet, some files are still to be checked |
| no date | 1.5 billion to go | the [goal](https://github.com/grok-rs/draughts/issues/41) is 10 billion without the first row |

Each position has the score of a search. Those from games also have the result of the game, those from inside a search have none.

## Open questions

- **How strong is it really?** It has met one strong [engine of today](#against-other-engines), and that one was better. More such matches would tell.
- **How often does it lose?** Elo hides that: a win makes up for a loss. It should be counted [from openings that are really
  level](https://github.com/grok-rs/draughts/issues/44).
- **Pattern tables with a second layer**, as in [Rapfi](https://arxiv.org/abs/2503.13178) for Gomoku. In training they cut
  the loss by 15%. The engine cannot play them yet, so no game has tested them. `patches+16` in [designs.py](lab/designs.py).
- **Games that start where the search was wrong.** [Tsai et al., 2026](https://arxiv.org/abs/2602.20809) report 77
  Elo over AlphaZero on average, in Go, Othello and Hex. [Self-play](lab/selfplay) can start from given positions, but nothing picks them by that yet.
- **Is a game with a man less always lost?** Champion 4 lost 2,399 of 2,400 such games against itself, at 20 ms a move and with tables, but for
  none of the 24 possible starts has the [proof search](play/baseline.md) found an answer.
- **Is Russian draughts a draw?** It seems so. English draughts [is](https://doi.org/10.1126/science.1144079) (Schaeffer et al., 2007), and for
  this one a [preprint](https://arxiv.org/abs/2612.47009) of December 2026 (V. Naumik and V. Naumik) reports a proof, with
  [the files and programs to check it](https://doi.org/10.5281/zenodo.25689544). We have not checked it ourselves, and know of nobody outside
  that project who has ([#159](https://github.com/grok-rs/draughts/issues/159)).

### How to help

- **Pick something from the [roadmap](https://github.com/grok-rs/draughts/issues?q=is%3Aissue%20state%3Aopen%20label%3Aroadmap).** How fast is the engine [on ARM
  and on a phone](https://github.com/grok-rs/draughts/issues/49)? That needs neither a GPU nor knowledge of the game.
- **Play it against a strong engine.** Every match against others so far was played by one reader, and the last one changed our answer to "is it the best?".
- **Send a change.** A change of the engine is tested by itself in 1,600 endings against a perfect opponent, and a change of the search also in games of the
  old engine against the new one.
  [CONTRIBUTING.md](CONTRIBUTING.md) has the rest.
- **Offer hard puzzles.** Let your computer look for them, or make your own: [puzzles/offers](puzzles/offers/README.md) has the commands, and a
  program checks every one.
- **Found something, or have a stronger network?** Open an issue.

**If you like the idea of a small engine that proves its rules and publishes its failures, a star helps others to find it.**

## What is where

| Folder | |
|---|---|
| [shashki](shashki) | The engine: bitboards, parallel search, neural network or hand-written rules, optional endgame tables up to seven pieces |
| [lab](lab) | Self-play, training, matches that decide which network is champion, automatic experiments |
| [lab/endings](lab/endings) | The research on won endings, its exam and every try |
| [lab/tables](lab/tables) | Training on solved endgames, and the program that builds the tables for 10 pieces and more |
| [lab/notebooks](lab/notebooks) | The three notebooks on Kaggle |
| [proofs](proofs) | The rules of the game, and the proofs in Lean 4 and Verus |
| [puzzles](puzzles) | Composes combinations and quiet wins, each with one proved solution |
| [collect](collect) | Starts the machines that play for the next champion, counts the positions and publishes them |
| [play](play) | The board in the browser, on your own computer or as a website |

The [changelog](CHANGELOG.md) says what is new. [notes.md](lab/notes.md) is the diary of the lab, with most of the numbers behind this page.
[counts.py](lab/counts.py) counts the board, the positions and figure 6 again, from the rules and without the engine. Figures 1 to 10 are drawn by [charts.py](lab/charts.py) and [films.py](lab/films.py), which say where their numbers come from, figure 11 by
[growth.py](collect/growth.py), and the calendar of the status by charts.py from [status.json](lab/status.json).

## Papers

The method of the lab comes from [karpathy/autoresearch](https://github.com/karpathy/autoresearch), the design of champion 5 is close to
[DarkHorse](https://github.com/CheckersGuy/DarkHorse) for English draughts. More in [program.md](lab/program.md).

<details>
<summary><b>What is used in the engine, the lab and the proofs</b></summary>
<br>

| Paper | Here |
|---|---|
| Samuel, [Some Studies in Machine Learning Using the Game of Checkers](https://doi.org/10.1147/rd.33.0210), 1959 | Where learning a game by self-play began, on this very board |
| Knuth, Moore, [An Analysis of Alpha-Beta Pruning](https://doi.org/10.1016/0004-3702%2875%2990019-3), 1975 | The [search](shashki/src/search.rs), as principal variation search |
| Nasu, [Efficiently Updatable Neural-Network-based Evaluation Functions for Computer Shogi](https://github.com/ynasu87/nnue), 2018 | The [network](shashki/src/eval/nnue.rs): a move updates the first layer instead of computing it again |
| Silver et al., [Mastering Chess and Shogi by Self-Play](https://arxiv.org/abs/1712.01815), 2017 | Learning from nothing but one's own games, here with alpha-beta and a small network |
| Veness, Silver, Uther, Blair, [Bootstrapping from Game Tree Search](https://papers.nips.cc/paper/3722-bootstrapping-from-game-tree-search), 2009 | Learning from positions inside the search, the [one change that won](#what-failed) |
| Wald, [Sequential Tests of Statistical Hypotheses](https://doi.org/10.1214/aoms/1177731118), 1945 | When a [match](lab/stats.py) may stop |
| Spall, [Simultaneous Perturbation Stochastic Approximation](https://doi.org/10.1109/9.119632), 1992 | [Tuning](lab/tuning.py) ten numbers of the search at once. No gain so far |
| de Moura, Ullrich, [The Lean 4 Theorem Prover](https://doi.org/10.1007/978-3-030-79876-5_37), 2021; Lattuada et al., [Verus](https://arxiv.org/abs/2303.05491), 2023 | The [proofs](proofs) |

</details>

## Licence

[MIT](LICENSE), the networks too.
