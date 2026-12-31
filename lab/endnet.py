"""Private Kaggle experiment: champion 5 learns to convert endings by the shortest way.

    python endnet.py --submit --smoke     every step in miniature, about five minutes on a GPU session
    python endnet.py --submit             one private GPU session, about six hours
    python endnet.py --submit --finisher [--smoke]   a network for endings alone, about four hours (see FINISHER)
    python endnet.py --run [--smoke]      what the session does; refuses to run anywhere but on Kaggle

The labels of champion 5 say only win, draw or loss, and its evaluation sees no clock, so a win in 5 plies and a win in
25 look the same to it. Here endgame tables up to 5 pieces label boards offline with how near the win is (teacher
--distance: 900 one ply from the next capture or man move, falling to 300 at the 30-ply limit), and champion 5 is
fine-tuned on them, mixed with ordinary positions of its own games. The tables never go with the student: it is judged
as the website plays, without them.

Judged by:
  - the endgame exam (lab/exam): three kings against a lone king, the engine without tables against a perfect defender,
    under the rules, with the engine's endgame principles off and on, at 25,000 and 100,000 nodes;
  - the error on held-out table boards by number of pieces;
  - a match student against champion 5 as on the website: fixed nodes, 4 MiB hash, no tables.

Needs nothing but the sources and the network, bundled into the notebook: no hub, no secret.
"""
import argparse
import base64
import hashlib
import io
import json
import os
import subprocess
import tarfile
import tempfile
import time
from pathlib import Path

HERE = Path(__file__).resolve().parent
NAME = 'shashki-endnet'
NET = HERE.parent/'shashki/nets/champion5.bin'
PIN = 'b1ae29b0ff3890d62771aab007e907536f181e847b1108b71a48e6aaafb4c001'  # champion 5, play/wasm/release.json
# Public, and too large to travel in the script: Kaggle refuses a script of 2.5 MB.
PUBLIC = 'https://huggingface.co/dromix/shashki/resolve/c25bd74ef21573f7744563a7959c9edc615076cc/champion5.bin'
# `shapes`: the score of a win one ply from conversion and at the 30-ply limit, one student each. The first run
# used (900, 300): 99.99% to 95% expected points, nearly alike to the loss, and the network did not learn to
# rank near wins above far ones.
# The second run gave (400, 100) +7.8 ± 3.6 Elo, (600, 150) +4.0 ± 3.7, against champion 5 at 25k nodes.
# `games`: the ordinary positions. A number of files of the sitenet run (champion 5 playing itself without tables,
# as on the website; Kaggle mounts that run's output), or None for positions played here, with tables.
FULL = dict(pieces=5, teacher=100, positions=3_000_000, nodes=5000, seconds=2400, lr=1e-4, share=0.25,
            shapes=[(400, 100), (300, 75)], games=21, exam=[(25_000, 300), (100_000, 150)], men=(100, 25_000),
            match=[(25_000, 2000)], hours=7.0)
SMOKE = dict(pieces=4, teacher=1, positions=20_000, nodes=300, seconds=30, lr=1e-4, share=0.25,
             shapes=[(600, 150)], games=1, exam=[(5000, 12)], men=(4, 5000), match=[(5000, 20)], hours=0.5)
# A network that plays only when at most `pieces` are left, so nothing else is asked of it: twelve times the teacher
# boards and nearly the whole batch. The engine must win what is won, so it is judged at rising numbers of nodes, not in
# a match. The students of the first runs saw 1.9M boards; king and two men against king and man stayed at 85 to 97%.
FINISHER = dict(FULL, teacher=1200, share=0.95, lr=3e-4, seconds=5000, shapes=[(600, 200), (400, 100)], games=3,
                exam=[(25_000, 100)], men=[(100, 25_000), (100, 100_000), (60, 400_000)], match=[])
