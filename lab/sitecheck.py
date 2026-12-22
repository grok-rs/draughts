"""Does the website's Endgame option cost strength anywhere? A private Kaggle session on processors.

    python sitecheck.py --submit --smoke     every step in miniature, a few minutes
    python sitecheck.py --submit             about 3 hours, no GPU
    python sitecheck.py --submit --live      the same against the engine now on the website
    python sitecheck.py --submit --student endnet-400-100.bin    a network of the endnet run against champion 5
    python sitecheck.py --submit --duel A.bin B.bin   two network files of this computer, sent as a private dataset

Champion 5 (downloaded from its public page, checked by SHA-256) plays itself as on the website: fixed nodes, 4 MiB
hash, no tables, one side with `Endgame` on (principles and the fading of scores under the quiet-move clock), the
other with it off. Paired openings with colours reversed. Built from the sources it carries, so it needs no secret.
"""
import argparse
import base64
import io
import json
import re
import subprocess
import sys
import tarfile
import tempfile
from pathlib import Path

HERE = Path(__file__).resolve().parent
NAME = 'shashki-sitecheck'
PIN = 'b1ae29b0ff3890d62771aab007e907536f181e847b1108b71a48e6aaafb4c001'
PUBLIC = 'https://huggingface.co/dromix/shashki/resolve/c25bd74ef21573f7744563a7959c9edc615076cc/champion5.bin'
FULL = [(25_000, 4000), (100_000, 1600)]
SMOKE = [(5_000, 16)]
# The engine of the website as it is: its sources from git, built beside the new one.
LIVE = '5c7bf76'


def run(smoke, live, student=None, duel=None):
    import hashlib
    import urllib.request
    import engine
    import stats
    if not Path('/kaggle/working').is_dir():
        raise RuntimeError('Run on Kaggle')
    work = Path(tempfile.mkdtemp())
    programs = engine.Programs(work)
    net = work/'champion5.bin'
    urllib.request.urlretrieve(PUBLIC, net)
    if hashlib.sha256(net.read_bytes()).hexdigest() != PIN:
        raise ValueError('not champion 5')
    old = programs.shashki
    if live:
        import os
        environment = {**os.environ, 'CARGO_TARGET_DIR': str(work/'live'), 'RUSTFLAGS': '-C target-cpu=native'}
        environment['PATH'] = f"{Path.home()}/.cargo/bin:{environment['PATH']}"
        subprocess.run(['cargo', 'build', '--release', '--quiet'], cwd=HERE.parent/'live/shashki', env=environment, check=True)
        old = work/'live/release/shashki'
    first = net
    if student:
        # The output of the endnet run, which Kaggle mounts as an input of this one.
        found = sorted(Path('/kaggle/input').rglob(student))
        if not found:
            raise FileNotFoundError(student)
        first = found[0]
        # The run that made it says which network it is: a newer endnet version must not slip in unnoticed.
        made = json.loads((first.parent/'metrics.json').read_text())['students']
        digest = hashlib.sha256(first.read_bytes()).hexdigest()
        if not any(digest == s['sha256'] and student == 'endnet-{}-{}.bin'.format(*s['shape']) for s in made):
            raise ValueError(f'{first} is not the {student} of the endnet run')
        print(f'{student}: sha256 {digest}', flush=True)
    if duel:
        # Names with the start of their hash, see `share`.
        first, net = (next(iter(Path('/kaggle/input').rglob(name))) for name in duel)
        for path in (first, net):
            digest = hashlib.sha256(path.read_bytes()).hexdigest()
            if not digest.startswith(path.stem.rsplit('-', 1)[1]):
                raise ValueError(f'{path} is another network')
        student, digest = duel[0], hashlib.sha256(first.read_bytes()).hexdigest()
    result = {}
    for turn, (nodes, games) in enumerate(SMOKE if smoke else FULL):
        cpus = engine.cpus()
        command = [programs.shashki, 'arena', '--games', games, '--concurrency', cpus, '--nodes', nodes,
                   '--random-plies', 8, '--opening-bias', 120, '--seed', 5100 + turn]
        sides = [('--option1', 'true', programs.shashki, first), ('--option2', 'true' if live or student else 'false', old, net)]
        for option, endgame, binary, network in sides:
            command += ['--engine', binary, option, 'Hash=4', option, f'EvalFile={network}', option, f'Endgame={endgame}']
        text = programs._run(list(map(str, command)))
        final = text[text.rindex('final:'):]
        if 'FAULTS' in final:
            raise RuntimeError(final)
        pairs = [int(x) for x in re.search(r'pairs \[([\d, ]+)\]', final)[1].split(',')]
        elo, error = stats.elo(pairs)
        result[str(nodes)] = dict(games=games, pairs=pairs, elo=elo, error=error, final=final[-600:])
        print(f'{nodes} nodes: {student or "new"} against {"the live engine" if live else duel[1] if duel else "champion 5" if student else "Endgame off"} {elo:+.1f} ± {error:.1f} Elo, pairs {pairs}', flush=True)
        result[str(nodes)]['against'] = LIVE if live else duel[1] if duel else 'champion 5' if student else 'Endgame off'
        result[str(nodes)]['student'] = student
        result[str(nodes)]['sha256'] = digest if student else PIN
        Path('/kaggle/working/sitecheck.json').write_text(json.dumps(result, indent=1))


