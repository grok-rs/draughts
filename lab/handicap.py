"""Isolated Kaggle pilot. No credentials, writes to the hub or promotions."""
import argparse
import base64
import io
import json
import os
from pathlib import Path
import subprocess
import sys
import tarfile
import tempfile

HERE = Path(__file__).resolve().parent


def pilot():
    import engine
    from shutil import copyfile
    work = Path('/tmp/odds-run')
    programs = engine.Programs(work)
    programs.build_tables(6)
    files = []
    net = HERE/'champion4.bin'
    for i, (name, share) in enumerate([('normal',50),('odds',25),('flying',15),('defence',10)]):
        path = work/(name+'.bin')
        count = share*12000
        cmd = [programs.selfplay,'generate','--network',net,'--positions',count,'--tables',programs.tables,
               '--threads',engine.cpus(),'--seed',200+i,'--nodes',5000,'--visited',2,'--out',path]
        if i:
            cmd += ['--starts', HERE/(name+'.fen')]
        subprocess.run(list(map(str,cmd)), check=True)
        if path.stat().st_size < count*16:
            raise RuntimeError('Incomplete shard')
        with path.open('r+b') as f:
            f.truncate(count*16)
        files.append(str(path))
    manifest = work/'data.json'
    manifest.write_text(json.dumps({'4':files}))
    members = work/'members.json'
    members.write_text(json.dumps([dict(seed=i, set=dict(HIDDEN=256,POWER=2.5,VISITED_WEIGHT=0.5),
                                        out=str(work/f'm{i}.bin')) for i in range(8)]))
    subprocess.run([sys.executable,HERE/'frozen.py','--data',manifest,'--members',members,'--seconds','300'], check=True)
    import harness
    held = work/'held.bin'
    with held.open('wb') as f:
        for path in files:
            data = Path(path).read_bytes()
            f.write(data[-(len(data)//1600)*16:])
    losses = [harness.score(programs.selfplay,work/f'm{i}.bin',held)['loss'] for i in range(8)]
    winner = work/f'm{losses.index(min(losses))}.bin'
    print('Validation losses',losses,flush=True)
    copyfile(winner,'candidate.bin')
    # Independent classical screening match. Never insert its result in a lab gate.
    pairs, faults, report = programs.match(winner,net,300,engine.cpus(),
                                            dict(movetime_ms=20,opening_plies=8,opening_bias=120))
    import stats
    print(report, stats.elo(pairs),flush=True)
    Path('screen.json').write_text(json.dumps(dict(pairs=pairs,faults=faults,losses=losses)))


def launch(games, submit):
    import lab
    import hashlib
    sys.path.insert(0,str(HERE.parent/'play'))
    from odds import WHITE, BLACK, start, CHAMP, PIN
    from play import Engine
    if hashlib.sha256(CHAMP.read_bytes()).hexdigest()!=PIN:
        raise ValueError('wrong reference')
    e = Engine({})
    defence = set()
    for game in map(json.loads,games.read_text().splitlines()):
        if game['result']!='L':
            continue
        # Preserve the side and a sample of the early defence after each defeat.
        state=e.state(game['moves'][:8],start(game['square']))
        if state['result']=='*':
            defence.add(':'.join(state['fen'].split(':')[:3]))
    e.send('quit')
    if not defence:
        raise ValueError('no defensive positions')
    flying = [r[2] for r in json.loads((HERE.parent/'play/openings.json').read_text())]
    extras={'champion4.bin': CHAMP.read_bytes(),'frozen.py':lab.connect().read('recipes/0004.py'),
            'odds.fen':'\n'.join(map(start,WHITE+BLACK)).encode(),'flying.fen':'\n'.join(flying).encode(),
            'defence.fen':'\n'.join(sorted(defence)).encode()}
    blob = io.BytesIO()
    with tarfile.open(fileobj=blob,mode='w:gz') as tar:
        for part in ['shashki','lab/selfplay']:
            for file in ['Cargo.toml','Cargo.lock','src']:
                tar.add(HERE.parent/part/file,arcname=part+'/'+file)
        for file in ['engine.py','stats.py','handicap.py','harness.py']:
            tar.add(HERE/file,arcname='lab/'+file)
        for name,data in extras.items():
            info=tarfile.TarInfo('lab/'+name)
            info.size=len(data)
            tar.addfile(info,io.BytesIO(data))
    code = """import base64, io, tarfile, subprocess, sys
with tarfile.open(fileobj=io.BytesIO(base64.b64decode(BUNDLE)),mode='r:gz') as tar:
    tar.extractall('/tmp/odds-src',filter='data')
subprocess.run([sys.executable,'-u','/tmp/odds-src/lab/handicap.py','--pilot'],check=True)
"""
    code = 'BUNDLE = "'+base64.b64encode(blob.getvalue()).decode()+'"\n'+code
    compile(code,'pilot','exec')
    print(len(defence),'defensive positions,',len(code),'bytes')
    if not submit:
        return
    owner = json.loads(lab.SETTINGS.read_text())['hub'].split('/')[0]
    meta=dict(id=owner+'/shashki-handicap-pilot', title='shashki-handicap-pilot', code_file='run.py',
              language='python', kernel_type='script',is_private=True,enable_internet=True,
              enable_gpu=True,machine_shape='NvidiaTeslaT4')
    with tempfile.TemporaryDirectory() as d:
        Path(d,'run.py').write_text(code)
        Path(d,'kernel-metadata.json').write_text(json.dumps(meta))
        print(lab.kaggle('kernels','push','-p',d))


if __name__=='__main__':
    p=argparse.ArgumentParser()
    p.add_argument('--pilot',action='store_true')
    p.add_argument('--submit',action='store_true')
    p.add_argument('--games',type=Path)
    args=p.parse_args()
    if args.pilot:
        pilot()
    elif args.games:
        launch(args.games,args.submit)
    else:
        p.error('supply --games')
