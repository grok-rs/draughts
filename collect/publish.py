"""publish.py: puts the shards of finished jobs into public, numbered Kaggle datasets, each written once. Runs after collect.py, on the same schedule.
Every step can be repeated: a part that was cut off goes on where it stopped. A shard that fails a check is never published."""
import csv,io,json,shutil,subprocess,sys,time
from pathlib import Path
import numpy as np
D=Path(__file__).resolve().parent; exec((D/'store.py').read_text()); sys.path.insert(0,str(D/'dataset')); sys.dont_write_bytecode=True
import collect,page,read_positions,recipe as R
INDEX='dromix/russian-draughts-self-play-positions'; PARTS=collect.growth.OUT/'parts.json'; WORK=collect.TEMP/'part'; ENOUGH,MOST,KEEP_GB=40,47,2
log=collect.log; ref=lambda n:f'{INDEX}-part-{int(n):03}'
def kaggle(*c,limit=300): r=subprocess.run(['kaggle',*map(str,c)],capture_output=True,text=True,timeout=limit); return r.returncode,r.stdout+r.stderr
def save(parts): t=D/'parts.tmp'; t.write_text(json.dumps(parts,indent=1)); t.replace(PARTS)
def choose(state,parts):
    """The jobs of the next part, or none yet: all of one recipe. The first part is small: the three short jobs. So is the last of a recipe that is no longer played."""
    used={j for p in parts.values() for j in p['jobs']}; free=[j for j in sorted(state,key=int) if state[j]['state']=='done' and j not in used]; first=['1','2','3']
    if not parts and all(state.get(j,{}).get('state') in('done','failed','refused') for j in first): return [j for j in first if j in free]
    made=collect.made; played={R.RECIPE} if any(state[j]['state']=='done' and made(state[j])==R.RECIPE for j in state) else {R.RECIPE,R.BEFORE}; coming={made(x) for x in state.values() if x['state']=='running' or x.get('why')=='lost' and time.time()-x['start']<7*86400}
    for r in sorted({made(state[j]) for j in free}) if parts else ():
        jobs=[]; n=0
        for j in free:
            k=state[j]['total']['shards']
            if made(state[j])!=r or r in R.HOLD: continue
            if n+k>MOST: break
            jobs.append(j); n+=k
        if n>=ENOUGH or jobs and r not in played|coming: return jobs
    return []
def check(f):
    """Reads a shard as a user would, and looks for anything that cannot be."""
    x=R.RECIPES[R.of(f.name)]; r=read_positions.read(f); w,b,k=r['white'],r['black'],r['kings']; row=lambda y:np.uint32(sum(1<<read_positions.square(x,y) for x in range(y%2,8,2))); g=r[r['visited']==0]
    draws=float((g['result']==0).mean()); ok=not (w&b).any() and not (k&~(w|b)).any() and w.all() and b.all() and not (w&~k&row(7)).any() and not (b&~k&row(0)).any() and int(np.abs(r['score'].astype(int)).max())<=3000 and set(np.unique(r['result']))<={-1,0,1} and x['draws'][0]<draws<x['draws'][1] and x['inside'][0]<r['visited'].mean()<x['inside'][1] and int(np.bitwise_count(g['white']|g['black']).min())>=x['least']
    if not ok: raise ValueError(f'{f.name} fails the check: draws {draws:.2f}')
    # Whoever is far ahead hardly ever loses: in real files at most 4 of 100,000 such positions, and 800 if an engine plays with 50 nodes. A wrong sign of the results or
    # of the scores, even for one side only, makes it 28,000 and more. The ten are for small files, where one odd game counts for much.
    s=g['score'].astype(int); far=np.abs(s)>300; lost=int((far&(s*g['result']<0)).sum())
    if lost>10+far.sum()/10: raise ValueError(f'{f.name} fails the check: the side far ahead lost in {lost/far.sum():.0%} of its positions, is a sign wrong?')
    # Positions from searches have no result to compare with, so the men and kings on the board are asked: in real files the side with two more has a score above 100
    # in 91 to 97% and below -100 in 0.3 to 1.3%. Scores of the wrong sign, mixed up, or all 0 are far outside. A result they do not have, so theirs says 0.
    v=r[r['visited']!=0]; more=np.bitwise_count(v['white']).astype(int)-np.bitwise_count(v['black']); s=np.sign(more)*v['score'].astype(int); s=s[abs(more)>1]
    if v['result'].any(): raise ValueError(f'{f.name} fails the check: positions from searches have a result')
    if len(s) and ((s>100).mean()<.8 or (s<-100).mean()>.1): raise ValueError(f'{f.name} fails the check: with two pieces more the score is good in {(s>100).mean():.0%} and bad in {(s<-100).mean():.0%} of the positions from searches')
    return len(r)
