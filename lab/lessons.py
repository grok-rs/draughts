"""The lessons on endings that made both networks of champion 6. A new network needs them again.

    python lessons.py labels OUT                                       solves the endings; processors only, a quarter of an hour
    python lessons.py main BASE LABELS OUT --games FILES [--collection FILES]     the network that plays; 1.7 hours of a T4
    python lessons.py ends BASE LABELS OUT                             the second network, for endings alone; 50 minutes of a T4
    python lessons.py submit NAME [--processors] [--kernels ..] [--datasets ..] -- main ...     any of them, privately on Kaggle

BASE is a network file of the engine with the design of champion 6, or better its .design.npz with the weights before rounding, LABELS the folder that `labels` has written, OUT a folder.
All of them and FILES may be patterns in quotes, such as "/kaggle/input/**/games-*.bin". What `submit` sends has to be in the
work tree, not committed; its session finds the files of `--kernels` and `--datasets` in /kaggle/input.

`main` has two lessons, always beside ordinary positions with more than five pieces, three quarters of each batch:
  1. boards of up to 5 pieces, labelled by how near the next capture or man move is (`endnet.py`);
  2. how long lost endings last: boards labelled by the plies to the end of the game and by how easily a person slips, and
     pairs of moves of one position, whose difference counts as well.
Its ordinary positions are games of the engine, `--games`, their results corrected by the tables. With files of the big
collection, `--collection`, the games only give what that hardly has, 6 to 8 pieces.

`ends` is described in ends.py.
"""
import argparse
import glob
import json
import subprocess
import tempfile
from concurrent.futures import ThreadPoolExecutor
from pathlib import Path

import numpy as np

import designs
import endnet
import harness

HERE = Path(__file__).resolve().parent
SHAPE, LR, SHARE = (300, 75), 1e-4, .25  # of both lessons of `main`
PAIR_WEIGHT = .3
PIECE = 4_000_000  # positions of one file of the collection, every n-th


def call(*command):
    print(subprocess.run([str(c) for c in command], check=True, capture_output=True, text=True).stdout, end='', flush=True)


def find(pattern):
    found = sorted(glob.glob(str(pattern), recursive=True))
    if not found:
        raise SystemExit(f'nothing is called {pattern}')
    return [Path(f) for f in found]


def programs(work, pieces):
    """The engine, `selfplay` and `lessons` of lab/exam, and tables."""
    import engine
    built = engine.Programs(work, crates=(HERE/'selfplay', HERE/'exam'))
    built.lessons = built.selfplay.with_name('lessons')
    built.build_tables(pieces)
    return built


def labels(built, out, pieces=5, teacher=100, boards=9_000_000, pairs=3_000_000, per_million=1_000_000, families=8_000_000):
    """Everything that `main` and `ends` learn from, with the numbers of champion 6."""
    (out/'ends').mkdir(parents=True, exist_ok=True)
    near = out/'near.bin', out/'near-held.bin'
    call(built.selfplay, 'teacher', built.tables, *near, 38191, teacher, '--distance', '--pieces', pieces)
    call(built.lessons, 'lost', built.tables, *near, out, boards, pairs)
    call(built.lessons, 'ends', pieces, out/'ends', per_million, families)


class Steps:
    """In place of `harness.Clock`: progress by steps."""

    def __init__(self, steps):
        self.steps, self.done = steps, -1

    def progress(self):
        self.done += 1
        return min(self.done/self.steps, 1.)


def ordinary(built, games, collection, work):
    """The positions that are no lesson, in files for `harness.Data`. Endings that the tables label are left out."""
    def corrected(i, file):  # files of several sessions may have the same name
        to = work/f'games-{i}.bin'
        call(built.selfplay, 'repair', built.tables, file, to)
        rows = np.fromfile(to, harness.RECORD)
        pieces = harness.piece_counts(rows)
        rows[(pieces > 5) & (pieces < (9 if collection else 25))].tofile(to)
        return str(to)

    def collected(i, file):
        import zstandard
        planes = np.frombuffer(zstandard.ZstdDecompressor().decompress(file.read_bytes()), np.uint8).reshape(16, -1)
        # Sorted by board: every n-th row, not a stretch of them.
        planes = planes[:, ::max(1, round(planes.shape[1]/PIECE))]
        to = work/f'collection-{i}.bin'
        np.ascontiguousarray(planes.T).tofile(to)
        return str(to)

    with ThreadPoolExecutor(3) as pool:
        groups = [list(pool.map(corrected, range(len(games)), games)), list(pool.map(collected, range(len(collection)), collection))]
    # Two groups, as their scores may come from searches of different depth: each has its own unit.
    (work/'data.json').write_text(json.dumps({str(i): files for i, files in enumerate(groups) if files}))
    return work/'data.json'


