#!/usr/bin/env python3
"""What a pull request does to the engine, as Markdown: compare.py BASE HEAD NETS

BASE and HEAD are two checkouts in which shashki, lab/selfplay and play/wasm are built for release, for the same processor. NETS is a
folder with the public networks. This informs. It fails only where there is no doubt: a wrong count of moves, tables that contradict
themselves, an illegal move, a crash or a program that does not end.
"""
from concurrent.futures import ThreadPoolExecutor
from pathlib import Path
from strength import middle, pairs, work
import json, re, subprocess, sys, tempfile

BASE, HEAD, NETS = (Path(a).resolve() for a in sys.argv[1:4])
TREES, FOLDER, bad, gaps = (BASE, HEAD), tempfile.TemporaryDirectory(), [], []
WORK = Path(FOLDER.name)
ENGINE, SELFPLAY, WASM = 'shashki/target/release/shashki', 'lab/selfplay/target/release/selfplay', 'play/wasm/target/wasm32-unknown-unknown/release/champion.wasm'
# Every one of these counts was also found by a slow generator that was written from the rules, apart from the engine.
PERFT = {'W:Wa1,c1,e1,g1,b2,d2,f2,h2,a3,c3,e3,g3:Bb6,d6,f6,h6,a7,c7,e7,g7,b8,d8,f8,h8': [7, 49, 302, 1469, 7482, 37986, 190146, 929899, 4570586, 22444032],
         'W:WKa1,Kc1,Kh2,b4,f4:BKb8,Kd8,h6,c7,g7': [1, 8, 107, 613, 7005, 43102, 436306, 2894181],
         'B:Wb6,d6,f4,g3,Ka1:Ba7,e7,Kh8,c3,Kd8': [3, 11, 95, 461, 3207, 19954, 151008, 1043946]}
net = lambda n: ['--network', NETS/f'champion{n}.bin']
SEARCH = {'the hand-written evaluation': (14, []), 'champion 4': (13, net(4)), 'champion 5': (12, net(5)), 'champion 6': (11, net(6))}


def bench(tree, depth, options):
    return [tree/ENGINE, 'bench', depth, *options]


def selfplay(tree, positions):
    # One thread: with more, the order of the games in the file is a matter of chance.
    return [tree/SELFPLAY, 'generate', '--positions', positions, '--seed', 7, '--threads', 1, '--visited', 4, '--tables', WORK/tree.name, '--tables-end', 4,
            *net(5), '--out', WORK/f'{tree.name}.bin']


def run(*command, tree=HEAD):
    """What a program prints, '' if it fails. That is an error of the pull request; what only the base cannot do is a gap in the report."""
    p = subprocess.run(['timeout', '300', *map(str, command)], capture_output=True, text=True)
    if p.returncode:
        (gaps if tree == BASE else bad).append(f'`{tree.name}: {" ".join(Path(str(c)).name for c in command)}` ended with {p.returncode}. {p.stderr.strip()[-300:]}')
    return '' if p.returncode else p.stdout


def both(command):
    return [run(*command(tree), tree=tree) for tree in TREES]


def counts(command):
    """Instructions, branches guessed wrong, lines not in a second-level cache of 1 MB, and the work done. They repeat to 0.01%, the lines to 0.3%."""
    p = subprocess.run(['valgrind', '--tool=cachegrind', '--cache-sim=yes', '--branch-sim=yes', '--I1=32768,8,64', '--D1=32768,8,64', '--LL=1048576,16,64',
                        '--cachegrind-out-file=/dev/null', *map(str, command)], capture_output=True, text=True)
    if p.returncode: sys.exit(f'valgrind cannot run {command}: {p.stderr[-600:]}')
    return [int(re.search(name + r':\s+([\d,]+)', p.stderr)[1].replace(',', '')) for name in ('I refs', 'Mispredicts', 'LL misses')] + [work(p.stdout)]


def change(ratios):
    return '{:+.0f}% ({:+.0f} to {:+.0f})'.format(*(100*x for x in middle(ratios)))


for fen, known in PERFT.items():
    got = [int(line.split()[1]) for line in run(HEAD/ENGINE, 'perft', len(known), fen).splitlines()]
    if got != known: bad.append(f'perft of `{fen}` gives {got}, the rules {known}')

same, rows = {}, []
for name, (depth, options) in SEARCH.items():
    a, b = (text.splitlines() for text in both(lambda tree: bench(tree, depth, options)))
    same[f'bench with {name}'] = a[:-1] == b[:-1]
    if a and b: rows.append(f'| {name} | {work(a[-1]):,} | {work(b[-1]):,} | {sum(x != y for x, y in zip(a[:-1], b[:-1]))} of {len(b) - 1} |')
