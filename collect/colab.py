"""colab.py: one look at two Colab processor machines: fetches finished shards, checks them, publishes them as public Kaggle datasets, starts
new machines. GitHub runs it on a schedule, see .github/workflows/collect.yml; a machine goes on by itself between two looks, see `visit`.
The branch `stats-colab` keeps the state, and the sessions encrypted; the release `colab-shards` keeps the shards until a part is published.
A file `stop` in that branch ends it at once; with a file `rest` the machines finish their games and no new one starts. Never uses graphics cards; stops at FLOOR units."""
import base64,hashlib,json,os,re,shutil,subprocess,sys,time
from pathlib import Path
C=Path(__file__).resolve().parent; D=Path(os.environ.get('COLAB_DIR',C/'colab-state')); os.environ.setdefault('STATE_DIR',str(D/'unused')); sys.dont_write_bytecode=True; sys.path.insert(0,str(C))
import publish as P,recipe as R
MACHINES,FLOOR,HOURS,FIRST,PART=2,20,7.5,4,40; REPO='grok-rs/draughts'; RELEASE='colab-shards'; CLI=Path.home()/'.config/colab-cli'
SHARDS=Path(os.environ.get('RUNNER_TEMP','/tmp'))/'colab-shards'; STATE=D/'state.json'
def log(*t): print(time.strftime('%F %T'),re.sub(r'[\w./+=-]{45,}','***',' '.join(map(str,t))),flush=True)  # the log is public: nothing that could be a key
def sh(*c,limit=300,**k):
    try: r=subprocess.run([str(x) for x in c],capture_output=True,text=True,timeout=limit,**k); return r.returncode,r.stdout+r.stderr
    except subprocess.TimeoutExpired: return 1,'timeout'
def load(): return json.loads(STATE.read_text()) if STATE.exists() else dict(next=50101,machines={},shards={},parts={})
def save(s): t=D/'state.tmp'; t.write_text(json.dumps(s,indent=1)); t.replace(STATE)
def units(): m=re.search(r'balance: ([\d.]+)',sh('colab','usage',limit=60)[1]); return float(m[1]) if m else None
def sessions():
    """Names of the open machines, or None if Colab did not answer."""
    c,o=sh('colab','sessions',limit=90); return set(re.findall(r'\[([\w-]+)\]',o))-{'colab'} if c==0 else None
def job(m):
    """The program for a machine. It ends HOURS after the start of the machine, however late the cell comes: 8 hours after the start Colab takes a machine
    away with all that was not fetched (25 of 25 from 25 to 29 December 2026). Looks are mostly 16 minutes apart, and seldom more than 25."""
    t=R.text(m.get('recipe',1),m['job'],round(HOURS-(time.time()-m['start'])/3600,2)); a='(4000000,32000000)'; assert t.count(a)==1; return t.replace(a,'(2000000,8000000)')
def cell(m):
    """The job runs beside the notebook, so a lost connection does not end it; the cell waits for it, so the machine counts as busy. Every cell first
    makes the folder `out`. One that finds it does nothing: a machine plays one job, however often it gets its cell."""
    return f'''import os,subprocess,time
try: os.mkdir('/content/out'); first=True
except FileExistsError: first=False
if first:
    open('/content/job.py','w').write({job(m)!r})
    subprocess.run("pip install -q zstandard; which cargo || curl -sSf https://sh.rustup.rs | sh -s -- -y --profile minimal",shell=True,stdout=subprocess.DEVNULL,stderr=subprocess.DEVNULL)
    p=subprocess.Popen(['python3','-u','/content/job.py'],stdout=open('/content/out/log','w'),stderr=subprocess.STDOUT,start_new_session=True,env={{**os.environ,'OUT':'/content/out','PATH':os.path.expanduser('~/.cargo/bin')+':'+os.environ['PATH']}})
    while p.poll() is None: time.sleep(60); print(open('/content/out/log').read().strip().splitlines()[-1:],flush=True)
    open('/content/out/log','a').write('exit %d\\n'%p.returncode)
'''
def git(*c): return sh('git',*c,cwd=D,limit=120)
def lock():
    from cryptography.fernet import Fernet
    return Fernet(base64.urlsafe_b64encode(hashlib.sha256(b'sessions'+os.environ['COLAB_TOKEN'].encode()).digest()))
