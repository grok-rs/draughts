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
    "ROUND": 0,  # 1: train with weights rounded as they will be in the engine
}

# These concern a whole group; all others may differ from member to member.
SHARED = ("HIDDEN", "BATCH", "HALF")

# What the lab may tune by itself: the scale and the range. Not RESULT_WEIGHT and
# POWER: they lower the loss on the holdout without better play (e0001 to e0004),
# so only `propose --play` can judge them.
TUNE = {
    "LR": ("log", 0.0003, 0.03),
    "LR_END": ("log", 0.000001, 0.001),
    "WEIGHT_DECAY": ("log", 1e-7, 0.1),
    "EMA": ("linear", 0.0, 0.2),
}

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


def losses(weights, rounding, result_weight, power, views, k, chance, points):
    """Sum over the batch for each member. A mean would have gradients too small for 16 bits."""
    target = result_weight * points + (1 - result_weight) * chance
    error = torch.sigmoid(SLOPE * value(weights, rounding, views, k)) - target
    return (error.abs() ** power).sum(1)


def inputs(batch):
    white, black, kings, chance, points = batch
    return torch.cat(planes(white, black, kings)), bucket(white, black), chance, points


class Group:
    """Networks of equal width and AdamW for them, with rates of their own."""

    def __init__(self, members, device):
        """`members`: a seed and settings for each."""
        if len({tuple(c[name] for name in SHARED) for _, c in members}) > 1:
            raise SystemExit(f"{SHARED} must be equal in a group")
        self.width = members[0][1]["HIDDEN"]
        single = [self.initial(seed) for seed, _ in members]
        self.weights = [torch.stack(w).to(device).requires_grad_() for w in zip(*single)]
        self.mean, self.square, self.average = ([w.detach().clone() for w in self.weights] for _ in range(3))
        for moment in (*self.mean, *self.square):
            moment.zero_()
        self.steps = 0
        for name in ("LR", "LR_END", "WEIGHT_DECAY", "EMA"):
            setattr(self, name.lower(), self.column(name, members, device)[:, None, None])
        # What `losses` needs besides the weights.
        self.about = [self.column("ROUND", members, device)[:, None, None]]
        self.about += [self.column(name, members, device)[:, None] for name in ("RESULT_WEIGHT", "POWER")]

    @staticmethod
    def column(name, members, device):
        return torch.tensor([float(c[name]) for _, c in members], device=device)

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
        columns, bias, output, _ = self.weights
        columns.clamp_(-HIDDEN_LIMIT, HIDDEN_LIMIT)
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
        parts = list(zip(*(data.validation[name].split(16384) for name in data.FIELDS)))
        sums = sum(losses(self.average, *self.about, *inputs(p)) for p in parts)
        return [x / len(data.validation["white"]) for x in sums.tolist()]

    def export(self, paths):
        columns, bias, output, output_bias = (w.detach().cpu().numpy() for w in self.average)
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
    data = harness.Data(args.data, device)
    group = Group(members, device)
    fast = device.type == "cuda"
    loss_of = torch.compile(losses) if fast else losses

    def learn():
        index = torch.randint(data.size, (batch,), device=device)
        with torch.autocast("cuda", torch.float16, enabled=fast and bool(common["HALF"])):
            loss = loss_of(group.weights, *group.about, *inputs(data.batch(index)))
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
