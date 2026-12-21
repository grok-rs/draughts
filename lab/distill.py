"""Private Kaggle experiment. Tables label boards offline, never accompany the student."""
import argparse
import base64
import hashlib
import io
import json
from pathlib import Path
import subprocess
import sys
import tarfile
import tempfile

HERE = Path(__file__).resolve().parent
PIN = '31b806e9719542e0e9fa83cf5fb1a174b720d15ffc802c70b6521d2965521d36'
NAME = 'shashki-distill'


def digest(path):
    return hashlib.sha256(path.read_bytes()).hexdigest()


def student(path, lr):
    import torch
    import recipe
    import harness
    columns, bias, output, offset = harness.read_network(path)
    settings = dict(recipe.SETTINGS, HIDDEN=len(bias), LR=lr, LR_END=lr/10,
                    ROUND=1, EMA=.05, POWER=2.5, VISITED_WEIGHT=.5)
    net = recipe.Group([(71, settings)], 'cpu')
    arrays = [columns, bias[None,:], output.reshape(harness.BUCKETS,-1).T, offset[None,:]]
    with torch.no_grad():
        for w, avg, values in zip(net.weights, net.average, arrays):
            w[0].copy_(torch.as_tensor(values))
            avg.copy_(w)
    return net


def examples(path):
    import torch
    import harness
    import numpy as np
    records = np.fromfile(path, dtype=harness.RECORD)
    fields = [torch.from_numpy(records[k].astype(np.int32)) for k in ('white','black','kings')]
    target = torch.from_numpy((records['result'].astype(np.float32)+1)/2)
    return fields, target


def teach(net, exact, data, seconds, share):
    import torch
    import recipe
    import harness
    fields, target = exact
    size = 4096
    n = int(share*size)
    sampler = recipe.Sampler(data, size-n, True)
    clock = harness.Clock(seconds)
    while (progress := clock.progress()) < 1:
        batch = sampler.draw('cpu')
        normal = recipe.inputs((*data.batch(batch),data.visited[batch],torch.ones_like(batch,dtype=torch.float)))
        loss = recipe.losses(net.weights,*net.about,*normal).sum()
        index = torch.randint(len(target), (n,))
        w,b,k = (f[index] for f in fields)
        score = recipe.value(net.weights, net.about[0], torch.cat(recipe.planes(w,b,k)), recipe.bucket(w,b))
        error = (torch.sigmoid(harness.SLOPE*score[0])-target[index]).abs()
        (loss + error.pow(2.5).sum()).backward()
        net.step(progress,size)
        net.average_over(1 / net.steps)
        if net.steps % 1000 == 0:
            print(f'{progress:.0%}  step {net.steps}  teacher MAE {error.detach().mean().item():.4f}',flush=True)
    print('Completed',net.steps,'steps',flush=True)


def evaluate(binary, network, held):
    import numpy as np
    import harness
    records = np.fromfile(held, dtype=harness.RECORD)
    pieces = harness.piece_counts(records)
    labels = records['result']
    target = (labels.astype(float)+1)/2
    expected = harness.sigmoid(harness.evaluations(binary, network, held).astype(float)/100)
    # Nearest of loss, draw and win in expected-points space.
    prediction = (expected > .75).astype(int) - (expected < .25).astype(int)
    report = {}
    for n in [None,2,3,4,5,6]:
        mask = pieces == n if n else pieces > 0
        report[str(n or 'all')] = dict(records=int(mask.sum()),
            mse=float(np.square(expected[mask]-target[mask]).mean()),
            accuracy=float((labels[mask]==prediction[mask]).mean()),
            confusion=np.histogram2d(labels[mask],prediction[mask],bins=[[-1.5,-.5,.5,1.5]]*2)[0].astype(int).tolist())
    return report


