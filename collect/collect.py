"""collect.py once | status: keeps the free Kaggle processor sessions busy with job.py. GitHub runs it on a schedule, see .github/workflows/collect.yml.
The state is in the branch `stats`; a file `stop` there ends the collection."""
import json,os,re,shutil,subprocess,sys,time
import growth,recipe as R
from pathlib import Path
D=Path(__file__).resolve().parent; STATE=growth.OUT/'state.json'; TEMP=Path(os.environ.get('RUNNER_TEMP','/tmp'))/'collect'; LIMIT_GB=1450; SLOTS=R.SLOTS; refused=[]
state=json.loads(STATE.read_text()) if STATE.exists() else {}
def save(): t=STATE.with_suffix('.tmp'); t.write_text(json.dumps(state,indent=1)); t.replace(STATE)
def log(*t): print(time.strftime('%F %T'),*t,flush=True)
def kaggle(*c):
    try: r=subprocess.run(['kaggle','kernels',*map(str,c)],capture_output=True,text=True,timeout=120); return r.stdout+r.stderr
    except subprocess.TimeoutExpired: return 'timeout'
name=lambda j:f'shashki-big-{int(j):05}'
made=lambda x:(x.get('total') or x).get('recipe',1)  # by which recipe; a job from before there were numbers says nothing
parts=lambda n:'{part}' in str(R.RECIPES.get(n,{}).get('options'))  # whether its jobs have groups of boards
proven=lambda n:any(x['state']=='done' and made(x)==n for x in state.values())
def turn(now):
    """Recipe and hours of the next job. A new recipe is tried in one short job, again six hours after a failure; until it has finished well the others play the one before."""
    n=R.RECIPE; mine=[x for x in state.values() if made(x)==n]
    if n==R.BEFORE or proven(n): return n,11
    return (R.BEFORE,11) if any(x['state']=='running' or now-x.get('end',now)<6*3600 for x in mine) else (n,2)
def push(job):
    # The first three are short, to see the real speed and check the data before the long ones.
    n,hours=turn(time.time()); hours=2 if job<=3 else hours; k=name(job); d=TEMP/k; d.mkdir(parents=True,exist_ok=True); (d/'run.py').write_text(R.text(n,job,hours))
    (d/'kernel-metadata.json').write_text(json.dumps(dict(id='dromix/'+k,title=k,code_file='run.py',language='python',kernel_type='script',is_private=True,enable_gpu=False,enable_tpu=False,enable_internet=True,dataset_sources=[],competition_sources=[],kernel_sources=[])))
    o=kaggle('push','-p',d)
    if 'successfully pushed' not in o: log('not taken',k,o.strip()[-160:]); 'Maximum batch' in o or refused.append('Kaggle did not take a job: '+' '.join(o.split())[-160:]); return False
    state[str(job)]=dict(state='running',start=time.time(),hours=hours,recipe=n); save(); log('started',k,hours,'h, recipe',n); return True
def look(j):
    x=state[j]; m=re.search(r'KernelWorkerStatus\.(\w+)',kaggle('status','dromix/'+name(j))); s=m[1] if m else '?'
    late=time.time()-x['start']-x['hours']*3600
    if x['state']=='running' and (s=='?' and late>3*3600 or s not in('?','COMPLETE','ERROR') and not s.startswith('CANCEL') and late>12*3600): x.update(state='failed',end=time.time(),total=None,why='lost'); save(); log(name(j),'lost'); return
    if s=='COMPLETE' or s=='ERROR' or s.startswith('CANCEL'):
        o=kaggle('logs','dromix/'+name(j)); t=re.findall(r'T (\{.*?\})',o.replace('\\"','"'))
        early=re.search(r'(STOPPED EARLY: [\w .,:%-]*)',o)  # a later shard failed its check; those before it are good and count
        # Finished, but its report did not arrive: ask again later instead of losing the job.
        if s=='COMPLETE' and not t and x.get('tries',0)<12: x['tries']=x.get('tries',0)+1; save(); return
        x.update(state='done' if s=='COMPLETE' and t else 'failed',end=time.time(),total=json.loads(t[-1]) if t else None,why=(early[1] if early else '') if s=='COMPLETE' else s); save(); log(name(j),x['state'],x['total'])
def sums(): t=[x['total'] for x in state.values() if x.get('total') and x['state']=='done']; return {k:sum(a[k] for a in t) for k in('positions','searches','games','bytes')}
def health(kind,what=None,note=None,alarm=True):
    """Remembers a problem, or that it is over (what=None). True if a mail is due: once a day for as long as it lasts."""
    f=growth.OUT/'health.json'; h=json.loads(f.read_text()) if f.exists() else {}; x=h.setdefault(kind,dict(mail=0)); due=bool(what) and alarm and time.time()-x['mail']>86400
    if what: log('PROBLEM:',what)
    x['what']=what
    if due: x['mail']=time.time()
    if note is not None: h['note']=note
    f.write_text(json.dumps(h,indent=1)); return due
