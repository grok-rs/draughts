"""page.py: the Kaggle page of a published part: text, cover, sources and a description of every file. Kaggle takes most of this only for a dataset that exists,
so a part is created first and gets its page afterwards. A "<" in the text makes Kaggle cut off everything behind it."""
import json,shutil,time
from pathlib import Path
D=Path(__file__).resolve().parent; INDEX='dromix/russian-draughts-self-play-positions'
QUICK='''## Quick start

Add the dataset to a notebook and run:

```python
import sys
from pathlib import Path

files = sorted(Path("/kaggle/input").rglob("big-*.zst"))
sys.path.insert(0, str(files[0].parent))
from read_positions import read, show

positions = read(files[0])      # a numpy array, one record a position
print(show(positions[1_000_000]), positions[1_000_000]["score"], sep="\\n")
```

`read_positions.py` needs only `numpy` and `zstandard`. As input for a network:

```python
import numpy as np

def planes(p):
    """(n, 4, 32) zeros and ones: own men, own kings, their men, their kings."""
    own, their, kings = p["white"], p["black"], p["kings"]
    boards = np.stack([own & ~kings, own & kings, their & ~kings, their & kings], axis=1)
    return np.unpackbits(boards.view(np.uint8).reshape(-1, 4, 4), axis=2, bitorder="little")
```

'''
ONE='''## One position, 16 bytes

| Field | Type | Meaning |
|---|---|---|
| `white` | uint32 | the pieces of the side to move, one bit for each dark square |
| `black` | uint32 | the pieces of the other side |
| `kings` | uint32 | which of all these pieces are kings |
| `score` | int16 | the verdict of the search for the side to move, from -3000 (lost) to 3000 (won) |
| `result` | int8 | how the game ended for the side to move: 1 won, 0 drawn, -1 lost. Only valid if `visited` is 0 |
| `visited` | uint8 | 0: a position of a game. 1: a position from inside a search, which has no result |

The board is always turned so that the side to move is White and moves up. The bits do not follow the rows of the board: `square(file, rank)` in `read_positions.py` gives the bit of a square.

**What a score is worth**, measured on the games of part 001:

| Score | 0 | 50 | 100 | 200 | 300 | 3000 |
|---|---:|---:|---:|---:|---:|---:|
| Points won on average (win 1, draw ½) | 50% | 56% | 72% | 95% | 99.7% | 100% |

About a fifth of the positions there have a score of 3000 or -3000.

'''
HOW='''## How it was made

1. **Openings.** About 13 of 16 games start with 10 to 16 random moves from the usual position. The others start from 3 to 9 pieces a side on random squares, some of them kings. An opening that a short search already calls decided is thrown away.
2. **Games.** The same engine plays both sides, with the network *champion 5* and 5,000 search nodes a move. It knows every ending of up to six pieces exactly, so a game ends with the exact result as soon as six pieces are left.
3. **Positions from the searches.** Up to four positions that each search looked at are kept as well. Each gets a score from a search of its own, of 2,000 nodes. They show what games do not: in part 001, 31% of them have a difference of two or more pieces, against 16% in the games.
4. **Filter.** Only positions in which the side to move has no capture are kept.
5. **Checks.** Before it was published, every file was read back and tested for impossible boards and values.

'''
TRAIN='''## Before you train

- **Mask the result.** In positions with `visited` = 1, `result` is always 0. That means "unknown", not "drawn".
- **Shuffle.** The files are sorted by board, because that packs better.
- **Validate on whole files.** Positions of one game are alike, and nothing says which game a position comes from. A game is never spread over two files, so keep some files for the test; a random split would put near copies on both sides.
- **Repeats.** Some boards occur more than once, 13% of the positions in part 001. Remove them if that matters to you.

## Limits

- The scores are the opinion of an engine after a short search, not the truth.
- The history of a game is not stored: neither the number of moves without progress nor repetitions, which can make a won position a draw.
- The style is that of one engine with one network, and the openings are random. For how people play, use games of people.

## More

- [The whole collection](https://www.kaggle.com/datasets/dromix/russian-draughts-self-play-positions), with a list of all parts
- [Quickstart notebook](https://www.kaggle.com/code/dromix/russian-draughts-engine-quickstart) for the engine, and the [research log](https://www.kaggle.com/code/dromix/russian-draughts-self-play-research-log) with what worked and what did not
- [Source code](https://github.com/grok-rs/draughts), [networks](https://huggingface.co/dromix/shashki), and [the engine to play against](https://shashki-champion-4.vercel.app)

Found a mistake, or trained something with it? Please write in the Discussion tab.

'''
FIELDS=(('white','Pieces of the side to move, one bit for each of the 32 dark squares (uint32)'),('black','Pieces of the other side, one bit for each dark square (uint32)'),('kings','Which of all these pieces are kings (uint32)'),('score','Score of the search for the side to move, -3000 lost to 3000 won (int16)'),('result','Result of the game for the side to move: 1 won, 0 drawn, -1 lost; only valid if visited is 0 (int8)'),('visited','0: position of a game; 1: position from inside a search, without a result (uint8)'))
def million(n): return f'{n/1e6:.0f} million' if n<1e9 else f'{n/1e9:.2f} billion'
def about(ref,title,name,p,files):
    """`p` has the totals of the part, `files` the positions and bytes of every shard."""
    rows=''.join(f'| `{f}` | {n:,} | {b/1e6:.1f} MB |\n' for f,(n,b) in files.items()); big=max(n for n,_ in files.values())*16/1e6; games=p['positions']-p['searches']
    t=f"""**{p['positions']:,} positions of Russian draughts (шашки), each with the score of an engine search. {million(games)} of them also carry the result of the game they come from.** They were made for training evaluation networks: the engine [shashki](https://github.com/grok-rs/draughts) played {p['games']:,} games against itself. No human games, no personal data.

This is {name} of a growing [collection](https://www.kaggle.com/datasets/{INDEX}). Every part has the same format and works on its own.

## At a glance

| Positions | {p['positions']:,} |
|---|---|
| From the games | {games:,}, with score and result |
| From inside the searches | {p['searches']:,}, with score only |
| Pieces on the board | 7 to 24 |
| Size | {sum(b for _,b in files.values())/1e9:.2f} GB packed, up to {big:.0f} MB for a file in memory |

{QUICK}{ONE}{HOW}{TRAIN}## Files

| File | Positions | Size |
|---|---:|---:|
{rows}| `read_positions.py` | the reader, with a function that prints a board | 2 KB |

## Licence and citation

MIT, like the [engine](https://github.com/grok-rs/draughts/blob/main/LICENSE): use it for anything, keep the notice.

```
@misc{{{ref.split('/')[1].replace('russian-draughts-self-play-positions','shashki_selfplay').replace('-','_')},
  title  = {{{title}}},
  author = {{dromix}},
  year   = {{{time.gmtime().tm_year}}},
  url    = {{https://www.kaggle.com/datasets/{ref}}}
}}
```
"""
    assert '<' not in t,'Kaggle would cut the text'
    return t
