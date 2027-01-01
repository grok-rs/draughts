"""Rehearsal of colab.py with a pretended Colab and Kaggle."""
import json,os,re,shutil,subprocess,sys,tempfile,time,types
from pathlib import Path
import numpy as np
import colab as L,recipe as R
R.RECIPE,R.BEFORE,R.COLAB,R.HOLD=1,1,1,()
T=Path(tempfile.mkdtemp(dir=sys.argv[1])); L.D,L.SHARDS,L.STATE,L.CLI=T,T/'tmp/shards',T/'state.json',T/'cli'; (T/'tmp').mkdir(); os.environ['COLAB_TOKEN']='{"refresh_token":"x"}'; L.time.sleep=lambda s:None; ns={}; exec('import subprocess,sys\nimport numpy as np\n'+(L.C/'store.py').read_text(),ns); rng=np.random.default_rng(1)
inner=[L.P.read_positions.square(x,y) for y in range(1,7) for x in range(y%2,8,2)]; r=np.zeros(2000,ns['R'])
for q in r: s=rng.permutation(inner)[:10]; q['white']=sum(1<<int(x) for x in s[:5]); q['black']=sum(1<<int(x) for x in s[5:])
r['visited']=rng.random(2000)<.8; r['result']=np.where(r['visited']==1,0,rng.choice([-1,0,0,1],2000)); good=ns['pack'](r)
# Boards of few pieces, for the second recipe: every shard has the same.
r=np.zeros(300,ns['R'])
for q in r: s=rng.permutation(inner)[:4]; q['white']=sum(1<<int(x) for x in s[:2]); q['black']=sum(1<<int(x) for x in s[2:]); q['result']=1; q['score']=700
r,_=ns['once'](r); few=len(r); tiny=ns['pack'](r); w=dict(units=70.,open={},cut=False,bad=False,sets={},answer=True,store={},keeps=True)
def ok(t,x): print('ok  ' if x else 'BAD ',t); assert x
# The cell itself, really run, with a job of a moment and nothing to install.
real=L.job; L.job=lambda m:"import os,time; open(os.environ['OUT']+'/jobs','a').write('x'); time.sleep(1); print('done')"; code=L.cell({}); L.job=real
def cells(folder,n):
    t=code; f=T/folder; f.mkdir(exist_ok=True)
    for a,b in(('/content',str(f)),('pip install','true'),('curl','true'),('time.sleep(60)','time.sleep(.1)')): assert a in t; t=t.replace(a,b)
    for p in[subprocess.Popen([sys.executable,'-c',t],stdout=subprocess.DEVNULL) for _ in range(n)]: assert p.wait()==0
    return [x.read_text() if x.exists() else None for x in(f/'out/jobs',f/'out/log')]
ok('the cell plays its job',cells('one',1)==['x','done\nexit 0\n']); ok('and does nothing when it comes again',cells('one',1)==['x','done\nexit 0\n']); ok('of cells that come at once only one plays',cells('three',3)==['x','done\nexit 0\n'])
(T/'old/out').mkdir(parents=True); ok('nor does it play where a cell of before 30 December 2026 is at work',cells('old',1)==[None,None])
class Popen:
    """Hands a cell over, or loses it, as long as w['lost'] says so."""
    def __init__(s,c,stdin=None,**k):
        t=stdin.read(); compile(t,'cell','exec'); w['cells']=w.get('cells',0)+1; m=w['open'][c[3]]
        if w.get('lost'): w['lost']-=1; return
        m.setdefault('made',int(re.search(r'RECIPE=(\d+);',t)[1])); m.setdefault('hours',float(re.search(r'JOB,HOURS=\d+,([\d.]+)',t)[1]))
    def kill(s): pass
    def wait(s): pass
