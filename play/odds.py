"""Reproducible, resumable handicap baseline. Run from play/ with Python 3."""
import argparse
import hashlib
import json
import random
from concurrent.futures import ThreadPoolExecutor
from pathlib import Path
from threading import local
from play import Engine, SHASHKI

CHAMP = SHASHKI / 'nets/champion4.bin'
PIN = '31b806e9719542e0e9fa83cf5fb1a174b720d15ffc802c70b6521d2965521d36'
WHITE = 'a1 c1 e1 g1 b2 d2 f2 h2 a3 c3 e3 g3'.split()
BLACK = 'b6 d6 f6 h6 a7 c7 e7 g7 b8 d8 f8 h8'.split()


def start(removed=None):
    return 'W:W' + ','.join(x for x in WHITE if x != removed) + ':B' + ','.join(x for x in BLACK if x != removed)


def engine(net, tables=True):
    options = dict(Hash=16, Threads=1, EvalFile=net.resolve())
    if tables:
        options['Tables'] = SHASHKI / 'db'
    return Engine(options)


def choices(e, moves, fen, legal, nodes=3000, ms=0):
    # Score all replies from the opponent's point of view.
    scores = {}
    for move in legal:
        child = e.go(moves + [move], fen, ms, nodes)
        if child['move'] == 'none':
            scores[move] = -100000
        elif 'score' in child:
            score = child['score']
            scores[move] = score if child['kind'] == 'cp' else (90000 if score > 0 else -90000)
    if not scores:
        return []
    return [m for m, s in scores.items() if s <= min(scores.values()) + 10]


workers = local()


def game(job):
    square, seed, net, ms, opening, tables = job
    if not hasattr(workers, 'players'):
        workers.players = engine(net, tables), engine(CHAMP, tables)
    challenger, reference = workers.players
    for e in workers.players:
        e.send('ucinewgame')
        e.send('isready')
        e.until('readyok')
    if opening is None:
        fen = start(square)
        side = 'W' if square in WHITE else 'B'
    else:
        fen = opening
        side = 'WB'[seed]
    moves = []
    rng = random.Random(f'{square}-{seed}')
    while True:
        state = challenger.state(moves, fen)
        if state['result'] != '*':
            reason = state['result']
            result = ('W' if reason[0] == side else 'L') if reason.endswith('wins') else 'D'
            if opening is not None:
                return dict(opening=square, side=side, result=result, reason=reason, moves=moves)
            return dict(square=square, seed=seed, result=result, reason=reason, moves=moves)
        player = challenger if state['fen'][0] == side else reference
        legal = state['moves']
        if opening is None and player == reference and len(moves) < 6 and 1 < len(legal) <= ms // 2:
            options = choices(player, moves, fen, legal, nodes=None, ms=ms//len(legal))
            move = rng.choice(options or legal)
        else:
            move = player.go(moves, fen, ms)['move']
        if move not in state['moves']:
            raise RuntimeError((square, seed, move))
        moves.append(move)


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument('out', type=Path)
    parser.add_argument('--net', type=Path, default=CHAMP)
    parser.add_argument('--games', type=int, default=100)
    parser.add_argument('--workers', type=int, default=8)
    parser.add_argument('--ms', type=int, default=20)
    parser.add_argument('--losses', type=Path)
    parser.add_argument('--idf', action='store_true', help='Play both colours on every IDF opening')
    parser.add_argument('--no-tables', action='store_true', help='Disable endgame tables for both sides')
    args = parser.parse_args()
    if args.idf and (args.losses or args.games != 100):
        parser.error('--idf plays all entries and both sides, omit --games and --losses')
    openings = {}

    assert hashlib.sha256(CHAMP.read_bytes()).hexdigest() == PIN
    config = dict(policy='split-opening-time-v1', net=hashlib.sha256(args.net.read_bytes()).hexdigest(), ms=args.ms,
                  engine=hashlib.sha256((SHASHKI/'target/release/shashki').read_bytes()).hexdigest())
    if args.idf:
        library = Path(__file__).with_name('openings.json').read_bytes()
        openings = {name: fen for name, _, fen in json.loads(library)}
        if len(openings) != 780:
            raise ValueError('Expected 780 numbered openings')
        config.update(policy='idf-both-colours-v1', library=hashlib.sha256(library).hexdigest())

    if args.no_tables:
        config.update(tables=False, reference=PIN)

    def key(row):
        if args.idf:
            return row['opening'], 'WB'.index(row['side'])
        return row['square'], row['seed']
    done = set()
    if args.out.exists():
        for line in args.out.read_text().splitlines():
            row = json.loads(line)
            if row['config'] != config:
                raise ValueError('Use a separate output for each configuration')
            done.add(key(row))
    starts = [(x, i) for i in range(args.games) for x in WHITE + BLACK]
    if args.idf:
        starts = [(x,i) for x in openings for i in (0,1)]
    if args.losses:
        starts = [key(r) for r in map(json.loads, args.losses.read_text().splitlines()) if r['result']=='L']
    jobs = [(x,i,args.net,args.ms,openings.get(x),not args.no_tables) for x,i in starts if (x,i) not in done]
    with args.out.open('a') as f, ThreadPoolExecutor(args.workers) as pool:
        for row in pool.map(game, jobs):
            print(json.dumps(dict(config=config, **row)), file=f, flush=True)


if __name__ == '__main__':
    main()
