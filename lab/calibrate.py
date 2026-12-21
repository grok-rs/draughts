"""Queue one recipe 4 experiment: turn search scores into chances with a scale for each number of pieces.

`harness.Data` fits one scale per generation. Measured on 1.9 M game positions of champion 3, the best scale runs
from about 52 at 11 pieces to 95 at 7 and at 22, so one scale of 72 is too sure of itself at 7 and too modest at 11.
"""
import lab

BASE = 'r0004-b0002'
TITLE = 'Score scale fitted for each number of pieces'

HELPER = '''
# Factor on the log odds of `chance` by number of pieces, see `fit_phases`.
PHASES = torch.ones(25)


def rescaled(views, chance):
    """`chance` with the scale that belongs to the number of pieces."""
    count = views[: len(chance)].sum(1).long()
    return torch.sigmoid(torch.logit(chance.float(), 1e-6) * PHASES.to(chance.device)[count])


def fit_phases(data):
    """Fits PHASES to the results of games. Up to six pieces the tables play, so nothing changes there."""
    factors = torch.ones(25)
    occupied, games = data.white | data.black, ~data.visited
    count = torch.zeros_like(occupied)
    for square in range(32):
        count += (occupied >> square) & 1
    for low, high in [(n, n) for n in range(7, 21)] + [(21, 24)]:
        index = (games & (count >= low) & (count <= high)).nonzero()[:, 0]
        if len(index) < 5000:
            continue
        index = index[:: max(1, len(index) // 200_000)]
        odds = torch.logit(data.chance[index].float(), 1e-6).cpu().numpy()
        unit = harness.fit_unit(100 * odds, data.points[index].cpu().numpy())
        factors[low : high + 1] = min(max(100 / unit, 0.4), 2.5)
    print("scale by pieces:", " ".join(f"{n}:{f:.2f}" for n, f in enumerate(factors.tolist()) if n > 6), flush=True)
    return factors


'''

PATCHES = [
    ('    "ROUND": 0,', '    "PHASE_UNITS": 0,  # 1: a scale of the search score for each number of pieces\n    "ROUND": 0,'),
    ('def losses(weights,', HELPER + 'def losses(weights,'),
    ('visited_weight, views, k, chance, points,', 'visited_weight, phase, views, k, chance, scaled, points,'),
    ('    target = result_weight',
     '    chance = chance + phase * (scaled - chance)\n'
     '    points = torch.where(visited, chance, points)  # those from searches have no result\n'
     '    target = result_weight'),
    ('    return torch.cat(planes(white, black, kings)), bucket(white, black), chance, points, share, visited',
     '    views = torch.cat(planes(white, black, kings))\n'
     '    return views, bucket(white, black), chance, rescaled(views, chance), points, share, visited'),
    ('("RESULT_WEIGHT", "POWER", "VISITED_WEIGHT")', '("RESULT_WEIGHT", "POWER", "VISITED_WEIGHT", "PHASE_UNITS")'),
    ('    group = Group(members, device)\n',
     '    if any(c["PHASE_UNITS"] for _, c in members):\n'
     '        global PHASES\n'
     '        PHASES = fit_phases(data).to(device)\n'
     '    group = Group(members, device)\n'),
]


def source_for(source):
    for old, new in PATCHES:
        if source.count(old) != 1:
            raise ValueError(f'Unexpected baseline at {old}')
        source = source.replace(old, new)
    compile(source, 'calibrate', 'exec')
    return source


def main():
    hub = lab.connect()
    state = lab.State(hub)
    if state.baseline() != BASE or state.champion != 4:
        raise SystemExit('Baseline changed, review before queueing')
    if any(state.meta(e)['title'] == TITLE and state.meta(e)['baseline'] == BASE for e in state.experiments()):
        raise SystemExit('Already queued')
    source = source_for(state.source(BASE).decode()).encode()
    # By games: the holdout uses a single scale as well, so its loss would punish the change.
    print(lab.new_experiment(hub, state, source, TITLE, {**state.meta(BASE)['set'], 'PHASE_UNITS': 1}, play=True))


if __name__ == '__main__':
    main()
