# Contributing

Pull requests are welcome, also from forks and as drafts. Small ones are read sooner.

- Every pull request is tested as merged into `main`. One check, **CI**, has to be green, and it runs only what your change
  can break. `.github/scripts/changes.sh origin/main HEAD` shows which jobs that is (in a clone of a fork, name the main of
  this repository instead of `origin/main`), and `.github/workflows/ci.yml` has their commands.
- The checks that take seconds are in `.pre-commit-config.yaml`. If you like them before each of your commits, too, install
  [prek](https://prek.j178.dev) (`brew install prek` or `uv tool install prek`) and run
  `prek install --allow-missing-config` once in your clone. You do not have to: CI runs the same.
- Rust and Node have the versions of CI with [mise](https://mise.jdx.dev): `mise trust && mise install`, then `mise run` lists short
  commands to build, play and test. With direnv, start from `.envrc.example`. Nobody needs either.
- For your first pull request somebody has to start the tests. After that they start by themselves.
- A change of the engine must not make it weaker. If it searches as before, a node may not take 5% more time. If not, the
  job `strength` plays the old engine against the new one, for up to half an hour, and is red when it loses about 5 Elo. One
  harmless change in 20 is red by chance: run the job again. If a loss is worth it, say why. The same job then lets both
  engines win and defend 1,600 endings against a perfect opponent, without endgame tables and with them, and is red when the
  new one does it clearly worse.
- It also gets an **Engine report** in the summary of its run, with the cost of a node in detail. No merge waits for it.
- CI has no secrets and no file that is not public. `python3 play/wasm/networks.py` and then
  `python3 play/wasm/build.py --stand-ins` build the website without them, for tests.
- The Rust crates have no dependencies, and that should stay. `cargo fmt` gives Rust its form. The
  rest is dense on purpose: please no formatter there.
- A change of the move generator needs its proofs, see [proofs](proofs/README.md).
- Before a change in `collect/`, run its rehearsals, as the job `collect` does. After a merge it is at work within minutes.
- Pull requests are merged as one commit, which gets the title of the pull request. So a title says what it is about and then
  what changes: `Explore: the moves sorted by estimate`. The areas are Engine, Endgame tables, Puzzles, Proofs, Website, Explore,
  Prove, Online, Lab, Collection, CI and README. The check **Title** has to be green, too. A draft may have any
  title, and so may your commits inside of the pull request.
- If players or users of the engine will notice your change, add a line to [CHANGELOG.md](CHANGELOG.md).
- Hard puzzles that you have found are welcome, too: [puzzles/offers](puzzles/offers/README.md) says how to find, check and send
  them. The job `offers` judges them.
- A merge does not update the website. The owner deploys it.
