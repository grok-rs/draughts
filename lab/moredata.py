"""Does the design centre+deep of `designs.py` gain from more data? Training only; the matches are played afterwards.

    python moredata.py notebook     write a notebook for a Kaggle GPU session to local-training/
    python moredata.py run --hub USER/REPOSITORY --files LIST --out FOLDER     what that notebook does

With the 40 million positions of the benchmark the design began to learn them by heart, 15 times over: loss 0.0053 in
training, 0.0062 on positions held back. Here it gets the newest 300 million, and so does its plain twin, which tells
what is due to the design and what to the data. All else is as in `designs.py`: recipe 4, equal steps, the same batches
for equal seeds. The list of files is fixed when the notebook is written. The hub is only read.

The benchmark's holdout is judged without the positions that also occur in this larger training data.
"""

import argparse
import base64
import hashlib
import io
import json
import tarfile
import time
from pathlib import Path

import numpy as np

import designs
import harness

POSITIONS = 300_000_000
STEPS = 110_000  # 6 times through the data
LEAST = 40_000  # fewer would only repeat what is known
DEEP = "centre+deep"
GROUPS = [[(name, seed) for seed in pair] for name in (DEEP, designs.BASE) for pair in designs.PAIRS]
RESERVE = 900  # seconds for loading the data twice and for judging


def boards(records):
    """A number for each board, as in `Worker.make_bench`."""
    white, black, kings = (records[n].astype(np.uint64) for n in ("white", "black", "kings"))
    return (white * np.uint64(0x9E3779B97F4A7C15) ^ black) * np.uint64(0xBF58476D1CE4E5B9) ^ kings


def unseen(holdout, files, out):
    """Writes the records of `holdout` whose boards are in none of `files`; returns how many there were and are."""
    records = np.fromfile(holdout, harness.RECORD)
    wanted, known = boards(records), np.zeros(len(records), bool)
    for path in files:
        known |= np.isin(wanted, boards(np.fromfile(path, harness.RECORD)))
    records[~known].tofile(out)
    return len(records), int((~known).sum())


