"""Replay lost handicap games. Search gaps are leads for analysis, never proofs."""
import argparse
import hashlib
import json
from concurrent.futures import ThreadPoolExecutor
from threading import local
from pathlib import Path

from odds import CHAMP, PIN, WHITE, engine, start
from survival import solve

workers = local()


def motifs(state, played, alternative):
    """Observable patterns around a decision. A pattern need not be its cause."""
    side, w, b, *_ = state['fen'].split(':')
    groups = [set(g[1:].split(',')) for g in (w, b)]
    own, enemy = groups if side == 'W' else groups[::-1]
    step = 1 if side == 'W' else -1
    def ahead(s, dx, dy):
        return chr(ord(s[0])+dx) + str(int(s[1])+step*dy)
    labels = []
    if ':' in played + alternative:
        labels.append('capture choice')
    if 'K' in w+b:
        labels.append('kings present')
    if any(s[1] == ('7' if step == 1 else '2') for s in own if len(s)==2) and any(
            s[1] == ('2' if step == 1 else '7') for s in enemy if len(s)==2):
        labels.append('promotion race')
    men = [s for s in own if len(s)==2]
    if any(ahead(s,0,2) in enemy for s in men):
        labels.append('opposition')
    if any(all(ahead(s,d,1) in enemy for d in [-1,1]) for s in men):
        labels.append('possible bind')
    if {played[-2:], alternative[-2:]} & {'c5','d4','e5','f4'}:
        labels.append('centre')
    return labels


def evaluate(e, fen, path, nodes):
    e.send('ucinewgame')
    return e.go(path, fen, 0, nodes)


def after(e, fen, path, move, nodes):
    line = path + [move]
    state = e.state(line, fen)
    if state['result'] != '*':
        return 10000 if state['result'].endswith('wins') else 0
    value = evaluate(e, fen, line, nodes)
    if 'score' not in value:
        return None
    if value['kind'] == 'cp':
        return -value['score']
    if value['score']:
        return -10000 if value['score'] > 0 else 10000
    return None


def inspect(row):
    if not hasattr(workers, 'player'):
        workers.player = engine(CHAMP)
    e = workers.player
    square, moves = row['square'], row['moves']
    fen = start(square)
    side = 'W' if square in WHITE else 'B'
    result = dict(square=square, seed=row['seed'], tested=0, incomplete=0)
    for i in range(int(side=='B'), len(moves), 2):
        path, actual = moves[:i], moves[i]
        state = e.state(path, fen)
        if len(state['moves']) < 2:
            continue
        result['tested'] += 1
        shallow, deep = (evaluate(e,fen,path,n)['move'] for n in (5000,50000))
        if deep == actual:
            continue
        scores = [after(e,fen,path,m,200000) for m in (actual,deep)]
        if None in scores:
            result['incomplete'] += 1
            continue
        if scores[1]-scores[0] < 50:
            continue
        tags = motifs(state,actual,deep)
        for m in (actual,deep):
            replies = e.state(path+[m],fen)['moves']
            if replies and ':' in replies[0] and any(
                    any(':' in r for r in e.state(path+[m,t],fen)['moves']) for t in replies):
                tags.append('exchange available')
                break
        result.update(ply=i+1, fen=state['fen'], played=actual, shallow=shallow,
                      alternative=deep, scores=scores, motifs=tags)
        fresh = ':'.join(state['fen'].split(':')[:3])
        if fresh.count(',') <= 4:
            result['fresh_board_check'] = solve(fresh,side,10000)[0]
        break
    return result


def ending(game):
    """Check the first live position with six or fewer pieces as a fresh board."""
    square = game['square']
    side = 'W' if square in WHITE else 'B'
    count = 23
    for i, move in enumerate(game['moves'][:-1], 1):
        count -= move.count(':')
        if count <= 6:
            if not hasattr(workers, 'player'):
                workers.player = engine(CHAMP)
            state = workers.player.state(game['moves'][:i],start(square))
            fen = ':'.join(state['fen'].split(':')[:3])
            verdict, _ = solve(fen,side,10000)
            return dict(square=square, seed=game['seed'], ply=i, fen=fen, verdict=verdict)
    return dict(square=square, seed=game['seed'], verdict='No live six-piece ending')


if __name__ == '__main__':
    p = argparse.ArgumentParser(description=__doc__)
    p.add_argument('games', type=Path)
    p.add_argument('output', type=Path)
    p.add_argument('--workers',type=int,default=8)
    p.add_argument('--endings', action='store_true')
    args = p.parse_args()
    if hashlib.sha256(CHAMP.read_bytes()).hexdigest()!=PIN:
        raise ValueError('Reference mismatch')
    games = [g for g in map(json.loads,args.games.read_text().splitlines()) if g['result']=='L']
    with args.output.open('x') as f, ThreadPoolExecutor(args.workers) as pool:
        for r in pool.map(ending if args.endings else inspect,games):
            print(json.dumps(r),file=f,flush=True)
