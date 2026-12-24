"""The big collection: champion 5 plays itself with six-piece tables, 5,000 nodes a move, four positions of each search beside that of the game.
Shards of 32 million positions, sorted and packed; `unpack` in store.py reads them. Processors only, all sources public. MINI=1 is a miniature."""
import hashlib,json,os,subprocess,sys,time,urllib.request
from pathlib import Path
import numpy as np
@PATCH@
@STORE@
JOB,HOURS=@JOB@,@HOURS@
MINI=os.environ.get('MINI')=='1'; T=Path(os.environ.get('WORK','/tmp/big')); W=Path(os.environ.get('OUT','/kaggle/working')); T.mkdir(parents=True,exist_ok=True); b=time.time(); say=lambda *t:print(round(time.time()-b),*t,flush=True)
R0=Path(os.environ.get('REPO','/tmp/draughts'))
if not R0.exists(): subprocess.run(['git','clone','-q','https://github.com/grok-rs/draughts',R0],check=True); subprocess.run(['git','checkout','-q','acbdf7b'],cwd=R0,check=True); patch(R0)
sys.path.insert(0,str(R0/'lab')); import engine,harness
assert harness.RECORD==R
net=T/'champion5.bin'
if not net.exists(): urllib.request.urlretrieve('https://huggingface.co/dromix/shashki/resolve/main/champion5.bin',net)
assert hashlib.sha256(net.read_bytes()).hexdigest().startswith('b1ae29b0ff38')
p=engine.Programs(T); say('built',engine.describe_cpu())
if MINI: p.tables=Path(os.environ['TABLES'])
else: p.build_tables(6)
say('tables'); n=2 if MINI else engine.cpus(); CHUNK,SHARD=(4000,8000) if MINI else (4000000,32000000)
total=dict(job=JOB,positions=0,searches=0,games=0,bytes=0,shards=0); have=[]; i=slow=0
def store():
    r=np.concatenate(have); have.clear(); k=harness.piece_counts(r); g=r['visited']==0; assert k[g].min()>=7 and k.max()<=24 and set(np.unique(r['result']))<={-1,0,1}
    c=pack(r); u=unpack(c); assert np.array_equal(u,order(r)),'packing changed something'
    f=W/f'big-{JOB:05}-{total["shards"]:02}.zst'; f.write_bytes(c); total['shards']+=1; total['positions']+=len(r); total['searches']+=int((~g).sum()); total['bytes']+=len(c)
    say(f'shard of {len(r)}: {len(c)/len(r):.2f} bytes a position, results {[round(float((r["result"][g]==x).mean()),3) for x in(-1,0,1)]}, {total["positions"]/(time.time()-b):.0f} a second in all'); print('T',json.dumps(total),flush=True)
while True:
    if i and (MINI and i==3 or time.time()-b+1.3*slow+240>HOURS*3600): break
    t=time.time(); f=T/'g.bin'; x=subprocess.run([str(a) for a in(p.selfplay,'generate','--out',f,'--positions',CHUNK,'--nodes',5000,'--threads',n,'--seed',10**9+JOB*1000+i,'--visited',4,'--visited-nodes',2000,'--network',net,'--tables',p.tables)],stdout=subprocess.PIPE,stderr=subprocess.STDOUT,text=True)
    assert x.returncode==0,x.stdout[-800:]
    l=x.stdout.strip().splitlines()[-1]; have.append(np.fromfile(f,dtype=R)); total['games']+=int(l.split()[0]); i+=1; slow=max(slow,time.time()-t); say(i,l)
    if sum(map(len,have))>=SHARD: store()
if have: store()
say('done')
