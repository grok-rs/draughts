"""Rehearsal of the whole schedule: python test_collect.py. Every pass is a new machine; Kaggle and GitHub are pretended by a program and a folder.
It runs a copy of this folder, in which the switches of recipe.py are set as each step needs them."""
import json,os,shutil,subprocess,sys,tempfile
from pathlib import Path
import numpy as np
D=Path(__file__).resolve().parent
KAGGLE='''#!%s
import json,os,re,shutil,sys
from pathlib import Path
T=Path(%r); w=json.loads((T/'world.json').read_text()); a=sys.argv[1:]; mode=w['mode']
def end(text,code=0): (T/'world.json').write_text(json.dumps(w)); print(text); sys.exit(code)
if mode=='no login': end('Unauthenticated',1)
if a[:2]==['kernels','status']: s=w['jobs'].get(a[2]); end('has status "KernelWorkerStatus.%%s"'%%s if s else '404 Client Error',0 if s else 1)
if a[:2]==['kernels','push']:
    n=json.loads((Path(a[3])/'kernel-metadata.json').read_text()); assert n['is_private'] and not n['enable_gpu']; t=(Path(a[3])/'run.py').read_text(); compile(t,'run.py','exec'); r=int(re.search(r'^RECIPE=(\\d+);',t,re.M)[1]); h=int(re.search(r'^JOB,HOURS=\\d+,(\\d+)$',t,re.M)[1]); assert ('{small}' in t.split('KNOWN,SMALL')[0])==(r==2)
    if sum(s=='RUNNING' for s in w['jobs'].values())+w['others']>=5: end('Kernel push error: Maximum batch CPU session count of 5 reached.',1)
    w['jobs'][n['id']]='RUNNING'; w['pushed']+=1; w['made'][n['id']]=[r,h]; end('Kernel version 1 successfully pushed.')
if a[:2]==['kernels','logs']: r=w['made'].get(a[2],[1])[0]; end('' if mode=='log late' else 'T '+json.dumps(dict(json.loads((T/'total.json').read_text()),recipe=r,**(json.loads((T/'tiny.json').read_text()) if r==2 else {})))+('\\n9 STOPPED EARLY: draws 0.35, from searches 0.14\\n' if mode=='early' else ''))
if a[:2]==['kernels','output']:
    d=Path(a[4]); d.mkdir(parents=True)
    for i,x in enumerate(sorted((T/'shards').glob('*.zst'))): r=w['made'].get(a[2],[1])[0]; shutil.copy(x,d/(a[2].split('/')[1].replace('shashki-','')+'-%%02d'%%i+('' if r==1 else '-r%%d'%%r)+'.zst'))
    if r==2:
        for i,x in enumerate(sorted((T/'tiny').glob('*.zst'))): shutil.copy(x,d/(a[2].split('/')[1].replace('shashki-big','small')+'-%%02d-r2.zst'%%i))
    if mode in('broken','broken small'): f=next(d.glob('*.zst' if mode=='broken' else 'small-*.zst')); b=bytearray(f.read_bytes()); b[len(b)//2]^=255; f.write_bytes(b)
    end('')
if a[:2]==['datasets','files']: f=w['sets'].get(a[2]); end('name,size,creationDate\\n'+''.join('%%s,%%d,x\\n'%%x for x in f.items()) if f else '404',0 if f else 1)
if a[:2]==['datasets','download']:
    if a[2] in w['colab']: (Path(a[6])/'totals.json').write_text(json.dumps(w['colab'][a[2]]))
    end('')
if a[:2]==['datasets','create']:
    if mode=='cut': end('connection lost',1)
    p=Path(a[3]); m=json.loads((p/'dataset-metadata.json').read_text()); assert len(m['title'])<=50 and len(m['id'].split('/')[1])<=50 and 20<=len(m['subtitle'])<=80 and len(list(p.iterdir()))<=50
    assert m['id'] not in w['sets']; w['sets'][m['id']]={x.name:x.stat().st_size for x in p.iterdir()}; end('Your public Dataset is being created.')
if a[:2]==['datasets','metadata']:
    m=json.loads((Path(a[4])/'dataset-metadata.json').read_text()); assert '<' not in m['description']
    if a[5].endswith('positions'): w['index']=m['description']
    elif mode=='no page': end('500',1)
    else: assert (Path(a[4])/m['image']).stat().st_size and {x['name'] for x in m['data']}==set(w['sets'][a[5]])-{'dataset-metadata.json'}; w['pages'][a[5]]=m
    end('successfully updated dataset metadata')
end('unknown '+' '.join(a),2)
'''
def texts():
    """Every recipe of recipe.py gives a program and a page."""
    sys.path.insert(0,str(D)); import page,recipe as R
    for n in R.RECIPES:
        x=R.RECIPES[n]; compile(R.text(n,24,11),'job.py','exec'); [str(o).format(job=1,chunk=0,work='w',part=1,known='k',small='s') for y in x['options'] for o in y]
        few=any('{small}' in str(o) for y in x['options'] for o in y); p=dict(recipe=n,positions=10**9,searches=8*10**8,games=10**7,**(dict(small=dict(file='small-part-009.zst',boards=5,bytes=9)) if few else {}))
        assert ('small boards' in page.about('dromix/a','A','part 9',p,{'big-00001-00.zst':(10**9,3)}))==few and f'recipe {n} of' in page.sources('Kaggle',n)
        if len(x['commit'])<7 or not all(c in '0123456789abcdef' for c in x['commit']): print(f'NOT READY: recipe {n} has no commit yet, only {x["commit"]}')
    print('ok   every recipe gives a program and a page')
    # Late in a job a part has few new boards left: a third from searches is thin then, not wrong. Without parts it would be.
    import publish as P; q=P.read_positions; r=np.zeros(3000,q.RECORD); r['white'],r['black']=[sum(1<<q.square(x,y) for x in range(y%2,8,2)) for y in(2,5)]; r['visited'][:1000]=1; r['result'][1000:1900]=1
    def good(n):
        f=Path(tempfile.mkdtemp())/f'big-00001-00{R.tag(n)}.zst'; f.write_bytes(P.pack(r))
        try: return P.check(f)==3000
        except ValueError: return False
        finally: shutil.rmtree(f.parent)
    for n in R.RECIPES: assert good(n)==('{part}' in str(R.RECIPES[n]['options'])),f'recipe {n}: a shard with a third from searches'
    print('ok   a shard with a third from searches is good only for a recipe with parts')
    # Whoever is far ahead wins, the side to move or the other. A wrong sign does not pass, not even that of the lost games alone, but a few odd games do.
    r['visited'][:1800]=1; r['score'][1800:2700]=[500,-500]*450; right=np.sign(r['score'])
    for what,result,fine in(('right',right,True),('swapped',-right,False),('wrong where the game was lost',abs(right),False),('wrong in one of 20',np.where(np.arange(3000)%20,right,-right),True)): r['result']=result; assert all(good(n)==fine for n in R.RECIPES),f'results {what}'
    # Positions from searches have no result, so the side with two pieces more has the good score.
    u=r.copy(); r['result']=right; two=lambda y:sum(1<<q.square(x,y) for x in range(y%2,4,2)); r['white'][:1000]=two(2); r['black'][1000:1800]=two(5)
    for what,score,fine in(('right',[-400]*1000+[400]*800,True),('swapped',[400]*1000+[-400]*800,False),('all 0',[0]*1800,False),('mixed up',[400,-400]*900,False)): r['score'][:1800]=score; assert all(good(n)==fine for n in R.RECIPES),f'scores of searches {what}'
    r['score'][:1800]=[-400]*1000+[400]*800; r['result'][0]=1; assert not any(map(good,R.RECIPES)),'a position from a search with a result'
    print('ok   a shard with wrong scores in the positions from searches is refused'); r=u
    r['score']//=2; r['score'][1800:1820]=600; r['result'][1800:1820]=[-1,1]*10; assert all(map(good,R.RECIPES)),'few positions far ahead, and an odd game'
    print('ok   a shard in which the side far ahead mostly loses is refused')
