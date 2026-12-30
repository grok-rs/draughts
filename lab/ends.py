"""The lesson of the second network of champion 6, which plays endings alone; `lessons.py ends` gives it.

What it says is the length of the game (`shashki/src/eval/ends.rs`). It starts from the network that plays everything else and
learns from 74 million boards, half of each batch, and from the moves of 8 million positions, all solved to the end; the files
are described in `exam/src/bin/lessons/ends.rs`. At each of `ROUNDS` it is judged and the best state is kept, and from then on
half of the lessons are what it gets wrong.
"""
import json

import numpy as np
import torch

import designs
import endnet
import harness

# For a win in `plies` it says WIN + STEP * (CAP - plies), as `Options::champion6` reads it. From SURE on it means a win.
WIN, STEP, CAP, SURE = 1000, 10, 110, 500
STEPS, ROUNDS = 14_400, (.3, .55, .8, 1)
BATCH, SEARCH = 32_768, 12_000_000  # boards in a step, and looked at after a round for those that it gets wrong
ROUNDED = .2  # from here on it learns with the integers of the engine: without that they cost 2 plies of precision
GAIN = 5  # it begins with the values of the first network times that, whose wins are worth 100 to 200 points
FIRST = ['columns', 'bias', 'output', 'output bias']  # weights of every network; its group names the others
LAST = ('output', 'output bias', 'after', 'end', 'centre', 'centre bias')  # the value is a sum of these


def points(code):
    """What a network should say for a code."""
    plies = (code.abs() - (code < 0).int()).clamp(max=CAP)
    return code.sign()*(WIN + STEP*(CAP - plies)).float()


def result(value):
    return (value >= SURE).int() - (value <= -SURE).int()


def later(value):
    """A value one ply further from the root, as the search counts it."""
    return value - STEP*(value/SURE).clamp(-1, 1)


def regression(value, target):
    """The error in plies, squared near 0 and of slope 4 far away, and 8 for each ply that a value is on the wrong side of the
    border between a win and a draw, or within 20 plies of it."""
    error = (value - target)/STEP
    size = value.abs().where(target == 0, value*target.sign())
    short = (size - .6*SURE).where(target == 0, 1.4*SURE - size).clamp(min=0)
    return 4*((16 + error**2).sqrt() - 4) + 8*short/STEP


def waste(moves, truth, owner, count, heat):
    """The plies that a player gives away who chooses among the moves of each family with chances of exp(value / heat). A
    win that is given away costs a hundred and more, as the values do."""
    largest = lambda x: x.new_full((count,), -torch.inf).scatter_reduce(0, owner, x, 'amax')[owner]
    total = lambda x: x.new_zeros(count).index_add(0, owner, x)
    chance = ((moves - largest(moves))/heat).exp()
    return total(chance*(largest(truth) - truth)/STEP)/total(chance)


class Boards:
    """A file of `lessons ends` on the device."""

    def __init__(self, path, device):
        rows = np.fromfile(path, harness.RECORD)
        self.fields = [torch.from_numpy(rows[k].astype(np.int32)).to(device) for k in ('white', 'black', 'kings')]
        self.code, self.kind = (torch.from_numpy(rows[k].copy()).to(device) for k in ('score', 'visited'))
        self.size, self.device = len(rows), device
        # Families: a position, then what its moves lead to.
        self.parents = (self.kind == 2).nonzero()[:, 0]
        self.ends = torch.cat([self.parents[1:], self.parents.new_tensor([self.size])])

    def board(self, index):
        return [f[index] for f in self.fields]

    def children(self, chosen):
        """The places of all children of these families, and which of the families each belongs to."""
        first, sizes = self.parents[chosen] + 1, self.ends[chosen] - self.parents[chosen] - 1
        owner = torch.arange(len(chosen), device=self.device).repeat_interleave(sizes)
        return (first + sizes - sizes.cumsum(0))[owner] + torch.arange(len(owner), device=self.device), owner

    def waste(self, value_of, chosen, heat):
        """`waste` of a player who asks a network, for these families."""
        index, owner = self.children(chosen)
        truth = -points(self.code[index])
        asked = (self.kind[index] == 0).nonzero()[:, 0]
        moves = truth.index_copy(0, asked, -value_of(*self.board(index[asked])))
        return waste(later(moves), later(truth), owner, len(chosen), heat)