def few(files,to):
    """Joins files of small boards, each board once. Returns what a part remembers of them."""
    r,_=once(np.concatenate([read_positions.read(f) for f in files])); to.write_bytes(pack(r)); assert np.array_equal(read_positions.read(to),order(r)); return dict(file=to.name,boards=len(r),bytes=to.stat().st_size)
def check_small(f):
    r=read_positions.read(f)
    if not solved(r) or len(once(r)[0])!=len(r): raise ValueError(f'{f.name} fails the check')
    return len(r)
def everything(p): x=p.get('small'); return {**p['files'],**({x['file']:x['bytes']} if x else {})}
title=lambda n:f'Russian draughts self-play positions, part {int(n):03}'
def shards(p): return {f:(p['rows'][f],b) for f,b in p['files'].items()}
def dress(parts):
    """The page of a part that is public. If Kaggle does not take it, the next run tries again; the data does not wait for it."""
    for n,p in parts.items():
        if p['state']!='public' or p.get('page',True): continue
        try: page.dress(kaggle,WORK/'page',ref(n),title(n),f'part {int(n)}',p,shards(p),'Kaggle'); p['page']=True; save(parts); log('part',n,'has its page')
        except Exception as e: log('no page yet:',e)
def meta(folder,name,title,subtitle,text): (folder/'dataset-metadata.json').write_text(json.dumps(dict(title=title,subtitle=subtitle,id=name,licenses=[dict(name='other')],keywords=['games','board games'],description=text),indent=1,ensure_ascii=False))
def listed(name):
    c,o=kaggle('datasets','files',name,'-v','--page-size',200); i=o.find('name,'); return {x['name']:int(x['size']) for x in csv.DictReader(io.StringIO(o[i:]))} if c==0 and i>=0 else {}
def index(parts):
    """The front page: its description lists every part."""
    m=json.loads((D/'dataset/dataset-metadata.json').read_text()); t=m['description']; done={n:p for n,p in parts.items() if p['state']=='public'}
    made=lambda p:p.get('recipe',1); rows=''.join(f"| [Part {int(n)}](https://www.kaggle.com/datasets/{ref(n)}) | {made(p)} | {p['positions']:,} | {sum(p['files'].values())/1e9:.2f} GB |\n" for n,p in done.items()); colab=collect.growth.colab(); rows+=''.join(f"| [Colab part {k}](https://www.kaggle.com/datasets/{INDEX}-colab-{int(k):03}) | {made(x['total'])} | {x['total']['positions']:,} | {x['total']['bytes']/1e9:.2f} GB |\n" for k,x in colab.items()); total=sum(p['positions'] for p in done.values())+sum(x['total']['positions'] for x in colab.values())
    tiny=sum((p.get('small') or {}).get('boards',0) for p in done.values())+sum(x['total'].get('small',0) for x in colab.values()); tiny=f'\nBeside them, and not counted here: {tiny:,} boards of 2 to 6 pieces with the exact result, in files of their own named `small-`.\n' if tiny else ''
    ways=''.join(f"- **Recipe {k}:** {R.RECIPES[k]['short']}.\n" for k in sorted({made(p) for p in done.values()}|{made(x['total']) for x in colab.values()})); f=WORK/'index'; f.mkdir(parents=True,exist_ok=True); meta(f,INDEX,m['title'],m['subtitle'],t.replace('## Files\n',f'## The parts: {total:,} positions\n\n| | Recipe | Positions | Packed |\n|---|---:|---:|---:|\n{rows}\n{ways}{tiny}\n## Files here\n',1)); c,o=kaggle('datasets','metadata','--update','-p',f,INDEX); assert c==0 and 'successfully' in o,o[-300:]
def fetch(j,want,to):
    """The shards of a finished job, checked: the big ones with their positions, and the small ones."""
    shutil.rmtree(to,ignore_errors=True); c,o=kaggle('kernels','output','dromix/'+collect.name(j),'-p',to,limit=7200); z=sorted(to.glob('big-*.zst')); y=sorted(to.glob('small-*.zst'))
    if c: raise OSError(f'{collect.name(j)} could not be fetched: {o[-200:]}')
    assert len(z)==want['shards'] and sum(x.stat().st_size for x in z)==want['bytes'],f'{collect.name(j)}: not the files its log names {o[-200:]}'
    assert {R.of(x.name) for x in z}=={want.get('recipe',1)},f'{collect.name(j)}: not the recipe its log names'; n_={x.name:check(x) for x in z}; assert sum(n_.values())==want['positions'],f'{collect.name(j)}: not the positions its log names'
    assert [x.name for x in y]==([R.small(x.name) for x in z] if 'small' in want else []) and sum(x.stat().st_size for x in y)==want.get('small_bytes',0) and sum(map(check_small,y))==want.get('small',0),f'{collect.name(j)}: not the small boards its log names'
    return z,y,n_
