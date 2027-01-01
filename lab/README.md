# Shashki lab

Makes the [shashki](../shashki) engine stronger by having it play against itself on free Kaggle machines.

```
            ┌──────────── self-play ────────────┐
            │  the champion plays itself (CPU)  │
            ▼                                   │
     positions ──► training (GPU) ──► candidate ──► match against the champion
                       ▲                            won: new champion
                       │
     research: idle GPUs tune the numbers in recipe.py, an AI agent edits it;
     experiments are judged by games
```

All sessions share one private Hugging Face repository, the *hub*. Files there are written once and never changed, and
every session derives what to do from the list of files. So any number of sessions can run, and any can be killed.

## Where what runs

| Place | What for |
|---|---|
| Kaggle, CPU only | self-play and matches. This is the bottleneck, and it does not use GPU quota |
| Kaggle, GPU T4 x2 | training and research, one job per GPU. The session ends itself when there is nothing left to train |
| Colab, free | looking at results and analysing positions. Its FAQ rules out "chess training" and "running distributed computing workers" on free runtimes, so the worker refuses to start there |
| Colab with compute units | the worker, with `--colab-with-compute-units` |
| Your computer | `lab.py`: set up, watch, propose experiments, download the champion. It never trains |

Use one account on each service: Colab's FAQ names several accounts to get around quotas as forbidden.

## Set up

1. On your computer, with `pip install "huggingface_hub>=2.7,<3"` and `HF_HOME=~/.config/shashki-lab/huggingface hf auth login` done:
   `python lab.py init YOUR_NAME/shashki-lab`. This creates the private hub.
2. On huggingface.co, create a *fine-grained* token that can write to this one repository only.
3. On Kaggle, import `notebooks/kaggle.ipynb`, put the hub's name into it, and follow the three steps at its top.
4. Run it with `SMOKE = True`, once with a GPU and once without. It tries every step in miniature and uploads nothing.
5. Set `SMOKE = False` and use *Save Version, Save & Run All*.

After `python lab.py push` of sources that changed `harness.py`, use `python lab.py replace` only when the sessions that
started before have ended, or with a recipe that runs with both: what they cannot run counts as crashed.

From the command line, after `kaggle auth login`:

- `python lab.py launch gpu --smoke` tests a session without needing the secret; the notebook carries the sources.
- `python lab.py launch cpu` (or `gpu`) creates the notebook without running it.

Attach the secret to each notebook once (*Add-ons, Secrets*). What starts a notebook decides what it gets:

| Started by | Secret | GPU |
|---|---|---|
| *Save Version, Save & Run All* on the website | yes | yes |
| Kaggle's scheduler (*Settings, Schedule a notebook to run*) | yes | **no**, whatever the notebook says |
| Kaggle's API and command line | no (Kaggle/kaggle-cli issue 582) | yes |

So CPU sessions can run by themselves every day, and a GPU session has to be started on the website.

## Run

Let the scheduler start CPU sessions, and start a GPU session by hand when there is time, best every day. It waits if a
training will be due within the hour, and plays meanwhile. Without a GPU, a CPU session trains by itself after half an
hour, more slowly and only one network.

A variant with a `DESIGN` trains the deep network of `deepnet.py`, like champion 5. It learns slower and gains from more
data, so it has its own time, group and window: `design_seconds`, `design_group` and `design_window_positions`. Equal
variants train different seeds, so two of them keep both GPUs busy for about an hour and a half with loading. Only GPUs
train it. To use it, upload the sources and set the variants as shown at the top of `deepnet.py`.

`python lab.py status` begins with `healthy` or with what somebody should look at: failures of the last day with their
message (the whole text is in the hub under `failures/`), sessions that did nothing, tasks begun in vain, self-play that
got slower, GPU hours running out. Below that: positions per second, what the processors and GPUs spent their time on, and
the Elo gained in a week, measured by re-matches that nobody was selected by.

`python lab.py pull` downloads the champion to `../shashki/nets/champion.bin`.

Self-play writes two kinds of positions: those of the games, and some that the searches evaluated on the way (`visited`
for each move). The second kind is what a network is asked about when it plays; `program.md` says what that is worth.

Once there are 40 million positions, a CPU session freezes a benchmark and research can begin. (The first benchmark has
no positions from searches. It is replaced when there are 20 million positions in files that do.) From then on a GPU without
other work tunes the numbers that the recipe lists in `TUNE`, proposes the best as experiments and adopts winners, all by
itself. It trains groups of 8 networks, the recipe in use and 7 variations, and judges them by games alone: each variation
plays `trial_pairs` against the recipe in use. (Until 17 December 2026 it went by the loss. The settings it chose cut the
loss by 5 to 7% and lost 5 to 30 Elo, all eight of them.) The games take turns with self-play, also in CPU sessions, and
a GPU trains no further groups while `trials_waiting` wait for theirs. It stops when sessions with a GPU have lasted
`research_hours` in seven days, or after `screens` groups in a row without a success.

