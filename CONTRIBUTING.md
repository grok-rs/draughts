# Contributing

Pull requests are welcome, also from forks and as drafts. Small ones are read sooner.

- Every pull request is tested as merged into `main`. One check, **CI**, has to be green, and it runs only what your change
  can break. `.github/scripts/changes.sh origin/main HEAD` shows which jobs that is (in a clone of a fork, name the main of
  this repository instead of `origin/main`), and `.github/workflows/ci.yml` has their commands.
- For your first pull request somebody has to start the tests. After that they start by themselves.
- A change of the engine must not make it weaker. If it searches as before, a node may not take 5% more time. If not, the
  job `strength` plays the old engine against the new one, for up to 25 minutes, and is red when it loses about 5 Elo. One
  harmless change in 20 is red by chance: run the job again. If a loss is worth it, say why.
- It also gets an **Engine report** in the summary of its run, with the cost of a node in detail. No merge waits for it.
- CI has no secrets and no file that is not public. `python3 play/wasm/networks.py` and then
  `python3 play/wasm/build.py --stand-ins` build the website without them, for tests.
- The Rust crates have no dependencies, and that should stay. The code has its own style: please do not run `cargo fmt`.
- A change of the move generator needs its proofs, see [proofs](proofs/README.md).
- Before a change in `collect/`, run its rehearsals, as the job `collect` does. After a merge it is at work within minutes.
- Pull requests are merged as one commit, so the title should say what changes; if there is
  only one commit, its message too.
- A merge does not update the website. The owner deploys it.
