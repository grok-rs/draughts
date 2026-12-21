import json
import os
import sys
from pathlib import Path

import numpy as np
import pytest

import calibrate
import harness

torch = pytest.importorskip('torch')
pytestmark = pytest.mark.skipif('RECIPE4' not in os.environ, reason='requires the frozen recipe')


def load(patched=True):
    source = Path(os.environ['RECIPE4']).read_text()
    env = {'__name__': 'test'}
    exec(calibrate.source_for(source) if patched else source, env)
    return env


def boards(count, n, random):
    """Boards with `count` men, half of them White's."""
    squares = np.argsort(random.random((n, 32)), 1)[:, :count]
    bits = np.uint32(1) << squares.astype(np.uint32)
    half = count // 2
    return bits[:, :half].sum(1, dtype=np.uint32), bits[:, half:].sum(1, dtype=np.uint32)


def records(scales, n=40_000):
    """Games whose results follow the scale of their number of pieces, and as many positions from searches."""
    random, parts = np.random.default_rng(3), []
    for count, scale in scales.items():
        r = np.zeros(n, harness.RECORD)
        r['white'], r['black'] = boards(count, n, random)
        r['score'] = random.integers(-200, 200, n)
        r['result'] = np.where(random.random(n) < harness.sigmoid(r['score'] / scale), 1, -1)
        r['visited'] = np.arange(n) % 2
        r['result'][r['visited'] == 1] = 0
        parts.append(r)
    r = np.concatenate(parts)
    random.shuffle(r)
    return r


def test_twin_is_unchanged_and_searches_follow_the_new_scale():
    env, base = load(), load(False)
    env['PHASES'][:] = 0.5
    batch = (torch.tensor([15, 15, 31, 15]), torch.tensor([240, 496, 224, 240]), torch.zeros(4, dtype=torch.long),
             torch.tensor([.4, 1., .6, .95]), torch.tensor([0., 1., .6, 1.]), torch.tensor([False, True, True, False]))
    settings = dict(env['SETTINGS'], POWER=2.5, VISITED_WEIGHT=.5)
    g = env['Group']([(7, settings), (7, {**settings, 'PHASE_UNITS': 1})], 'cpu')
    loss = env['losses'](g.weights, *g.about, *env['inputs'](batch))
    loss.sum().backward()
    assert all(torch.isfinite(w.grad).all() for w in g.weights)
    ref = base['Group']([(7, {k: v for k, v in settings.items() if k != 'PHASE_UNITS'})], 'cpu')
    assert torch.equal(loss[:1], base['losses'](ref.weights, *ref.about, *base['inputs'](batch)))
    # By hand: both parts of the target of a position from a search move.
    scaled = torch.sigmoid(torch.logit(batch[3], 1e-6) * 0.5)
    points = torch.where(batch[5], scaled, batch[4])
    by_hand = (*batch[:3], scaled, points, batch[5])
    assert torch.allclose(loss[1:], base['losses'](ref.weights, *ref.about, *base['inputs'](by_hand)))


def test_whole_program_finds_the_scales(tmp_path, monkeypatch, capsys):
    """Everything but the training: the clock is over at once."""
    records({7: 120, 8: 60, 4: 200}).tofile(tmp_path / 'a.bin')
    (tmp_path / 'data.json').write_text(json.dumps({'3': [str(tmp_path / 'a.bin')]}))
    members = [{'seed': 0, 'set': {'HIDDEN': 64, 'BATCH': 256, 'POWER': 2.5, 'VISITED_WEIGHT': .5, 'PHASE_UNITS': x},
                'out': str(tmp_path / f'{x}.bin')} for x in (1, 0)]
    (tmp_path / 'members.json').write_text(json.dumps(members))
    monkeypatch.setattr(harness.Clock, 'progress', lambda self: 1.0)
    monkeypatch.setattr(sys, 'argv', ['recipe', '--data', str(tmp_path / 'data.json'), '--members',
                                      str(tmp_path / 'members.json'), '--seconds', '1', '--device', 'cpu'])
    env = load()
    env['main']()
    phases = env['PHASES'].tolist()
    assert phases[7] / phases[8] == pytest.approx(0.5, rel=0.1)
    assert phases[4] == 1 and phases[12] == 1
    assert all((tmp_path / f'{x}.bin').is_file() for x in (0, 1))