def sh(*c,limit=0,**k):
    c=[str(x) for x in c]
    if c[0]=='git': return 0,''
    if c[0]=='gh':
        if c[1:3]==['release','upload']:
            if not w['keeps']: return 1,'503'
            w['store'][Path(c[4]).name]=Path(c[4]).read_bytes(); return 0,''
        if c[1:3]==['release','download']: (Path(c[7])/c[5]).write_bytes(w['store'][c[5]]); return 0,''
        if c[1:3]==['release','delete-asset']: w['store'].pop(c[4]); return 0,''
        if c[1]=='run': return 0,json.dumps([dict(createdAt=time.strftime('%Y-%m-%dT%H:%M:%SZ',time.gmtime(time.time()-w.get('late',0))),status='waiting')])
        if c[1]=='variable': return 0,w.get('switch','on')+'\n'
        if c[1:3]==['workflow','run']: w['woken']=w.get('woken',0)+1
        return 0,'active'
    if not w['answer']: return 1,'503'
    if c[1]=='usage': return 0,f"Current balance: {w['units']} compute units"
    if c[1]=='sessions': return 0,''.join(f'[{n}] m-s | Hardware: CPU\n' for n in w['open']) or '[colab] No active sessions'
    if c[1]=='new': w['open'][c[3]]=dict(n=0,done=False); return 0,'READY'
    if c[1]=='stop': w['open'].pop(c[3],None); return 0,''
    m=w['open'][c[3]]; f=Path(c[5])
    if 'made' not in m or m.get('silent'): return 1,'404'
    if c[4].endswith('log'): f.write_text('5 built\n'+''.join('T '+json.dumps(dict(job=1,recipe=m['made'],positions=2000*i,searches=1600*i,games=10*i,bytes=len(good)*i,shards=i,**(dict(small=few*i,small_bytes=len(tiny)*i) if m['made']==2 else {})))+'\n' for i in range(1,m['n']+1))+('exit 0\n' if m['done'] else ''))
    elif 'small-' in c[4]: b=bytearray(tiny); w.get('badsmall') and b.__setitem__(len(b)//2,b[len(b)//2]^255); f.write_bytes(b)
    else: b=bytearray(good[:len(good)//2] if w['cut'] else good); w['bad'] and b.__setitem__(len(b)//2,b[len(b)//2]^255); f.write_bytes(b)
    return 0,''
def kaggle(*c,limit=0):
    if c[1]=='create': p=Path(c[3]); m=json.loads((p/'dataset-metadata.json').read_text()); assert len(m['title'])<=50 and len(m['id'].split('/')[1])<=50 and 20<=len(m['subtitle'])<=80 and m['id'] not in w['sets'],m; w['text']=m['description']; w['sets'][m['id']]={x.name:x.stat().st_size for x in p.iterdir()}; return 0,'is being created'
    if c[1]=='metadata': w.setdefault('pages',{})[c[5]]=json.loads((Path(c[4])/'dataset-metadata.json').read_text()); return 0,'successfully updated'
L.sh,L.subprocess.Popen,L.P.kaggle,L.P.listed=sh,Popen,kaggle,lambda n:w['sets'].get(n,{}); L.log=lambda *t:None
# The connection of `visit`, pretended: a machine knows how often somebody connected.
def connect(url,header=(),timeout=0): assert 'X-Colab-Runtime-Proxy-Token: t' in header; n=url.split('/')[2]; assert not w.get('far'); w['open'][n].update(visits=w['open'][n].get('visits',0)+1,kernel=url.split('/')[5]); return types.SimpleNamespace(close=lambda:None)
def kernels(url,**k): m=w['open'][url.split('/')[2]]; return types.SimpleNamespace(json=lambda:[dict(id=str(i),execution_state=x) for i,x in enumerate(m.get('kernels',['busy' if 'made' in m and not m['done'] else 'idle']))])
sys.modules.update(requests=types.SimpleNamespace(get=kernels),websocket=types.SimpleNamespace(create_connection=connect),colab_cli=types.ModuleType('colab_cli'))
sys.modules['colab_cli.common']=types.SimpleNamespace(state=types.SimpleNamespace(get_session=lambda n,missing:types.SimpleNamespace(url=f'https://{n}/',token='t')))
def more(k=1): [m.update(n=m['n']+k) for m in w['open'].values()]
s=L.load(); L.tick(s); ok('two machines start',len(w['open'])==2); L.tick(s); ok('and no third',len(w['open'])==2); ok('each is visited at every look',[m['visits'] for m in w['open'].values()]==[2,2])
more(); w['cut']=True; L.tick(s); ok('a half download is not kept',not s['shards']); w['cut']=False; w['bad']=True; L.tick(s); ok('a damaged shard is refused',not s['shards'] and not list(L.SHARDS.glob('*'))); w['bad']=False; more(); L.tick(s); 
print(len(s['shards']),'shards kept'); w['keeps']=False; more(); n=len(s['shards']); L.tick(s); ok('a shard that could not be stored is not counted',len(s['shards'])==n); w['keeps']=True; shutil.rmtree(L.SHARDS); L.tick(s); ok('the first part is published, from the store',len(w['sets'])==1); L.tick(s); a=json.loads((T/'state.json').read_text()); ok('its local files are gone and it is public',a['parts']['1']['state']=='public' and len(a['parts']['1']['names'])+len(w['store'])==len(a['shards'])); ok('and it has its page',len(w['pages'])==1 and a['parts']['1']['page'] and all('Colab part 1' in m['description'] for m in w['pages'].values())); print(w['text'][:330])
s=L.load(); [m.update(done=True) for m in w['open'].values()]; old=set(w['open']); L.tick(s); ok('finished machines are closed and replaced',not old&set(w['open']) and len(w['open'])==2)
w['open'].pop(next(iter(w['open']))); L.tick(s); ok('a machine that vanished is replaced',len(w['open'])==2); w['answer']=False; L.tick(s); w['answer']=True; ok('silence of Colab changes nothing',len(s['machines'])==2)
w['units']=20.; more(); n=len(s['shards']); L.tick(s); ok('at 20 units: last shards fetched, machines closed',not w['open'] and len(s['shards'])==n+2); L.tick(s); ok('and none is started',not w['open'])
w['units']=70.; L.tick(s); (T/'stop').touch(); L.tick(s); ok('the stop file closes all',not w['open'] and not s['machines']); (T/'stop').unlink(); told=lambda:json.loads((T/'status.json').read_text())
L.tick(s); (T/'rest').touch(); L.tick(s); ok('with the rest file the machines go on',len(w['open'])==2 and len(s['machines'])==2); w['open'].pop(next(iter(w['open']))); L.tick(s); L.tick(s); ok('but no new one starts',len(w['open'])==1 and len(s['machines'])==1)
w['open'].clear(); L.tick(s); s['playing']-=3*86400; L.tick(s); ok('and a long rest is no problem',not s['machines'] and told()['problem']=='' and 'No new jobs' in told()['note'])
(T/'rest').unlink(); L.tick(s); ok('without the file they start again',len(w['open'])==2); (T/'stop').touch(); L.tick(s); (T/'stop').unlink()
L.CLI.mkdir(); (L.CLI/'sessions.json').write_text('{"plays-1":{"token":"secret"}}'); L.keep(); ok('sessions are sent encrypted',b'secret' not in (T/'sessions.enc').read_bytes()); (L.CLI/'sessions.json').unlink(); L.begin(); ok('and the next run reads them',json.loads((L.CLI/'sessions.json').read_text())['plays-1']['token']=='secret')
s=L.load(); L.tick(s); n=w['cells']; L.tick(L.load()); ok('a machine that plays gets no second cell',w['cells']==n); s=L.load()
more(); L.tick(s); ok('the state is told',len(told()['machines'])==2 and told()['machines'][0]['positions']==2000 and not told()['problem'])
old=set(w['open']); [m.update(seen=time.time()-3*3600) for m in s['machines'].values()]; L.tick(s); ok('hanging machines are replaced',not old&set(w['open']) and len(w['open'])==2)
s['bad']=3; s['badtime']=time.time(); w['open'].clear(); L.tick(s); ok('after three failures a pause, and the problem is told',not w['open'] and 'three failed' in told()['problem']); s['badtime']-=7*3600; L.tick(s); ok('then one machine is tried',len(w['open'])==1)
[m.update(n=1,done=True) for m in w['open'].values()]; L.tick(s); L.tick(s); ok('it worked: two play again',len(w['open'])==2 and not told()['problem'])
w['open'].clear(); w['far']=True; L.tick(s); ok('a visit that fails stops nothing',len(w['open'])==2 and not any(m.get('visited') for m in s['machines'].values())); w['far']=False; L.tick(s); ok('and is made at the next look',all(m.get('visited') for m in s['machines'].values()))
# A cell that does not arrive, and machines that an older version of colab.py has started.
age=lambda h:time.time()-h*3600; w['open'].clear(); w['lost']=3; w['cells']=0; L.tick(s); a,b=w['open'].values(); ok('of two machines without their cell one gets it at the first visit',w['cells']==4 and 'made' not in a and 'made' in b)
[m.update(start=age(1.5)) for m in s['machines'].values()]; L.tick(s); ok('the other at the next look, with less time for its job',w['cells']==5 and abs(a['hours']-6)<.02 and abs(b['hours']-7.5)<.02); more(); L.tick(s); L.tick(s); ok('and then none gets another',w['cells']==5 and all(x['got']==1 for x in s['machines'].values()))
[m.update(done=True) for m in w['open'].values()]; L.tick(s); ok('both end well',not s['bad'] and len(w['open'])==2 and all(m['hours']>7.4 for m in w['open'].values()))
w['open'].clear(); w['lost']=2; L.tick(s); [m.update(kernels=[]) for m in w['open'].values()]; w['cells']=0; [m.pop('made',None) for m in w['open'].values()]; L.tick(s); ok('one without any kernel gets it, too',w['cells']==2)
w['cells']=0; [m.update(kernels=['idle','busy'],silent=True) for m in w['open'].values()]; L.tick(s); ok('one that is busy in its second kernel does not, before its first line, and is visited there',w['cells']==0 and all(m['kernel']=='1' for m in w['open'].values()))
[m.update(kernels=['idle'],silent=False) for m in w['open'].values()]; L.tick(s); ok('nor does one that has written a line',w['cells']==0)
w['open'].clear(); w['lost']=99; L.tick(s); old=set(w['open']); [m.update(start=age(2.6)) for m in s['machines'].values()]; L.tick(s); ok('those that never get it are closed after two and a half hours',not old&set(w['open']) and s['bad']==2); w['lost']=0; s['bad']=0
w['open'].clear(); s['machines'].clear(); w['cells']=0
for j in(50001,50002): w['open'][f'plays-{j}']=dict(n=5,done=False,made=1); s['machines'][f'plays-{j}']=dict(job=j,start=age(7.8),got=4,recipe=1,visited=age(.3),line='17315 11 15701 games',seen=age(.3))
L.save(s); s=L.load(); L.tick(s); ok('a machine with the job of 11 hours plays on, and its shard is fetched',w['cells']==0 and [m['got'] for m in s['machines'].values()]==[5,5] and 'plays-50001' in w['open']); w['open'].clear(); L.tick(s); ok('until Colab takes it',w['cells']==2 and len(s['machines'])==2 and not s['bad'])
more(); L.tick(s); ok('the page says an end that comes',all(m['hours']==7.5 for m in told()['machines']))
# A second recipe on new machines: names and parts keep the two apart.
s=L.load(); R.RECIPES[2]=dict(R.RECIPES[1],short='a second way',options=[['--small','{small}']]); R.COLAB=2; w['units']=70.; [m.update(done=True) for m in w['open'].values()]; L.tick(s); more(2); L.tick(s); two=[y for y in s['shards'] if R.of(y)==2]; ok('shards of the new recipe carry its number',len(two)==4 and all(y.endswith('-r2.zst') for y in two))
for _ in range(4): L.tick(s)
used=lambda n:[x for x in s['parts'].values() if x.get('recipe',1)==n and x['state']=='public']; ok('the last of the old recipe is published apart',sum(len(x['names']) for x in s['parts'].values())==len(s['shards'])-4 and all({R.of(y) for y in x['names']}=={x['recipe']} for x in s['parts'].values()) and not used(2))
for _ in range(20): more(); L.tick(s)
ok('and forty of the new one make a part that says so',len(used(2))==1 and len(used(2)[0]['names'])==40 and 'By recipe 2 of the collection' in w['text'])
x=used(2)[0]; files=next(f for f in w['sets'].values() if any('-r2' in y for y in f)); ok('with their boards of few pieces in one file, each once and not counted',x['small']['boards']==few and files[x['small']['file']]==x['small']['bytes'] and x['positions']==80000 and f'{few:,} more boards' in w['text']); ok('and nothing of it is left in the store',not {y for a in x['names'] for y in(a,R.small(a))}&set(w['store']) and any(y.startswith('small-') for y in w['store']))
w['badsmall']=True; more(); L.tick(s); new=list(s['shards'])[-1]; ok('damaged ones are left out, their shard stays','small' not in s['shards'][new] and R.small(new) not in w['store'] and new in w['store']); w['badsmall']=False
shutil.rmtree(T); print('all fine')
