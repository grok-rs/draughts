"""The big collection: champion 5 plays itself with six-piece tables; the numbers are those of a recipe, see recipe.py.
Shards of 32 million positions, sorted and packed; `unpack` in store.py reads them. Processors only, all sources public. MINI=1 is a miniature."""
import hashlib,json,os,subprocess,sys,time,urllib.request
from pathlib import Path
import numpy as np
@PATCH@
@STORE@
JOB,HOURS=@JOB@,@HOURS@
RECIPE=@RECIPE@; COMMIT,OPTIONS,LEAST,DRAWS,INSIDE=@HOW@
PART=JOB%80 if JOB<50000 else 80+JOB%16  # of 96: Kaggle jobs have 0 to 79, Colab 80 to 95; a part that comes again repeats the boards of its first time
MINI=os.environ.get('MINI')=='1'; T=Path(os.environ.get('WORK','/tmp/big')); W=Path(os.environ.get('OUT','/kaggle/working')); T.mkdir(parents=True,exist_ok=True); b=time.time(); say=lambda *t:print(round(time.time()-b),*t,flush=True)
R0=Path(os.environ.get('REPO','/tmp/draughts'))
if not R0.exists(): subprocess.run(['git','clone','-q','https://github.com/grok-rs/draughts',R0],check=True); subprocess.run(['git','checkout','-q',COMMIT],cwd=R0,check=True); patch(R0)
sys.path.insert(0,str(R0/'lab')); import engine,harness
assert harness.RECORD==R
net=T/'champion5.bin'
if not net.exists(): urllib.request.urlretrieve('https://huggingface.co/dromix/shashki/resolve/main/champion5.bin',net)
assert hashlib.sha256(net.read_bytes()).hexdigest().startswith('b1ae29b0ff38')
p=engine.Programs(T); say('built',engine.describe_cpu())
if MINI: p.tables=Path(os.environ['TABLES'])
else: p.build_tables(6)
say('tables'); n=2 if MINI else engine.cpus(); CHUNK,SHARD=(4000,8000) if MINI else (4000000,32000000)
total=dict(job=JOB,recipe=RECIPE,positions=0,searches=0,games=0,bytes=0,shards=0); have=[]; i=slow=0
KNOWN,SMALL=T/'known.bin',T/'small.bin'; asks=lambda word:any(word in str(o) for x in OPTIONS for o in x); few=[]; seen=np.zeros(0,np.uint64)
if asks('{known}'): KNOWN.write_bytes(b'')  # all positions of the job so far
if asks('{small}'): total.update(small=0,small_bytes=0)
def small(name,new):
    """The boards of 2 to 6 pieces of this shard, in a file beside it: each once in the whole job, and never counted as positions."""
    global seen
    r,seen=once(np.concatenate(few),seen); few.clear(); assert solved(r),'boards of few pieces'
    c=pack(r); assert np.array_equal(unpack(c),order(r)),'packing changed something'; (W/name.replace('big-','small-')).write_bytes(c); new['small']+=len(r); new['small_bytes']+=len(c); say(f'{len(r)} boards of few pieces')
def store():
    """Checks and writes a shard. The totals name it only when all of it is there."""
    r=np.concatenate(have); have.clear(); k=harness.piece_counts(r); g=r['visited']==0; d,v=float((r['result'][g]==0).mean()),float((~g).mean()); assert DRAWS[0]<d<DRAWS[1] and INSIDE[0]<v<INSIDE[1],f'draws {d:.2f}, from searches {v:.2f}'; assert k[g].min()>=LEAST and k.max()<=24 and set(np.unique(r['result']))<={-1,0,1}
    c=pack(r); u=unpack(c); assert np.array_equal(u,order(r)),'packing changed something'
    f=W/f'big-{JOB:05}-{total["shards"]:02}{"" if RECIPE==1 else f"-r{RECIPE}"}.zst'; f.write_bytes(c); new=dict(total,shards=total['shards']+1,positions=total['positions']+len(r),searches=total['searches']+int((~g).sum()),bytes=total['bytes']+len(c))
    if few: small(f.name,new)
    total.update(new,seconds=round(time.time()-b))
    say(f'shard of {len(r)}: {len(c)/len(r):.2f} bytes a position, results {[round(float((r["result"][g]==x).mean()),3) for x in(-1,0,1)]}, {total["positions"]/(time.time()-b):.0f} a second in all'); print('T',json.dumps(total),flush=True)
try:
    while True:
        if i and (MINI and i==3 or time.time()-b+1.3*slow+240>HOURS*3600): break
        t=time.time(); f=T/'g.bin'; x=subprocess.run([str(a) for a in(p.selfplay,'generate','--out',f,'--positions',CHUNK,'--threads',n,'--seed',10**9+JOB*1000+i,'--network',net,'--tables',p.tables,*(str(o).format(job=JOB,chunk=i,work=T,part=PART,known=KNOWN,small=SMALL) for o in OPTIONS[i%len(OPTIONS)]))],stdout=subprocess.PIPE,stderr=subprocess.STDOUT,text=True)
        assert x.returncode==0,x.stdout[-800:]
        l=x.stdout.strip().splitlines()[-1]; have.append(np.fromfile(f,dtype=R)); total['games']+=int(l.split()[0]); i+=1; slow=max(slow,time.time()-t); v=have[-1]['visited']; say(i,l,f'{v.sum()/max(1,(v==0).sum()):.2f} from searches for each of a game')
        if asks('{known}'):
            with KNOWN.open('ab') as k: have[-1].tofile(k)
        if asks('{small}'): few.append(np.fromfile(SMALL,dtype=R))
        if sum(map(len,have))>=SHARD: store()
    if have: store()
except Exception as e:
    # What is stored and named in the last report stays good: it must not be lost with a job that ends in an error.
    if not total['shards']: raise
    for f in W.glob('*.zst'):
        if int(f.name.split('-')[2][:2])>=total['shards']: f.unlink()
    say('STOPPED EARLY:',''.join(x for x in ' '.join(str(e).split())[-160:] if x.isalnum() or x in ' .,:%-') or type(e).__name__)
say('done')