def begin():
    """The login and the sessions of the last look."""
    CLI.mkdir(parents=True,exist_ok=True); os.umask(0o077); (CLI/'token.json').write_text(os.environ['COLAB_TOKEN']); f=D/'sessions.enc'
    try: f.exists() and (CLI/'sessions.json').write_bytes(lock().decrypt(f.read_bytes()))
    except Exception as e: log('the old sessions cannot be read, was the login changed?',type(e).__name__)
def keep():
    """Sends the state: one commit on the branch `stats-colab`, which only this writes."""
    f=CLI/'sessions.json'
    if f.exists(): (D/'sessions.enc').write_bytes(lock().encrypt(f.read_bytes()))
    git('add','-A')
    git('-c','user.name=grok-rs','-c','user.email=37833861+grok-rs@users.noreply.github.com','commit','-q','--allow-empty',*(['--amend','--reset-author'] if git('rev-parse','-q','--verify','HEAD')[0]==0 else []),'-m','State of the Colab machines'); c,o=git('push','-q','--force','origin','HEAD:refs/heads/stats-colab')
    if c: log('state not sent:',' '.join(o.split())[-160:])
    return c==0
def put(name): return sh('gh','release','upload',RELEASE,SHARDS/name,'--clobber','-R',REPO,limit=900)[0]==0
def bring(name):
    if not (SHARDS/name).exists(): SHARDS.mkdir(exist_ok=True); sh('gh','release','download',RELEASE,'-p',name,'-D',SHARDS,'-R',REPO,limit=900)
    return (SHARDS/name).exists()
def drop(name): (SHARDS/name).unlink(missing_ok=True); sh('gh','release','delete-asset',RELEASE,name,'-y','-R',REPO)
def hold(n,code):
    """Hands a cell to the machine and leaves. The cell stays busy as long as the job."""
    f=D/f'{n}.cell'; f.write_text(code); p=subprocess.Popen(['colab','exec','-s',n,'--timeout','3600'],stdin=open(f),stdout=subprocess.DEVNULL,stderr=subprocess.DEVNULL); time.sleep(45); p.kill(); p.wait(); f.unlink()
def visit(s):
    """Connects to the cell of every machine for a moment, at every look; to a new one 8 minutes after its start. Although the cell is busy, Colab
    took machines away 11 minutes after their start without a second connection, and one an hour after its last (measured on 2026-12-25).
    `hold` does not see whether the cell arrives. If nothing runs there and the machine never wrote a line, it gets the cell again."""
    if not s['machines']: return
    import requests,websocket
    from colab_cli.common import state
    time.sleep(max(0,max(m['start'] for m in s['machines'].values())+480-time.time()))
    for n,m in s['machines'].items():
        for again in range(3):
            try:
                x=state.get_session(n,True); h={'X-Colab-Runtime-Proxy-Token':x.token}; ks=requests.get(x.url.rstrip('/')+'/api/kernels',headers=h,timeout=20).json()
                k=next((k for k in ks if k['execution_state']=='busy'),ks[0] if ks else dict(execution_state='missing'))  # a cell that comes again can have a kernel of its own
                if ks: c=websocket.create_connection(re.sub('^http','ws',x.url.rstrip('/'))+f"/api/kernels/{k['id']}/channels",header=[f'{a}: {b}' for a,b in h.items()],timeout=20); time.sleep(20); c.close(); m['visited']=time.time(); save(s)
                log(n,'visited, its cell is',k['execution_state'])
                if k['execution_state']!='busy' and 'line' not in m: hold(n,cell(m)); log(n,'got its cell again')
                break
            except Exception as e: log(n,'could not be visited:',type(e).__name__); time.sleep(10)
def start(s):
    j=s['next']; n=f'plays-{j}'; s['next']+=1; m=s['machines'][n]=dict(job=j,start=time.time(),got=0,recipe=R.COLAB); save(s)
    c,o=sh('colab','new','-s',n); keep()  # at once, so that no machine is forgotten
    if n not in(sessions() or ()): log('no machine:',' '.join(o.split())[-160:]); s['machines'].pop(n); save(s); sh('colab','stop','-s',n); return False
    hold(n,cell(m)); log(n,'plays'); return True