def bundle(live):
    blob = io.BytesIO()
    with tarfile.open(fileobj=blob, mode='w:gz') as tar:
        def add(source):
            if source.is_symlink() or source.suffix not in ('.rs', '.toml', '.lock', '.py'):
                raise ValueError(source)
            tar.add(source, arcname=str(source.relative_to(HERE.parent)), recursive=False)
        for crate in [HERE.parent/'shashki', HERE/'selfplay']:
            add(crate/'Cargo.toml')
            add(crate/'Cargo.lock')
            for source in sorted((crate/'src').rglob('*.rs')):
                add(source)
        for name in ['sitecheck.py', 'engine.py', 'stats.py']:
            add(HERE/name)
        if live:
            root = HERE.parent
            names = subprocess.run(['git', 'ls-tree', '-r', '--name-only', LIVE, 'shashki/Cargo.toml', 'shashki/Cargo.lock', 'shashki/src'],
                                   cwd=root, check=True, capture_output=True, text=True).stdout.split()
            for name in names:
                if not name.endswith(('.rs', '.toml', '.lock')):
                    raise ValueError(name)
                data = subprocess.run(['git', 'show', f'{LIVE}:{name}'], cwd=root, check=True, capture_output=True).stdout
                info = tarfile.TarInfo('live/'+name)
                info.size = len(data)
                tar.addfile(info, io.BytesIO(data))
    return blob.getvalue()


def share(paths, owner):
    """Puts two networks into a private dataset of their own and returns their names there and its name."""
    import hashlib
    import shutil
    import time
    import lab
    hashes = [hashlib.sha256(Path(p).read_bytes()).hexdigest()[:12] for p in paths]
    names = [f'{Path(p).stem}-{h}.bin' for p, h in zip(paths, hashes)]
    slug = f'{owner}/shashki-duel-{hashes[0][:8]}-{hashes[1][:8]}'
    if 'ready' in lab.kaggle('datasets', 'status', slug, check=False):
        return names, slug  # sent before; the name holds both hashes
    with tempfile.TemporaryDirectory() as folder:
        for path, name in zip(paths, names):
            shutil.copyfile(path, Path(folder, name))
        Path(folder, 'dataset-metadata.json').write_text(json.dumps(dict(title=slug.split('/')[1], id=slug, licenses=[dict(name='other')])))
        print(lab.kaggle('datasets', 'create', '-p', folder))  # private unless it is told --public
    for _ in range(20):
        if 'ready' in lab.kaggle('datasets', 'status', slug, check=False):
            return names, slug
        time.sleep(5)
    raise RuntimeError(f'{slug} is not ready')


def submit(smoke, live, student=None, duel=None):
    import lab
    owner = json.loads(lab.SETTINGS.read_text())['hub'].split('/')[0]
    names, dataset = share(duel, owner) if duel else (None, None)
    code = 'BUNDLE = '+repr(base64.b64encode(bundle(live)))+'\n'+f"""
import base64, io, subprocess, sys, tarfile, tempfile
source = tempfile.mkdtemp()
with tarfile.open(fileobj=io.BytesIO(base64.b64decode(BUNDLE)), mode='r:gz') as tar:
    tar.extractall(source, filter='data')
subprocess.run([sys.executable, '-u', source+'/lab/sitecheck.py', '--run'{", '--smoke'" if smoke else ""}{", '--live'" if live else ""}{f", '--student', {student!r}" if student else ""}{f", '--duel', {names[0]!r}, {names[1]!r}" if duel else ""}], check=True)
"""
    name = NAME+('-live' if live else '')+('-student' if student else '')+('-duel-'+dataset.split('-')[-2] if duel else '')+('-smoke' if smoke else '')
    meta = dict(id=owner+'/'+name, title=name, code_file='run.py', language='python',
                kernel_type='script', is_private=True, enable_internet=True, enable_gpu=False,
                kernel_sources=[owner+'/shashki-endnet'] if student else [],
                dataset_sources=[dataset] if duel else [])
    with tempfile.TemporaryDirectory() as folder:
        Path(folder, 'run.py').write_text(code)
        Path(folder, 'kernel-metadata.json').write_text(json.dumps(meta))
        print(lab.kaggle('kernels', 'push', '-p', folder))


if __name__ == '__main__':
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    action = parser.add_mutually_exclusive_group(required=True)
    action.add_argument('--run', action='store_true')
    action.add_argument('--submit', action='store_true')
    parser.add_argument('--smoke', action='store_true')
    parser.add_argument('--live', action='store_true', help=f'against the engine of the website, commit {LIVE}, both with Endgame on')
    parser.add_argument('--student', help='a network in the output of the endnet run, e.g. endnet-400-100.bin, against champion 5')
    parser.add_argument('--duel', nargs=2, metavar='NETWORK', help='two network files, the first against the second')
    args = parser.parse_args()
    if bool(args.live) + bool(args.student) + bool(args.duel) > 1:
        parser.error('one of --live, --student and --duel')
    (run if args.run else submit)(args.smoke, args.live, args.student, args.duel)
