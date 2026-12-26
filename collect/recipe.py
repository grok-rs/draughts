"""recipe.py: how the games of the collection are played. Every way has a number, and a number once used is never changed or given again: every shard says by which
it was made, `big-JOB-NN.zst` by recipe 1, `big-JOB-NN-rK.zst` by recipe K.
A new way: add its number to RECIPES and set RECIPE to it. One short job tries it first, and until that has finished well all others play BEFORE. The way back: set
RECIPE to the old number. A job on its way keeps the recipe it was sent with, and a part holds shards of one recipe only."""
import re
from pathlib import Path
D=Path(__file__).resolve().parent
# ---- THE SWITCHES ----
RECIPE=1  # what new Kaggle jobs play
BEFORE=1  # what they play while RECIPE is on trial, and if its trial fails
COLAB=1   # what new Colab machines play; to be set to a new recipe only after its trial on Kaggle
HOLD=()   # recipes whose shards are not published for now, such as (2,): Kaggle keeps them with their jobs
# ---- THE RECIPES ----
# commit   of the repository, on main, that is built; patch: a file here that changes it first, or None
# options  of `selfplay generate`, one list for every chunk of 4 million positions, in turn; these are filled in: {job}, {chunk}, {work} (a folder that stays for the
#          whole job), {part} (the job's own of 96 parts of all boards), {known} (a file with all positions of the job so far), {small} (a file for boards of 2 to 6 pieces:
#          they are stored beside the shards as `small-JOB-NN-rK.zst` and counted apart)
# least    pieces on the board in positions of games; draws and inside: the shares of drawn game positions and of positions from searches that are believed, for every shard. With {part}
#          the second falls while a job runs, because fewer and fewer new boards are left for it: leave much room below
# short, pieces, how: what the pages on Kaggle say
RECIPES={1:dict(commit='acbdf7b',patch='patch.py',options=[['--nodes',5000,'--visited',4,'--visited-nodes',2000]],least=7,draws=(.2,.9),inside=(.5,.95),
    short='games of 5,000 nodes a move from random openings, up to four positions of each search scored with 2,000 nodes, the end of a game from exact tables of six pieces',pieces='7 to 24',
    how='''1. **Openings.** About 13 of 16 games start with 10 to 16 random moves from the usual position. The others start from 3 to 9 pieces a side on random squares, some of them kings. An opening that a short search already calls decided is thrown away.
2. **Games.** The same engine plays both sides, with the network *champion 5* and 5,000 search nodes a move. It knows every ending of up to six pieces exactly, so a game ends with the exact result as soon as six pieces are left.
3. **Positions from the searches.** Up to four positions that each search looked at are kept as well. Each gets a score from a search of its own, of 2,000 nodes. They show what games do not: in part 001, 31% of them have a difference of two or more pieces, against 16% in the games.
4. **Filter.** Only positions in which the side to move has no capture are kept.
''')}
# ----
def of(shard): m=re.search(r'-r(\d+)\.zst',str(shard)); return int(m[1]) if m else 1
def tag(n): return '' if n==1 else f'-r{n}'
def small(shard): return shard.replace('big-','small-')
def text(n,job,hours):
    """The program of one job, whole: it needs nothing else from here."""
    x=RECIPES[n]; t=(D/'job.py').read_text()
    for a,b in(('@PATCH@',(D/x['patch']).read_text() if x['patch'] else 'def patch(repo): pass'),('@STORE@',(D/'store.py').read_text()),('@JOB@',str(job)),('@HOURS@',str(hours)),('@RECIPE@',str(n)),('@HOW@',repr(tuple(x[k] for k in('commit','options','least','draws','inside'))))): assert t.count(a)==1,a; t=t.replace(a,b)
    return t
