"""Independent recipe 4 experiments, with the same paired controls as the lab."""
import lab

BASE = 'r0004-b0002'
TESTS = {
    'Critical decisions 7-18': 'CRITICAL',
    'One-man defence and attack': 'ODDS',
    'Integer-aware training': 'ROUND',
    'Calibrate 7-18 using results': 'CALIBRATE',
}

HELPER = '''
def decision_masks(views, chance):
    own = views[:len(chance)].reshape(-1,4,32).sum(2)
    total = own.sum(1)
    middle = (total >= 7) & (total <= 18)
    critical = middle & (chance >= .25) & (chance <= .75)
    diff = own[:,0] - own[:,2]
    odds = (own[:,1] == own[:,3]) & (
        ((diff == -1) & (chance >= .10) & (chance <= .45)) |
        ((diff == 1) & (chance >= .55) & (chance <= .90)))
    return middle, critical, odds


def normalized(raw, visited):
    # Restore unit mean separately in each part of the batch.
    def mean(mask):
        count = mask.sum()
        return torch.where(count > 0, (raw * mask).sum(1, keepdim=True) / count.clamp_min(1), 1.)
    return raw / torch.where(visited, mean(visited), mean(~visited))


'''


def source_for(source, flag):
    if flag == 'ROUND':
        return source
    patches = [
        ('    "ROUND": 0,', f'    "{flag}": 0,\n    "ROUND": 0,'),
        ('def losses(weights,', HELPER + 'def losses(weights,'),
        ('power, visited_weight, views,', 'power, visited_weight, setting, views,'),
        ('("RESULT_WEIGHT", "POWER", "VISITED_WEIGHT")',
         f'("RESULT_WEIGHT", "POWER", "VISITED_WEIGHT", "{flag}")'),
    ]
    mask = '    middle, critical, odds = decision_masks(views, chance)\n'
    if flag == 'CALIBRATE':
        mask += '    result_weight = torch.where(middle & ~visited & (setting > 0), .6, result_weight)\n'
    else:
        mask += f'    emphasis = normalized(1 + setting * {flag.lower()}, visited)\n'
        patches.append(('** power * weight)', '** power * weight * emphasis)'))
    patches.append(('    target = result_weight', mask + '    target = result_weight'))
    for old, new in patches:
        if source.count(old) != 1:
            raise ValueError(f'Unexpected baseline at {old}')
        source = source.replace(old, new)
    compile(source, flag, 'exec')
    return source


def main():
    hub = lab.connect()
    for title, flag in TESTS.items():
        state = lab.State(hub)
        if state.baseline() != BASE or state.champion != 4:
            raise SystemExit('Baseline changed, review before queueing')
        source = source_for(state.source(BASE).decode(), flag)
        settings = {**state.meta(BASE)['set'], flag: 1}
        if any(state.meta(e)['title'] == title and state.meta(e)['baseline'] == BASE
               for e in state.experiments()):
            continue
        print(lab.new_experiment(hub, state, source.encode(), title, settings, play=True),
              title, flush=True)


if __name__ == '__main__':
    main()