def sources(where): return f'''All positions were generated by a program; nothing was collected from people or from other data sets.

- **Engine:** [shashki](https://github.com/grok-rs/draughts/tree/acbdf7b), version `acbdf7b`, playing against itself
- **Network:** [champion5.bin](https://huggingface.co/dromix/shashki/blob/main/champion5.bin), itself trained only on games of the engine
- **Endgames:** exact tables of up to six pieces, computed by the engine at the start of each run
- **Method:** runs on {where} processors with the scripts [job.py](https://github.com/grok-rs/draughts/blob/main/collect/job.py) and [patch.py](https://github.com/grok-rs/draughts/blob/main/collect/patch.py)'''
def dress(kaggle,folder,ref,title,name,p,files,where):
    """Gives a published part its whole page."""
    shutil.rmtree(folder,ignore_errors=True); folder.mkdir(parents=True); shutil.copy(D/'dataset/cover.png',folder/'dataset-cover-image.png'); columns=[dict(name=a,description=b,type='integer') for a,b in FIELDS]
    data=[dict(name=f,description=f'{n:,} positions. Sorted, packed with Zstandard; read it with read() of read_positions.py, which gives a numpy array of 16-byte records.',columns=columns) for f,(n,_) in files.items()]+[dict(name='read_positions.py',description='Reads the .zst files into numpy: read(path), square(file, rank) for the bit of a square, show(position) to print a board. Needs numpy and zstandard.')]
    (folder/'dataset-metadata.json').write_text(json.dumps(dict(id=ref,title=title,subtitle=subtitle(p),description=about(ref,title,name,p,files),isPrivate=False,licenses=[dict(name='MIT')],keywords=['games','board games','artificial intelligence','reinforcement learning','neural networks','tabular'],expectedUpdateFrequency='never',userSpecifiedSources=sources(where),data=data,image='dataset-cover-image.png'),indent=1,ensure_ascii=False))
    c,o=kaggle('datasets','metadata','--update','-p',folder,ref); shutil.rmtree(folder,ignore_errors=True)
    if c or 'successfully' not in o: raise OSError(f'{ref} has no page yet: {o[-200:]}')
def subtitle(p): return f"{million(p['positions'])} positions with engine search scores and game results"
