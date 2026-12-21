"""Only accept certificates independently checked with the Lean executable."""
import subprocess
import tempfile
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]
SOLVE = ROOT/'shashki/target/release/examples/survive'
CERT = ROOT/'proofs/.lake/build/bin/cert'


def key(fen):
    side, white, black, *_ = fen.split(':')
    colors = [0, 0]
    kings = 0
    for i, field in enumerate((white, black)):
        for name in filter(None, field[1:].split(',')):
            x, y = ord(name[-2])-97, int(name[-1])-1
            bit = 1 << (((x+y)//2 + 7*((y+8-x)//2)) % 32)
            colors[i] |= bit
            if name.startswith('K'):
                kings |= bit
    return f'{colors[0]} {colors[1]} {kings} {int(side=="B")}'


def solve(fen, side, budget=40000, checkpoint=None):
    if side not in ('W','B') or len(fen.split(':')) != 3:
        raise ValueError('Expected a fresh setup')
    cmd = [SOLVE, fen, side, str(budget)]
    if checkpoint:
        cmd.append(checkpoint)
    if not CERT.exists() or not SOLVE.exists():
        raise ValueError('Build the survival solver and Lean checker first')
    root, kind, *nodes = subprocess.check_output(cmd, text=True, timeout=30).splitlines()
    if root != key(fen):
        raise ValueError('Certificate root mismatch')
    if kind == 'unknown':
        return 'Unresolved', None
    winner = ('B' if side == 'W' else 'W') if kind == 'loss' else side
    with tempfile.NamedTemporaryFile('w') as f:
        f.write('\n'.join(nodes)+'\n')
        f.flush()
        subprocess.run([CERT,winner,root,f.name if kind=='safe' else 'win'],
                       check=True, timeout=45, stdout=subprocess.PIPE)
    return {'safe':'Proven survival','win':'Proven win','loss':'Proven loss'}[kind], set(nodes)


if __name__ == '__main__':
    import sys
    from odds import WHITE, BLACK, start
    folder = Path(sys.argv[1])
    folder.mkdir(exist_ok=True, parents=True)
    for sq in WHITE+BLACK:
        verdict, nodes = solve(start(sq), 'W' if sq in WHITE else 'B', int(sys.argv[2]), folder/sq)
        print(sq, verdict)
        if nodes:
            (folder/(sq+'.cert')).write_text('\n'.join(sorted(nodes))+'\n')
