"""growth.py [publish]: the count of collected positions and its chart, for the README and the website; kept in the one commit of the branch `stats`."""
import datetime,json,os,re,subprocess,sys,time
import status
from pathlib import Path
D=Path(__file__).resolve().parent; OUT=Path(os.environ.get('STATE_DIR',D/'state'))  # a checkout of the branch `stats`
COLORS=dict(light=dict(paper='#ffffff',ink='#191919',soft='#666666',grid='#e7e7e7',axis='#9a9a9a',line='#257de0'),dark=dict(paper='#0d1117',ink='#efefef',soft='#a3a3a3',grid='#262c36',axis='#6b7280',line='#338ced'))
def says(n): return f'{n/1e9:.2f} billion' if n<1e11 else f'{n/1e9:.0f} billion'
def colab(): f=OUT/'colab.json'; return json.loads(f.read_text()) if f.exists() else {}
def data(state,now):
    points=json.loads((D/'history.json').read_text()); n=points[-1][1]
    for x in sorted([x for x in state.values() if x['state']=='done' and x.get('total')]+list(colab().values()),key=lambda x:x['end']): n+=x['total']['positions']; points.append([int(x['end']),n])
    few=sum(x['total'].get('small',0) for x in [*state.values(),*colab().values()] if x.get('total') and x.get('state','done')=='done')
    return dict(**({'small':few} if few else {}),total=n,label=says(n),updated=int(now),running=sum(x['state']=='running' for x in state.values()),points=points,**({'paused':pause()} if pause() and not any(x['state']=='running' for x in state.values()) else {}))
def pause():
    """Since when no new job starts, in the words of the file `stop`; empty while the collection goes on."""
    f=OUT/'stop'
    if not f.exists() or status.colab().get('machines'): return ''  # Colab has a switch of its own
    m=re.search(r'since (\d+ \w+ \d{4})',f.read_text(errors='replace')); return f'since {m[1]}' if m else 'for now'
def nice(top):
    p=10**(len(str(int(top*1000)))-4); return next(s*p for s in(.1,.2,.25,.5,1,2,2.5,5,10) if 5*s*p>=top)
def chart(d,theme):
    c=COLORS[theme]; P=d['points']; a,b=P[0][0],P[-1][0] if d.get('paused') else max(P[-1][0],d['updated']); top=max(P[-1][1]*1.05/1e9,.5); s=nice(top); k=int(-(-top//s)); L,Rt,B,Tp=64,796,284,84
    x=lambda t:L+(Rt-L-10)*(t-a)/(b-a); y=lambda n:B-(B-Tp)*n/1e9/(s*k); o=[]
    text=lambda X,Y,t,col='ink',size=12,anchor='start',w=400:o.append(f'<text x="{X:.1f}" y="{Y:.1f}" fill="{c[col]}" font-size="{size}" text-anchor="{anchor}" font-weight="{w}">{t}</text>')
    o.append(f'<rect width="820" height="330" rx="8" fill="{c["paper"]}"/>'); text(24,34,f'{d["label"]} positions from self-play',size=18,w=600)
    day=lambda t:datetime.datetime.fromtimestamp(t,datetime.timezone.utc); text(24,56,'All positions collected so far, in billions. '+(f'Paused {d["paused"]}, last machine counted {day(P[-1][0]):%-d %B, %H:%M} UTC' if d.get('paused') else f'Updated {day(d["updated"]):%-d %B %Y, %H:%M} UTC'),'soft',13)
    for i in range(k+1): o.append(f'<line x1="{L}" x2="{Rt}" y1="{y(i*s*1e9):.1f}" y2="{y(i*s*1e9):.1f}" stroke="{c["grid" if i else "axis"]}"/>'); text(L-10,y(i*s*1e9)+4,f'{i*s:g}','soft',12,'end')
    for i in range(6): t=a+(b-a)*i/5; text(x(t),B+22,f'{day(t):%-d %b}','soft',12,'middle' if i<5 else 'end')
    line=' '.join(f'{x(t):.1f},{y(n):.1f}' for t,n in P+[[b,P[-1][1]]]); X,Y=x(b),y(P[-1][1])
    o.append(f'<path d="M{x(a):.1f},{B} L{line} L{X:.1f},{B}z" fill="{c["line"]}" opacity=".1"/><polyline points="{line}" fill="none" stroke="{c["line"]}" stroke-width="2" stroke-linejoin="round"/><circle cx="{X:.1f}" cy="{Y:.1f}" r="5" fill="{c["line"]}" stroke="{c["paper"]}" stroke-width="2"/>')
    t=f'{d["label"]} positions collected from self-play'; return f'<svg xmlns="http://www.w3.org/2000/svg" width="820" height="330" viewBox="0 0 820 330" role="img" aria-label="{t}" font-family="-apple-system,BlinkMacSystemFont,Segoe UI,Noto Sans,Helvetica,Arial,sans-serif"><title>{t}</title>{"".join(o)}</svg>\n'
def write(state):
    OUT.mkdir(exist_ok=True); d=data(state,time.time()); (OUT/'growth.json').write_text(json.dumps(d,separators=(',',':'))+'\n')
    for t in COLORS: (OUT/f'growth-{t}.svg').write_text(chart(d,t))
    status.write(state,OUT,d['label'],d.get('small',0)); return d
def git(*c): r=subprocess.run(['git',*c],cwd=OUT,capture_output=True,text=True,timeout=120); assert r.returncode==0,(r.stdout+r.stderr)[-300:]; return r.stdout
def publish(state):
    """One commit, replaced each time, on a branch of its own: `main` is never touched."""
    d=write(state)
    git('add','-A'); first=subprocess.run(['git','rev-parse','-q','--verify','HEAD'],cwd=OUT,capture_output=True).returncode
    git('-c','user.name=grok-rs','-c','user.email=37833861+grok-rs@users.noreply.github.com','commit','-q','--allow-empty',*([] if first else ['--amend','--reset-author']),'-m',f'{d["label"]} positions'); git('push','-q','--force','origin','HEAD:refs/heads/stats'); return d['label']
if __name__=='__main__':
    f=OUT/'state.json'; s=json.loads(f.read_text()) if f.exists() else {}; print(publish(s) if 'publish' in sys.argv else write(s)['label'])
