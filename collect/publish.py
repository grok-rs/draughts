"""publish.py: puts the shards of finished jobs into public, numbered Kaggle datasets, each written once. Runs after collect.py, on the same schedule.
Every step can be repeated: a part that was cut off goes on where it stopped. A shard that fails a check is never published."""
import csv,io,json,os,shutil,subprocess,sys,time
from pathlib import Path
import numpy as np
D=Path(__file__).resolve().parent; exec((D/'store.py').read_text()); sys.path.insert(0,str(D/'dataset')); sys.dont_write_bytecode=True
import collect,read_positions
INDEX='dromix/russian-draughts-self-play-positions'; PARTS=collect.growth.OUT/'parts.json'; WORK=collect.TEMP/'part'; ENOUGH,MOST,KEEP_GB=40,47,2
log=collect.log; ref=lambda n:f'{INDEX}-part-{int(n):03}'
def kaggle(*c,limit=300): r=subprocess.run(['kaggle',*map(str,c)],capture_output=True,text=True,timeout=limit); return r.returncode,r.stdout+r.stderr
def save(parts): t=D/'parts.tmp'; t.write_text(json.dumps(parts,indent=1)); t.replace(PARTS)
def choose(state,parts):
    """The jobs of the next part, or none yet. The first part is small: the three short jobs."""
    used={j for p in parts.values() for j in p['jobs']}; free=[j for j in sorted(state,key=int) if state[j]['state']=='done' and j not in used]; first=['1','2','3']
    if not parts and all(state.get(j,{}).get('state') in('done','failed','refused') for j in first): return [j for j in first if j in free]
    jobs=[]; n=0
    for j in free:
        k=state[j]['total']['shards']
        if n+k>MOST: break
        jobs.append(j); n+=k
    return jobs if parts and n>=ENOUGH else []
def check(f):
    """Reads a shard as a user would, and looks for anything that cannot be."""
    r=read_positions.read(f); w,b,k=r['white'],r['black'],r['kings']; row=lambda y:np.uint32(sum(1<<read_positions.square(x,y) for x in range(y%2,8,2))); g=r[r['visited']==0]
    draws=float((g['result']==0).mean()); ok=not (w&b).any() and not (k&~(w|b)).any() and w.all() and b.all() and not (w&~k&row(7)).any() and not (b&~k&row(0)).any() and int(np.abs(r['score'].astype(int)).max())<=3000 and set(np.unique(r['result']))<={-1,0,1} and .2<draws<.9 and .5<r['visited'].mean()<.95
    if not ok: raise ValueError(f'{f.name} fails the check: draws {draws:.2f}')
    return len(r)
def about(n,p):
    s=(D/'dataset/dataset-metadata.json').read_text(); fields=json.loads(s)['description']; fields=fields[fields.index('## One position'):fields.index('## Licence')]; lic='## Licence\n\nMIT, like the [engine](https://github.com/grok-rs/draughts/blob/main/LICENSE): use it for anything, keep the notice.\n'
    return f"""Part {int(n)} of the [positions](https://www.kaggle.com/datasets/{INDEX}) of **Russian draughts (шашки)** from games that the engine [shashki](https://github.com/grok-rs/draughts) plays against itself. No human games, no personal data.

**{p['positions']:,} positions** in {len(p['files'])} files, {p['searches']/p['positions']:.0%} of them from inside searches, from {p['games']:,} games of champion 5. A file unpacks to about half a gigabyte.

```python
import sys
from pathlib import Path
files = sorted(Path("/kaggle/input").rglob("big-*.zst"))
sys.path.insert(0, str(files[0].parent))
from read_positions import read, show
positions = read(files[0])
print(len(positions), show(positions[0]), sep="\\n")
```

{fields}## Good to know

- Scores come from searches of 5,000 nodes a move for positions of games and 2,000 for those from searches, with exact tables of endings up to six pieces.
- A game ends with the exact result of the tables as soon as six pieces are left. Positions of games therefore have seven or more; those from searches can have fewer.
- Only positions without a capture for the side to move are kept. Some occur more than once.
- Files are sorted, not in the order of the games. Shuffle before training.

{lic}"""
def meta(folder,name,title,subtitle,text): (folder/'dataset-metadata.json').write_text(json.dumps(dict(title=title,subtitle=subtitle,id=name,licenses=[dict(name='other')],keywords=['games','board games'],description=text),indent=1,ensure_ascii=False))
def listed(name):
    c,o=kaggle('datasets','files',name,'-v','--page-size',200); i=o.find('name,'); return {x['name']:int(x['size']) for x in csv.DictReader(io.StringIO(o[i:]))} if c==0 and i>=0 else {}
