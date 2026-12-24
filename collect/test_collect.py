"""Rehearsal of the whole schedule: python test_collect.py. Every pass is a new machine; Kaggle and GitHub are pretended by a program and a folder."""
import json,os,shutil,subprocess,sys,tempfile
from pathlib import Path
import numpy as np
D=Path(__file__).resolve().parent
KAGGLE='''#!%s
import json,os,shutil,sys
from pathlib import Path
T=Path(%r); w=json.loads((T/'world.json').read_text()); a=sys.argv[1:]; mode=w['mode']
def end(text,code=0): (T/'world.json').write_text(json.dumps(w)); print(text); sys.exit(code)
if mode=='no login': end('Unauthenticated',1)
if a[:2]==['kernels','status']: s=w['jobs'].get(a[2]); end('has status "KernelWorkerStatus.%%s"'%%s if s else '404 Client Error',0 if s else 1)
if a[:2]==['kernels','push']:
    n=json.loads((Path(a[3])/'kernel-metadata.json').read_text()); assert n['is_private'] and not n['enable_gpu']; compile((Path(a[3])/'run.py').read_text(),'run.py','exec')
    if sum(s=='RUNNING' for s in w['jobs'].values())+w['others']>=5: end('Kernel push error: Maximum batch CPU session count of 5 reached.',1)
    w['jobs'][n['id']]='RUNNING'; w['pushed']+=1; end('Kernel version 1 successfully pushed.')
if a[:2]==['kernels','logs']: end('' if mode=='log late' else 'T '+(T/'total.json').read_text())
if a[:2]==['kernels','output']:
    d=Path(a[4]); d.mkdir(parents=True)
    for i,x in enumerate(sorted((T/'shards').glob('*.zst'))): shutil.copy(x,d/(a[2].split('/')[1].replace('shashki-','')+'-%%02d.zst'%%i))
    if mode=='broken': f=next(d.glob('*.zst')); b=bytearray(f.read_bytes()); b[len(b)//2]^=255; f.write_bytes(b)
    end('')
if a[:2]==['datasets','files']: f=w['sets'].get(a[2]); end('name,size,creationDate\\n'+''.join('%%s,%%d,x\\n'%%x for x in f.items()) if f else '404',0 if f else 1)
if a[:2]==['datasets','download']:
    if a[2] in w['colab']: (Path(a[6])/'totals.json').write_text(json.dumps(w['colab'][a[2]]))
    end('')
if a[:2]==['datasets','create']:
    if mode=='cut': end('connection lost',1)
    p=Path(a[3]); m=json.loads((p/'dataset-metadata.json').read_text()); assert len(m['title'])<=50 and len(m['id'].split('/')[1])<=50 and 20<=len(m['subtitle'])<=80 and len(list(p.iterdir()))<=50
    assert m['id'] not in w['sets']; w['sets'][m['id']]={x.name:x.stat().st_size for x in p.iterdir()}; end('Your public Dataset is being created.')
if a[:2]==['datasets','metadata']: w['index']=json.loads((Path(a[4])/'dataset-metadata.json').read_text())['description']; end('successfully updated dataset metadata')
end('unknown '+' '.join(a),2)
'''
def main():
    T=Path(tempfile.mkdtemp()); run=lambda *c,**k:subprocess.run([str(x) for x in c],check=True,capture_output=True,text=True,**k).stdout
    ns={}; exec('import subprocess,sys\nimport numpy as np\n'+(D/'store.py').read_text(),ns); sys.path.insert(0,str(D/'dataset')); import read_positions as P
    rng=np.random.default_rng(1); (T/'shards').mkdir(); total=dict(positions=0,searches=0,games=99,bytes=0,shards=4)
    inner=[P.square(x,y) for y in range(1,7) for x in range(y%2,8,2)]
    for i in range(4):
        r=np.zeros(3000,ns['R'])
        for q in r: s=rng.permutation(inner)[:10]; q['white']=sum(1<<int(x) for x in s[:5]); q['black']=sum(1<<int(x) for x in s[5:])
        r['score']=rng.integers(-900,900,3000); r['visited']=rng.random(3000)<.8; r['result']=np.where(r['visited']==1,0,rng.choice([-1,0,0,1],3000)); c=ns['pack'](r); (T/f'shards/{i}.zst').write_bytes(c); total['positions']+=3000; total['searches']+=int(r['visited'].sum()); total['bytes']+=len(c)
    (T/'total.json').write_text(json.dumps(total)); world=dict(mode='good',others=5,jobs={},sets={},pushed=0,index='',colab={}); (T/'world.json').write_text(json.dumps(world))
    (T/'bin').mkdir(); (T/'bin/kaggle').write_text(KAGGLE%(sys.executable,str(T))); (T/'bin/kaggle').chmod(0o755)
    run('git','init','-q','--bare','-b','stats',T/'hub'); run('git','init','-q','-b','stats',T/'seed'); (T/'seed/x').write_text('x'); g=['git','-C',T/'seed','-c','user.name=a','-c','user.email=a@b']; run(*g,'add','-A'); run(*g,'commit','-qm','x'); run(*g,'push','-q',T/'hub','stats')
    set_=lambda **k:(T/'world.json').write_text(json.dumps({**json.loads((T/'world.json').read_text()),**k})); see=lambda:json.loads((T/'world.json').read_text())
    def go():
        for d in('state','temp'): shutil.rmtree(T/d,ignore_errors=True)
        run('git','clone','-q','--depth','1','-b','stats','file://'+str(T/'hub'),T/'state'); (T/'temp').mkdir()
        env={**os.environ,'PATH':f"{T/'bin'}:{os.environ['PATH']}",'STATE_DIR':str(T/'state'),'RUNNER_TEMP':str(T/'temp'),'PYTHONDONTWRITEBYTECODE':'1'}; codes=[]
        for c in(['collect.py','once'],['publish.py']): x=subprocess.run([sys.executable,'-u',D/c[0],*c[1:]],env=env,capture_output=True,text=True); codes.append(x.returncode); last=(x.stdout+x.stderr).strip(); assert 'Traceback' not in last,last
        return codes
    hub=lambda f:json.loads(run('git','-C',T/'hub','show','stats:'+f)); finish=lambda:set_(jobs={j:'COMPLETE' for j in see()['jobs']})
    def ok(what,x): print('ok  ' if x else 'BAD ',what); assert x
    ok('Kaggle is full: nothing starts, no alarm',go()==[0,0] and see()['pushed']==0)
    set_(others=2); ok('three free places: three jobs',go()==[0,0] and see()['pushed']==3 and len(hub('state.json'))==3); ok('nothing new: nothing started twice',go()==[0,0] and see()['pushed']==3)
    before=hub('growth.json')['total']; finish(); set_(mode='log late',others=5); go(); ok('a report that comes late does not lose the job',all(x['state']=='running' for x in hub('state.json').values()))
    set_(mode='broken'); ok('a damaged shard is refused, with one alarm',go()==[0,1] and not see()['sets'] and hub('growth.json')['total']==before+36000); ok('the same alarm only once a day',go()==[0,0] and not see()['sets'])
    set_(mode='cut'); go(); ok('an upload that is cut off publishes nothing',not see()['sets']); set_(mode='good'); go(); ok('the next machine does it again',len(see()['sets'])==1 and hub('parts.json')['1']['state']=='public' and 'Part 1]' in see()['index']); go(); ok('nothing is published twice',len(see()['sets'])==1)
    old=hub('growth.json')['total']; set_(colab={'dromix/russian-draughts-self-play-positions-colab-001':dict(positions=777,searches=600,games=9,bytes=2800,shards=1)}); go(); go(); ok('a part from Colab is counted once and listed',hub('growth.json')['total']==old+777 and '| [Colab part 1]' in see()['index'] and len(see()['sets'])==1)
    set_(others=0)
    for _ in range(2): go(); finish()
    go(); ok('ten more finished jobs make part 2',len(see()['sets'])==2 and len(hub('parts.json')['2']['jobs'])>=10 and '| [Part 2]' in see()['index'])
    n=see()['pushed']; s=hub('state.json'); j=max(s,key=int); s.pop(j); run('git','clone','-q',T/'hub',T/'e'); (T/'e/state.json').write_text(json.dumps(s)); g[2]=T/'e'; run(*g,'commit','-qam','x'); run(*g,'push','-q'); go(); ok('a job missing from the state is found again',see()['pushed']==n and j in hub('state.json'))
    ok('one commit on the branch',run('git','-C',T/'hub','rev-list','--count','stats').strip()=='1')
    f=hub('state.json')
    set_(mode='no login',others=0); shutil.rmtree(T/'e'); run('git','clone','-q',T/'hub',T/'e'); (T/'e/problem.txt').write_text('0 x\n'); [x.update(state='done',total=total,end=x.get('end',1.8e9)) for x in f.values()]; (T/'e/state.json').write_text(json.dumps(f)); run(*g,'commit','-qam','x'); run(*g,'push','-q'); ok('a login that no longer works raises the alarm',go()[0]==1)
    shutil.rmtree(T); print('all fine')
if __name__=='__main__': main()