def run():
    if not Path('/kaggle/working').is_dir():
        raise RuntimeError('Run on Kaggle')
    import engine
    import harness
    import torch
    import numpy as np
    work = Path(tempfile.mkdtemp())
    ref = HERE/'champion4.bin'
    if digest(ref) != PIN:
        raise ValueError('wrong reference')
    torch.manual_seed(719)
    torch.set_num_threads(engine.cpus())
    programs = engine.Programs(work)
    programs.build_tables(6)
    train, held = work/'teacher.bin', work/'held.bin'
    subprocess.run([programs.selfplay,'teacher',programs.tables,train,held,'38191','100'],check=True)
    exact = examples(train)
    result = dict(reference=PIN, teacher='fresh 30-ply rule', train=len(exact[1]),
                  baseline=evaluate(programs.selfplay,ref,held), rounds=[])
    data = {}
    net = ref
    for i,(records,seconds,share,lr) in enumerate([(2_000_000,600,.25,.0002),(3_000_000,600,.125,.0001)]):
        games = work/f'games-{i}.bin'
        cmd = [programs.selfplay,'generate','--network',net,'--out',games,
               '--positions',records,'--threads',engine.cpus(),'--nodes',5000,
               '--visited',2,'--visited-nodes',2000,'--seed',9130+i]
        subprocess.run(list(map(str,cmd)),check=True)
        # Do not import held-out endgames as ordinary training records.
        rows = np.fromfile(games,dtype=harness.RECORD)
        rows[harness.piece_counts(rows)>6].tofile(games)
        data[str(i)] = [str(games)]
        manifest = work/'data.json'
        manifest.write_text(json.dumps(data))
        normal = harness.Data(manifest,'cpu',searches=True)
        group = student(net,lr)
        teach(group,exact,normal,seconds,share)
        net = Path(f'student-{i+1}.bin').resolve()
        group.export([net])
        validation = evaluate(programs.selfplay,net,held)
        result['rounds'].append(dict(steps=group.steps,share=share,sha256=digest(net),
                                     regular=normal.size,validation=validation))
        print('Round',i+1,validation['all'],flush=True)
        Path('metrics.json').write_text(json.dumps(result,indent=2))
    args = [programs.shashki,'arena','--games',1200,'--concurrency',engine.cpus(),
            '--movetime',20,'--random-plies',8,'--opening-bias',120,'--seed',71893]
    for j,network in enumerate([net,ref],1):
        args.extend(['--engine',programs.shashki,f'--option{j}','Hash=16',f'--option{j}',f'EvalFile={network}'])
    report = programs._run(args)
    print(report[-900:],flush=True)
    Path('match.txt').write_text(report)


def bundle():
    import tablefree
    net = HERE.parent/'shashki/nets/champion4.bin'
    if digest(net) != PIN:
        raise ValueError('Reference mismatch')
    buf = io.BytesIO()
    with tarfile.open(fileobj=io.BytesIO(tablefree.bundle()),mode='r:gz') as src, \
         tarfile.open(fileobj=buf,mode='w:gz') as dest:
        for member in src:
            dest.addfile(member,src.extractfile(member))
        dest.add(HERE/'distill.py',arcname='lab/distill.py')
        dest.add(net,arcname='lab/champion4.bin')
    return buf.getvalue()


def submit():
    import lab
    owner = json.loads(lab.SETTINGS.read_text())['hub'].split('/')[0]
    code = 'BUNDLE = '+repr(base64.b64encode(bundle()))+'\n'+"""
import base64, io, subprocess, sys, tarfile, tempfile
source = tempfile.mkdtemp()
with tarfile.open(fileobj=io.BytesIO(base64.b64decode(BUNDLE)),mode='r:gz') as tar:
    tar.extractall(source,filter='data')
subprocess.run([sys.executable,'-u',source+'/lab/distill.py','--run'],check=True)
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
    action.add_argument('--run',action='store_true')
    action.add_argument('--submit',action='store_true')
    args = parser.parse_args()
    run() if args.run else submit()