FINISHER_SMOKE = dict(SMOKE, teacher=120, share=0.95, lr=3e-4, shapes=[(600, 200)], men=[(4, 5000), (4, 20_000)], match=[])
# For a GPU of Colab with compute units, where processors are few and paid for: training and exams; the matches go to
# Kaggle. The first run there: (300, 75) with another seed, and (200, 50).
# The second: labels that keep progress, see `progress`. The distance of the tables ends at the next capture or man move,
# so a win with a man to push is one ply from its goal and three kings are many: the students lost the order that
# champion 5 had. Median score of won positions against a lone king, champion 5 and endnet-300-75: MMM 19 and 196,
# KMM 180 and 252, KKM 486 and 271, KKK 658 and 238.
COLAB = dict(FULL, shapes=['end', 'keep'], seed=172, exam=[(25_000, 100)], men=[(100, 25_000), (50, 100_000)],
             pace=[(100_000, 100)], match=[], hours=2.5)
COLAB_SMOKE = dict(COLAB, teacher=10, games=2, seconds=60, shapes=['end', 'keep'], exam=[(5000, 12)], men=(10, 5000),
                   pace=[(5000, 10)], hours=0.3)
SITENET = 'shashki-sitenet'
# The men exam's endings: those that the local calibration found hard, or the 4-piece ones of a smoke run.
MEN = {4: 'KKM-K,KMM-K,KKK-K,KM-KM', 5: 'KKM-K,KMM-K,KKM-KM,KMM-KM,KKK-KM'}


def digest(path):
    return hashlib.sha256(Path(path).read_bytes()).hexdigest()


def student(path, lr, device, seed=71, **more):
    """A design group of one member that starts as the network at `path`: an engine file or, better, the .design.npz beside it,
    which has the weights before they were rounded. `more`: other settings of the recipe."""
    import torch
    import designs
    import harness
    plan, weights = (designs.read_exact if Path(path).suffix == '.npz' else designs.read_engine_file)(path)
    clock = harness.Clock
    recipe = designs.load_recipe(HERE/'recipe.py', {'centre+deep': plan})
    harness.Clock = clock  # load_recipe counts steps instead; here the time counts
    settings = dict(recipe.SETTINGS, **designs.SETTINGS, HIDDEN=plan['width'], DESIGN='centre+deep',
                    LR=lr, **{'LR_END': lr/10, 'EMA': .05, **more})
    group = recipe.Group([(seed, settings)], device)
    with torch.no_grad():
        for w, average, values in zip(group.weights, group.average, weights, strict=True):
            w[0].copy_(torch.as_tensor(values))
            average.copy_(w)
    return recipe, group


