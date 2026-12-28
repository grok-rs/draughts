"""The program of a job as Kaggle and Colab get it, really run, in miniature: python test_job.py [FOLDER]. test_collect.py only pretends the jobs.
For every recipe that a switch in recipe.py names: the commit is on main, and the program clones the repository, builds the engine, plays about 13,000
positions with four-piece tables and writes shards that publish.py accepts. Needs git, Rust, numpy and zstandard; about two minutes a recipe, no account.
MAIN names the branch to compare with, or a commit of it. Without FOLDER only the commits and the numbers are checked."""
import os,subprocess,sys
from pathlib import Path
import recipe as R
D=Path(__file__).resolve().parent; MAIN=os.environ.get('MAIN','origin/main')
git=lambda *c:subprocess.run(['git','-C',D,*c],capture_output=True,text=True)
def commits():
    """A job clones main. A commit that only a pull request has is gone after the merge, and then every job fails."""
    assert git('rev-parse','-q','--verify',MAIN+'^{commit}').returncode==0,f'no {MAIN} here: fetch it with all its commits'
    for n,x in R.RECIPES.items():
        used=n in(R.RECIPE,R.BEFORE,R.COLAB)
        if git('merge-base','--is-ancestor',x['commit'],MAIN).returncode: assert not used,f'recipe {n}: {x["commit"]} is not on main'; print(f'NOT READY: recipe {n}: {x["commit"]} is not on main')
        elif used: print(f'ok   recipe {n}: {x["commit"]} is on main')
def numbers():
    """Shards say only the number of their recipe, so a number keeps its meaning. A recipe without a commit on main was never used."""
    was=dict(__file__=str(D/'recipe.py')); exec(git('show',MAIN+':collect/recipe.py').stdout,was)
    for n,old in was.get('RECIPES',{}).items():
        if git('merge-base','--is-ancestor',old['commit'],MAIN).returncode: continue
        new=R.RECIPES.get(n); assert new,f'recipe {n} is gone'
        for k in('commit','patch','options'): assert new[k]==old[k],f'recipe {n}: {k} is not what it was; give the new way a new number'
        if old['patch']: assert git('show',f'{MAIN}:collect/{old["patch"]}').stdout==(D/old['patch']).read_text(),f'recipe {n}: its patch is not what it was'
    print('ok   the numbers mean what they meant')
def play(n,folder):
    """Four-piece tables instead of six, which take 5 minutes and 2.6 GB: games then end later, so fewer pieces are allowed, and so few games may have any share of draws."""
    x=R.RECIPES[n]; x.update(least=5,draws=(-1,2),options=[[4 if i and o[i-1]=='--tables-end' else v for i,v in enumerate(o)] for o in x['options']])
    t=R.text(n,1,1); a="p.tables=Path(os.environ['TABLES'])"; assert t.count(a)==1; f=folder/f'recipe-{n}'; (f/'out').mkdir(parents=True); (f/'job.py').write_text(t.replace(a,'p.build_tables(4)'))
    subprocess.run([sys.executable,'-u','job.py'],cwd=f,check=True,env={**os.environ,'MINI':'1','WORK':str(f/'work'),'OUT':str(f/'out'),'REPO':str(f/'repo')})
    import publish as P
    big=sorted((f/'out').glob('big-*.zst')); small=sorted((f/'out').glob('small-*.zst')); assert len(big)==2 and all(R.of(b)==n for b in big),big
    k=sum(map(P.check,big)); assert k>=12000; assert [b.name for b in small]==([R.small(b.name) for b in big] if '{small}' in str(x['options']) else []); [P.check_small(b) for b in small]
    print(f'ok   recipe {n}: publish.py takes its {k:,} positions'+(' and its boards of few pieces' if small else ''))
if __name__=='__main__':
    commits(); numbers()
    if len(sys.argv)>1: [play(n,Path(sys.argv[1]).resolve()) for n in sorted({R.RECIPE,R.BEFORE,R.COLAB})]
