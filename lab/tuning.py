"""Tunes the numbers of the search by playing (SPSA).

In every batch of games the champion plays itself with all numbers moved at
once, each up or down at random, against the opposite. The result moves every
number a little towards the side that scored more. Single batches say almost
nothing, thousands of games say which way is up.

The directions follow from the name of the batch. So the estimate follows from
the names of the result files alone, and sessions need not wait for each other.

REACH, GAIN and the batch size were chosen by simulation with the draws of real
matches. With 12 numbers whose steps cost 0.5 to 1.5 Elo each, 1 to 2.5 Elo are
left after 30,000 pairs, of 4 to be gained and of 15. Twice the GAIN with twice
the batch swings wider and wider instead, once the steps of all numbers cost
more than some 9 Elo together, and sooner if several sessions play.
"""

import hashlib

REACH = 2  # steps between the centre and a player
GAIN = 0.05  # steps per pair won 2:0, at the start
CALM = 0.1  # share of the batches before the steps get smaller


def directions(name, count):
    bits = int.from_bytes(hashlib.sha256(name.encode()).digest(), "big")
    return [1 if bits >> i & 1 else -1 for i in range(count)]


def within(value, low, high):
    return min(max(value, low), high)


def players(parameters, centre, name):
    """Values for the two players of a batch. `parameters`: name, start, low, high, step of each."""
    signs = directions(name, len(parameters))
    return tuple(
        {
            p: round(within(value + side * sign * REACH * step, low, high))
            for (p, _, low, high, step), value, sign in zip(parameters, centre, signs)
        }
        for side in (1, -1)
    )


def estimate(parameters, batches, planned):
    """The centre after `batches`, a list of (name, pair counts), of which there will be `planned`."""
    centre, calm = [start for _, start, *_ in parameters], CALM * planned
    for k, (name, pairs) in enumerate(batches):
        points = sum(n * (i / 4 - 0.5) for i, n in enumerate(pairs))
        gain = GAIN * ((1 + calm) / (1 + calm + k)) ** 0.602
        centre = [
            within(value + gain * points * sign * step, low, high)
            for (_, _, low, high, step), value, sign in zip(parameters, centre, directions(name, len(parameters)))
        ]
    return centre