def main():
    texts()
    T=Path(tempfile.mkdtemp()); run=lambda *c,**k:subprocess.run([str(x) for x in c],check=True,capture_output=True,text=True,**k).stdout
    ns={}; exec('import subprocess,sys\nimport numpy as np\n'+(D/'store.py').read_text(),ns); sys.path.insert(0,str(D/'dataset')); import read_positions as P
    rng=np.random.default_rng(1); (T/'shards').mkdir(); total=dict(positions=0,searches=0,games=99,bytes=0,shards=4)
    inner=[P.square(x,y) for y in range(1,7) for x in range(y%2,8,2)]
    for i in range(4):
        r=np.zeros(3000,ns['R'])
        for q in r: s=rng.permutation(inner)[:10]; q['white']=sum(1<<int(x) for x in s[:5]); q['black']=sum(1<<int(x) for x in s[5:])
        r['score']=rng.integers(-900,900,3000); r['visited']=rng.random(3000)<.8; r['result']=np.where(r['visited']==1,0,np.sign(r['score'])*rng.integers(0,2,3000)); c=ns['pack'](r); (T/f'shards/{i}.zst').write_bytes(c); total['positions']+=3000; total['searches']+=int(r['visited'].sum()); total['bytes']+=len(c)
    # Boards of few pieces for the second recipe: the four files share some, and all jobs have the same.
    (T/'tiny').mkdir(); tiny=dict(small=0,small_bytes=0); r=np.zeros(900,ns['R'])
    for q in r: n=int(rng.integers(2,7)); s=rng.permutation(inner)[:n]; q['white']=1<<int(s[0]); q['black']=sum(1<<int(x) for x in s[1:]); q['result']=rng.integers(-1,2); q['score']=int(q['result'])*int(rng.integers(300,901))
    r,_=ns['once'](r); different=len(r)
    for i in range(4): x=r[i*200:i*200+250]; c=ns['pack'](x); (T/f'tiny/{i}.zst').write_bytes(c); tiny['small']+=len(x); tiny['small_bytes']+=len(c)
    different=len(r[:850]); (T/'tiny.json').write_text(json.dumps(tiny)); (T/'total.json').write_text(json.dumps(total)); world=dict(mode='good',others=5,jobs={},sets={},pushed=0,index='',colab={},pages={},made={}); (T/'world.json').write_text(json.dumps(world))
    C=T/'code'; shutil.copytree(D,C,ignore=shutil.ignore_patterns('__pycache__')); plain=(C/'recipe.py').read_text()
    def recipe(**k): (C/'recipe.py').write_text(plain+'\nRECIPES[2]=dict(RECIPES[1],options=[["--small","{small}","--part","{part}/96"]],least=2,short="a second way")\n'+''.join(f'{a}={b!r}\n' for a,b in dict(dict(RECIPE=1,BEFORE=1,COLAB=1,HOLD=(),SLOTS=5),**k).items()))
    recipe()
    (T/'bin').mkdir(); (T/'bin/kaggle').write_text(KAGGLE%(sys.executable,str(T))); (T/'bin/kaggle').chmod(0o755)
    run('git','init','-q','--bare','-b','stats',T/'hub'); run('git','init','-q','-b','stats',T/'seed'); (T/'seed/x').write_text('x'); g=['git','-C',T/'seed','-c','user.name=a','-c','user.email=a@b']; run(*g,'add','-A'); run(*g,'commit','-qm','x'); run(*g,'push','-q',T/'hub','stats')
    set_=lambda **k:(T/'world.json').write_text(json.dumps({**json.loads((T/'world.json').read_text()),**k})); see=lambda:json.loads((T/'world.json').read_text())
    def go():
        for d in('state','temp'): shutil.rmtree(T/d,ignore_errors=True)
        run('git','clone','-q','--depth','1','-b','stats','file://'+str(T/'hub'),T/'state'); (T/'temp').mkdir()
        env={**os.environ,'PATH':f"{T/'bin'}:{os.environ['PATH']}",'STATE_DIR':str(T/'state'),'RUNNER_TEMP':str(T/'temp'),'COLAB_STATUS':'file://'+str(T/'colab.json'),'PYTHONDONTWRITEBYTECODE':'1'}; codes=[]
        for c in(['collect.py','once'],['publish.py']): x=subprocess.run([sys.executable,'-u',C/c[0],*c[1:]],env=env,capture_output=True,text=True); codes.append(x.returncode); last=(x.stdout+x.stderr).strip(); assert 'Traceback' not in last,last
        return codes
    hub=lambda f:json.loads(run('git','-C',T/'hub','show','stats:'+f)); page=lambda:run('git','-C',T/'hub','show','stats:README.md'); finish=lambda:set_(jobs={j:'COMPLETE' for j in see()['jobs']})
    def ok(what,x): print('ok  ' if x else 'BAD ',what); assert x
    ok('Kaggle is full: nothing starts, no alarm',go()==[0,0] and see()['pushed']==0)
    set_(others=2); ok('three free places: three jobs',go()==[0,0] and see()['pushed']==3 and len(hub('state.json'))==3); ok('nothing new: nothing started twice',go()==[0,0] and see()['pushed']==3)
    before=hub('growth.json')['total']; finish(); set_(mode='log late',others=5); go(); ok('a report that comes late does not lose the job',all(x['state']=='running' for x in hub('state.json').values()))
    set_(mode='broken'); ok('a damaged shard is refused, with one alarm',go()==[0,1] and not see()['sets'] and hub('growth.json')['total']==before+36000); ok('the same alarm only once a day',go()==[0,0] and not see()['sets'])
    ok('the page names the problem','Needs attention: publishing' in page() and hub('status.json')['problems'])
    set_(mode='cut'); go(); ok('an upload that is cut off publishes nothing',not see()['sets']); set_(mode='no page'); go(); ok('the next machine does it again',len(see()['sets'])==1 and hub('parts.json')['1']['state']=='public' and 'Part 1]' in see()['index']); ok('a page Kaggle does not take holds nothing up',not see()['pages']); set_(mode='good'); go(); m=next(iter(see()['pages'].values())); ok('and comes with the next run',m['licenses']==[dict(name='MIT')] and '36,000 positions' in m['description'] and hub('parts.json')['1']['page']); ok('the problem is over on the page','No problems.' in page() and '[Part 1]' in page()); go(); ok('nothing is published twice',len(see()['sets'])==1)
    old=hub('growth.json')['total']; set_(colab={'dromix/russian-draughts-self-play-positions-colab-001':dict(positions=777,searches=600,games=9,bytes=2800,shards=1)}); go(); go(); ok('a part from Colab is counted once and listed',hub('growth.json')['total']==old+777 and '| [Colab part 1]' in see()['index'] and len(see()['sets'])==1)
    set_(others=0)
    for _ in range(2): go(); finish()
    go(); ok('ten more finished jobs make part 2',len(see()['sets'])==2 and len(hub('parts.json')['2']['jobs'])>=10 and '| [Part 2]' in see()['index'])
    n=see()['pushed']; s=hub('state.json'); j=max(s,key=int); s.pop(j); run('git','clone','-q',T/'hub',T/'e'); (T/'e/state.json').write_text(json.dumps(s)); g[2]=T/'e'; run(*g,'commit','-qam','x'); run(*g,'push','-q'); go(); ok('a job missing from the state is found again',see()['pushed']==n and j in hub('state.json'))
    ok('one commit on the branch',run('git','-C',T/'hub','rev-list','--count','stats').strip()=='1')
    def put(files):
        shutil.rmtree(T/'e',ignore_errors=True); run('git','clone','-q',T/'hub',T/'e')
        for a,b in files.items(): (T/'e'/a).write_text(json.dumps(b))
        run(*g,'add','-A'); run(*g,'commit','-qm','x'); run(*g,'push','-q')
    import time; now=time.time(); quiet=lambda:{k:dict(mail=0,what=None) for k in('jobs','publishing','colab')}; full=lambda k,**x:dict(dict(state='done',start=now-9e4,hours=11,end=now-5e4+k,total=total),**x)
    f={str(k):full(k) for k in range(1,4)}
    for k in(4,5,6): f[str(k)]=full(k,state='failed',total=None,why='ERROR')
    set_(jobs={},others=0); put({'state.json':f,'health.json':quiet(),'parts.json':{'1':dict(state='public',jobs=['1','2','3'],positions=1)},'shown':2}); n=see()['pushed']; ok('three failures: one job is tried, with an alarm',go()[0]==1 and see()['pushed']==n+1); ok('not a second one beside it',go()[0]==0 and see()['pushed']==n+1)
    finish(); go(); ok('it worked: all five places are used again',see()['pushed']==n+6 and 'No problems.' in page())
    f=hub('state.json'); f['4'].update(end=now-60); f['5'].update(end=now-50); f['6'].update(end=now-40); f={k:f[k] for k in '123456'}; set_(jobs={}); put({'state.json':f,'health.json':quiet()}); n=see()['pushed']; go(); ok('fresh failures: nothing is tried for six hours',see()['pushed']==n)
    f={str(k):full(k) for k in range(1,4)}; f['4']=dict(state='running',start=now-15*3600,hours=11); set_(jobs={},others=5); put({'state.json':f,'health.json':quiet()}); go(); ok('a job Kaggle lost gives its place back',hub('state.json')['4']['why']=='lost')
    set_(jobs={'dromix/shashki-big-00004':'COMPLETE'}); go(); ok('and counts if it turns up again',hub('state.json')['4']['state']=='done')
    set_(mode='broken',sets={},jobs={}); put({'state.json':{k:f[k] for k in '123'},'parts.json':{},'health.json':quiet()}); old=None
    for _ in range(3): go(); old=old or hub('growth.json')['total']
    ok('a job that stays damaged is left out after three tries',hub('state.json')['1']['state']=='refused' and hub('growth.json')['total']==old-total['positions'])
    for _ in range(6): go()
    ok('a part of only damaged jobs is given up',not hub('parts.json') and not see()['sets'])
    set_(mode='good'); (T/'colab.json').write_text(json.dumps(dict(updated=now,units=55,problem='no machine for a day',machines=[dict(name='Colab 50001',state='playing',start=now,hours=11,positions=5)]))); ok('a problem on Colab raises the alarm and shows',go()[0]==1 and 'Colab 50001' in page() and 'no machine for a day' in page()); (T/'colab.json').unlink()
    set_(mode='no login',others=0,jobs={}); put({'health.json':quiet()}); ok('a login that no longer works raises the alarm',go()[0]==1)
    # A second recipe: one short trial, then all; its shards keep apart.
    count=lambda:sorted((j,x['recipe'],x['hours']) for j,x in hub('state.json').items() if x['state']=='running'); some=lambda n:{str(k):full(k,start=now-9e4+k) for k in range(1,n)}
    f=some(10); set_(mode='good',others=0,jobs={},sets={},made={}); put({'state.json':f,'health.json':quiet(),'parts.json':{'1':dict(state='public',jobs=['1','2','3'],positions=1,files={})},'shown':1}); recipe(RECIPE=2); go(); ok('a new recipe: one short job tries it, four go on as before',count()==[('10',2,2)]+[(str(j),1,11) for j in(11,12,13,14)])
    s=see(); s['jobs']['dromix/shashki-big-00011']='COMPLETE'; set_(jobs=s['jobs']); go(); ok('no second trial beside it',[x[1] for x in count()]==[2,1,1,1,1] and count()[-1]==('15',1,11))
    s=see(); s['jobs']['dromix/shashki-big-00010']='ERROR'; set_(jobs=s['jobs']); c=go(); ok('a failed trial raises the alarm and stops nothing',c[0]==1 and all(x[1:]==(1,11) for x in count()) and len(count())==5 and 'the trial of recipe 2 failed' in page())
    f=hub('state.json'); f['10']['end']-=7*3600; put({'state.json':f}); s=see(); s['jobs']['dromix/shashki-big-00012']='COMPLETE'; set_(jobs=s['jobs']); go(); ok('six hours later it is tried again',[x[1:] for x in count()].count((2,2))==1)
    finish(); go(); ok('it worked: all places play it, and the alarm is over',[x[1:] for x in count()]==[(2,11)]*5 and 'No problems.' in page())
    p=hub('parts.json'); st=hub('state.json'); own=lambda p:{R_(st[j]) for j in p['jobs']}; R_=lambda x:(x.get('total') or x).get('recipe',1); kept=len(p); ok('what is left of the old recipe makes its last parts',kept>1 and all(own(x)=={1} and x.get('recipe',1)==1 for x in p.values()) and {j for j,x in st.items() if R_(x)==1 and x['state']=='done'}=={j for x in p.values() for j in x['jobs']} and all('recipe 1 of' in x['userSpecifiedSources'] for x in see()['pages'].values()))
    finish(); go(); finish(); recipe(RECIPE=2,HOLD=(2,)); go(); go(); ok('a recipe on hold is not published',len(hub('parts.json'))==kept); recipe(RECIPE=2); go(); go(); p=hub('parts.json'); new=str(kept+1); st=hub('state.json'); m=see(); ok('ten jobs of the new one make a part of their own, and it says so',p[new]['recipe']==2 and own(p[new])=={2} and len(p[new]['jobs'])>=10 and all('-r2.zst' in x or '.zst' not in x for x in m['sets'][f'dromix/russian-draughts-self-play-positions-part-{int(new):03}']) and '| 2 | ' in m['index'] and '**Recipe 2:** a second way' in m['index'] and 'By recipe 2 of the collection' in list(m['pages'].values())[-1]['description'])
    s=p[new]['small']; g_=hub('growth.json'); jobs2=[x['total'] for x in st.values() if x['state']=='done' and R_(x)==2]; ok('its boards of few pieces are one file, each once, and not in the count',s['boards']==different and m['sets'][f'dromix/russian-draughts-self-play-positions-part-{int(new):03}'][s['file']]==s['bytes'] and p[new]['positions']==total['positions']*len(p[new]['jobs']) and g_['small']==tiny['small']*len(jobs2) and f"{different:,}, with the exact result" in list(m['pages'].values())[-1]['description'] and f'{different:,} boards of 2 to 6 pieces' in m['index'] and 'Not counted above' in page())
    ok('and the parts of the old recipe have none',all('small' not in x for x in p.values() if x.get('recipe',1)==1))
    set_(mode='broken small'); finish(); go(); finish(); c=go(); q=hub('parts.json'); ok('a damaged file of them is not published',c[1]==1 and any(x['state']=='chosen' for x in q.values())); set_(mode='good'); go(); ok('and is fetched again',all(x['state']=='public' for x in hub('parts.json').values()) and len(hub('parts.json'))==len(q))
    recipe(); finish(); go(); ok('the way back: new jobs play the old recipe again',{x[1:] for x in count()}=={(1,11)} and len(count())==5)
    # What somebody has to look at is said, once by mail.
    old={'1':dict(state='public',jobs=['1','2','3'],positions=1,files={})}; fresh=lambda st,**k:(set_(**dict(dict(mode='good',others=0,jobs={},sets={},made={}),**k)),put({'state.json':st,'health.json':quiet(),'parts.json':old,'shown':1}))
    fresh(some(10)); recipe(RECIPE=2,HOLD=(2,)); go(); st=hub('state.json'); put({'state.json':{k:x for k,x in st.items() if int(k)<10}}); s=see(); set_(jobs={k:x for k,x in s['jobs'].items() if k.endswith('10')}); go(); ok('a trial missing from the state is found again as the trial',count()==[('10',2,2)]+[(str(j),1,11) for j in(11,12,13,14)])
    s=see(); s['jobs']['dromix/shashki-big-00010']='ERROR'; set_(jobs=s['jobs']); c=go(); ok('and if it fails there is the alarm',c[0]==1 and 'the trial of recipe 2 failed' in page())
    fresh(some(10)); go(); s=see(); s['jobs']['dromix/shashki-big-00010']='COMPLETE'; set_(jobs=s['jobs']); c=go(); ok('a good trial of a recipe on hold: one mail, and the page says that it waits',c==[1,0] and 'No problems.' in page() and 'Recipe 2 is on hold: 1 finished job' in page() and count()[-1]==('15',2,11)); c=go(); ok('no second mail, but the page still says it',c==[0,0] and 'Recipe 2 is on hold' in page()); finish(); c=go(); ok('nor with more jobs of it',c==[0,0] and 'on hold: 2 finished jobs' in page())
    recipe(RECIPE=2); go(); ok('nothing is said once it is not on hold','on hold' not in page())
    set_(mode='early'); finish(); c=go(); s=hub('state.json'); ok('a job that stopped early counts, with an alarm',c[0]==1 and 'stopped early: draws 0.35' in page().lower() and all(x['state']!='failed' for x in s.values()) and hub('growth.json')['total']>=total['positions']*sum(x['state']=='done' for x in s.values())); set_(mode='good'); finish(); go(); ok('and the next good ones end the alarm','No problems.' in page())
    fresh({**some(4),'10':full(10,total=dict(total,recipe=2)),'89':full(89,total=dict(total,recipe=2))}); go(); ok('it is said when groups of boards come again','Since job 90 the groups' in page() and [x[0] for x in count()]==['90','91','92','93','94'])
    shutil.rmtree(T); print('all fine')
if __name__=='__main__': main()
