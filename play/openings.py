"""Convert pdftotext -layout output of the IDF 2024 draw table to verified positions."""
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

def main():
    e = Engine({})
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
    Path(__file__).with_name('openings.json').write_text(json.dumps(entries,indent=1)+'\n')
    e.send('quit')

if __name__=='__main__':
    main()
