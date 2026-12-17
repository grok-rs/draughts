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
2. *Loss*: the exported networks, run by the engine, on holdout games they never saw. Unless they beat their twins with
   5% risk of error, the verdict is `worse loss` and it ends there.
3. *Match*: the networks play those of the recipe in use at equal **time** per move. After a better loss the match only
   has to show that the loss does not deceive (4 Elo better rather than 4 worse). With `--play` nothing has been shown
   yet, and it tests 8 Elo better against none.

Simulated with seeds that differ by 5 Elo: of recipes that are no better 2 to 3% are adopted, of those 4 Elo better
half or more, of those 8 Elo better nine in ten. With `--play` it is 4 to 16% of those no better.

**Make your change a setting** whose value in `SETTINGS` is what the recipe in use does, and propose it with `--set`.
Only then there are twins. A change of the code itself, or of a setting in `SHARED`, is compared with networks trained
at another time, perhaps on a busier machine, and small gains stay unseen.

A lower loss is not the goal. A wider network has a lower loss and searches fewer positions; only the match knows
which effect is larger. For a change whose point is speed, such as a narrower network, skip step 2 with `--play`.

The lab itself tunes the numbers listed in `TUNE`, whenever a GPU has nothing better to do: groups of settings by the
hundred, then an experiment for the best, marked `automatic`. So do not spend ideas on values of `LR`. Contribute what it
cannot: new terms, inputs and schedules. If one has a number, give it a range in `TUNE` and the lab will find the value.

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
- `EMA` and `POWER` 2.5 (errors of sure wins count less). They are off.
- Targets: `RESULT_WEIGHT` by number of pieces. The results of neighbouring positions are one and the same game, about
  fifteen positions say as much as one, so a small benchmark wants less of it than a large one.
- Sampling: positions with up to six pieces are a tenth of the data, nearly all of them draws, and the tables play them.
  Leave them out. Weight by age, so that the games of old champions fade.
- Optimizer: batch size against learning rate, warm-up.
- Factorised inputs: a king as a man plus a shared correction, squares as file plus rank, summed up at export.
- Width: 64 to 512, with `--play`.

These need changes to the engine's `nnue.rs` and its tests, so discuss them with the user first: a second hidden layer,
pairs of neighbouring squares as inputs, other output buckets.
