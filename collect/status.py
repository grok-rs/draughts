"""The state of every job for people: status.json for the website's page /growth, and the README of the branch `stats`."""
import json,os,time,urllib.request
INDEX='dromix/russian-draughts-self-play-positions'
def read(f,empty): return json.loads(f.read_text()) if f.exists() else empty
def colab():
    """What the Colab service last said; empty if it never did or cannot be read."""
    try:
        with urllib.request.urlopen(os.environ.get('COLAB_STATUS','https://raw.githubusercontent.com/grok-rs/draughts/stats-colab/status.json'),timeout=20) as r: return json.loads(r.read())
    except Exception: return {}
def data(state,out,now,small=0):
    h=read(out/'health.json',{}); parts=read(out/'parts.json',{}); jobs=[]
    for j in sorted(state,key=int,reverse=True):
        x=state[j]; jobs.append(dict(name=f'Kaggle {int(j)}',state=x['state'],start=int(x['start']),hours=x['hours'],end=int(x['end']) if x.get('end') else None,positions=(x.get('total') or {}).get('positions'),recipe=(x.get('total') or x).get('recipe',1),why=x.get('why') or ''))
    on=[x for x in jobs if x['state']=='running']; rest=[x for x in jobs if x['state']!='running']; count=lambda s:sum(x['state']==s for x in jobs)
    return dict(**({'small':small} if small else {}),updated=int(now),problems=[x['what'] for x in h.values() if isinstance(x,dict) and x.get('what')],note=h.get('note',''),done=count('done'),failed=count('failed')+count('refused'),jobs=on+rest[:12],
        parts=[dict(name=f'Part {k}',state=p['state'],recipe=p.get('recipe',1),positions=p.get('positions'),url=f'https://www.kaggle.com/datasets/{INDEX}-part-{int(k):03}' if p['state']=='public' else None) for k,p in parts.items()][::-1][:12])
def page(d,c,label):
    t=lambda s:time.strftime('%d %b %H:%M',time.gmtime(s)) if s else ''; n=lambda v:f'{v:,}' if v else ''
    rows=[(x['name']+(f", recipe {x['recipe']}" if x['recipe']>1 else ''),x['state']+(f": {x['why']}" if x['why'] else ''),t(x['start']),t(x['end']) or f"about {t(x['start']+x['hours']*3600)}",n(x['positions'])) for x in d['jobs']]
    rows+=[(m['name'],m['state'],t(m['start']),f"about {t(m['start']+m['hours']*3600)}",n(m['positions'])) for m in c.get('machines',[])]
    o=[f'# {label} positions','','Written by [`collect/`](https://github.com/grok-rs/draughts/tree/main/collect) at every run. All times are UTC.','',f"**{'Needs attention: '+'; '.join(d['problems']) if d['problems'] else 'No problems.'}** Last run {t(d['updated'])}. {d['note']}",'']
    if d.get('small'): o+=[f"Not counted above: {d['small']:,} boards of 2 to 6 pieces with their exact result, in files of their own. Repeats inside a job are removed.",'']
    if c: o+=[f"Colab: last word {t(c['updated'])}, {c['units']} units left. {c.get('note','')}",'']
    o+=['## Jobs','','| Job | State | Started | Ends | Positions |','|---|---|---|---|---:|']+['| '+' | '.join(r).replace('\n',' ')+' |' for r in rows]
    if d['parts']: o+=['','## Published','','| Part | State | Positions |','|---|---|---:|']+[f"| {'['+p['name']+']('+p['url']+')' if p['url'] else p['name']} | {p['state']} | {n(p['positions'])} |" for p in d['parts']]
    return '\n'.join(o)+'\n'
def write(state,out,label,small=0):
    d=data(state,out,time.time(),small); (out/'status.json').write_text(json.dumps(d,separators=(',',':'))+'\n'); (out/'README.md').write_text(page(d,colab(),label))
