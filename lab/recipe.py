"""How to train a network. This is the file the research loop edits.

Everything here is open to change: the loss, the targets, the optimizer, the
schedule, what is sampled, the width, helper weights that exist only during
training. Two things are fixed: the command line (`harness.arguments`), and
that the result is written with `harness.export`.

Several networks, the members of a group, are trained at once: one of this size
keeps a GPU less than a tenth busy. Every weight has the member as its first
dimension. All members see the same batches, and equal seeds start from equal
weights, so that twins differ by their settings and not by luck.
"""

import torch
import torch.nn.functional as F

import harness
from harness import BUCKETS, HIDDEN_LIMIT, INPUTS, OUTPUT_LIMIT, QA, QB, SLOPE

SETTINGS = {
    "HIDDEN": 128,  # accumulators per view: 64, 128, 192, 256, ...
    "BATCH": 16384,
    "HALF": 1,  # 1: matrix products in 16 bits, on a GPU
    "LR": 0.002,
    "LR_END": 0.00002,
    "WEIGHT_DECAY": 1e-5,
    "RESULT_WEIGHT": 0.4,  # share of the game result in the target; the rest is the search score
    "POWER": 2,  # of the error in the loss
    "EMA": 0,  # share of the training over which the final weights are averaged
    # How much the positions that searches evaluate count: 0 only games, 1 only searches. The error of a network that
    # knows games alone is almost three times as large there, see "Positions from searches" in program.md.
    "VISITED_WEIGHT": 0,
    "REPEATS": 0,  # 1: a position that is n times in the data counts 1/n each time, 0: as often as it came up
    "CROSS_ENTROPY": 0,  # its share in the loss, which punishes being sure and wrong; the rest is the power of the error
    "FACTORS": 0,  # size of helper weights that similar inputs share, see `factors`; summed up at export
    "ROUND": 0,  # 1: train with weights rounded as they will be in the engine
}

# These concern a whole group; all others may differ from member to member.
SHARED = ("HIDDEN", "BATCH", "HALF")

# What the lab may tune by itself, by games: the scale and the range. Few, because every
# one more makes the search longer. An LR from 0.008 on has lost every match.
TUNE = {
    "LR": ("log", 0.0005, 0.008),
    "EMA": ("linear", 0.0, 0.2),
    "RESULT_WEIGHT": ("linear", 0.0, 0.8),
    "POWER": ("linear", 2.0, 3.0),
    "VISITED_WEIGHT": ("linear", 0.0, 0.8),
}

VISITED_SHARE = 0.5  # of a batch
REPEATED = 10  # at most so many times more often than the others is a position from a search drawn

OUTPUT_SUM_LIMIT = 500  # magnitudes of one bucket's output weights in sum: QA * QA * QB * 512 is 2**31
SQUARES = torch.arange(32)


def planes(white, black, kings):
    """Inputs of both views: (batch, INPUTS) for the side to move, and for the opponent."""
    kinds = torch.stack([white & ~kings, white & kings, black & ~kings, black & kings], 1)
    own = ((kinds[:, :, None] >> SQUARES.to(kinds.device)) & 1).float()
    # The opponent sees the colours swapped and the board turned around.
    other = own[:, [2, 3, 0, 1]].flip(2)
    return own.flatten(1), other.flatten(1)


