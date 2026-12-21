import os
from pathlib import Path

import pytest

import decisions

torch = pytest.importorskip('torch')


def test_masks():
    scope = {'torch': torch}
    exec(decisions.HELPER, scope)
    views = torch.zeros(6, 4, 32)
    for i, (a, b) in enumerate([(4,4),(4,5),(5,4),(3,3),(10,10),(4,5)]):
        views[i,0,:a] = views[i,2,:b] = 1
    views[5,1,10] = 1
    masks = scope['decision_masks'](views, torch.tensor([.5,.1,.9,.5,.5,.3]))
    assert [x.tolist() for x in masks] == [
        [1,1,1,0,0,1], [1,0,0,0,0,1], [0,1,1,0,0,0]]
    raw = torch.tensor([[1.,2.,1.,1.,1.,2.]])
    for visited in [torch.arange(6)<2, torch.arange(6)<6, torch.arange(6)<0]:
        w = scope['normalized'](raw, visited)
        for m in (visited, ~visited):
            if m.any():
                assert torch.allclose(w[:,m].mean(), torch.tensor(1.))


@pytest.mark.skipif('RECIPE4' not in os.environ, reason='requires the frozen recipe')
def test_paired_gradients():
    original = Path(os.environ['RECIPE4']).read_text()
    batch = (torch.tensor([15,15,31,15]),torch.tensor([240,496,224,240]),
             torch.zeros(4,dtype=torch.long),torch.tensor([.4,.4,.6,.95]),
             torch.tensor([0.,.4,.6,1.]),torch.tensor([False,True,True,False]))
    for flag in decisions.TESTS.values():
        env = {'__name__':'test'}
        exec(decisions.source_for(original,flag),env)
        settings = dict(env['SETTINGS'], POWER=2.5, VISITED_WEIGHT=.5)
        g = env['Group']([(7,settings),(7,{**settings,flag:1})],'cpu')
        losses = env['losses'](g.weights,*g.about,*env['inputs'](batch))
        losses.sum().backward()
        assert all(torch.isfinite(w.grad).all() for w in g.weights)
        base = {'__name__':'test'}
        exec(original,base)
        ref = base['Group']([(7,settings)],'cpu')
        expected = base['losses'](ref.weights,*ref.about,*base['inputs'](batch))
        assert torch.allclose(losses[:1],expected)
        assert losses[0] != losses[1], flag
