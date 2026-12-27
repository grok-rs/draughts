# Contributing

Pull requests are welcome, also from forks and as drafts. Small ones are read sooner.

- Every pull request is tested as merged into `main`. One check, **CI**, has to be green, and it runs only what your change
  can break. `.github/scripts/changes.sh origin/main HEAD` shows which jobs that is (in a clone of a fork, name the main of
  this repository instead of `origin/main`), and `.github/workflows/ci.yml` has their commands.
- For your first pull request somebody has to start the tests. After that they start by themselves.
- A change of the engine also gets an **Engine report** in the summary of its run: whether it searches as before, and what
  a node costs. It informs, and no merge waits for it.
- CI has no secrets and no file that is not public. `python3 play/wasm/networks.py` and then
  `python3 play/wasm/build.py --stand-ins` build the website without them, for tests.
- The Rust crates have no dependencies, and that should stay. The code has its own style: please do not run `cargo fmt`.
- A change of the move generator needs its proofs, see [proofs](proofs/README.md).
- Before a change in `collect/`, run its rehearsals, as the job `collect` does. After a merge it is at work within minutes.
- Pull requests are merged as one commit. It gets the title of the pull request, so that should say what changes.
- A merge does not update the website. The owner deploys it.
