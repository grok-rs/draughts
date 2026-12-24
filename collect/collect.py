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
    if s=='COMPLETE' or s=='ERROR' or s.startswith('CANCEL'):
        o=kaggle('logs','dromix/'+name(j)); t=re.findall(r'T (\{.*?\})',o.replace('\\"','"'))
        # Finished, but its report did not arrive: ask again later instead of losing the job.
        if s=='COMPLETE' and not t and x.get('tries',0)<12: x['tries']=x.get('tries',0)+1; save(); return
        x.update(state='done' if s=='COMPLETE' and t else 'failed',end=time.time(),total=json.loads(t[-1]) if t else None,why='' if s=='COMPLETE' else s); save(); log(name(j),x['state'],x['total'])
def sums(): t=[x['total'] for x in state.values() if x.get('total') and x['state']=='done']; return {k:sum(a[k] for a in t) for k in('positions','searches','games','bytes')}
def problem(what):
    """Fails the run, so that GitHub writes a mail, but only once a day for as long as it lasts."""
    f=growth.OUT/'problem.txt'; old=float(f.read_text().split()[0]) if f.exists() else 0; log('PROBLEM:',what)
    if time.time()-old<86400: return
    f.write_text(f'{time.time():.0f} {what}\n'); growth.publish(state); raise SystemExit(1)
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
    """Looks after the running jobs and fills the free places. The state is pushed after every new job, so none is forgotten."""
    before=json.dumps(state); new=colab()
    for j in [j for j,x in state.items() if x['state']=='running']: look(j)
    ends=[x['state'] for x in sorted(state.values(),key=lambda x:x.get('end',9e99)) if x['state'] in('done','failed')]
    if ends[-3:]==['failed']*3: return problem('three failed jobs in a row, no new ones are started')
    if (growth.OUT/'stop').exists() or sums()['bytes']>LIMIT_GB*1e9: log('no new jobs: stopped or full')
    else:
        while sum(x['state']=='running' for x in state.values())<SLOTS:
            job=max(map(int,state),default=0)+1
            if 'KernelWorkerStatus' in kaggle('status','dromix/'+name(job)): state[str(job)]=dict(state='running',start=time.time(),hours=2 if job<=3 else 11); save(); log('found again',name(job)); continue
            if not push(job): break
            growth.publish(state)
    old=json.loads((growth.OUT/'growth.json').read_text())['updated'] if (growth.OUT/'growth.json').exists() else 0
    if new or json.dumps(state)!=before or time.time()-old>6*3600: log('published',growth.publish(state))
    if refused: problem(refused[-1])
def status():
    s=sums(); on=[j for j,x in state.items() if x['state']=='running']; print(f"{s['positions']/1e9:.3f} billion positions ({s['searches']/max(1,s['positions']):.0%} from searches), {s['games']/1e6:.2f} million games, {s['bytes']/1e9:.2f} GB; running: {on}; failed: {[j for j,x in state.items() if x['state']=='failed']}")
if __name__=='__main__': dict(once=once,status=status)[sys.argv[1]]()
