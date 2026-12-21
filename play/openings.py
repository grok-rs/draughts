"""Convert the IDF draw tables to verified positions.

python3 openings.py table.txt     the table of 2024, from `pdftotext -layout`
python3 openings.py women.html    the women's table of 2016, from `pdftotext -bbox`
"""
import json
import re
import sys
from pathlib import Path
from odds import WHITE, BLACK, start
from play import Engine

def decode(e, line):
    if '-' in line:
        groups = [WHITE.copy(), BLACK.copy()]
        tokens = line.split()
        for group, token in zip(groups, tokens):
            if token != '---':
                a,b = token.split('-')
                group[group.index(a)] = b
        fen = ('B' if len(tokens)==1 else 'W') + ':W' + ','.join(groups[0]) + ':B' + ','.join(groups[1])
        return e.state([], fen)['fen']
    moves = []
    for short in line.split():
        state = e.state(moves, start())
        move, = [m for m in state['moves'] if m[0]+m[-2:] == short]
        moves.append(move)
    return e.state(moves, start())['fen']

def women(e, text):
    """The columns of this table touch, so each word goes to the nearest column and row number."""
    words = [(w, (float(a)+float(b))/2, (float(c)+float(d))/2) for a,c,b,d,w in
             re.findall(r'<word xMin="(.*?)" yMin="(.*?)" xMax="(.*?)" yMax="(.*?)">(.*?)</word>', text)]
    columns = [(x,w) for w,x,_ in words if re.fullmatch('[IVX]+',w)]
    rows = [(y,w) for w,_,y in words if re.fullmatch(r'\d+',w)]
    cells = {}
    for w,x,y in words:
        if re.fullmatch('[a-h][a-h][1-8]',w):
            cells.setdefault((min(columns,key=lambda c:abs(c[0]-x))[1], min(rows,key=lambda r:abs(r[0]-y))[1]), []).append((x,w))
    order = [(c,r) for _,c in columns for _,r in rows]
    lines = {k:' '.join(w for _,w in sorted(cells[k])) for k in order if k in cells}
    # 15 rows of 10, and one says "Free".
    assert len(lines)==149 and set(order)-set(lines)=={('VII','5')}
    return [[f'{c}-{r}',line,decode(e,line)] for (c,r),line in lines.items()]

def write(name, entries):
    Path(__file__).with_name(name).write_text(json.dumps(entries,indent=1)+'\n')

def main():
    e = Engine({})
    if '<word ' in Path(sys.argv[1]).read_text():
        write('women.json', women(e, Path(sys.argv[1]).read_text()))
        return e.send('quit')
    entries = []
    for page in Path(sys.argv[1]).read_text().split('\f'):
        for line in page.splitlines():
            if line.startswith('№'):
                columns = line.split()[1:]
            if re.match(r'^\s*\d',line):
                row,*cells = re.split('  +',line.strip())
                for col,cell in zip(columns,cells,strict=True):
                    try:
                        entries.append([f'{col}-{row}',cell,decode(e,cell)])
                    except ValueError as err:
                        print(col,row,cell,err)
                        raise
    assert len(entries)==len(set(x[0] for x in entries))==780
    write('openings.json', entries)
    e.send('quit')

if __name__=='__main__':
    main()
