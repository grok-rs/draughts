"""Research without a human: which settings of the recipe to try next.

A recipe names the numbers that may be tuned, `TUNE`. When a GPU has nothing
better to do it runs a *screen*: one group of networks, first the recipe in use
and then other settings, with the same seed and batches. Each of the others
then plays some games against the first. Only these count: settings chosen by
their loss lost 5 to 30 Elo, every time. To all results so far this module fits
a Gaussian process, a smooth function of the settings under noise. What it
calls deficit is Elo below the recipe in use, so lower is better. Each network of the next screen takes the best settings of one random
function that agrees with the data (Thompson sampling), so that the trials
gather where the optimum may still be.

A screen decides nothing, because the best of many looks better than it is. Now
and then the settings with the best estimate become an experiment, with fresh
seeds and a match like any other.
"""

import math

import numpy as np


def encode(settings, tune):
    """Place of the settings in the unit cube."""
    place = []
    for name, (scale, low, high) in tune.items():
        f = math.log if scale == "log" else float
        place.append((f(min(max(settings[name], low), high)) - f(low)) / (f(high) - f(low)))
    return place


def decode(place, tune):
    settings = {}
    for x, (name, (scale, low, high)) in zip(place, tune.items()):
        value = low * (high / low) ** x if scale == "log" else low + (high - low) * x
        settings[name] = float(f"{value:.3g}")
    return settings


LUCK = 4.0  # Elo by which networks of the same settings differ, roughly; the fit corrects the scale


class Surface:
    """Posterior of the deficit. Units of variance: the luck of a network, see `LUCK`."""

    JOB = 9.0  # an offset shared by a job: the luck of the network that the others play against

    def __init__(self, places, deficits, jobs, errors):
        self.places, jobs = np.asarray(places, float), np.asarray(jobs)
        y = np.asarray(deficits, float)
        self.same_job = self.JOB * (jobs[:, None] == jobs) + np.diag(1 + np.square(errors) / LUCK**2)
        self.reach, self.signal = max(
            ((r, s) for r in (0.4, 0.8, 1.6) for s in (0.1, 1, 4, 16)), key=lambda p: self._fit(y, *p)
        )
        self._fit(y, self.reach, self.signal)

    def _like(self, a, b, reach, signal):
        return signal * np.exp(-((a[:, None] - b[None]) ** 2).sum(-1) / (2 * reach**2))

    def _fit(self, y, reach, signal):
        """Returns the log likelihood with the best mean and noise."""
        n = len(y)
        self.root = np.linalg.cholesky(self._like(self.places, self.places, reach, signal) + self.same_job)
        one, z = np.linalg.solve(self.root, np.stack([np.ones(n), y], 1)).T
        self.residual = z - one * (one @ z) / (one @ one)
        self.noise = max(self.residual @ self.residual / n, 1e-30)
        return -n / 2 * math.log(self.noise) - np.log(np.diag(self.root)).sum()

    def at(self, places):
        """Mean and covariance of the deficit, up to a common constant."""
        cross = np.linalg.solve(self.root, self._like(self.places, places, self.reach, self.signal))
        covariance = self._like(places, places, self.reach, self.signal) - cross.T @ cross
        return cross.T @ self.residual, covariance * self.noise


def surface(runs):
    """`runs`: (place, deficit or None, standard error, job) of every network.

    The first of a job is the recipe in use, with deficit 0. None is a crash.
    """
    deficits = np.array([np.inf if run[1] is None else run[1] for run in runs])
    # How bad a bad setting is says nothing about the optimum, and a crash is bad.
    others = np.abs(deficits[np.isfinite(deficits) & (deficits != 0)])
    limit = 3 * np.median(others) if len(others) else 1.0
    return Surface([r[0] for r in runs], np.minimum(deficits, limit), [r[3] for r in runs], [r[2] for r in runs])


def suggest(runs, current, count, seed):
    """Places of `count` networks for the next screen."""
    random = np.random.default_rng(seed)
    size = len(current)
    if len({job for *_, job in runs}) < 2:
        return np.clip(current + 0.25 * random.normal(size=(count, size)), 0, 1)
    known = surface(runs)
    near = known.places[random.integers(len(known.places), size=300)] + 0.1 * random.normal(size=(300, size))
    places = np.clip(np.concatenate([near, random.random((300, size))]), 0, 1)
    mean, covariance = known.at(places)
    root = np.linalg.cholesky(covariance + 1e-6 * np.trace(covariance) / len(places) * np.eye(len(places)))
    functions = mean[:, None] + root @ random.normal(size=(len(places), count))
    return places[functions.argmin(0)]


def best(runs, current, seed):
    """The place with the best estimate if it probably beats the recipe in use, else None."""
    if len({job for *_, job in runs}) < 2:
        return None
    known = surface(runs)
    random = np.random.default_rng(seed)
    near = known.places[random.integers(len(known.places), size=500)] + 0.05 * random.normal(size=(500, len(current)))
    places = np.concatenate([[current], known.places, np.clip(near, 0, 1)])
    mean, covariance = known.at(places)
    i = int(mean.argmin())
    spread = math.sqrt(max(covariance[0, 0] + covariance[i, i] - 2 * covariance[0, i], 1e-30))
    return places[i] if mean[0] - mean[i] > spread else None
