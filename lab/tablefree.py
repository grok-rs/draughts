"""Isolated CPU bootstrap. Submit only sources. No Hub, pre-trained weights or tables."""
import argparse
import base64
import hashlib
import io
import json
import os
from pathlib import Path
import subprocess
import sys
import tarfile
import tempfile

HERE = Path(__file__).resolve().parent
NAME = 'shashki-tablefree'
# Newly generated records, search nodes, training seconds and hidden width.
ROUNDS = [(4_000_000, 3000, 600, 128), (8_000_000, 4000, 900, 256),
          (12_000_000, 5000, 1200, 256)]


def generate(binary, path, threads, generation, net):
    count, nodes, _, _ = ROUNDS[generation]
    cmd = [binary, 'generate', '--out', path, '--positions', count,
           '--threads', threads, '--nodes', nodes, '--seed', 71231 + generation,
           '--visited', 2, '--visited-nodes', 2000]
    if net is not None:
        cmd.extend(['--network', net])
    return list(map(str, cmd))


def run():
    import engine
    import harness
    import numpy as np
    if not os.environ.get('KAGGLE_KERNEL_RUN_TYPE') and not Path('/kaggle/working').is_dir():
        raise RuntimeError('Run on Kaggle')
    work = Path(tempfile.mkdtemp())
    programs = engine.Programs(work)
    threads = engine.cpus()
    manifest = work/'train.json'
    data = {}
    report = []
    net = None
    for g, (_, _, seconds, width) in enumerate(ROUNDS):
        path = work/f'games{g}.bin'
        cmd = generate(programs.selfplay, path, threads, g, net)
        print('Self-play',cmd,flush=True)
        subprocess.run(cmd, check=True)
        records = np.memmap(path, dtype=harness.RECORD, mode='r')
        held = work/f'held{g}.bin'
        records[-(len(records)//100):].tofile(held)
        print(harness.mixture(records), flush=True)
        data[str(g)] = [str(path)]
        manifest.write_text(json.dumps(data))
        candidate = Path(f'tablefree-{g+1}.bin').resolve()
        training = [sys.executable, '-u', HERE/'recipe.py', '--device','cpu',
                    '--data',manifest,'--out',candidate,'--seconds',str(seconds),
                    '--seed',str(931+g),'--set',f'HIDDEN={width}','--set','POWER=2.5',
                    '--set','VISITED_WEIGHT=0.5','--set','BATCH=4096']
        subprocess.run(training, env={**os.environ, 'OMP_NUM_THREADS':str(threads),
                                     'MKL_NUM_THREADS':str(threads)},check=True)
        result = harness.score(programs.selfplay, candidate, held)
        report.append(dict(generation=g+1, teacher=net.name if net else 'handcrafted',
                           tables=False, generation_command=cmd, training_command=list(map(str,training)),
                           records=len(records), sha256=hashlib.sha256(candidate.read_bytes()).hexdigest(),
                           validation=result))
        Path('lineage.json').write_text(json.dumps(report, indent=2))
        print('Generation',g+1,'loss',result['loss'],flush=True)
        net = candidate


def bundle():
    blob = io.BytesIO()
    with tarfile.open(fileobj=blob, mode='w:gz') as tar:
        def add(source):
            if source.is_symlink() or source.suffix not in ('.rs','.toml','.lock','.py'):
                raise ValueError(source)
            tar.add(source,arcname=str(source.relative_to(HERE.parent)),recursive=False)
        for crate in [HERE.parent/'shashki', HERE/'selfplay']:
            add(crate/'Cargo.toml')
            add(crate/'Cargo.lock')
            for source in sorted((crate/'src').rglob('*.rs')):
                add(source)
        for name in ['tablefree.py','engine.py','harness.py','recipe.py']:
            add(HERE/name)
    return blob.getvalue()


def submit():
    import lab
    owner = json.loads(lab.SETTINGS.read_text())['hub'].split('/')[0]
    code = 'BUNDLE = '+repr(base64.b64encode(bundle()))+'\n'+"""
import base64, io, subprocess, sys, tarfile, tempfile
source = tempfile.mkdtemp()
with tarfile.open(fileobj=io.BytesIO(base64.b64decode(BUNDLE)),mode='r:gz') as tar:
    tar.extractall(source,filter='data')
subprocess.run([sys.executable,'-u',source+'/lab/tablefree.py','--run'],check=True)
"""
    meta = dict(id=owner+'/'+NAME, title=NAME, code_file='run.py',language='python',
                kernel_type='script',is_private=True,enable_internet=True,enable_gpu=False)
    with tempfile.TemporaryDirectory() as folder:
        Path(folder,'run.py').write_text(code)
        Path(folder,'kernel-metadata.json').write_text(json.dumps(meta))
        print(lab.kaggle('kernels','push','-p',folder))


if __name__ == '__main__':
    parser = argparse.ArgumentParser(description=__doc__)
    action = parser.add_mutually_exclusive_group(required=True)
    action.add_argument('--run', action='store_true')
    action.add_argument('--submit', action='store_true')
    args = parser.parse_args()
    run() if args.run else submit()
