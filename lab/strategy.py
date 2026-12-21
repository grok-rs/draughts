"""Queue independent training-only signals on top of recipe 4, without editing recipe.py."""
import lab

SIGNALS = {
    "opposition": "((men * enemy[:, ahead] * free[:, left] * free[:, right]).sum(1)/3).clamp(max=1)",
    "centre": "((men[:, centre] * support[:, centre]).sum(1)/2).clamp(max=1)",
    "bind": "((men * enemy[:, left] * enemy[:, right]).sum(1)/2).clamp(max=1)",
    "breakthrough": "(men[:, near] * (free[:, left][:, near] + free[:, right][:, near])).sum(1).clamp(max=1)",
    "reserve": "((men * support * (free[:, left] + free[:, right])).sum(1)/12).clamp(max=1)",
}


def source_for(source, name):
    # Construct the geometry once. Index 32 is padding for off-board squares.
    squares = {((x+y)//2+7*((y+8-x)//2))%32:(x,y)
               for y in range(8) for x in range(y%2,8,2)}
    at = {xy:i for i,xy in squares.items()}
    def offset(dx,dy):
        return [at.get((x+dx,y+dy),32) for i in range(32) for x,y in [squares[i]]]
    definition = f"""
def strategic_target(views):
    men = torch.nn.functional.pad(views[:, :32], (0,1))
    enemy = torch.nn.functional.pad(views[:, 64:96], (0,1))
    free = torch.nn.functional.pad(1-views.reshape(-1,4,32).sum(1), (0,1))
    left, right, ahead = {offset(-1,1)}, {offset(1,1)}, {offset(0,2)}
    support = (men[:, {offset(-1,-1)}] + men[:, {offset(1,-1)}]).clamp(max=1)
    centre = {[at[xy] for xy in [(2,4),(3,3),(4,4),(5,3)]]}
    near = {[at[(x,6)] for x in range(0,8,2)]}
    men = men[:, :32]
    return {SIGNALS[name]}


"""
    # Hidden unit zero in each view learns a bounded positional feature. The
    # output layer learns its value for each piece-count bucket independently.
    patches = [
        ('    "ROUND": 0,', '    "AUX": 0,\n    "ROUND": 0,'),
        ('def value(weights,', definition+'def value(weights,'),
        ('    hidden = torch.cat(hidden.chunk', '    prediction = hidden[:, :, 0]\n    hidden = torch.cat(hidden.chunk'),
        ('    return outputs.gather', '    return prediction, outputs.gather'),
        ('power, visited_weight, views,', 'power, visited_weight, aux, views,'),
        ('    error = torch.sigmoid(SLOPE * value(weights, rounding, views, k)) - target',
         '''    prediction, score = value(weights, rounding, views, k)
    error = torch.sigmoid(SLOPE * score) - target
    extra = ((prediction.float() - strategic_target(views)) ** 2).sum(1) * aux[:, 0] / 2'''),
        ('return (error.abs() ** power * weight).sum(1)', 'return (error.abs() ** power * weight).sum(1) + extra'),
        ('("RESULT_WEIGHT", "POWER", "VISITED_WEIGHT")', '("RESULT_WEIGHT", "POWER", "VISITED_WEIGHT", "AUX")'),
    ]
    for old,new in patches:
        if source.count(old)!=1:
            raise ValueError(f'Unexpected source at {old}')
        source=source.replace(old,new)
    compile(source, name, 'exec')
    return source.encode()


def main():
    hub = lab.connect()
    state = lab.State(hub)
    if state.baseline() != 'r0004-b0002':
        raise SystemExit('Review the baseline before queueing')
    base = state.source(state.baseline()).decode()
    known = {state.meta(n)['title'] for n in state.experiments()}
    for name in SIGNALS:
        title = 'Training-only positional signal: ' + name
        if title not in known:
            print(lab.new_experiment(hub,state,source_for(base,name),title,
                  {**state.meta(state.baseline())['set'],'AUX':0.003},play=True),title,flush=True)
            state = lab.State(hub)


if __name__ == '__main__':
    main()
