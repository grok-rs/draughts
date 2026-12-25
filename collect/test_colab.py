"""Rehearsal of colab.py with a pretended Colab and Kaggle."""
import json,os,re,shutil,sys,tempfile,time,types
from pathlib import Path
import numpy as np
import colab as L
T=Path(tempfile.mkdtemp(dir=sys.argv[1])); L.D,L.SHARDS,L.STATE,L.CLI=T,T/'tmp/shards',T/'state.json',T/'cli'; (T/'tmp').mkdir(); os.environ['COLAB_TOKEN']='{"refresh_token":"x"}'; L.time.sleep=lambda s:None; ns={}; exec('import subprocess,sys\nimport numpy as np\n'+(L.C/'store.py').read_text(),ns); rng=np.random.default_rng(1)
inner=[L.P.read_positions.square(x,y) for y in range(1,7) for x in range(y%2,8,2)]; r=np.zeros(2000,ns['R'])
for q in r: s=rng.permutation(inner)[:10]; q['white']=sum(1<<int(x) for x in s[:5]); q['black']=sum(1<<int(x) for x in s[5:])
r['visited']=rng.random(2000)<.8; r['result']=np.where(r['visited']==1,0,rng.choice([-1,0,0,1],2000)); good=ns['pack'](r); w=dict(units=70.,open={},cut=False,bad=False,sets={},answer=True,store={},keeps=True)
class Popen:
    def __init__(s,c,stdin=None,**k): compile(stdin.read(),'cell','exec'); w['cells']=w.get('cells',0)+1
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
    if c[4].endswith('log'): f.write_text('5 built\n'+''.join('T '+json.dumps(dict(job=1,positions=2000*i,searches=1600*i,games=10*i,bytes=len(good)*i,shards=i))+'\n' for i in range(1,m['n']+1))+('exit 0\n' if m['done'] else ''))
    else: b=bytearray(good[:len(good)//2] if w['cut'] else good); w['bad'] and b.__setitem__(len(b)//2,b[len(b)//2]^255); f.write_bytes(b)
    return 0,''
def kaggle(*c,limit=0):
    if c[1]=='create': p=Path(c[3]); m=json.loads((p/'dataset-metadata.json').read_text()); assert len(m['title'])<=50 and len(m['id'].split('/')[1])<=50 and 20<=len(m['subtitle'])<=80 and m['id'] not in w['sets'],m; w['text']=m['description']; w['sets'][m['id']]={x.name:x.stat().st_size for x in p.iterdir()}; return 0,'is being created'
    if c[1]=='metadata': w.setdefault('pages',{})[c[5]]=json.loads((Path(c[4])/'dataset-metadata.json').read_text()); return 0,'successfully updated'
L.sh,L.subprocess.Popen,L.P.kaggle,L.P.listed=sh,Popen,kaggle,lambda n:w['sets'].get(n,{}); L.log=lambda *t:None
# The connection of `visit`, pretended: a machine knows how often somebody connected.
def connect(url,header=(),timeout=0): assert 'X-Colab-Runtime-Proxy-Token: t' in header; n=url.split('/')[2]; assert not w.get('far'); w['open'][n]['visits']=w['open'][n].get('visits',0)+1; return types.SimpleNamespace(close=lambda:None)
sys.modules.update(requests=types.SimpleNamespace(get=lambda u,**k:types.SimpleNamespace(json=lambda:[dict(id='k',execution_state='busy')])),websocket=types.SimpleNamespace(create_connection=connect),colab_cli=types.ModuleType('colab_cli'))
sys.modules['colab_cli.common']=types.SimpleNamespace(state=types.SimpleNamespace(get_session=lambda n,missing:types.SimpleNamespace(url=f'https://{n}/',token='t')))
def ok(t,x): print('ok  ' if x else 'BAD ',t); assert x
def more(k=1): [m.update(n=m['n']+k) for m in w['open'].values()]
s=L.load(); L.tick(s); ok('two machines start',len(w['open'])==2); L.tick(s); ok('and no third',len(w['open'])==2); ok('each is visited at every look',[m['visits'] for m in w['open'].values()]==[2,2])
more(); w['cut']=True; L.tick(s); ok('a half download is not kept',not s['shards']); w['cut']=False; w['bad']=True; L.tick(s); ok('a damaged shard is refused',not s['shards'] and not list(L.SHARDS.glob('*'))); w['bad']=False; more(); L.tick(s); 
print(len(s['shards']),'shards kept'); w['keeps']=False; more(); n=len(s['shards']); L.tick(s); ok('a shard that could not be stored is not counted',len(s['shards'])==n); w['keeps']=True; shutil.rmtree(L.SHARDS); L.tick(s); ok('the first part is published, from the store',len(w['sets'])==1); L.tick(s); a=json.loads((T/'state.json').read_text()); ok('its local files are gone and it is public',a['parts']['1']['state']=='public' and len(a['parts']['1']['names'])+len(w['store'])==len(a['shards'])); ok('and it has its page',len(w['pages'])==1 and a['parts']['1']['page'] and all('Colab part 1' in m['description'] for m in w['pages'].values())); print(w['text'][:330])
s=L.load(); [m.update(done=True) for m in w['open'].values()]; old=set(w['open']); L.tick(s); ok('finished machines are closed and replaced',not old&set(w['open']) and len(w['open'])==2)
w['open'].pop(next(iter(w['open']))); L.tick(s); ok('a machine that vanished is replaced',len(w['open'])==2); w['answer']=False; L.tick(s); w['answer']=True; ok('silence of Colab changes nothing',len(s['machines'])==2)
w['units']=20.; more(); n=len(s['shards']); L.tick(s); ok('at 20 units: last shards fetched, machines closed',not w['open'] and len(s['shards'])==n+2); L.tick(s); ok('and none is started',not w['open'])
w['units']=70.; L.tick(s); (T/'stop').touch(); L.tick(s); ok('the stop file closes all',not w['open'] and not s['machines']); (T/'stop').unlink(); told=lambda:json.loads((T/'status.json').read_text())
L.CLI.mkdir(); (L.CLI/'sessions.json').write_text('{"plays-1":{"token":"secret"}}'); L.keep(); ok('sessions are sent encrypted',b'secret' not in (T/'sessions.enc').read_bytes()); (L.CLI/'sessions.json').unlink(); L.begin(); ok('and the next run reads them',json.loads((L.CLI/'sessions.json').read_text())['plays-1']['token']=='secret')
s=L.load(); L.tick(s); n=w['cells']; L.tick(L.load()); ok('a machine that plays gets no second cell',w['cells']==n); s=L.load()
more(); L.tick(s); ok('the state is told',len(told()['machines'])==2 and told()['machines'][0]['positions']==2000 and not told()['problem'])
old=set(w['open']); [m.update(seen=time.time()-3*3600) for m in s['machines'].values()]; L.tick(s); ok('hanging machines are replaced',not old&set(w['open']) and len(w['open'])==2)
s['bad']=3; s['badtime']=time.time(); w['open'].clear(); L.tick(s); ok('after three failures a pause, and the problem is told',not w['open'] and 'three failed' in told()['problem']); s['badtime']-=7*3600; L.tick(s); ok('then one machine is tried',len(w['open'])==1)
[m.update(n=1,done=True) for m in w['open'].values()]; L.tick(s); L.tick(s); ok('it worked: two play again',len(w['open'])==2 and not told()['problem'])
w['open'].clear(); w['far']=True; L.tick(s); ok('a visit that fails stops nothing',len(w['open'])==2 and not any(m.get('visited') for m in s['machines'].values())); w['far']=False; L.tick(s); ok('and is made at the next look',all(m.get('visited') for m in s['machines'].values()))
shutil.rmtree(T); print('all fine')