def reshape(scores, high, low):
    """The teacher's scores (900 at one ply from conversion to 300 at 30, see teacher.rs) on another scale."""
    import numpy as np
    near = {300 + (30 - t) * 600 // 29: t for t in range(1, 31)}
    size = np.abs(scores.astype(np.int64))
    t = np.array([near.get(int(x), 30) for x in size])
    new = low + (30 - t) * (high - low) / 29
    return np.where(scores == 0, 0, np.sign(scores) * new)


def progress(records, way, own, plies):
    """Scores of teacher boards that rise with every step to the win. `own`: champion 5's values, `plies`: `pace --label`.

    `keep`: a won board is worth what champion 5 says, at least 100. Only what it has wrong is corrected.
    `end`: up to three pieces against a lone king by the plies to the end of the game, 400 to 100 over 60 plies. Other
    wins with a man of the winner: champion 5's value from 0 to 1000 brought to 75 to 300 (against a lone king 100 to
    400), so that its order stays. Without one the next capture is the goal, and the distance of the tables is right: 300 to 75.
    """
    import numpy as np
    sign = np.sign(records['score']).astype(int)
    value = sign * own.astype(int)
    if way == 'keep':
        return sign * np.clip(value, 100, 1500)
    count = lambda x: np.bitwise_count(x.astype(np.uint32)).astype(int)
    winner = np.where(sign > 0, records['white'], records['black'])
    loser = np.where(sign > 0, records['black'], records['white'])
    lone = (count(loser) == 1) & (loser & records['kings'] != 0)
    near = np.clip(value, 0, 1000) / 1000
    men = (winner & ~records['kings']) != 0
    size = np.where(men, 75 + near * 225, np.abs(reshape(records['score'], 300, 75)))
    size = np.where(lone, 100 + near * 300, size)
    if (plies * sign < 0).any():
        raise ValueError('the tables and the shortest wins disagree')
    size = np.where(plies != 0, np.maximum(400 - (np.abs(plies.astype(int)) - 1) * 300 / 59, 100), size)
    return sign * size


def progress_examples(path, way, selfplay, pace, reference):
    import torch
    import numpy as np
    import harness
    records = np.fromfile(path, dtype=harness.RECORD)
    out = Path(path).with_suffix('.plies')
    subprocess.run([str(pace), '--label', str(path), str(out)], check=True)
    scores = progress(records, way, harness.evaluations(selfplay, reference, path), np.fromfile(out, np.int8))
    fields = [torch.from_numpy(records[k].astype(np.int32)) for k in ('white', 'black', 'kings')]
    return fields, torch.sigmoid(torch.from_numpy(scores.astype(np.float32))/100)


def ladder(selfplay, network, held):
    """Median value of held-out wins of three pieces against a lone king, by number of kings: it should rise."""
    import numpy as np
    import harness
    r = np.fromfile(held, dtype=harness.RECORD)
    values = harness.evaluations(selfplay, network, held)
    count = lambda x: np.bitwise_count(x.astype(np.uint32))
    won = (r['result'] == 1) & (count(r['white']) == 3) & (count(r['black']) == 1) & (r['black'] & r['kings'] != 0)
    kings = count(r['white'] & r['kings'])
    return {'K'*k+'M'*(3-k): float(np.median(values[won & (kings == k)])) for k in range(4) if (won & (kings == k)).any()}


def examples(path, high, low):
    """Teacher boards and what they are worth: expected points from the distance score."""
    import torch
    import numpy as np
    import harness
    records = np.fromfile(path, dtype=harness.RECORD)
    fields = [torch.from_numpy(records[k].astype(np.int32)) for k in ('white', 'black', 'kings')]
    scores = reshape(records['score'], high, low).astype(np.float32)
    return fields, torch.sigmoid(torch.from_numpy(scores)/100)


def teach(recipe, group, exact, data, seconds, share, device, clock=None, draw=None, order=None):
    """Ordinary positions with the loss of the recipe, and in each batch `share` of teacher boards.

    `clock`: in place of the seconds. `draw(n)`: which teacher boards come next, if not any. `order(logits, those boards)`:
    a loss besides.
    """
    import torch
    import harness
    fields, target = [f.to(device) for f in exact[0]], exact[1].to(device)
    size = recipe.SETTINGS['BATCH']
    n = int(share*size)
    sampler = recipe.Sampler(data, size-n, True)
    power = float(group.about[2][0, 0])
    clock = clock or harness.Clock(seconds)
    while (progress := clock.progress()) < 1:
        index = sampler.draw(device)
        normal = recipe.inputs((*data.batch(index), data.visited[index], torch.ones(len(index), device=device)))
        loss = recipe.losses(group.weights, *group.about, *normal).sum()
        pick = draw(n) if draw else torch.randint(len(target), (n,), device=device)
        w, b, k = (f[pick] for f in fields)
        score = recipe.value(group.weights, group.about[0], torch.cat(recipe.planes(w, b, k)), recipe.bucket(w, b))
        logit = harness.SLOPE*score[0]
        error = (torch.sigmoid(logit)-target[pick]).abs()
        (loss + error.pow(power).sum() + (order(logit, pick) if order else 0)).backward()
        group.step(progress, size)
        group.average_over(1/group.steps)
        if group.steps % 1000 == 0:
            print(f'{progress:.0%}  step {group.steps}  teacher MAE {error.detach().mean().item():.4f}', flush=True)
    print('Completed', group.steps, 'steps', flush=True)


def export(group, out):
    import designs
    group.export([out])
    designs.engine_file(Path(out).with_suffix('.design.npz'), out)
    return out


def held_out(selfplay, network, held):
    """Error of the engine's evaluation on held-out teacher boards, by number of pieces."""
    import numpy as np
    import harness
    records = np.fromfile(held, dtype=harness.RECORD)
    pieces = harness.piece_counts(records)
    target = harness.sigmoid(records['score'].astype(float)/100)
    values = harness.evaluations(selfplay, network, held).astype(float)
    expected = harness.sigmoid(values/100)
    report = {}
    for n in [None, 2, 3, 4, 5]:
        mask = pieces == n if n else pieces > 0
        if mask.any():
            won = mask & (records['result'] == 1)
            # Do nearer wins get the higher values? Rank correlation of value and distance score among won boards.
            order = float(np.corrcoef(np.argsort(np.argsort(values[won])), np.argsort(np.argsort(records['score'][won])))[0, 1]) if won.sum() > 2 else None
            report[str(n or 'all')] = dict(records=int(mask.sum()), mse=float(np.square(expected[mask]-target[mask]).mean()),
                                           order_of_wins=order)
    return report


def exam(binary, network, nodes, positions, endgame, threads):
    command = [binary, '--nodes', nodes, '--positions', positions, '--min-plies', 9, '--seed', 1,
               '--threads', min(4, threads), '--network', network, '--endgame', 'on' if endgame else 'off']
    text = subprocess.run(list(map(str, command)), check=True, capture_output=True, text=True).stdout
    line = text.strip().splitlines()[-1]
    return dict(x.split('=', 1) for x in line.removeprefix('result: ').split())


def plans(smoke, finisher, colab=False):
    if colab:
        return COLAB_SMOKE if smoke else COLAB
    return (FINISHER_SMOKE if smoke else FINISHER) if finisher else (SMOKE if smoke else FULL)


def run(smoke, finisher=False, colab=False, seconds=None):
    if colab and 'COLAB_RELEASE_TAG' not in os.environ:
        raise RuntimeError('Run on Colab')
    if not colab and not os.environ.get('KAGGLE_KERNEL_RUN_TYPE') and not Path('/kaggle/working').is_dir():
        raise RuntimeError('Run on Kaggle')
    import torch
    import numpy as np
    import engine
    import harness
    import netmatch
    import stats
    plan = plans(smoke, finisher, colab)
    if seconds:
        plan = dict(plan, seconds=seconds)
    began = time.monotonic()
    hours = lambda: (time.monotonic()-began)/3600
    out, given = (Path('/content/out'), '/content/input') if colab else (Path('/kaggle/working'), '/kaggle/input')
    out.mkdir(exist_ok=True)
    reference = HERE/'web-champion.bin'
    if not reference.exists():
        import urllib.request
        urllib.request.urlretrieve(PUBLIC, reference)
    if digest(reference) != PIN:
        raise ValueError('not champion 5')
    device = 'cuda' if torch.cuda.is_available() else 'cpu'
    torch.manual_seed(plan.get('seed', 719))
    threads = engine.cpus()
    work = Path(tempfile.mkdtemp())
    programs = engine.Programs(work)
    environment = {**os.environ, 'CARGO_TARGET_DIR': str(work/'target'), 'RUSTFLAGS': '-C target-cpu=native'}
    environment['PATH'] = f"{Path.home()}/.cargo/bin:{environment['PATH']}"
    subprocess.run(['cargo', 'build', '--release', '--quiet'], cwd=HERE/'exam', env=environment, check=True)
    examiner = work/'target/release/exam'
    programs.build_tables(plan['pieces'])
    print(f'{60*hours():.0f} min: programs and tables ready, {device}, {threads} processors', flush=True)
    result = dict(plan=plan, reference=PIN, device=device)

    def save():
        (out/'metrics.json').write_text(json.dumps(result, indent=1))

    train, held = work/'teacher.bin', work/'held.bin'
    subprocess.run(list(map(str, [programs.selfplay, 'teacher', programs.tables, train, held, 38191, plan['teacher'],
                                  '--distance', '--pieces', plan['pieces']])), check=True)
    if plan['games']:
        sources = sorted(Path(given).rglob('games-*.bin'))[:plan['games']]
        if len(sources) < plan['games']:
            raise FileNotFoundError(f'{plan["games"]} game files of {SITENET}, found {len(sources)}')
        result['games'] = {p.name: p.stat().st_size for p in sources}
    else:
        sources = [work/'played.bin']
        programs.generate(reference, plan['positions'], plan['nodes'], threads, sources[0], visited=2)
    files = []
    for n, source in enumerate(sources):
        # Endings that the teacher labels stay its own: no ordinary records of them.
        rows = np.fromfile(source, dtype=harness.RECORD)
        files.append(work/f'games-{n:02}.bin')
        rows[harness.piece_counts(rows) > plan['pieces']].tofile(files[-1])
    manifest = work/'data.json'
    manifest.write_text(json.dumps({'0': [str(f) for f in files]}))
    data = harness.Data(manifest, device, searches=True)
    result |= dict(teacher=int(np.fromfile(train, dtype=harness.RECORD).size), ordinary=int(data.size))
    print(f'{60*hours():.0f} min: {result["teacher"]} teacher boards, {data.size} ordinary positions', flush=True)
    men = work/'target/release/men'

    def examine(name, path):
        report = dict(held_out=held_out(programs.selfplay, path, held), exam=[], men={})
        for nodes, positions in plan['exam']:
            for endgame in (False, True):
                found = exam(examiner, path, nodes, positions, endgame, threads)
                report['exam'].append(dict(found, endgame=endgame))
                print(f'exam {name} endgame {"on" if endgame else "off"} {nodes} nodes: {found["hard_won"]} won', flush=True)
        levels = plan['men'] if isinstance(plan['men'], list) else [plan['men']]
        for seed, (positions, nodes) in [(seed, level) for level in levels for seed in (2, 3)]:
            command = [men, '--tables', programs.tables, '--material', MEN[plan['pieces']], '--positions', positions, '--min-plies', 7,
                       '--nodes', nodes, '--network', path, '--endgame', 'on', '--threads', min(4, threads), '--seed', seed]
            text = subprocess.run(list(map(str, command)), check=True, capture_output=True, text=True).stdout
            report['men'][str(seed) if len(levels) == 1 else f'{nodes}/{seed}'] = text
            print(f'men {name} {nodes} nodes seed {seed}: {text.strip().splitlines()[-1]}', flush=True)
        for nodes, positions in plan.get('pace', []):
            report['ladder'] = ladder(programs.selfplay, path, held)
            print(f'ladder {name}: {report["ladder"]}', flush=True)
            command = [work/'target/release/pace', '--material', 'KMM-K,KKM-K,MMM-K', '--positions', positions, '--nodes', nodes,
                       '--network', path, '--threads', min(4, threads), '--seed', 1]
            text = subprocess.run(list(map(str, command)), check=True, capture_output=True, text=True).stdout
            report.setdefault('pace', {})[str(nodes)] = text
            print(f'pace {name} {nodes} nodes:\n{text}', flush=True)
        return report

    result['champion 5'] = examine('champion 5', reference)
    save()
    result['students'] = []
    for turn, shape in enumerate(plan['shapes']):
        name = shape if isinstance(shape, str) else '{}-{}'.format(*shape)
        if hours() > plan['hours']:
            print('no time for shape', name, flush=True)
            break
        if isinstance(shape, str):
            exact = progress_examples(train, shape, programs.selfplay, work/'target/release/pace', reference)
        else:
            exact = examples(train, *shape)
        recipe, group = student(reference, plan['lr'], device, plan.get('seed', 71))
        if turn == 0:
            result['start_is_champion'] = digest(export(group, work/'start.bin')) == PIN
        teach(recipe, group, exact, data, plan['seconds'], plan['share'], device)
        net = export(group, out/f'endnet-{name}.bin')
        report = dict(shape=shape, sha256=digest(net), **examine(name, net), match={})
        result['students'].append(report)
        save()
        # As on the website: fixed nodes, 4 MiB hash, no tables.
        for nodes, games_ in plan['match']:
            how = {**netmatch.SITE, 'limit': ('--nodes', nodes)}
            pairs = netmatch.play(programs, net, reference, how, games_, 4100 + turn)
            elo, error = stats.elo(pairs)
            report['match'][str(nodes)] = dict(pairs=pairs, elo=elo, error=error)
            print(f'{60*hours():.0f} min: {name} against champion 5 at {nodes} nodes: {elo:+.1f} ± {error:.1f}', flush=True)
            save()
    print(json.dumps(result, indent=1), flush=True)


def bundle():
    """The sources that a session needs."""
    blob = io.BytesIO()
    with tarfile.open(fileobj=blob, mode='w:gz') as tar:
        def add(source):
            if source.is_symlink() or source.suffix not in ('.rs', '.toml', '.lock', '.py'):
                raise ValueError(source)
            tar.add(source, arcname=str(source.relative_to(HERE.parent)), recursive=False)
        for crate in [HERE.parent/'shashki', HERE/'selfplay', HERE/'exam']:
            add(crate/'Cargo.toml')
            add(crate/'Cargo.lock')
            for source in sorted((crate/'src').rglob('*.rs')):
                add(source)
        for name in ['endnet.py', 'engine.py', 'harness.py', 'recipe.py', 'designs.py', 'netmatch.py', 'stats.py',
                     'lessons.py', 'ends.py']:
            add(HERE/name)
    return blob.getvalue()


def push(name, arguments, gpu=True, kernels=(), datasets=()):
    """Starts a private Kaggle session that runs a program of the lab: its file and what follows. `kernels` and `datasets`:
    what it finds in /kaggle/input."""
    import lab
    owner = json.loads(lab.SETTINGS.read_text())['hub'].split('/')[0]
    program, *rest = map(str, arguments)
    code = 'BUNDLE = '+repr(base64.b64encode(bundle()))+'\n'+f"""
import base64, io, subprocess, sys, tarfile, tempfile
source = tempfile.mkdtemp()
with tarfile.open(fileobj=io.BytesIO(base64.b64decode(BUNDLE)), mode='r:gz') as tar:
    tar.extractall(source, filter='data')
subprocess.run([sys.executable, '-u', source+{'/lab/'+program!r}, *{rest!r}], check=True)
"""
    mine = lambda names: [x if '/' in x else owner+'/'+x for x in names]
    meta = dict(id=owner+'/'+name, title=name, code_file='run.py', language='python',
                kernel_type='script', is_private=True, enable_internet=True, enable_gpu=gpu,
                kernel_sources=mine(kernels), dataset_sources=mine(datasets), **({'machine_shape': 'NvidiaTeslaT4'} if gpu else {}))
    with tempfile.TemporaryDirectory() as folder:
        Path(folder, 'run.py').write_text(code)
        Path(folder, 'kernel-metadata.json').write_text(json.dumps(meta))
        print(lab.kaggle('kernels', 'push', '-p', folder))


def submit(smoke, finisher=False):
    name = ('shashki-finisher' if finisher else NAME)+('-smoke' if smoke else '')
    push(name, ['endnet.py', '--run', *['--smoke']*smoke, *['--finisher']*finisher],
         kernels=[SITENET] if plans(smoke, finisher)['games'] else [])


if __name__ == '__main__':
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    action = parser.add_mutually_exclusive_group(required=True)
    action.add_argument('--run', action='store_true')
    action.add_argument('--submit', action='store_true')
    action.add_argument('--bundle', type=Path, help='write the sources to this file, for Colab')
    parser.add_argument('--smoke', action='store_true')
    parser.add_argument('--finisher', action='store_true')
    parser.add_argument('--colab', action='store_true', help='with --run: on Colab, with compute units')
    parser.add_argument('--seconds', type=int, help='with --run: training time of a student')
    args = parser.parse_args()
    if args.bundle:
        args.bundle.write_bytes(bundle())
    elif args.run:
        run(args.smoke, args.finisher, args.colab, args.seconds)
    else:
        submit(args.smoke, args.finisher)
