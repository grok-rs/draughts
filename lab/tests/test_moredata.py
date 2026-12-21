import json
import sys
from pathlib import Path

import numpy as np

sys.path.insert(0, str(Path(__file__).resolve().parents[1]))
import designs
import harness
import moredata


def records(n, seed):
    random, r = np.random.default_rng(seed), np.zeros(n, harness.RECORD)
    for name in ("white", "black", "kings"):
        r[name] = random.integers(0, 2**32, n, dtype=np.uint64)
    return r


def test_unseen_drops_known_boards_only(tmp_path):
    a, b = records(100, 1), records(50, 2)
    a.tofile(tmp_path / "holdout")
    known = np.concatenate([b, a[:30]])
    known["score"] = 7  # another score, the same board
    known.tofile(tmp_path / "data")
    assert moredata.unseen(tmp_path / "holdout", [tmp_path / "data"], tmp_path / "out") == (100, 70)
    assert np.fromfile(tmp_path / "out", harness.RECORD).tobytes() == a[30:].tobytes()


def test_steps_fit_into_the_time():
    assert moredata.steps_for([24.5, 170], 1e6) == moredata.STEPS
    steps = moredata.steps_for([10, 100], moredata.RESERVE + 6000)
    assert steps % 20 == 0 and 5900 < steps / 10 + steps / 100 <= 6000


def test_groups_are_the_design_and_its_twins():
    names = [m for g in moredata.GROUPS for m in g]
    assert sorted(names) == sorted((n, s) for n in (moredata.DEEP, designs.BASE) for s in range(4))
    assert all(len({n for n, _ in g}) == 1 for g in moredata.GROUPS)
    assert json.dumps(designs.DESIGNS[moredata.DEEP])
