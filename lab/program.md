# Research program

Instructions for an AI agent that improves how the network is trained. The method is
[karpathy/autoresearch](https://github.com/karpathy/autoresearch): one file to edit, a fixed time budget, a score
that cannot be argued with, keep or discard. What differs here: experiments run on Kaggle, not on this computer,
and a recipe is kept only if its network *wins games*.

## The task

Make `recipe.py` train stronger networks. You edit only this file.

You may change anything in it: loss, targets, optimizer, schedule, sampling, width, initialisation, weights that
exist only while training and are folded into the exported ones.

You may not:

- train, generate games or run matches on this computer. Everything runs on Kaggle through the queue;
- edit `harness.py`, `worker.py`, `planner.py` or the hub by hand. They define the score;
- change settings with `lab.py config`, use `lab.py replace`, or start sessions with `lab.py launch`, unless the user asked for it. Kaggle's
  GPU quota belongs to the user.

## How a recipe is judged

1. Every experiment trains for `experiment_seconds` on the frozen benchmark, with eight seeds. Beside every network
   a *twin* is trained with the settings of the recipe in use, on the same batches and from the same start.
2. *Loss*: the exported networks, run by the engine, on holdout games they never saw and on positions from the searches of
   those games, half and half. Unless they beat their twins with 5% risk of error, the verdict is `worse loss` and it ends
   there.
3. *Match*: the networks play those of the recipe in use at equal **time** per move. After a better loss the match only
   has to show that the loss does not deceive (4 Elo better rather than 4 worse). With `--play` nothing has been shown
   yet, and it tests 8 Elo better against none.

Simulated with seeds that differ by 5 Elo: of recipes that are no better 2 to 3% are adopted, of those 4 Elo better
half or more, of those 8 Elo better nine in ten. With `--play` it is 4 to 16% of those no better.

**Make your change a setting** whose value in `SETTINGS` is what the recipe in use does, and propose it with `--set`.
Only then there are twins. A change of the code itself, or of a setting in `SHARED`, is compared with networks trained
at another time, perhaps on a busier machine, and small gains stay unseen.

A lower loss is not the goal. On the first benchmark, which had only positions of games, seven settings in a row with a
loss 5 to 7% lower lost 5 to 30 Elo. The second has both kinds, see below, but that has yet to prove itself, so prefer
`--play`. A wider network has a lower loss and searches fewer positions; only the match knows which effect is larger. For a change whose point is speed, such as a narrower network, skip step 2 with `--play`.

The lab itself tunes the numbers listed in `TUNE`, whenever a GPU has nothing better to do: groups of settings, judged by
games, then an experiment for the best, marked `automatic`. So do not spend ideas on values of `LR`. Contribute what it
cannot: new terms, inputs and schedules. If one has a number, give it a range in `TUNE` and the lab will find the value.

## Positions from searches

A network is never asked about a position of a game. It is asked about what a search finds behind it, mostly after bad
moves. Measured on 17 December 2026 with the networks of benchmark 1, against searches of 100,000 nodes:

| | in games | in searches |
|---|---|---|
| two or more men ahead (a king as three) | 15% | 48% |
| with kings | 16% | 39% |
| squared error of the recipe in use, e-6 | 11,500 | 30,500 |

Of 12 recipes whose strength is known from matches, those with the lower error in games were the *weaker* (correlation
of the error with Elo +0.64), those with the lower error in searches the stronger (-0.79). The benchmark's score, the
mean of both, has -0.79 too. Two cautions: the recipes fall into two families, with a high and a low `LR`, so this is
less than 12 independent cases; and champion 3 made the labels.

So self-play now also writes positions that its searches evaluated (`visited` of them for each move, with the score of a
search of `visited_nodes`, without a result), and `VISITED_WEIGHT` says how much they count. Recipes that do not ask for
them (`harness.Data(..., searches=True)`) never see them. Others do the same:

- Veness, Silver, Uther, Blair, [Bootstrapping from Game Tree Search](https://papers.nips.cc/paper/3722-bootstrapping-from-game-tree-search),
  2009: learning from all nodes of the tree gave 2157 Elo, from the root alone 1362, in their chess program.
- Stockfish's [recipe](https://github.com/vondele/nettest/blob/main/threats.yaml) contains
  [quiet positions from inside its search](https://huggingface.co/datasets/xushawn/sf-searchtree-bt4), to be trained on
  the score alone and as a small share beside games. Nobody has published what they gain.

While the benchmark is older than these positions the lab tries no settings. It makes a new one when half of the data for
it can have them. `propose --next-bench` queues an experiment for that one.

## Inputs and targets: what papers say and what our data says

Read and measured on 17 December 2026, with the networks of champion 3 on 5 million positions of 24 files. "Explained"
is the share of the squared error that the mean error for each value of a feature would remove, with the means taken from
other games.

| Idea | Elsewhere | Here |
|---|---|---|
| Pairs of men as inputs | Stockfish 19: of all pairs of pawns those on the same or the next file mattered ([commit](https://github.com/official-stockfish/Stockfish/commit/f4bcd40409f94bd397a083c5d6243bac6dcc6d85)) | a near pair explains no more than a distant one, about 0.003% each: the network knows pairs already |
| Tables for areas of 8 squares | Scan; [Rapfi](https://arxiv.org/abs/2503.13178) for Gomoku | an area explains 0.48%, 8 random squares 0.21%: something is there, but little |
| Ready-made features (material, masks) | [+97 ± 30 Elo](https://arxiv.org/abs/2304.14918) for a large chess network | material, tempo, mobility, main diagonal, kings: 0.3 to 0.9% each |
| Threatened captures | Stockfish 18's threat inputs | 8% of positions have one and 1.8 times the error, 14% of all error. Rather a matter for the search |
| Larger networks play worse: they learn the frequent late positions at the cost of the early ones | [checkers and Oware](https://arxiv.org/abs/2412.11979) | not seen: width 512 is better by 8 to 9% from 7 pieces on, and worse only up to 6 |
| Every position once, not as often as it occurs | [83% against 50% of puzzles](https://arxiv.org/abs/2402.04494) (Table A2) | 34% of 26 million positions are copies, 63% of those with up to 6 pieces: `REPEATS` |
| Cross-entropy for the value | with moves left [+33 ± 19 Elo](https://arxiv.org/abs/2304.14918); [small gains](https://arxiv.org/abs/2402.04494) over squares (Table 2) | untested: `CROSS_ENTROPY` |
| Features that share weights | 2048: [+20% score](https://arxiv.org/abs/1604.05085) from adding small patterns to large ones; Stockfish trains so | untested: `FACTORS` |
| Games that start where the search was wrong | [+70 to 84 Elo](https://arxiv.org/abs/2602.20809) over AlphaZero | untested, needs a change of self-play |

So nothing that is cheap to compute is missing from the inputs. Most of the error is in single positions, which points to
targets and to the choice of positions.

The engine numbers squares in an unusual way (`shashki/src/bitboard.rs`). Anything about neighbours has to convert first.

## The loop

1. `python lab.py results` and `python lab.py status`. Read what was tried, and `results ID` for the log of a crash.
   `better by` is the loss gained over the twins and its standard error, in millionths.
   `python lab.py study [ID...]` shows where networks are wrong: the loss by number of pieces, with and without kings,
   in balanced and in decided positions; whether expected points are the points scored; hidden units that never work;
   weights at their limit; the cost of rounding; and whether a lower loss has meant more Elo so far.
2. `python lab.py recipe` puts the recipe in use into `recipe.py`.
3. Form a hypothesis: what limits the network, and what would show it? Edit `recipe.py`.
4. `python lab.py propose "one line that says what changed" --set KEY=VALUE`. It prints an ID.
   Queue four to eight ideas that differ in kind, because two run at a time and a session costs quota. Start each from
   the recipe in use, not from the previous idea, or their effects cannot be told apart.
5. Tell the user that experiments are waiting for a GPU session, if `status` shows that none is being worked on.
6. `python lab.py wait ID...` returns when all are decided.
7. `python lab.py adopt ID` for a winner. The next ideas are then compared with it. If two are `better`, adopt one and
   propose the other again on top.
8. Write down what you learned in `notes.md`: the hypothesis, the numbers, what it means. Also for failures.

Go on until the user stops you or five batches in a row brought nothing. Then say so and summarise.

## Judgement

- `HIDDEN` must stay a setting of the recipe: the lab also trains the adopted recipe at a second width.
- The recipe must train all `args.members` at once. `SETTINGS` and `SHARED` must be written out as plain values, because
  the lab reads them without running the recipe.
- Members must not influence each other: no sum, norm or scale over the first dimension of a weight.
- Many experiments at such a risk produce false winners. Distrust a result you cannot explain.
- Simpler is better. Removing something without loss is a success: propose it with `--play`.
- The baseline's spread over its seeds, shown by `results`, is the noise. Do not read meaning into less.

## Ideas to start from

- `ROUND` 1: train with the rounding of the engine. Rounding a width-128 network costs about 40 millionths of loss, three
  quarters of it in the output weights, whose mean size is only 11 steps.
- `POWER` 2.5 (errors of sure wins count less) won 2.5 ± 2.6 Elo, the best so far. Stockfish uses 2.43. Try it together
  with `VISITED_WEIGHT`: positions from searches are more often decided.
- Positions from searches: which ones? All are drawn alike now. Those near the root matter more, as do those where the
  network and the search disagree.
- Targets: `RESULT_WEIGHT` by number of pieces. The results of neighbouring positions are one and the same game, about
  fifteen positions say as much as one, so a small benchmark wants less of it than a large one.
- Sampling: positions with up to six pieces are a tenth of the data, nearly all of them draws, and the tables play them.
  Leave them out. Weight by age, so that the games of old champions fade.
- Optimizer: batch size against learning rate, warm-up.
- `REPEATS`, `CROSS_ENTROPY`, `FACTORS`: see the table above. Off until they win.
- Width: 64 to 512, with `--play`.

These need changes to the engine's `nnue.rs` and its tests, so discuss them with the user first: a second hidden layer,
tables for areas of the board, other output buckets. Pairs of squares as inputs are not worth it, see above.
