"""The deep network of `designs.py` as an experiment of the lab: the recipe in use, with a setting DESIGN.

    python deepnet.py source            the recipe that would be queued, on standard output; reads the hub
    python deepnet.py queue             queue it as an experiment with --play; writes to the hub
    python deepnet.py queue --loss      the same, judged by the loss first

Candidates for the champion get the design from the lab's own settings, without an experiment: give each of the
`variants` a DESIGN, one variant for each GPU, and see `design_seconds` and what follows it in planner.py.

    python lab.py config variants '[{"HIDDEN": 256, "DESIGN": "centre+deep"}, {"HIDDEN": 256, "DESIGN": "centre+deep"}]'

Before queueing, `python lab.py push`, and let the sessions that began before it end: they would run the recipe with
sources that lack this file and an engine that cannot read SHNN0002. `queue` checks both.

`source_for` adds to the recipe in use one setting, DESIGN, and a hook that calls `install`. With DESIGN "" for all
members, which is its value in SETTINGS, the recipe is the one in use: `install` hands its own Group back unchanged.
With "centre+deep" (or "deeper") a member is the network of that name in `designs.py`: output and first-layer weights
chosen by which of seven central squares the opponent holds, then 32 units and a stack of four small layers. Its file
is SHNN0002, written by `designs.engine_file`; the engine reads both kinds.

DESIGN is not in SHARED. Members without a design can train in the same group: they get the added weights too, but
those stay zero, so that they compute, learn and export (SHNN0001) as the recipe in use would. So an experiment has
its twins, trained on the same batches for the same number of steps. All members of such a group pay for the deep
layers: on a T4, designs.py measured 24.5 steps a second for two members of width 256, against about 200 for the plain
network (kings, which costs nothing) and 149 for `centre` alone. Within the lab's `experiment_seconds` a group of
deep members therefore makes about a tenth of the steps of the recipe in use, and so do its twins.

The match then plays these networks against those of the recipe in use, trained alone in the same time. That is the
lab's rule: equal training time, equal time per move.
"""

import argparse
import io
import json
import sys
import tarfile
import time
from pathlib import Path

import numpy as np

import designs
import harness
from harness import BUCKETS, OUTPUT_LIMIT, QA, QB

BASE = "r0004-b0002"  # the recipe in use that `source_for` was written for
CHOICES = ("deeper", "centre+deep")  # the designs the engine can play
DESIGN = "centre+deep"
TITLE = "Deep network: centre+deep of designs.py (SHNN0002)"
# What the engine checks when it loads a file: no sum of an output row may overflow 32 bits (nnue.rs, validate).
OUTPUT_SUM = (2**31 - 1) // (QA * QA)
# The engine adds the first-layer weights of the bucket and of the centre in 8 bits, with saturation (deep.rs, read).
# Training keeps the sum within this, so that the engine computes what was trained.
FIRST_LIMIT = designs.WEIGHT_LIMIT

SETTING = '    "DESIGN": "",  # "centre+deep" or "deeper": a network of designs.py, see deepnet.py\n'
HOOK = '    import deepnet\n\n    deepnet.install(globals())\n'
PATCHES = [
    ("SETTINGS = {\n", "SETTINGS = {\n" + SETTING),
    ('if __name__ == "__main__":\n    main()', 'if __name__ == "__main__":\n' + HOOK + "    main()"),
]


def source_for(source):
    """The recipe `source` with the setting DESIGN."""
    for old, new in PATCHES:
        if source.count(old) != 1:
            raise ValueError(f"unexpected recipe at {old!r}")
        source = source.replace(old, new)
    compile(source, "deepnet", "exec")
    return source


def plan_of(name, width):
    if name not in CHOICES:
        raise SystemExit(f"DESIGN must be one of {('', *CHOICES)}, not {name!r}")
    return {**designs.DESIGNS[name], "width": width}