def look(jobs):
    """publish.py look 63 64: the same checks for jobs that wait, before their recipe leaves HOLD. Publishes nothing and changes no state."""
    state=json.loads(subprocess.run(['git','show','origin/stats:state.json'],cwd=D,capture_output=True,text=True,check=True).stdout); bad=[]
    for j in jobs:
        t=WORK/f'look-{j}'
        try: z,y,n_=fetch(j,state[j]['total'],t); log(collect.name(j),'is good:',len(z),'files,',f'{sum(n_.values()):,} positions,',len(y),'files of small boards')
        except Exception as e: bad.append(j); log('BAD' if not isinstance(e,OSError) else 'NOT FETCHED',collect.name(j),e)
        finally: shutil.rmtree(t,ignore_errors=True)
    return bad
def go(n,p,parts,state):
    f=WORK/n; f.mkdir(parents=True,exist_ok=True); tiny=WORK/f'{n}-small'
    if p['state']=='checked' and not listed(ref(n)) and not all((f/x).exists() for x in everything(p)): p['state']='chosen'
    if p['state']=='chosen':
        size=sum(state[j]['total']['bytes']+2*state[j]['total'].get('small_bytes',0) for j in p['jobs']); free=shutil.disk_usage(WORK).free
        if free<size*1.1+KEEP_GB*1e9: raise OSError(f'part {n}: only {free/1e9:.0f} GB free, {size/1e9:.1f} GB needed')
        files={}; rows={}; shutil.rmtree(tiny,ignore_errors=True); tiny.mkdir()
        for j in list(p['jobs']):
          try:
            t=WORK/'job'; want=state[j]['total']; assert want.get('recipe',1)==p.get('recipe',1),f'{collect.name(j)}: not the recipe of the part'; z,y,n_=fetch(j,want,t)
            rows.update(n_)
            for x in y: x.replace(tiny/x.name)
            for x in z: files[x.name]=x.stat().st_size; x.replace(f/x.name)
            shutil.rmtree(t)
          except OSError: raise
          except Exception as e:
            # Damaged on the way, or for good: after three tries the part goes on without this job, and its positions leave the count.
            n_=p.setdefault('tries',{}); n_[j]=n_.get(j,0)+1; save(parts)
            if n_[j]<3: raise
            state[j].update(state='refused',why=str(e)[-160:]); collect.STATE.write_text(json.dumps(state,indent=1)); p['jobs'].remove(j); save(parts); log('REFUSED',collect.name(j),e)
            for x in f.glob(f'big-{int(j):05}-*'): x.unlink(); files.pop(x.name,None)
            for x in tiny.glob(f'small-{int(j):05}-*'): x.unlink()
        if not p['jobs']: parts.pop(n); save(parts); keep(state); return True
        p.pop('small',None); y=sorted(tiny.glob('*.zst'))
        if y: p['small']=few(y,f/f"small-part-{int(n):03}{R.tag(p.get('recipe',1))}.zst")
        shutil.rmtree(tiny); shutil.copy(D/'dataset/read_positions.py',f); p.update(files=files,rows={f:rows[f] for f in files},page=False,**{k:sum(state[j]['total'][k] for j in p['jobs']) for k in('positions','searches','games')}); meta(f,ref(n),title(n),page.subtitle(p),page.about(ref(n),title(n),f'part {int(n)}',p,shards(p))); p['state']='checked'; save(parts); log(f"part {n}: {p['positions']:,} positions checked")
    if p['state']=='checked':
        if not listed(ref(n)): c,o=kaggle('datasets','create','-p',f,'--public','-q',limit=6*3600); assert c==0 and 'being created' in o,o[-400:]
        p['state']='sent'; save(parts); keep(state); log('part',n,'sent')
    if p['state']=='sent':
        for _ in range(40):
            have=listed(ref(n))
            if all(have.get(a)==b for a,b in everything(p).items()): break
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
            if any(p.get('page') is False for p in parts.values()): dress(parts); keep(state)
            have=len(parts)+len(collect.growth.colab())
            if have!=int(shown.read_text() if shown.exists() else 0): index(parts); shown.write_text(str(have)); keep(state); log('front page updated')
            jobs=choose(state,parts)
            if not jobs: return
            n=str(len(parts)+1); parts[n]=dict(state='chosen',recipe=collect.made(state[jobs[0]]),jobs=jobs); save(parts); log('part',n,'of recipe',parts[n]['recipe'],'from jobs',jobs)
        if not go(n,parts[n],parts,state): return
if __name__=='__main__':
    if sys.argv[1:2]==['look']: raise SystemExit(bool(look(sys.argv[2:])))
    try: main(); what=None
    except Exception as e: what=f'publishing: {type(e).__name__} {str(e)[-300:]}'
    old=json.loads((collect.growth.OUT/'health.json').read_text()).get('publishing',{}).get('what') if (collect.growth.OUT/'health.json').exists() else None; due=collect.health('publishing',what)
    if what or old: collect.growth.publish(json.loads(collect.STATE.read_text()) if collect.STATE.exists() else {})
    if due: raise SystemExit(1)
