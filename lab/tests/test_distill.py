
import pytest

import distill

torch = pytest.importorskip("torch")
import numpy as np
import harness


def test_exact_probabilities(tmp_path):
    rows = np.zeros(3, dtype=harness.RECORD)
    rows['result'] = [-1,0,1]
    rows['white'] = [1,2,4]
    rows['black'] = [8,16,32]
    path = tmp_path/'examples'
    rows.tofile(path)
    fields, target = distill.examples(path)
    assert target.tolist() == [0,.5,1]
    assert fields[0].tolist() == [1,2,4]


def test_warm_start_and_gradient(tmp_path, monkeypatch):
    ref = distill.HERE.parent/'shashki/nets/champion4.bin'
    if not ref.exists():
        pytest.skip('requires private network')
    group = distill.student(ref,.0002)
    out = tmp_path/'warm.bin'
    group.export([out])
    assert out.read_bytes() == ref.read_bytes()
    data = type('Mock', (), {})()
    data.size = 8
    data.visited = torch.arange(8) % 2 == 0
    fields = [torch.full((8,),i,dtype=torch.int32) for i in [15,240,0]]
    y = torch.full((8,),.5)
    data.batch = lambda i: tuple(x[i] for x in [*fields,y,y])
    times = iter([0.,1.])
    monkeypatch.setattr(harness.Clock,'progress',lambda self: next(times))
    distill.teach(group,(fields,torch.ones(8)),data,1,.25)
    assert group.steps == 1
    assert all(torch.isfinite(w).all() for w in group.weights)
    assert any(torch.count_nonzero(x) > 0 for x in group.mean)