# Some faults show only with five pieces, which take a minute.
code = [[f.read_bytes() for f in sorted((tree/'shashki/src/egdb').iterdir())] for tree in TREES]
pieces = 4 if code[0] == code[1] else 5
both(lambda tree: [tree/ENGINE, 'tables', 'build', '--pieces', pieces, '--out', WORK/tree.name])
tables = [[f.read_bytes() for f in sorted((WORK/tree.name).glob('*'))] for tree in TREES]
same[f'tables of up to {pieces} pieces'] = tables[0] == tables[1]
if tables[0] != tables[1]: run(HEAD/ENGINE, 'tables', 'verify', '--tables', WORK/HEAD.name)
if all(both(lambda tree: selfplay(tree, 2000))): same['data of self-play'] = (WORK/f'{BASE.name}.bin').read_bytes() == (WORK/f'{HEAD.name}.bin').read_bytes()
site = json.loads(run('uv', 'run', '-q', '--script', Path(__file__).with_name('compare_wasm.py'), BASE/WASM, HEAD/WASM) or '{}')
if site: same[f'{site["asked"]} answers of the website'] = site['other'] == 0
# With the same search and as many nodes, both games of a pair go the same way: one point for each side, in every pair.
games = run(BASE/ENGINE, 'arena', '--engine', HEAD/ENGINE, '--engine', BASE/ENGINE, *[w for i in '12' for w in (f'--option{i}', f'EvalFile={NETS}/champion5.bin')],
            '--nodes', 2500, '--concurrency', 4, '--games', 200)
same['200 games'] = 'pairs [0, 0, 100, 0, 0]' in games
if 'FAULTS' in games: bad.append('illegal moves or crashes in games')
elo = re.search(r'final: .* Elo (\S+) ± (\S+)', games)
other = [name for name, equal in same.items() if not equal]

print('## The engine against the base branch\n')
for text in bad: print(f'> [!CAUTION]\n> {text}\n')
for text in gaps: print(f'> [!NOTE]\n> {text}\n')
print(f'**The answers changed.** Not as before: {", ".join(other)}.\n' if other else f'**The same search.** As before: {", ".join(same)}.\n')
if other:
    print('| nodes | base | pull request | other positions |\n|---|---|---|---|\n' + '\n'.join(rows))
    # 200 games see only a disaster. A change that 1,000 games put at +2 ± 9 Elo got +21 ± 20 here, so no other number is shown.
    lost = elo and float(elo[1]) + float(elo[2]) < -25
    print('\n' + (f'**It loses to the base**, 200 games at 2,500 nodes a move: Elo {elo[1]} ± {elo[2]}.' if lost else 'It does not lose 200 short games by much. Whether it is weaker, the job strength of CI asks more games.') + '\n')
if bad or gaps: sys.exit(bool(bad))

# Counting takes a hundred times as long as running, so it gets smaller searches, and the cost of the start is taken off: what is left is for a node
# and means something after a change of the search too.
jobs = [(f'a node with {name}', lambda tree, d, o=options: bench(tree, d, o), depth - 3, depth) for name, (depth, options) in SEARCH.items()]
jobs += [('start with champion 6', lambda tree, d: bench(tree, d, net(6)), 1, 1), ('self-play with champion 5', selfplay, 200, 1000)]
asked = [(command, tree, size) for name, command, small, _ in jobs for tree in TREES for size in ([small, 1] if 'node' in name else [small])]
with ThreadPoolExecutor(4) as pool: counted = dict(zip(asked, pool.map(lambda job: counts(job[0](*job[1:])), asked)))
print('| cost | instructions | wrong branches | cache misses | time |\n|---|---|---|---|---|')
for name, command, small, large in jobs:
    costs = []
    for tree in TREES:
        *whole, done = counted[command, tree, small]
        if 'node' in name:
            *start, first = counted[command, tree, 1]
            whole, done = [a - b for a, b in zip(whole, start)], done - first
        costs.append([a/(done if small > 1 else 1) for a in whole])
    ratios = pairs(*(command(tree, large) for tree in TREES), 15)
    print(f'| {name} | ' + ' | '.join(f'{100*(y/x - 1):+.2f}%' for x, y in zip(*costs)) + f' | {change(ratios)} |')
print(f'| four requests to the website | {100*(site["costs"][1]/site["costs"][0] - 1):+.2f}% | | | |')
size = lambda path: ' to '.join(f'{(tree/path).stat().st_size/1e6:.2f}' for tree in TREES)
print(f'\nSize in MB: engine {size(ENGINE)}, WebAssembly with its networks {size(WASM)}. The counts are exact; those of the website are WebAssembly instructions. A time says something only if its range does not reach 0.')
