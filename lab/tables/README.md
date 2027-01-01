# Training on solved endgames

Since December 2026 the endgames of Russian draughts are solved up to 8 pieces, and in part with 9. Here a network learns from these exact
values, beside our self-play. Released engines go on without tables, so what they know has to end up in the network. Half of
each batch from the tables [did not make it stronger](../notes.md#solved-endgames-and-longer-training-1-january-2027). Whether exact values on our own
positions do is not known yet: [program.md](program.md) has the experiments, the score and the rules for an agent that runs them.

## Whose tables these are

V. Naumik and V. Naumik, "Russian and Brazilian draughts are solved", [arXiv 2612.47009](https://arxiv.org/abs/2612.47009), data
[doi.org/10.5281/zenodo.25689544](https://doi.org/10.5281/zenodo.25689544), licence [CC BY 4.0](https://creativecommons.org/licenses/by/4.0/). 12.5 GB, not in this
repository except for four files of two pieces in `stream/tests/tables`. The programs here are our own, written from the text of the paper. Whoever
shares rows, labels, tables or networks made with them gives this credit and says what was changed.

## What is here

| | |
|---|---|
| [`stream/`](stream) | Rust: reads the tables. Draws new positions with their values without end, and finds the values of our own rows |
| `train.py` | `bigtrain.py` with solved rows in its batches, and two trainings side by side, one on each card |
| `jobs.py` | packs a training into a folder for Kaggle |
| `judge.py` | the score: the truth set, the distance of a network from it, and the sums of the matches of `netmatch.py` |
| [`solve/`](solve) | Rust: a search above the tables, for the truth set |
| [`men/`](men) | Rust: builds tables with men only for 10 pieces and more |

## How to run it

Everything heavy runs on Kaggle. These commands write a folder with one `run.py` and a private `kernel-metadata.json`, and send nothing:

```sh
python tables/jobs.py smoke --out FOLDER                        # a few minutes of training: speed, memory, a file that the engine loads
python tables/jobs.py first --out FOLDER                        # `only` tables, and a `mix` of tables and self-play
python tables/jobs.py long --out FOLDER                         # `mix` against `today`, which knows no tables
python tables/jobs.py marks --men shashki-men-10 --out FOLDER   # exact values for our own rows, against `today`
python tables/judge.py pack --out FOLDER                        # the truth set
python tables/men/job.py 5v5 6v4 --name shashki-men-10 --out FOLDER

kaggle kernels push -p FOLDER [--accelerator NvidiaTeslaT4]     # sends one; the trainings need the accelerator
```

All of them need the tables as the output of a job `shashki-solved-tables`: `tables-2-7.tar`, `tables-8.tar` and `tables-9.tar` as published. The
trainings also need the collection, and the jobs 50111, 50112, 34 and 63 of it, which nobody learns from: the truth set is drawn from them.
Look for the word FAILED in a log, and not only at the status of the job.

Then the score. A network is compared with its twin, which differs in one thing:

```sh
python tables/judge.py score today.bin mix.bin --truth truth.npz                             # step 1: `mix` nearer to the truth?
python netmatch.py notebook --plan twin --pairs mix:today --out match.ipynb                  # step 2: does it win games?
python netmatch.py notebook --plan champion-100 --pairs mix:champion6.1 --out match.ipynb    # step 3, and champion-500
python tables/judge.py matches matches.json ... --rule champion
```

Tests: `python -m pytest tests/test_tables_train.py tests/test_tables_judge.py`, and `cargo test` in each of the three crates.