def colab():
    """Parts played on Colab are published from there as numbered datasets with their totals; add the new ones to the count."""
    parts=growth.colab(); new=False
    while True:
        k=str(len(parts)+1); d=TEMP/'colab'; shutil.rmtree(d,ignore_errors=True); d.mkdir(parents=True)
        try: subprocess.run(['kaggle','datasets','download','dromix/russian-draughts-self-play-positions-colab-'+k.zfill(3),'-f','totals.json','-p',str(d)],capture_output=True,timeout=120)
        except subprocess.TimeoutExpired: return new
        if not (d/'totals.json').exists(): return new
        parts[k]=dict(total=json.loads((d/'totals.json').read_text()),end=time.time()); (growth.OUT/'colab.json').write_text(json.dumps(parts,indent=1)); new=True; log('Colab part',k,parts[k]['total'])
def once():
    """Looks after the running jobs and fills the free places. The state is pushed after every new job, so none is forgotten.
    Heals itself: a job Kaggle lost gives its place back, and counts if it turns up again; after three failures in a row one job is tried every six hours."""
    now=time.time(); colab(); note=''; trial=False
    for j in [j for j,x in state.items() if x['state']=='running' or x.get('why')=='lost' and now-x['start']<7*86400]: look(j)
    ends=[x for x in sorted(state.values(),key=lambda x:x.get('end',9e99)) if x['state'] in('done','failed')][-3:]; bad=len(ends)==3 and all(x['state']=='failed' for x in ends); room=SLOTS
    if (growth.OUT/'stop').exists() or sums()['bytes']>LIMIT_GB*1e9: note='No new jobs: the collection is stopped or full.'; room=0
    elif bad: room=1 if now-ends[-1]['end']>6*3600 else 0; note='After three failed jobs in a row one job is tried every six hours.'
    while sum(x['state']=='running' for x in state.values())<room:
        job=max(map(int,state),default=0)+1
        if 'KernelWorkerStatus' in kaggle('status','dromix/'+name(job)): n,hours=turn(now); state[str(job)]=dict(state='running',start=time.time(),hours=2 if job<=3 else hours,recipe=n); save(); log('found again',name(job)); continue  # what it plays is not known until it reports: while no trial runs, it counts as the trial
        if not push(job): note=note or ('' if refused else "Kaggle's five places are taken; the next job starts when one is free."); break
        growth.publish(state)
    for n in sorted(n for n in R.HOLD if proven(n)):
        out={j for p in growth.status.read(growth.OUT/'parts.json',{}).values() for j in p['jobs']}; wait=[x for j,x in sorted(state.items(),key=lambda a:int(a[0])) if x['state']=='done' and made(x)==n and j not in out]
        if wait:
            note=f'{note} Recipe {n} is on hold: {len(wait)} finished job{'s wait' if len(wait)>1 else ' waits'} unpublished until somebody has looked.'.strip()
            # One mail, when the trial has finished.
            if n==R.RECIPE and not any(x.get('told') for x in wait): t=wait[0]['total']; wait[0]['told']=trial=True; save(); log(f"THE TRIAL OF RECIPE {R.RECIPE} HAS FINISHED: {t['positions']:,} positions, {t['positions']/max(1,t.get('seconds',0)):.0f} a second, {t['searches']/t['positions']:.0%} from searches. Look at it, then empty HOLD in recipe.py")
    again=[int(j) for j,x in state.items() if made(x)==R.RECIPE and parts(made(state.get(str(int(j)-80),dict(recipe=0))))] if parts(R.RECIPE) else []  # two recipes with parts share the groups
    if again: note=f'{note} Since job {min(again)} the groups of boards are used a second time.'.strip()
    tried=[x for x in state.values() if made(x)==R.RECIPE]; due=health('recipe',f'the trial of recipe {R.RECIPE} failed' if R.RECIPE!=R.BEFORE and not proven(R.RECIPE) and any(x['state'] in('failed','refused') for x in tried) else None)
    due=health('jobs','three failed jobs in a row' if bad else refused[-1] if refused else None,note) or due or trial; short=[(j,x) for j,x in state.items() if any(x is y for y in ends) and str(x.get('why','')).startswith('STOPPED')]; due=health('early',f"{name(short[-1][0])} {short[-1][1]['why'][:120]}" if short else None) or due; c=growth.status.colab(); due=health('colab',c.get('problem') or None) or due
    log('published',growth.publish(state))
    if due: raise SystemExit(1)
def status():
    s=sums(); on=[j for j,x in state.items() if x['state']=='running']; print(f"{s['positions']/1e9:.3f} billion positions ({s['searches']/max(1,s['positions']):.0%} from searches), {s['games']/1e6:.2f} million games, {s['bytes']/1e9:.2f} GB; running: {on}; failed: {[j for j,x in state.items() if x['state']=='failed']}")
if __name__=='__main__': dict(once=once,status=status)[sys.argv[1]]()