def index(parts):
    """The front page: its description lists every part."""
    m=json.loads((D/'dataset/dataset-metadata.json').read_text()); t=m['description']; done={n:p for n,p in parts.items() if p['state']=='public'}
    rows=''.join(f"| [Part {int(n)}](https://www.kaggle.com/datasets/{ref(n)}) | {p['positions']:,} | {sum(p['files'].values())/1e9:.2f} GB |\n" for n,p in done.items()); colab=collect.growth.colab(); rows+=''.join(f"| [Colab part {k}](https://www.kaggle.com/datasets/{INDEX}-colab-{int(k):03}) | {x['total']['positions']:,} | {x['total']['bytes']/1e9:.2f} GB |\n" for k,x in colab.items()); total=sum(p['positions'] for p in done.values())+sum(x['total']['positions'] for x in colab.values())
    f=WORK/'index'; f.mkdir(parents=True,exist_ok=True); meta(f,INDEX,m['title'],m['subtitle'],t.replace('## Files\n',f'## The parts: {total:,} positions\n\n| | Positions | Packed |\n|---|---:|---:|\n{rows}\n## Files here\n',1)); c,o=kaggle('datasets','metadata','--update','-p',f,INDEX); assert c==0 and 'successfully' in o,o[-300:]
def go(n,p,parts,state):
    f=WORK/n; f.mkdir(parents=True,exist_ok=True)
    if p['state']=='checked' and not listed(ref(n)) and not all((f/x).exists() for x in p['files']): p['state']='chosen'
    if p['state']=='chosen':
        size=sum(state[j]['total']['bytes'] for j in p['jobs']); free=shutil.disk_usage(WORK).free
        if free<size*1.1+KEEP_GB*1e9: raise OSError(f'part {n}: only {free/1e9:.0f} GB free, {size/1e9:.1f} GB needed')
        files={}
        for j in list(p['jobs']):
          try:
            t=WORK/'job'; shutil.rmtree(t,ignore_errors=True); c,o=kaggle('kernels','output','dromix/'+collect.name(j),'-p',t,limit=7200); z=sorted(t.glob('*.zst')); want=state[j]['total']
            if c: raise OSError(f'{collect.name(j)} could not be fetched: {o[-200:]}')
            assert len(z)==want['shards'] and sum(x.stat().st_size for x in z)==want['bytes'],f'{collect.name(j)}: not the files its log names {o[-200:]}'
            assert sum(check(x) for x in z)==want['positions'],f'{collect.name(j)}: not the positions its log names'
            for x in z: files[x.name]=x.stat().st_size; x.replace(f/x.name)
            shutil.rmtree(t)
          except OSError: raise
          except Exception as e:
            # Damaged on the way, or for good: after three tries the part goes on without this job, and its positions leave the count.
            n_=p.setdefault('tries',{}); n_[j]=n_.get(j,0)+1; save(parts)
            if n_[j]<3: raise
            state[j].update(state='refused',why=str(e)[-160:]); collect.STATE.write_text(json.dumps(state,indent=1)); p['jobs'].remove(j); save(parts); log('REFUSED',collect.name(j),e)
            for x in f.glob(f'big-{int(j):05}-*'): x.unlink(); files.pop(x.name,None)
        if not p['jobs']: parts.pop(n); save(parts); keep(state); return True
        shutil.copy(D/'dataset/read_positions.py',f); p.update(files=files,**{k:sum(state[j]['total'][k] for j in p['jobs']) for k in('positions','searches','games')}); meta(f,ref(n),f'Russian draughts self-play positions, part {int(n):03}',f"{p['positions']/1e9:.2f} billion positions with search scores and game results",about(n,p)); p['state']='checked'; save(parts); log(f"part {n}: {p['positions']:,} positions checked")
    if p['state']=='checked':
        if not listed(ref(n)): c,o=kaggle('datasets','create','-p',f,'--public','-q',limit=6*3600); assert c==0 and 'being created' in o,o[-400:]
        p['state']='sent'; save(parts); keep(state); log('part',n,'sent')
    if p['state']=='sent':
        for _ in range(40):
            have=listed(ref(n))
            if all(have.get(a)==b for a,b in p['files'].items()): break
            time.sleep(30)
        else: raise TimeoutError(f'part {n} is not complete on Kaggle after 20 minutes')
        p.update(state='public',end=int(time.time())); save(parts); keep(state); shutil.rmtree(f,ignore_errors=True); log('part',n,'is public:',ref(n))
    return True
def keep(state): collect.growth.publish(state)
def main():
    while True:
        state=json.loads(collect.STATE.read_text()) if collect.STATE.exists() else {}; parts=json.loads(PARTS.read_text()) if PARTS.exists() else {}
        n=next((n for n,p in parts.items() if p['state']!='public'),None)
        if n is None:
            shown=PARTS.with_name('shown')
            have=len(parts)+len(collect.growth.colab())
            if have!=int(shown.read_text() if shown.exists() else 0): index(parts); shown.write_text(str(have)); keep(state); log('front page updated')
            jobs=choose(state,parts)
            if not jobs: return
            n=str(len(parts)+1); parts[n]=dict(state='chosen',jobs=jobs); save(parts); log('part',n,'from jobs',jobs)
        if not go(n,parts[n],parts,state): return
if __name__=='__main__':
    try: main(); what=None
    except Exception as e: what=f'publishing: {type(e).__name__} {str(e)[-300:]}'
    old=json.loads((collect.growth.OUT/'health.json').read_text()).get('publishing',{}).get('what') if (collect.growth.OUT/'health.json').exists() else None; due=collect.health('publishing',what)
    if what or old: collect.growth.publish(json.loads(collect.STATE.read_text()) if collect.STATE.exists() else {})
    if due: raise SystemExit(1)