class Teacher:
    def __init__(self, base, folder, device, batch, search):
        torch.manual_seed(1)
        self.device, self.batch, self.search = device, batch, search
        self.recipe, self.group = endnet.student(base, 2e-3, device, LR_END=2e-5, EMA=.04)
        self.rates = self.group.lr, self.group.lr_end
        with torch.no_grad():
            for weights in (self.group.weights, self.group.average):
                for name, w in self.named(weights).items():
                    w.mul_(GAIN if name in LAST else 1)
                self.fit(weights)
        self.boards, self.families, self.held, self.held_families = (
            Boards(folder/f'{name}.bin', device) for name in ('boards', 'families', 'held', 'held-families'))
        rows = [line.split()[1:] for line in (folder/'materials.txt').read_text().splitlines()]
        size, held, weight = torch.tensor([[float(x) for x in row] for row in rows], device=device).double().T
        self.sizes, self.starts, self.weights = size, size.cumsum(0) - size, weight*(size > 0)
        self.held_weights = (weight/held.clamp(min=1)).repeat_interleave(held.long()).float()
        self.asked = (self.families.kind == 0).sum().item()/len(self.families.parents)  # boards of a family for the network
        self.hard = None

    def named(self, weights):
        return dict(zip(FIRST + self.group.names, weights, strict=True))

    def value_of(self, weights, rounded=True):
        def value(w, b, k):
            views = torch.cat(self.recipe.planes(w, b, k))
            return harness.SCALE*designs.forward(self.group.designs[0], weights, views, self.recipe.bucket(w, b), rounded)[0]

        return value

    def any_boards(self, n):
        kind = torch.multinomial(self.weights, n, replacement=True)
        return (self.starts[kind] + torch.rand(n, device=self.device, dtype=torch.float64)*self.sizes[kind]).long()

    def any_families(self, n):
        return torch.randint(len(self.families.parents), (n,), device=self.device)

    def draw(self, n, usual, part):
        """`n` lessons, half of them hard ones once these are known."""
        if self.hard is None:
            return usual(n)
        index, sums = self.hard[part]
        at = torch.searchsorted(sums, torch.rand(n//2, device=self.device, dtype=torch.float64)*sums[-1])
        return torch.cat([usual(n - n//2), index[at.clamp(max=len(index) - 1)]])

    def look_for_hard(self):
        """How wrong is the network about many boards and families? The labels are exact, so what stays wrong is hard."""
        value_of = self.value_of(self.group.average)
        boards = self.any_boards(self.search//2)
        families = self.any_families(int(self.search/2/self.asked))
        with torch.no_grad():
            errors, costs = [], []
            for index in boards.split(self.batch):
                value, target = value_of(*self.boards.board(index)), points(self.boards.code[index])
                errors.append(((value - target).abs()/STEP).clamp(max=20) + 40*(result(value) != result(target)))
            for chosen in families.split(max(1, int(self.batch/self.asked))):
                costs.append(self.families.waste(value_of, chosen, 2*STEP).clamp(max=60) + .05)
        self.hard = [(i, torch.cat(x).double().cumsum(0)) for i, x in ((boards, errors), (families, costs))]

    def judge(self):
        """By boards held apart. `cost`: the plies that the move with the best value gives away, on average, with a hundred and
        more for a result. `choice`: by this number the best state is kept. The cost says best what a search gives away."""
        value_of, held, families = self.value_of(self.group.average), self.held, self.held_families
        with torch.no_grad():
            parts = torch.arange(held.size, device=self.device).split(self.batch)
            value = torch.cat([value_of(*held.board(index)) for index in parts])
            chosen = torch.arange(len(families.parents), device=self.device)
            # So cold that only the best move counts, and equal ones alike.
            rounded = lambda *board: value_of(*board).round()
            cost = torch.cat([families.waste(rounded, part, .01) for part in chosen.split(2048)]).mean().item()
        target, weight = points(held.code), self.held_weights
        wrong = result(value) != result(target)
        right = (weight*~wrong*(target != 0)).double()
        off = ((right*((value - target)/STEP)**2).sum()/right.sum().clamp(min=1e-9)).sqrt().item()
        wrong = ((weight*wrong).sum()/weight.sum()).item()
        return dict(choice=cost + .1*off + 10*wrong, cost=cost, plies_off=off, wrong_results=wrong)

    def step(self, progress):
        n = self.batch//2
        boards = self.draw(n, self.any_boards, 0)
        children, _ = self.families.children(self.draw(max(2, round(n/self.asked)), self.any_families, 1))
        children = children[self.families.kind[children] == 0]
        fields = [torch.cat(x) for x in zip(self.boards.board(boards), self.families.board(children))]
        target = points(torch.cat([self.boards.code[boards], self.families.code[children]]))
        loss = regression(self.value_of(self.group.weights, progress >= ROUNDED)(*fields), target).mean()
        loss.backward()
        self.group.lr, self.group.lr_end = (rate*min(1, (self.group.steps + 1)/300) for rate in self.rates)
        self.group.step(progress, 1)
        self.fit(self.group.weights)
        return loss.detach()

    def fit(self, weights):
        """The engine adds the first weights of a number of pieces and those of a case in 8 bits: they stay within that."""
        w = self.named(weights)
        with torch.no_grad():
            before = w['before'].unflatten(2, (harness.BUCKETS, -1))[:, :, :2]  # up to 8 pieces
            low, high = -designs.WEIGHT_LIMIT - before.amin(2), designs.WEIGHT_LIMIT - before.amax(2)
            more = w['before centre']
            more.copy_(more.clamp(low.repeat(1, 1, designs.HELD), high.repeat(1, 1, designs.HELD)))


def teach(base, folder, out, steps=STEPS, device='cuda', batch=BATCH, search=SEARCH):
    """Writes `main-endings.bin`: beside `main.bin` the engine finds it, as `Champion` and `men --champion`."""
    out.mkdir(parents=True, exist_ok=True)
    teacher, best, averaged = Teacher(base, folder, device, batch, search), float('inf'), 0
    rounds, found = list(ROUNDS), []
    for done in range(steps + 1):
        progress = done/steps
        if done % 10 == 0 or progress >= rounds[0]:
            teacher.group.average_over(progress - averaged)
            averaged = progress
        if progress >= rounds[0]:
            rounds.pop(0)
            found.append(dict(step=done, **teacher.judge()))
            print(found[-1], flush=True)
            if found[-1]['choice'] < best:
                best = found[-1]['choice']
                endnet.export(teacher.group, out/'main-endings.bin')
            (out/'ends.json').write_text(json.dumps(found, indent=1))
            if done == steps:
                break
            teacher.look_for_hard()
        loss = teacher.step(progress)
        if done % 1000 == 0:
            print(f'{progress:.0%}  step {done}  loss {loss.item():.1f}', flush=True)
    return found