def install(recipe):
    """Makes the recipe's Group train designs. `recipe`: the namespace of the recipe, as `globals()` gives it."""
    plain, plain_value = recipe["Group"], recipe["value"]

    class Group:
        def __new__(cls, members, device):
            names = {c.get("DESIGN") or "" for _, c in members} - {""}
            if not names:
                recipe["value"] = plain_value
                return plain(members, device)
            if len(names) > 1:
                raise SystemExit(f"one design in a group, not {sorted(names)}")
            plan = plan_of(names.pop(), members[0][1]["HIDDEN"])
            if any(c["ROUND"] for _, c in members):
                raise SystemExit("ROUND and DESIGN cannot be combined: the design is trained without rounding")
            recipe["value"] = lambda weights, rounding, views, k: designs.forward(plan, weights, views, k)
            return design_group(plain, plan)(members, device)

    recipe["Group"] = Group


def design_group(plain, plan):
    """A Group of the recipe that also has the weights of `plan`, for the members with a design."""
    import torch

    class Group(plain):
        def __init__(self, members, device):
            super().__init__(members, device)
            self.plan = plan
            self.designed = [bool(c.get("DESIGN")) for _, c in members]
            # Members without the design keep the added weights at zero: they are then the plain network, in their
            # values and in their gradients.
            self.keep = torch.tensor(self.designed, device=device).float()[:, None, None]
            single = [designs.extras(plan, seed) for seed, _ in members]
            self.names = list(single[0])
            assert self.names == designs.extras_names(plan)
            extra = [(torch.stack([s[n] for s in single]).to(device) * self.keep).requires_grad_() for n in self.names]
            self.fit_first(extra)
            self.weights += extra
            for moments in (self.mean, self.square):
                moments += [torch.zeros_like(w) for w in extra]
            self.average += [w.detach().clone() for w in extra]
            less = designs.CENTRE_LIMIT if plan["centre"] else 0.0
            self.output_limit = (OUTPUT_LIMIT - less * self.keep).to(device)

        def fit_first(self, extra):
            """Keeps the first-layer weights of bucket and centre together within what the engine adds up."""
            if not self.plan["centre"]:
                return
            w = dict(zip(self.names, extra))
            units, inputs = self.plan["units"], 2 * self.width
            before = w["before"].detach().reshape(len(self.designed), inputs, BUCKETS, units)
            low, high = -FIRST_LIMIT - before.amin(2, keepdim=True), FIRST_LIMIT - before.amax(2, keepdim=True)
            centre = w["before centre"].detach().view(len(self.designed), inputs, designs.HELD, units)
            centre.copy_(torch.minimum(torch.maximum(centre, low), high))

        @torch.no_grad()
        def step(self, progress, batch):
            everything = self.weights
            self.weights = everything[:4]
            super().step(progress, batch)  # zips, so it leaves the moments of the others alone
            self.weights = everything
            output = everything[2]
            output.copy_(torch.minimum(torch.maximum(output, -self.output_limit), self.output_limit))
            # The rest as in designs.py.
            rate = self.lr * (self.lr_end / self.lr) ** progress
            decay = 1 - rate * self.weight_decay
            rate = rate / (1 - 0.9**self.steps)
            for name, w, mean, square in zip(self.names, self.weights[4:], self.mean[4:], self.square[4:]):
                gradient = w.grad / batch
                mean.lerp_(gradient, 0.1)
                square.lerp_(gradient * gradient, 0.001)
                w.mul_(decay).sub_(rate * mean / ((square / (1 - 0.999**self.steps)).sqrt() + 1e-8))
                w.grad = None
                if name in designs.LIMITS:
                    w.clamp_(-designs.LIMITS[name], designs.LIMITS[name])
                w.mul_(self.keep)
            self.fit_first(self.weights[4:])

        def export(self, paths):
            """SHNN0001 by `harness.export` for members without the design, SHNN0002 for the others."""
            plain_ones = [i for i, d in enumerate(self.designed) if not d]
            if plain_ones:
                whole, self.average = self.average, [w[plain_ones] for w in self.average[:4]]
                try:
                    super().export([paths[i] for i in plain_ones])
                finally:
                    self.average = whole
            weights = [w.detach().cpu().numpy() for w in self.average]
            for i, path in enumerate(paths):
                if not self.designed[i]:
                    continue
                exact = Path(path).with_suffix(".design.npz")
                np.savez(exact, *(x[i] for x in weights), plan=json.dumps(self.plan))
                try:
                    engine_file(exact, path)
                except ValueError as e:  # settings that diverged; the others are still good
                    print(f"network {i}: {e}", flush=True)

    return Group


