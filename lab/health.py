"""Is the loop healthy? Computed from the names of files, for `lab.py status`."""

import time

import stats

DAY = 86400
QUOTA = 30  # hours of GPU sessions that Kaggle gives in a week


def kind(work):
    """self-play, gate, experiment, progress, trial, tune, or gpu train, gpu experiment, gpu screen, or failures."""
    first, second, *_ = work.path.split("/")
    names = {"data": "self-play", "matches": second, "tunes": "tune", "gpu": f"gpu {second}", "screens": "gpu screen", "trials": "gpu screen"}
    return names.get(first, first)


def activity(state, days):
    """What the sessions did in the last days: seconds by kind, positions, and their speed without a GPU beside."""
    recent = [w for w in state.work if w.end > time.time() - days * DAY]
    seconds = {}
    for w in recent:
        seconds[kind(w)] = seconds.get(kind(w), 0) + w.seconds
    played = [w for w in recent if kind(w) == "self-play"]
    alone = [w for w in played if not state.sessions.get(w.session, {"gpus": 0})["gpus"]]
    positions = lambda works: sum(state.files[w.path] for w in works) // 16
    return {
        "seconds": seconds,
        "positions": positions(played),
        "speed": positions(alone) / max(1, sum(w.seconds for w in alone)),
        "failures": [w for w in recent if kind(w) == "failures"],
        "gpu hours": state.gpu_hours(days),
    }


def crowned(state, number):
    """When a champion was crowned, as far as is known."""
    known = state.hub.fixed_json(f"champions/{number:04}.json").get("time")
    return known or min((w.end - w.seconds for w in state.work if w.path.startswith(f"data/{number:04}/")), default=0)


def progress(state, days=None):
    """Elo gained by the champions of the last days, and the margin. From re-matches with the champion two
    generations back, which nobody was selected by."""
    total = variance = 0
    for n in range(state.champion, 1, -2):
        pairs = state.pairs(f"progress/{n:04}--{n - 2:04}")
        if sum(pairs) and (days is None or crowned(state, n) > time.time() - days * DAY):
            elo, margin = stats.elo(pairs)
            total, variance = total + elo, variance + margin**2
    return total, variance**0.5


def problems(state):
    """What somebody should look at, in words."""
    now, found = time.time(), []
    day, week = activity(state, 1), activity(state, 7)
    last = max([w.end for w in state.work] + [s["start"] for s in state.sessions.values()], default=0)
    if state.sessions and now - last > 1.1 * DAY:
        found.append(f"no session has reported for {(now - last) / 3600:.0f} hours")
    working = {w.session for w in state.work if kind(w) != "failures"}
    for name, session in state.sessions.items():
        if 5400 < now - session["start"] < 2 * DAY and name not in working:
            found.append(f"session {name} did nothing: see its log on Kaggle")
    if day["failures"]:
        text = state.hub.read(max(day["failures"], key=lambda w: w.end).path).decode()
        # A training that failed ends with its status, and the reason stands above it.
        said = [x for x in text.splitlines() if x.strip() and x != "ended with status 1"] or ["nothing"]
        found.append(f"{len(day['failures'])} failures in 24 hours, the last: {said[-1][:150]}")
    if day["speed"] and day["speed"] < 0.7 * week["speed"]:
        found.append(f"self-play slowed down from {week['speed']:.0f} to {day['speed']:.0f} positions per second")
    if week["gpu hours"] > 0.9 * QUOTA:
        found.append(f"{week['gpu hours']:.0f} of {QUOTA} GPU hours are used")
    for name in state.given_up():
        found.append(f"{name} was begun {state.claims(name)} times and never finished")
    if state.attempts_due() >= 4:
        found.append("four attempts did not beat the champion: time for research (program.md) or more nodes per move")
    return found


def report(state):
    """Lines for `lab.py status`."""
    found = problems(state)
    yield "PROBLEMS" if found else "healthy"
    yield from (f"  {text}" for text in found)
    yield ""
    yield f"{'':24}{'24 hours':>12}{'7 days':>12}"
    spans = [activity(state, days) for days in (1, 7)]
    row = lambda name, values: f"{name:<24}" + "".join(f"{v:>12}" for v in values)
    yield row("positions, million", [f"{a['positions'] / 1e6:.1f}" for a in spans])
    yield row("  a second, CPU session", [f"{a['speed']:,.0f}" for a in spans])
    for gpu, title in ((False, "CPU hours"), (True, "hours of single GPUs")):
        parts = [{k: s / 3600 for k, s in a["seconds"].items() if k.startswith("gpu") == gpu and k != "failures"} for a in spans]
        yield row(title, [f"{sum(p.values()):.1f}" for p in parts])
        for name in sorted(parts[1], key=lambda k: -parts[1][k]):
            yield row(f"  {name.removeprefix('gpu ')}", [f"{p.get(name, 0) / max(sum(p.values()), 1e-9):.0%}" for p in parts])
    yield row("GPU sessions, hours", [f"{a['gpu hours']:.1f}" for a in spans])
    yield row("failures", [len(a["failures"]) for a in spans])
    for days, title in ((7, "in 7 days"), (None, "since champion " + str(state.champion % 2))):
        elo, margin = progress(state, days)
        yield f"Elo {title}: " + (f"{elo:+.0f} ± {margin:.0f}" if margin else "no re-matches yet")