def lost_endings(folder, device):
    """The boards of lesson 2 for `endnet.teach`: half of any ending, the rest of those where the defence was weak, and half
    of these are pairs."""
    import torch
    parts = [np.fromfile(folder/f'{name}.bin', harness.RECORD) for name in ('all', 'lost', 'pairs')]
    everything = np.concatenate(parts)
    fields = [torch.from_numpy(everything[k].astype(np.int32)) for k in ('white', 'black', 'kings')]
    logits = torch.from_numpy(everything['score'].astype(np.float32)/100).to(device)
    some, weak, pairs = map(len, parts)

    def draw(n):
        m = n//8
        any_of = lambda size, count: torch.randint(size, (count,), device=device)
        first = some + weak + 2*any_of(pairs//2, m)
        return torch.cat([any_of(some, n//2), some + any_of(weak, n//2 - 2*m), first, first + 1])

    def order(found, pick):
        m = len(pick)//8
        difference = lambda x: x[-2*m:-m] - x[-m:]
        return PAIR_WEIGHT*torch.nn.functional.smooth_l1_loss(difference(found), difference(logits[pick]), reduction='sum')

    return (fields, torch.sigmoid(logits)), draw, order


def teach(built, base, folder, out, games, collection=(), steps=(23_600, 14_000), device='cuda'):
    """Both lessons for the network that plays: `first.bin` and `main.bin` in `out`."""
    import torch
    out.mkdir(parents=True, exist_ok=True)
    with tempfile.TemporaryDirectory() as work:
        torch.manual_seed(719)
        data = harness.Data(ordinary(built, games, collection, Path(work)), device, searches=True)
    recipe, group = endnet.student(base, LR, device)
    endnet.teach(recipe, group, endnet.examples(folder/'near.bin', *SHAPE), data, 0, SHARE, device, Steps(steps[0]))
    first = endnet.export(group, out/'first.bin')
    torch.manual_seed(823)
    recipe, group = endnet.student(first.with_suffix('.design.npz'), LR, device)  # not rounded in between
    exact, draw, order = lost_endings(folder, device)
    endnet.teach(recipe, group, exact, data, 0, SHARE, device, Steps(steps[1]), draw, order)
    endnet.export(group, out/'main.bin')
    if Path(base).suffix == '.npz':
        designs.engine_file(base, base := out/'base.bin')
    report = {Path(net).name: held_out(built.selfplay, net, folder) for net in (base, first, out/'main.bin')}
    (out/'main.json').write_text(json.dumps(report, indent=1))
    print(json.dumps(report, indent=1), flush=True)


def held_out(selfplay, network, folder):
    """Errors on boards that no network learned from, and how often the better of two moves has the higher value."""
    found = {}
    for name in ('held', 'lost-held', 'pairs-held'):
        score = np.fromfile(folder/f'{name}.bin', harness.RECORD)['score'].astype(float)
        value = harness.evaluations(selfplay, network, folder/f'{name}.bin').astype(float)
        found[name] = float(np.square(harness.sigmoid(value/100) - harness.sigmoid(score/100)).mean())
    gap, by_value = score[::2] - score[1::2], value[::2] - value[1::2]
    for least in (5, 20):
        far = np.abs(gap) >= least
        found[f'right order, {least} points apart'] = float(np.where(by_value == 0, .5, by_value*gap > 0)[far].mean())
    return found


def command_line():
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    commands = parser.add_subparsers(dest='command', required=True)
    commands.add_parser('labels').add_argument('out', type=Path)
    for name in ('main', 'ends'):
        p = commands.add_parser(name)
        p.add_argument('base')
        p.add_argument('labels')
        p.add_argument('out', type=Path)
        if name == 'main':
            p.add_argument('--games', nargs='+', required=True)
            p.add_argument('--collection', nargs='+', default=[])
    p = commands.add_parser('submit')
    p.add_argument('name')
    p.add_argument('--processors', action='store_true', help='no graphics card')
    p.add_argument('--kernels', nargs='+', default=[], help='sessions whose output is the input')
    p.add_argument('--datasets', nargs='+', default=[])
    p.add_argument('arguments', nargs='+', help='after --: what the session runs')
    a = parser.parse_args()
    if a.command == 'submit':
        return endnet.push(a.name, ['lessons.py', *a.arguments], not a.processors, a.kernels, a.datasets)
    if a.command == 'ends':
        import ends
        return ends.teach(find(a.base)[0], find(a.labels)[0]/'ends', a.out)
    with tempfile.TemporaryDirectory() as work:
        built = programs(work, 5)
        if a.command == 'labels':
            return labels(built, a.out)
        files = [[f for pattern in patterns for f in find(pattern)] for patterns in (a.games, a.collection)]
        teach(built, find(a.base)[0], find(a.labels)[0], a.out, *files)


if __name__ == '__main__':
    command_line()