def engine_file(exact, out):
    """`designs.engine_file`, refusing what the engine would refuse to load."""
    with np.load(exact) as f:
        plan = json.loads(str(f["plan"]))
        output = np.rint(f["arr_2"].astype(np.float64) * QB)  # (2 * width, BUCKETS)
        centre = None
        if plan["centre"]:
            names = ["columns", "bias", "output", "output bias", *designs.extras_names(plan)]
            centre = np.rint(f[f"arr_{names.index('centre')}"].astype(np.float64) * QB)  # (2 * width, HELD)
    if np.abs(output).max(initial=0) > OUTPUT_LIMIT * QB:
        raise ValueError("output weights exceed OUTPUT_LIMIT")
    sums = np.abs(output).sum(0)
    if centre is not None:
        both = output[:, :, None] + centre[:, None, :]
        if np.abs(both).max() > OUTPUT_LIMIT * QB:
            raise ValueError("output and centre weights together exceed OUTPUT_LIMIT")
        sums = np.abs(both).sum(0)
    if sums.max() > OUTPUT_SUM:
        raise ValueError("output weights are so large in sum that the engine could overflow")
    designs.engine_file(exact, out)


# Commands.


def bundled(hub):
    """Whether sessions get what this needs: this file, designs.py and an engine that reads SHNN0002."""
    with tarfile.open(fileobj=io.BytesIO(Path(hub.fetch("code/bundle.tar.gz")).read_bytes())) as tar:
        names = set(tar.getnames())
    needed = {"lab/deepnet.py", "lab/designs.py", "shashki/src/eval/deep.rs"}
    return needed <= names, sorted(needed - names)


def pushed(hub):
    """When the sources on the hub were uploaded, in seconds since 1970."""
    if hasattr(hub, "api"):
        (info,) = hub.api.get_paths_info(paths=["code/bundle.tar.gz"], expand=True, **hub.repo)
        return info.last_commit.date.timestamp()
    return Path(hub.fetch("code/bundle.tar.gz")).stat().st_mtime


def older_sessions(state, since, now=None):
    """Sessions that began before `since` and may still run. They have the old sources: the recipe fails there,
    and an experiment with a failed seed is `crashed` for good."""
    now = now or time.time()
    found = []
    for name, session in state.sessions.items():
        last = max((w.end for w in state.work if w.session == name), default=session["start"])
        # Kaggle ends a session after 12 hours; one that did nothing for an hour has ended before.
        if session["start"] < since and session["start"] > now - 12.5 * 3600 and last > now - 3600:
            found.append(name)
    return found


def source(hub):
    from planner import State

    state = State(hub)
    sys.stdout.write(source_for(state.source(BASE).decode()))


def queue(hub, play=True, hidden=None, anyway=False):
    from planner import State, new_experiment

    state = State(hub)
    if state.baseline() != BASE:
        raise SystemExit(f"the baseline is {state.baseline()}, not {BASE}: review `source_for` before queueing")
    good, missing = bundled(hub)
    if not good:
        raise SystemExit(f"the sources on the hub lack {missing}: `python lab.py push` first")
    if (old := older_sessions(state, pushed(hub))) and not anyway:
        raise SystemExit(f"sessions {', '.join(old)} began before the sources were pushed and may still run: wait for "
                         "their end (`python lab.py status`), or pass --anyway if they have ended")
    if any(state.meta(e)["title"] == TITLE and state.meta(e)["baseline"] == BASE for e in state.experiments()):
        raise SystemExit("already queued")
    text = source_for(state.source(BASE).decode()).encode()
    settings = {**state.meta(BASE)["set"], "DESIGN": DESIGN}
    if hidden:
        settings["HIDDEN"] = hidden  # in SHARED: then there are no twins
    print(new_experiment(hub, state, text, TITLE, settings, play=play))


if __name__ == "__main__":
    import lab

    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    parser.add_argument("command", choices=("source", "queue"))
    parser.add_argument("--loss", action="store_true", help="judge by the loss first, without --play")
    parser.add_argument("--hidden", type=int, help="width; other than the recipe's, the experiment has no twins")
    parser.add_argument("--anyway", action="store_true", help="even if sessions with older sources seem to run")
    a = parser.parse_args()
    if a.command == "source":
        source(lab.connect())
    else:
        queue(lab.connect(), play=not a.loss, hidden=a.hidden, anyway=a.anyway)
