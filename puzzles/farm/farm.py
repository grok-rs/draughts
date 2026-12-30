"""Private Kaggle job on processors: puzzles for the collection, for hours.

    python farm.py --submit 1        the first session, eleven hours on 4 processors
    python farm.py --submit 2        goes on from what the first one has written, and so on
    python farm.py --run             what a session does; only on Kaggle
    python farm.py --smoke FOLDER    every step in miniature, two minutes, on any machine

A session writes `new.jsonl`: the collection, and after it every new puzzle as soon as it is proved, with a name and not
yet with a number. It works in shifts of half an hour, each with another seed. `shifts.jsonl` has a line for each, written
before it begins: what stops one costs only that shift, and a session that is started again in the same folder goes on with
the next. `new.jsonl.roots` has the zugzwangs from which quiet play has gone back, so that the next shifts take others. A session
that Kaggle ends leaves no output, so it finishes before that.

Then `puzzles join puzzles/collection.jsonl new.jsonl --network FILE` proves the puzzles that are wanted once more and takes them into the
collection.

It needs only the sources, which travel in the script, and champion 6, which is public: no hub, no secret.
"""
import argparse
import base64
import hashlib
import io
import json
import shutil
import subprocess
import sys
import tarfile
import tempfile
import time
import urllib.request
from pathlib import Path

HERE = Path(__file__).resolve().parent
ROOT = HERE.parent.parent
sys.path.insert(0, str(ROOT/'lab'))
import engine

NAME = 'shashki-puzzles'
RELEASE = json.loads((ROOT/'play/wasm/release.json').read_text())
KAGGLE = Path('/kaggle/working')
# Kaggle ends a session after 12 hours. The tables of six pieces take 2.6 GB and some minutes.
FULL = dict(hours=11.0, shift=30, pieces=6)
SMOKE = dict(hours=0.03, shift=0.4, pieces=4)
# Every puzzle is written while a type has fewer families than this. The choice comes later, with `join`.
FLOOR = 3000
# Hard puzzles are rare and come from other shares of the time. With a low floor only they are kept once there are enough of a type.
HARD = ['--hard', 0.1, '--quiet', 0.9, '--floor', 10]


def options(seed):
    """Five shifts in a row look for hard puzzles, the sixth for puzzles of every type."""
    return HARD if seed % 6 else ['--floor', FLOOR]


def begin(out, given):
    """The files of the session: as they are, or those of the session before, or the collection and no shifts."""
    new, shifts = out/'new.jsonl', out/'shifts.jsonl'
    if not new.exists():
        before = next(iter(given.rglob(new.name)), None)
        # A session whose build failed has no shifts.
        for file in (shifts, new.with_name(new.name + '.roots')) if before else ():
            if before.with_name(file.name).exists():
                shutil.copyfile(before.with_name(file.name), file)
        # Under another name first, so that half a file is never taken for a whole one.
        shutil.copyfile(before or ROOT/'puzzles/collection.jsonl', out/'copy')
        (out/'copy').rename(new)
    return new, shifts


def count(path):
    return path.read_bytes().count(b'\n') if path.exists() else 0


def run(out, given, plan):
    end = time.time() + 3600*plan['hours']
    new, shifts = begin(out, given)
    with tempfile.TemporaryDirectory() as work:
        network = Path(work, 'champion6.bin')
        urllib.request.urlretrieve(f"{RELEASE['public']}/{network.name}", network)
        if hashlib.sha256(network.read_bytes()).hexdigest() != RELEASE['network_sha256']:
            raise RuntimeError('this is not champion 6')
        programs = engine.Programs(work, [ROOT/'puzzles'])
        programs.build_tables(plan['pieces'])
        failures = 0
        # A shift shorter than half of one is not worth it, and three failures in a row are no accident.
        while (left := (end - time.time())/60) > plan['shift']/2 and failures < 3:
            seed, before = count(shifts) + 1, count(new)
            with shifts.open('a') as log:
                log.write(json.dumps(dict(seed=seed, puzzles=before, at=round(time.time()))) + '\n')
            command = [programs.shashki.with_name('puzzles'), 'fill', '--out', new, '--seed', seed, '--threads', engine.cpus(),
                       '--minutes', min(plan['shift'], left), *options(seed), '--tables', programs.tables, '--network', network]
            status = subprocess.run([str(c) for c in command]).returncode
            failures = failures + 1 if status else 0
            print(f'shift {seed}: {count(new) - before} new, {count(new)} in all, status {status}', flush=True)
        if not shifts.exists():
            raise RuntimeError('the build took all the time, and there was no shift')
        # Not an error, with which Kaggle could throw away what the shifts before have found.
        print('STOPPED: three shifts in a row failed' if failures == 3 else 'the time is up', flush=True)


def bundle():
    """The sources, and nothing else: no tables, no networks."""
    blob = io.BytesIO()
    crates = [ROOT/'shashki', ROOT/'puzzles']
    files = [crate/name for crate in crates for name in ('Cargo.toml', 'Cargo.lock')]
    files += [source for crate in crates for source in sorted((crate/'src').rglob('*.rs'))]
    files += [ROOT/'puzzles/collection.jsonl', ROOT/'play/wasm/release.json', ROOT/'lab/engine.py', HERE/'farm.py']
    with tarfile.open(fileobj=blob, mode='w:gz') as tar:
        for file in files:
            if file.is_symlink():
                raise ValueError(f'{file} is a link')
            tar.add(file, arcname=str(file.relative_to(ROOT)), recursive=False)
    return blob.getvalue()


def submit(session):
    import lab
    owner = json.loads(lab.SETTINGS.read_text())['hub'].split('/')[0]
    code = 'BUNDLE = '+repr(base64.b64encode(bundle()))+'\n'+"""
import base64, io, subprocess, sys, tarfile, tempfile
source = tempfile.mkdtemp()
with tarfile.open(fileobj=io.BytesIO(base64.b64decode(BUNDLE)), mode='r:gz') as tar:
    tar.extractall(source, filter='data')
subprocess.run([sys.executable, '-u', source+'/puzzles/farm/farm.py', '--run'], check=True)
"""
    name = f'{NAME}-{session}'
    meta = dict(id=owner+'/'+name, title=name, code_file='run.py', language='python',
                kernel_type='script', is_private=True, enable_internet=True, enable_gpu=False,
                kernel_sources=[f'{owner}/{NAME}-{session - 1}'] if session > 1 else [])
    with tempfile.TemporaryDirectory() as folder:
        Path(folder, 'run.py').write_text(code)
        Path(folder, 'kernel-metadata.json').write_text(json.dumps(meta))
        print(lab.kaggle('kernels', 'push', '-p', folder))


if __name__ == '__main__':
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    action = parser.add_mutually_exclusive_group(required=True)
    action.add_argument('--submit', type=int, metavar='SESSION')
    action.add_argument('--run', action='store_true')
    action.add_argument('--smoke', type=Path, metavar='FOLDER')
    args = parser.parse_args()
    if args.submit:
        submit(args.submit)
    elif args.smoke:
        args.smoke.mkdir(parents=True, exist_ok=True)
        run(args.smoke.resolve(), args.smoke.resolve()/'given', SMOKE)
    elif KAGGLE.is_dir():
        run(KAGGLE, Path('/kaggle/input'), FULL)
    else:
        raise SystemExit('It takes all processors for hours: only on Kaggle')