For ideas that are more than a number, open Claude Code in this folder
and say: *read program.md and start the research loop*. The agent needs to run `python lab.py` and edit `recipe.py`,
nothing more, so there is no reason to switch off its permission prompts.

`python lab.py tune [NAME...]` tunes numbers of the search, those that `shashki params` lists or only the named ones. CPU
sessions spend half their time on it, about six hours of one session for 30,000 pairs of games, and then test the result in a
match. If it wins, matches and self-play use it from then on; `status` shows the values, so that they can be written into
the engine. Tune at most a dozen numbers at once, with steps that cost an Elo or two. With `config tune_every 5` it
happens by itself after every fifth champion.

## The big collection

The sessions above train on what fits on a card. `bigtrain.py` trains the network of champion 6 on the whole
[collection](https://www.kaggle.com/datasets/dromix/russian-draughts-self-play-positions), and goes on in the next session where one had to
stop. It needs no hub. `python bigtrain.py pack --out run.py -- --steps 600000 --passes 4 --seeds 0,1,2,3` writes one file for a Kaggle
script with a GPU T4 x2, to which the datasets are attached. For the next session attach the output of the one before as well, and add `--resume`.
`--held` names jobs that nobody learns from, best one of each recipe. Many of their boards are in other jobs, too, so each report has the loss on all of
them and on those that were never on the card: only the second says how a network does on boards that it does not know. The last line is about the files that
the engine plays.

## What the numbers mean

- A GPU trains a group of networks at once, for little more than the price of one. A candidate is the best of its group
  on positions held back; an experiment is compared with twins trained beside it.
- A candidate becomes champion when its match rejects "not better" at 5% risk (a sequential test of 0 against 8 Elo).
- The gains in `status` are too optimistic when added up, since each was selected for being good. The re-matches against
  the champion two generations back are not selected; trust those.
- Games are played at 20 ms per move and by the same program, so an Elo here is not an Elo against other engines.

## How often does it lose?

Elo hides a lost game behind a won one, so `lostgames.py` counts lost games alone: a network at 500,000 positions a move, as on the
website, against one with four times as many. Champions 5 and 6 each meet both networks, from the same openings.

```
python lostgames.py starts --net champion6.bin --out starts.jsonl                             # 2,000 openings that are level
python netmatch.py notebook --plan lost --starts starts.jsonl --part 1/6 --out part1.ipynb    # and 2/6 to 6/6, for Kaggle
python lostgames.py count part1 part2 ...                                                     # folders with the games.jsonl of each
python lostgames.py blame part1 part2 ... --net champion6.bin --tables ../shashki/db --out lost.jsonl
```

`champion6.bin` needs `champion6-endings.bin` beside it. `blame` names the move that lost: exactly where the endgame tables know the
position, else as a deep search sees it, and it says so when that is not clear. With `--prove` the program of `../puzzles` tries to
prove that the loser still had a draw.

## Files

| File | |
|---|---|
| `recipe.py` | how a network is trained: the only file research changes |
| `harness.py` | data, network format, score: fixed |
| `worker.py` | a session |
| `bigtrain.py` | a training on more positions than a card can hold, see above |
| `planner.py` | what to do next, and the layout of the hub |
| `propose.py` | which numbers of the recipe to try next |
| `tuning.py` | how games move the numbers of the search |
| `health.py` | what `status` says about the last day and week |
| `hub.py`, `stats.py`, `engine.py` | storage, match statistics, running the Rust programs |
| `selfplay/` | Rust: plays the games, evaluates stored positions |
| `exam/` | Rust: how well endings are played, by solved ones; `endings` compares two engines, and CI runs it. `men --champion FILE` takes champion 6 with both networks |
| `lessons.py`, `ends.py` | the lessons on endings of champion 6, for both of its networks; `exam/src/bin/lessons` makes the labels |
| `netmatch.py`, `lostgames.py` | matches between network files, and how many games they lose |
| [`tables/`](tables) | training on the solved endgames of others with up to 9 pieces, and the score for it |
| `lab.py` | commands for your computer |
| `program.md` | instructions for the research agent |

Tests: `python -m pytest tests`. They use stand-ins for training and need neither a GPU nor an account.
