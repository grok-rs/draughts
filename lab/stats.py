"""Match statistics on pairs of games, the same formulas as `shashki arena`.

`pairs` counts the pairs in which the first player made 0, 0.5, 1, 1.5 or 2
points. The two games of a pair share an opening, so pairs are independent and
games are not.
"""

import math

# log((1 - 0.05) / 0.05): both kinds of wrong verdict stay near 5%.
BOUND = math.log(19)
MIN_PAIRS = 20


def add(*counts):
    return [sum(c) for c in zip(*counts)] if counts else [0] * 5


def points_of(elo):
    return 1 / (1 + 10 ** (-elo / 400))


def elo_of(points):
    p = min(max(points, 1e-4), 1 - 1e-4)
    return -400 * math.log10(1 / p - 1)


def moments(pairs):
    n = sum(pairs)
    mean = sum(i / 4 * c for i, c in enumerate(pairs)) / n
    return n, mean, sum((i / 4 - mean) ** 2 * c for i, c in enumerate(pairs)) / n


def elo(pairs):
    """Elo difference and the half-width of its 95% interval."""
    if not sum(pairs):
        return 0.0, math.inf
    n, mean, var = moments(pairs)
    margin = 1.96 * math.sqrt(var / n)
    return elo_of(mean), (elo_of(mean + margin) - elo_of(mean - margin)) / 2


def llr(pairs, elo0, elo1):
    if not sum(pairs):
        return 0.0
    n, mean, var = moments(pairs)
    if var == 0:
        # All pairs alike: no estimate of the spread. Assume a small one.
        var = 1 / (16 * n)
    s0, s1 = points_of(elo0), points_of(elo1)
    return n * (s1 - s0) * (2 * mean - s0 - s1) / (2 * var)


def verdict(pairs, bounds, max_pairs):
    """`better`, `not better`, or None while the match has to go on."""
    n = sum(pairs)
    if n < MIN_PAIRS:
        return None
    ratio = llr(pairs, *bounds)
    if ratio >= BOUND:
        return "better"
    if ratio <= -BOUND or n >= max_pairs:
        return "not better"
    return None


# 95% points of Student's distribution for 1, 2, ... degrees of freedom.
STUDENT = (6.31, 2.92, 2.35, 2.13, 2.02, 1.94, 1.90, 1.86, 1.83, 1.81, 1.80, 1.78, 1.77, 1.76, 1.75)


def lower(new, old):
    """Whether the numbers `new` are lower than `old` on average, at 5% risk of a false yes."""
    means = [sum(x) / len(x) for x in (new, old)]
    freedom = len(new) + len(old) - 2
    if freedom < 1:
        return False
    variance = sum((v - m) ** 2 for x, m in zip((new, old), means) for v in x) / freedom
    return means[1] - means[0] > student(freedom) * math.sqrt(variance * (1 / len(new) + 1 / len(old)))


def twins_gain(pairs):
    """By how much `new` is lower in pairs (new, old) that had their luck in common, and the standard error."""
    n, gains = len(pairs), [old - new for new, old in pairs]
    mean = sum(gains) / n
    return mean, math.sqrt(sum((g - mean) ** 2 for g in gains) / (n - 1) / n)


def twins_lower(pairs):
    """`lower` for such pairs."""
    gain, error = twins_gain(pairs)
    return gain > student(len(pairs) - 1) * error


def student(freedom):
    return STUDENT[min(freedom, len(STUDENT)) - 1]


def correlation(points):
    """Pearson's, 0 when one of the two never varies."""
    n = len(points)
    mx, my = (sum(p[i] for p in points) / n for i in (0, 1))
    xy = sum((x - mx) * (y - my) for x, y in points)
    xx, yy = sum((x - mx) ** 2 for x, _ in points), sum((y - my) ** 2 for _, y in points)
    return xy / math.sqrt(xx * yy) if xx and yy else 0.0