def steps_for(speeds, seconds):
    """Steps that fit into `seconds` when one GPU trains a group of each of `speeds`, a multiple of 20."""
    return min(STEPS, int((seconds - RESERVE) / sum(1 / s for s in speeds)) // 20 * 20)


def run(a):
    import torch
    from hub import open_hub

    began, out, hub = time.monotonic(), Path(a.out), open_hub(a.hub, "/tmp/moredata-hub")
    out.mkdir(parents=True, exist_ok=True)
    devices = [f"cuda:{i}" for i in range(torch.cuda.device_count())]
    if len(devices) < 2:
        raise SystemExit("choose the accelerator GPU T4 x2")
    recipe = hub.fetch(designs.RECIPE)
    if hashlib.sha256(Path(recipe).read_bytes()).hexdigest()[:12] != designs.RECIPE_HASH:
        raise SystemExit("not the recipe 4 that this was written for")
    listed = json.loads(Path(a.files).read_text())
    files = {g: [str(hub.fetch(p)) for p in paths] for g, paths in listed.items()}
    everything, manifest = [p for paths in files.values() for p in paths], out / "manifest.json"
    manifest.write_text(json.dumps(files))
    holdout = out / "holdout.bin"
    before, after = unseen(hub.fetch(hub.fixed_json(designs.BENCH)["holdout"]), everything, holdout)
    since = lambda: (time.monotonic() - began) / 60
    print(f"{len(everything)} files, {since():.0f} minutes; holdout: {after} of {before} positions are new", flush=True)

    # How fast is each kind? Then all groups get as many steps as fit into the time.
    small, speeds = out / "small.json", {}
    small.write_text(json.dumps({g: paths[-1:] for g, paths in list(files.items())[-1:]}))

    def attempt(members, device):
        _, text = designs.train(recipe, small, members, 300, out / "trial" / members[0][0], device, 1200)
        speeds[members[0][0]] = float(text.split("speed ")[1].split()[0])

    designs.each([GROUPS[0], GROUPS[2]], devices, attempt)
    if len(speeds) < 2:
        raise SystemExit("a trial failed, see above")
    steps = steps_for(speeds.values(), 3600 * a.hours - (time.monotonic() - began))
    print(f"steps per second {speeds}: {steps} steps each, {since():.0f} minutes", flush=True)
    if steps < LEAST:
        raise SystemExit("too slow to be worth it")

    results = {}

    def work(members, device):
        folder = out / f"{members[0][0]}-s{members[0][1]}"
        nets, text = designs.train(recipe, manifest, members, steps, folder, device, 3 * 3600)
        print(f"{members} on {device}, {since():.0f} minutes\n{text}", flush=True)
        for (name, seed), net in zip(members, nets):
            if name == DEEP:
                designs.engine_file(net, folder / f"{name}-s{seed}.bin")
            results[name, seed] = designs.judge(net, holdout)
            with designs.LOCK:
                rows = [{"design": n, "seed": s, **r} for (n, s), r in sorted(dict(results).items())]
                (out / "results.json").write_text(json.dumps({"steps": steps, "files": listed, "results": rows}, indent=1))

    designs.each(GROUPS, devices, work)
    for (name, seed), r in sorted(results.items()):
        print(f"{name:<12} seed {seed}  loss {r['loss']:.6f}  games {r['game_loss']:.6f}  searches {r['visited_loss']:.6f}")
    if len(results) < 8:
        raise SystemExit("WITHOUT RESULT: " + str([m for g in GROUPS for m in g if m not in results]))
    print("\n".join(designs.verdict(results)[0][:4]), flush=True)


def notebook(a):
    """That of `designs.py` with these sources and the newest files of the hub."""
    import lab
    from planner import SAMPLE, State

    state, files = State(lab.connect()), {}
    for path in state.window(POSITIONS):
        files.setdefault(path.split("/")[1], []).append(path)
    count = sum(state.files[p] // SAMPLE for paths in files.values() for p in paths)
    packed = io.BytesIO()
    with tarfile.open(fileobj=packed, mode="w:gz") as tar:
        for name in ("moredata.py", "designs.py", "harness.py", "hub.py"):
            tar.add(designs.LAB / name, name)
        content = json.dumps(files).encode()
        entry = tarfile.TarInfo("files.json")
        entry.size = len(content)
        tar.addfile(entry, io.BytesIO(content))
    designs.notebook(a)
    book = json.loads(Path(a.out).read_text())
    about, code = book["cells"]
    about["source"] = [
        f"# Shashki: the design centre+deep with {count / 1e6:.0f} million positions\n\n",
        "Training only, about two hours. Reads the lab's data, writes nothing to the hub.\n",
    ]
    lines = code["source"]
    at = next(i for i, line in enumerate(lines) if line.startswith("SOURCES = "))
    lines[at] = f"SOURCES = {base64.b64encode(packed.getvalue()).decode()!r}\n"
    text = "".join(lines)
    old = 'source + "/designs.py", "run", "--hub", HUB, '
    if text.count(old) != 1:
        raise SystemExit("the notebook of designs.py has changed")
    text = text.replace(old, 'source + "/moredata.py", "run", "--files", source + "/files.json", "--hub", HUB, ')
    code["source"] = text.splitlines(True)
    Path(a.out).write_text(json.dumps(book, indent=1))
    print({g: len(p) for g, p in files.items()}, f"{count:,} positions")


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    commands = parser.add_subparsers(dest="command", required=True)
    p = commands.add_parser("run")
    p.add_argument("--hub", required=True)
    p.add_argument("--files", required=True)
    p.add_argument("--out", required=True)
    p.add_argument("--hours", type=float, default=1.9)
    p = commands.add_parser("notebook")
    p.add_argument("--out", default=str(designs.LAB.parent / "local-training" / "moredata.ipynb"))
    args = parser.parse_args()
    globals()[args.command](args)
