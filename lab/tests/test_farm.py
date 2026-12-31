import io
import json
import sys
import tarfile
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent.parent
sys.path.insert(0, str(ROOT/'puzzles/farm'))
import farm


def test_only_sources_and_the_collection_travel():
    with tarfile.open(fileobj=io.BytesIO(farm.bundle())) as tar:
        names = tar.getnames()
    assert {'puzzles/farm/farm.py', 'puzzles/src/fill.rs', 'shashki/src/lib.rs', 'lab/engine.py'} < set(names)
    data = {name for name in names if Path(name).suffix not in ('.py', '.rs', '.lock', '.toml')}
    assert data == {'puzzles/collection.jsonl', 'play/wasm/release.json'}


def test_a_session_goes_on_from_the_one_before(tmp_path):
    first, given, second = tmp_path/'first', tmp_path/'given', tmp_path/'second'
    for folder in (first, given/'shashki-puzzles-1', second):
        folder.mkdir(parents=True)
    new, shifts = farm.begin(first, given/'nothing')
    assert new.read_bytes() == (ROOT/'puzzles/collection.jsonl').read_bytes() and farm.count(shifts) == 0
    # What is there stays, also when the session is started again.
    new.write_text('{"id": "1"}\n')
    shifts.write_text(json.dumps({'seed': 1}) + '\n')
    # The zugzwangs that were used, which `puzzles fill` writes beside the puzzles.
    (first/'new.jsonl.roots').write_text('B:Wf6:Bh6,h8\n')
    assert farm.count(farm.begin(first, given)[0]) == 1
    for file in (new, shifts, first/'new.jsonl.roots'):
        (given/'shashki-puzzles-1'/file.name).write_bytes(file.read_bytes())
    new, shifts = farm.begin(second, given)
    assert (farm.count(new), farm.count(shifts), farm.count(second/'new.jsonl.roots')) == (1, 1, 1)
    # The session before had not come to its first shift.
    (given/'shashki-puzzles-1'/shifts.name).unlink()
    third = tmp_path/'third'
    third.mkdir()
    new, shifts = farm.begin(third, given)
    assert (farm.count(new), farm.count(shifts)) == (1, 0)


def test_most_shifts_look_for_hard_puzzles_and_some_for_every_type():
    hard = [farm.options(seed) == farm.HARD for seed in range(1, 13)]
    assert hard == [True] * 5 + [False] + [True] * 5 + [False]
