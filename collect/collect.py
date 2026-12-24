"""collect.py once | status: keeps the free Kaggle processor sessions busy with job.py. GitHub runs it on a schedule, see .github/workflows/collect.yml.
The state is in the branch `stats`; a file `stop` there ends the collection."""
import json,os,re,shutil,subprocess,sys,time
import growth
from pathlib import Path
D=Path(__file__).resolve().parent; STATE=growth.OUT/'state.json'; TEMP=Path(os.environ.get('RUNNER_TEMP','/tmp'))/'collect'; LIMIT_GB=1450; SLOTS=5; refused=[]
state=json.loads(STATE.read_text()) if STATE.exists() else {}
def save(): t=STATE.with_suffix('.tmp'); t.write_text(json.dumps(state,indent=1)); t.replace(STATE)
def log(*t): print(time.strftime('%F %T'),*t,flush=True)
def kaggle(*c):
    try: r=subprocess.run(['kaggle','kernels',*map(str,c)],capture_output=True,text=True,timeout=120); return r.stdout+r.stderr
    except subprocess.TimeoutExpired: return 'timeout'
name=lambda j:f'shashki-big-{int(j):05}'
def text(job,hours):
    t=(D/'job.py').read_text()
    for a,b in(('@PATCH@',(D/'patch.py').read_text()),('@STORE@',(D/'store.py').read_text()),('@JOB@',str(job)),('@HOURS@',str(hours))): assert t.count(a)==1,a; t=t.replace(a,b)
    return t
def push(job):
    # The first three are short, to see the real speed and check the data before the long ones.
    hours=2 if job<=3 else 11; k=name(job); d=TEMP/k; d.mkdir(parents=True,exist_ok=True); (d/'run.py').write_text(text(job,hours))
    (d/'kernel-metadata.json').write_text(json.dumps(dict(id='dromix/'+k,title=k,code_file='run.py',language='python',kernel_type='script',is_private=True,enable_gpu=False,enable_tpu=False,enable_internet=True,dataset_sources=[],competition_sources=[],kernel_sources=[])))
    o=kaggle('push','-p',d)
    if 'successfully pushed' not in o: log('not taken',k,o.strip()[-160:]); 'Maximum batch' in o or refused.append('Kaggle did not take a job: '+' '.join(o.split())[-160:]); return False
    state[str(job)]=dict(state='running',start=time.time(),hours=hours); save(); log('started',k,hours,'h'); return True
def look(j):
    x=state[j]; m=re.search(r'KernelWorkerStatus\.(\w+)',kaggle('status','dromix/'+name(j))); s=m[1] if m else '?'
    late=time.time()-x['start']-x['hours']*3600
    if x['state']=='running' and (s=='?' and late>3*3600 or s not in('?','COMPLETE','ERROR') and not s.startswith('CANCEL') and late>12*3600): x.update(state='failed',end=time.time(),total=None,why='lost'); save(); log(name(j),'lost'); return
    if s=='COMPLETE' or s=='ERROR' or s.startswith('CANCEL'):
        o=kaggle('logs','dromix/'+name(j)); t=re.findall(r'T (\{.*?\})',o.replace('\\"','"'))
        # Finished, but its report did not arrive: ask again later instead of losing the job.
        if s=='COMPLETE' and not t and x.get('tries',0)<12: x['tries']=x.get('tries',0)+1; save(); return
        x.update(state='done' if s=='COMPLETE' and t else 'failed',end=time.time(),total=json.loads(t[-1]) if t else None,why='' if s=='COMPLETE' else s); save(); log(name(j),x['state'],x['total'])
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
    now=time.time(); colab(); note=''
    for j in [j for j,x in state.items() if x['state']=='running' or x.get('why')=='lost' and now-x['start']<7*86400]: look(j)
    ends=[x for x in sorted(state.values(),key=lambda x:x.get('end',9e99)) if x['state'] in('done','failed')][-3:]; bad=len(ends)==3 and all(x['state']=='failed' for x in ends); room=SLOTS
    if (growth.OUT/'stop').exists() or sums()['bytes']>LIMIT_GB*1e9: note='No new jobs: the collection is stopped or full.'; room=0
    elif bad: room=1 if now-ends[-1]['end']>6*3600 else 0; note='After three failed jobs in a row one job is tried every six hours.'
    while sum(x['state']=='running' for x in state.values())<room:
        job=max(map(int,state),default=0)+1
        if 'KernelWorkerStatus' in kaggle('status','dromix/'+name(job)): state[str(job)]=dict(state='running',start=time.time(),hours=2 if job<=3 else 11); save(); log('found again',name(job)); continue
        if not push(job): note=note or ('' if refused else "Kaggle's five places are taken; the next job starts when one is free."); break
        growth.publish(state)
    due=health('jobs','three failed jobs in a row' if bad else refused[-1] if refused else None,note); c=growth.status.colab(); due=health('colab',c.get('problem') or None) or due
    log('published',growth.publish(state))
    if due: raise SystemExit(1)
def status():
    s=sums(); on=[j for j,x in state.items() if x['state']=='running']; print(f"{s['positions']/1e9:.3f} billion positions ({s['searches']/max(1,s['positions']):.0%} from searches), {s['games']/1e6:.2f} million games, {s['bytes']/1e9:.2f} GB; running: {on}; failed: {[j for j,x in state.items() if x['state']=='failed']}")
if __name__=='__main__': dict(once=once,status=status)[sys.argv[1]]()