def fetch(s,n,m):
    """Takes the shards the machine has reported. A shard that fails the check is not kept."""
    f=SHARDS.with_name('machine.log'); f.unlink(missing_ok=True); c,o=sh('colab','download','-s',n,'/content/out/log',f)
    if not f.exists(): return None
    t=f.read_text(); m.update(line=t.strip().splitlines()[-1][-200:] if t.strip() else '',seen=time.time()) if t.strip().splitlines()[-1:]!=[m.get('line')] else None; told=[json.loads(x) for x in re.findall(r'^T (\{.*\})$',t,re.M)]; SHARDS.mkdir(exist_ok=True)
    for i in range(m['got'],len(told)):
        name=f"big-{m['job']:05}-{i:02}{R.tag(told[i].get('recipe',1))}.zst"; q=SHARDS/(name+'.part'); q.unlink(missing_ok=True); sh('colab','download','-s',n,'/content/out/'+name,q,limit=900); old=told[i-1] if i else dict.fromkeys(told[i],0); new={k:told[i][k]-old[k] for k in('positions','searches','games','bytes','small','small_bytes') if k in told[i]}; y=R.small(name)
        if not q.exists() or q.stat().st_size!=new['bytes']: log(name,'did not arrive whole, again later'); return t
        if 'small' in new:
            # They come first: with the shard the machine has nothing more to give. Damaged ones are left out, the shard is not.
            u=SHARDS/(y+'.part'); u.unlink(missing_ok=True); sh('colab','download','-s',n,'/content/out/'+y,u,limit=900)
            if not u.exists() or u.stat().st_size!=new['small_bytes']: log(y,'did not arrive whole, again later'); return t
            try: assert P.check_small(u)==new['small']; u.rename(SHARDS/y)
            except Exception as e: log('REFUSED',y,e); u.unlink(); new.pop('small'); new.pop('small_bytes')
        try: assert P.check(q)==new['positions']; good=True
        except Exception as e: log('REFUSED',name,e); q.unlink(); (SHARDS/y).unlink(missing_ok=True); good=False
        if good:
            q.rename(SHARDS/name)
            if not all(put(a) for a in([y] if 'small' in new else [])+[name]): log(name,'could not be stored, again later'); return t
            s['shards'][name]=new; log(name,f"{new['positions']:,} positions")
        m['got']=i+1; save(s)
    return t
def close(s,n,why):
    for _ in range(4):
        sh('colab','stop','-s',n); x=sessions()
        if x is not None and n not in x: break
        time.sleep(10)
    else: log('MACHINE STILL OPEN',n); return
    s['machines'].pop(n); save(s); log(n,'closed:',why)
ref=lambda k:f'{P.INDEX}-colab-{int(k):03}'; title=lambda k:f'Russian draughts self-play positions, Colab {int(k):03}'
def rows(s,x): return {y:(s['shards'][y]['positions'],s['shards'][y]['bytes']) for y in x['names']}
def dress(s):
    for k,x in s['parts'].items():
        if x['state']!='public' or x.get('page',True): continue
        try: P.page.dress(P.kaggle,SHARDS.with_name('colab-page'),ref(k),title(k),f'Colab part {int(k)}',x,rows(s,x),'Google Colab'); x['page']=True; save(s); log('page:',ref(k))
        except Exception as e: log('no page yet:',e)
def publish(s):
    dress(s)
    p=next(((k,x) for k,x in s['parts'].items() if x['state']!='public'),None)
    if p is None:
        used={y for x in s['parts'].values() for y in x['names']}; free={}
        for y in sorted(set(s['shards'])-used): free.setdefault(R.of(y),[]).append(y)
        # One recipe a part; what is left of one that is no longer played makes a smaller part.
        played={R.COLAB}|{m.get('recipe',1) for m in s['machines'].values()}; n=next((n for n,y in sorted(free.items()) if n not in R.HOLD and (len(y)>=(PART if s['parts'] else FIRST) or n not in played)),None)
        if n is None: return
        k=str(len(s['parts'])+1); names=free[n][:PART]; p=(k,dict(state='chosen',recipe=n,names=names,**{a:sum(s['shards'][y][a] for y in names) for a in('positions','searches','games','bytes')})); s['parts'][k]=p[1]; save(s)
    k,x=p; f=SHARDS.with_name('colab-part'); want={y:s['shards'][y]['bytes'] for y in x['names']}
    if x['state']=='chosen':
        if not P.listed(ref(k)):
            shutil.rmtree(f,ignore_errors=True); f.mkdir()
            tiny=[R.small(y) for y in x['names'] if 'small' in s['shards'][y]]
            if not all([bring(y) for y in x['names']+tiny]): log('a shard could not be fetched, again later'); return
            for y in x['names']: shutil.copy(SHARDS/y,f/y)
            if tiny: x['small']=P.few([SHARDS/y for y in tiny],f/f"small-colab-{int(k):03}{R.tag(x.get('recipe',1))}.zst"); save(s)
            shutil.copy(C/'dataset/read_positions.py',f); (f/'totals.json').write_text(json.dumps({**{a:x[a] for a in('positions','searches','games','bytes')},'shards':len(want),'recipe':x.get('recipe',1),**({'small':x['small']['boards'],'small_bytes':x['small']['bytes']} if tiny else {})}))
            P.meta(f,ref(k),title(k),P.page.subtitle(x),P.page.about(ref(k),title(k),f'Colab part {int(k)}',x,rows(s,x))); c,o=P.kaggle('datasets','create','-p',f,'--public','-q',limit=3*3600)
            if c or 'being created' not in o: log('not sent',ref(k),' '.join(o.split())[-200:]); return
        x['state']='sent'; save(s); log('sent',ref(k))
    have=P.listed(ref(k))
    if x.get('small'): want[x['small']['file']]=x['small']['bytes']
    if 'totals.json' in have and all(have.get(a)==b for a,b in want.items()):
        x.update(state='public',page=False); save(s); shutil.rmtree(f,ignore_errors=True); [drop(z) for y in x['names'] for z in([R.small(y)] if 'small' in s['shards'][y] else [])+[y]]; log('public:',ref(k),f"{x['positions']:,} positions"); dress(s)