def bucket(white, black):
    """Which output weights to use: by the number of pieces, as the engine does."""
    occupied = white | black
    count = ((occupied[:, None] >> SQUARES.to(occupied.device)) & 1).sum(1)
    return ((count - 1) // 4).clamp(0, BUCKETS - 1)


def factors():
    """What inputs have in common, (INPUTS, kinds of common things).

    A king on c3 is also a piece on c3, a king on the third rank and a king on the c file. What is learned about one
    input then reaches the others, which matters for those that are rare, such as kings on most squares.
    """
    table = torch.zeros(INPUTS, 64 + 32 + 32)
    for rank in range(8):
        for file in range(rank % 2, 8, 2):
            square = ((file + rank) // 2 + 7 * ((rank + 8 - file) // 2)) % 32  # as in the engine's bitboard.rs
            for kind in range(4):  # own men, own kings, enemy men, enemy kings
                table[32 * kind + square, [32 * (kind // 2) + square, 64 + 8 * kind + rank, 96 + 8 * kind + file]] = 1
    return table


def copies(white, black, kings):
    """How often the position at each place occurs."""
    key = (white.long() & 0xFFFFFFFF | black.long() << 32) * 0x1E3779B97F4A7C15
    key = (key ^ (key >> 29) ^ (kings.long() & 0xFFFFFFFF)) * 0x3F58476D1CE4E5B9
    key, order = key.sort()
    group = torch.cat([key.new_zeros(1), (key[1:] != key[:-1]).long().cumsum(0)])
    del key
    counts = group.bincount()[group].float()
    del group
    return torch.empty_like(counts).index_copy_(0, order, counts)


def value(weights, rounding, views, k):
    """Outputs of all members, (members, batch), for `views`, (2 * batch, INPUTS), own views first."""
    # Steps of the engine's integers; the gradient passes as if there were none.
    weights = [w + rounding * ((w * q).round() / q - w).detach() for w, q in zip(weights, (QA, QA, QB, QA * QB))]
    columns, bias, output, output_bias = weights
    hidden = (views @ columns + bias).clamp(0, 1) ** 2
    hidden = torch.cat(hidden.chunk(2, 1), 2)  # (members, batch, 2 * width)
    # All buckets and then a choice: the gradient of `output[k]` took two thirds of the time.
    outputs = (hidden @ output + output_bias).float()
    return outputs.gather(2, k[None, :, None].expand(len(outputs), -1, 1))[..., 0]


def losses(weights, rounding, result_weight, power, visited_weight, repeats, entropy, *batch):
    """Sum over the batch for each member. A mean would have gradients too small for 16 bits.

    `share` of the batch is from searches. Both kinds are weighted so that searches make up `visited_weight` of the
    loss; if one kind is missing the other has weight 1.
    """
    views, k, chance, points, share, visited, copies = batch
    target = result_weight * points + (1 - result_weight) * chance
    logit = SLOPE * value(weights, rounding, views, k)
    error = (torch.sigmoid(logit) - target).abs() ** power
    # Less what no network can avoid, and halved: then it equals the squared error of small errors near 50%.
    surprise = (F.softplus(logit) - logit * target - torch.special.entr(target) - torch.special.entr(1 - target)) / 2
    error = (1 - entropy) * error + entropy * surprise
    weight = copies**-repeats
    of_searches = (weight * visited).sum(1, keepdim=True) / len(visited)
    of_games = (weight * ~visited).sum(1, keepdim=True) / len(visited)
    both = (share > 0) & (share < 1)
    weight = weight * torch.where(
        visited,
        torch.where(both, visited_weight, 1.0) / of_searches.clamp(min=1e-9),
        torch.where(both, 1 - visited_weight, 1.0) / of_games.clamp(min=1e-9),
    )
    return (error * weight).sum(1)


def inputs(batch):
    white, black, kings, chance, points, visited, copies = batch
    share = visited.float().mean()
    return torch.cat(planes(white, black, kings)), bucket(white, black), chance, points, share, visited, copies


class Sampler:
    """Draws positions, more often from searches than they are in the data while there are few of them."""

    def __init__(self, data, batch, wanted):
        kinds = [(~data.visited).nonzero()[:, 0].int(), data.visited.nonzero()[:, 0].int()]
        share = min(VISITED_SHARE, REPEATED * len(kinds[1]) / data.size) if wanted else 0
        count = round(batch * share)
        self.kinds = [(kind, n) for kind, n in zip(kinds, (batch - count, count)) if n]
        print(f"positions from games {len(kinds[0])}, from searches {len(kinds[1])}, {share:.0%} of a batch", flush=True)

    def draw(self, device):
        return torch.cat([kind[torch.randint(len(kind), (n,), device=device)] for kind, n in self.kinds])


class Group:
    """Networks of equal width and AdamW for them, with rates of their own."""

    def __init__(self, members, device):
        """`members`: a seed and settings for each."""
        if len({tuple(c[name] for name in SHARED) for _, c in members}) > 1:
            raise SystemExit(f"{SHARED} must be equal in a group")
        self.width = members[0][1]["HIDDEN"]
        single = [self.initial(seed) for seed, _ in members]
        self.weights = [torch.stack(w).to(device).requires_grad_() for w in zip(*single)]
        self.factors = None
        if any(c["FACTORS"] for _, c in members):
            table = factors().to(device)
            self.factors = self.column("FACTORS", members, device)[:, None, None] * table
            # They start at zero, so a twin without them starts equal.
            self.weights.append(torch.zeros(len(members), table.shape[1], self.width, device=device, requires_grad=True))
        self.mean, self.square, self.average = ([w.detach().clone() for w in self.weights] for _ in range(3))
        for moment in (*self.mean, *self.square):
            moment.zero_()
        self.steps = 0
        for name in ("LR", "LR_END", "WEIGHT_DECAY", "EMA"):
            setattr(self, name.lower(), self.column(name, members, device)[:, None, None])
        # What `losses` needs besides the weights.
        self.about = [self.column("ROUND", members, device)[:, None, None]]
        names = ("RESULT_WEIGHT", "POWER", "VISITED_WEIGHT", "REPEATS", "CROSS_ENTROPY")
        self.about += [self.column(name, members, device)[:, None] for name in names]

    @staticmethod
    def column(name, members, device):
        return torch.tensor([float(c[name]) for _, c in members], device=device)

    def folded(self, weights):
        """Those of the engine: the helper weights are added to the columns."""
        if self.factors is None:
            return weights
        columns, bias, output, output_bias, shared = weights
        return [columns + self.factors @ shared, bias, output, output_bias]

    def initial(self, seed):
        """Weights of one network: columns, bias, output by view and bucket, output bias."""
        random = torch.Generator().manual_seed(seed)
        uniform = lambda low, high, *shape: torch.empty(shape).uniform_(low, high, generator=random)
        columns, bias = uniform(-0.15, 0.15, INPUTS, self.width), uniform(0.2, 0.4, 1, self.width)
        output = uniform(-0.1, 0.1, BUCKETS, 2 * self.width).T.contiguous()
        return columns, bias, output, torch.zeros(1, BUCKETS)

    @torch.no_grad()
    def step(self, progress, batch):
        """AdamW on the gradients of a summed loss, then the limits of the engine's integers."""
        self.steps += 1
        rate = self.lr * (self.lr_end / self.lr) ** progress
        decay = 1 - rate * self.weight_decay
        rate = rate / (1 - 0.9**self.steps)
        for w, mean, square in zip(self.weights, self.mean, self.square):
            gradient = w.grad / batch
            mean.lerp_(gradient, 0.1)
            square.lerp_(gradient * gradient, 0.001)
            w.mul_(decay).sub_(rate * mean / ((square / (1 - 0.999**self.steps)).sqrt() + 1e-8))
            w.grad = None
        columns, bias, output = self.weights[:3]
        if self.factors is None:
            columns.clamp_(-HIDDEN_LIMIT, HIDDEN_LIMIT)
        else:
            whole = self.folded(self.weights)[0]
            columns.add_(whole.clamp(-HIDDEN_LIMIT, HIDDEN_LIMIT) - whole)
        bias.clamp_(-HIDDEN_LIMIT, HIDDEN_LIMIT)
        output.clamp_(-OUTPUT_LIMIT, OUTPUT_LIMIT)
        output.mul_((OUTPUT_SUM_LIMIT / output.abs().sum(1, keepdim=True)).clamp(max=1))

    @torch.no_grad()
    def average_over(self, passed):
        """Moves the averages towards the weights after another `passed` share of the training."""
        share = (passed / self.ema.clamp(min=1e-9)).clamp(max=1)  # everything if EMA is 0
        for average, w in zip(self.average, self.weights):
            average.lerp_(w, share)

    @torch.no_grad()
    def validate(self, data):
        """Loss of the averaged weights on positions held back, one number per member."""
        parts = list(zip(*(data.validation[name].split(16384) for name in (*data.FIELDS, "visited"))))
        weights = self.folded(self.average)
        sums = sum(losses(weights, *self.about, *inputs((*p, torch.ones_like(p[3])))) for p in parts)
        return [x / len(data.validation["white"]) for x in sums.tolist()]

    def export(self, paths):
        columns, bias, output, output_bias = (w.detach().cpu().numpy() for w in self.folded(self.average))
        for i, path in enumerate(paths):
            by_bucket = output[i].T.reshape(BUCKETS, 2, self.width)
            try:
                harness.export(path, columns[i], bias[i, 0], by_bucket, output_bias[i, 0])
            except ValueError as e:  # settings that diverged; the others are still good
                print(f"network {i}: {e}", flush=True)


def line(values):
    return " ".join(f"{x:.6f}" for x in values)


def main():
    args = harness.arguments()
    # Sessions begun before 17 December 2026 train one network and know nothing of members.
    given = getattr(args, "members", None) or [{"seed": args.seed, "set": args.settings, "out": args.out}]
    unknown = {k for m in given for k in m["set"]} - set(SETTINGS)
    if unknown:
        raise SystemExit(f"unknown settings: {unknown}")
    members = [(m["seed"], {**SETTINGS, **m["set"]}) for m in given]
    common, device = members[0][1], torch.device(args.device)
    batch = common["BATCH"]
    data = harness.Data(args.data, device, searches=True)
    group = Group(members, device)
    fast = device.type == "cuda"
    loss_of = torch.compile(losses) if fast else losses
    sampler = Sampler(data, batch, any(c["VISITED_WEIGHT"] > 0 for _, c in members))
    if any(c["REPEATS"] for _, c in members):
        repeated = copies(data.white, data.black, data.kings)
        print(f"{(1 / repeated).sum() / data.size:.0%} of the positions are different ones", flush=True)
    else:
        repeated = None

    def learn():
        index = sampler.draw(device)
        seen = torch.ones(batch, device=device) if repeated is None else repeated[index]
        weights = group.folded(group.weights)
        with torch.autocast("cuda", torch.float16, enabled=fast and bool(common["HALF"])):
            loss = loss_of(weights, *group.about, *inputs((*data.batch(index), data.visited[index], seen)))
        loss.sum().backward()
        return loss.detach()

    learn()  # compiles, which takes a while
    for w in group.weights:
        w.grad = None
    torch.manual_seed(given[0]["seed"])
    clock, averaged, reported = harness.Clock(args.seconds), 0.0, 0
    while (progress := clock.progress()) < 1:
        total = 0
        for _ in range(20):
            total = total + learn()
            group.step(progress, batch)
        group.average_over(progress - averaged)
        averaged = progress
        # Reading numbers waits for the GPU, which keeps the clock honest.
        mean = (total / 20 / batch).tolist()
        if progress * 5 >= reported:
            # Training far below validation means that the data is learned by heart.
            print(f"{progress:4.0%}  step {group.steps}  loss {line(mean)}  validation {line(group.validate(data))}", flush=True)
            reported += 1
    seen = group.steps * batch
    print(f"validation {line(group.validate(data))}", flush=True)
    print(f"{group.steps} steps, {seen / 1e6:.0f} M positions, {seen / data.size:.1f} epochs", flush=True)
    group.export([m["out"] for m in given])


if __name__ == "__main__":
    main()