def failed(s,yes): s['bad']=s.get('bad',0)+1 if yes else 0; s['badtime']=time.time(); save(s)
def tick(s):
    stop=(D/'stop').exists(); rest=(D/'rest').exists(); x=sessions(); u=units()
    s['silent']=s.get('silent') or time.time() if x is None or u is None else 0
    if s['silent']: log('Colab does not answer'); tell(s,u); publish(s); return
    for n,m in list(s['machines'].items()):
        if n not in x: log(n,'is gone, shards kept:',m['got']); s['machines'].pop(n); save(s); continue
        t=fetch(s,n,m); age=time.time()-m['start']; told=len(re.findall(r'^T \{',t or '',re.M))
        if t and re.search(r'^exit -?\d+$',t,re.M) and (m['got']>=told or age>13*3600): good='exit 0' in t and 'STOPPED EARLY' not in t; close(s,n,'finished' if good else 'the job failed: '+' '.join(t.split())[-200:]); failed(s,not good)
        elif stop or u<=FLOOR: close(s,n,'stopped' if stop else f'{u} units left')
        elif age>13*3600 or time.time()-m.get('seen',m['start'])>2.5*3600: close(s,n,'nothing new from it for too long'); failed(s,True)
    # After three failures in a row one machine is tried every six hours.
    room=MACHINES if s.get('bad',0)<3 else int(time.time()-s['badtime']>6*3600)
    while not stop and not rest and u>FLOOR and len(s['machines'])<room:
        if not start(s): break
    tell(s,u); keep(); visit(s)  # before publishing, which can take longer than a new machine waits
    publish(s); tell(s,u)
    log(f"units {u}, machines {len(s['machines'])}, positions {sum(a['positions'] for a in s['shards'].values()):,}")
def tell(s,u):
    """The state of the machines, for the website: one commit on the branch `stats-colab`, which only this service writes."""
    g=D; now=time.time(); s['units']=u or s.get('units'); on=[dict(name=f"Colab {m['job']}",state='playing' if m['got'] else 'starting',start=int(m['start']),hours=HOURS,positions=sum(v['positions'] for k,v in s['shards'].items() if k.startswith(f"big-{m['job']:05}-"))) for m in s['machines'].values()]
    low=(s['units'] or 99)<=FLOOR; stop=(D/'stop').exists(); rest=(D/'rest').exists(); used={y for p in s['parts'].values() if p['state']=='public' for y in p['names']}
    if on or low or stop or rest or not s.get('playing'): s['playing']=now
    problem='three failed Colab machines in a row' if s.get('bad',0)>=3 else 'Colab has not answered for six hours' if s['silent'] and now-s['silent']>6*3600 else 'no Colab machine for a day' if now-s['playing']>86400 else ''
    note='Stopped by hand.' if stop else 'No new jobs: the collection is stopped or full.' if rest else f'Finished: the limit of {FLOOR} units is reached.' if low else ''; save(s)
    (g/'status.json').write_text(json.dumps(dict(updated=int(now),units=s['units'],note=note,problem=problem,machines=on,waiting=sum(v['positions'] for k,v in s['shards'].items() if k not in used)))+'\n')

if __name__=='__main__':
    D.mkdir(exist_ok=True); begin()
    try: tick(load())
    finally: sent=keep()
    sys.exit(not sent)
