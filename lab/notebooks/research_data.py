"""Copies what the lab has recorded on its hub into research-data.json, which research.ipynb draws from.

    cd lab && uv run --no-project --with "huggingface_hub>=2.7,<3" --with numpy python notebooks/research_data.py

Only reads the hub. Needs the hub's token; the notebook itself does not.
"""

import json
import re
import sys
import time
from concurrent.futures import ThreadPoolExecutor
from pathlib import Path

HERE = Path(__file__).resolve().parent
sys.path.insert(0, str(HERE.parent))

import health  # noqa: E402
import lab  # noqa: E402
import stats  # noqa: E402
from planner import HANDCRAFTED, State, constant  # noqa: E402


def dates(hub):
    """When each file was written, in seconds since 1970. Only newer names contain it."""
    tree = hub.api.list_repo_tree(recursive=True, expand=True, **hub.repo)
    return {f.path: f.last_commit.date.timestamp() for f in tree if getattr(f, "last_commit", None)}


def read_json(hub, recipe):
    return hub.fixed_json(f"recipes/{recipe:04}.json")


def epochs(text):
    found = re.findall(r"([\d.]+) epochs", text)
    return float(found[-1]) if found else None


def collect(hub):
    state, when = State(hub), dates(hub)
    paths = [p for p in state.files if re.fullmatch(r"nets/g[^/]*\.(json|log)", p) and "failed" not in p]
    paths += [p for p in state.files if re.fullmatch(r"(screens|trials|experiments|champions|bench)/.*\.json", p)]
    with ThreadPoolExecutor(12) as pool:
        local = dict(zip(paths, pool.map(hub.fetch, paths)))
    read = lambda p: json.loads(Path(local[p]).read_bytes())

    out = {"taken": time.time(), "config": state.config, "files": len(state.files)}
    out["champions"] = [
        {"n": n, **read(f"champions/{n:04}.json"), "time": when[f"champions/{n:04}.json"], "positions": state.positions(n)}
        for n in state.numbers("champions")
    ]
    out["rematches"] = [
        {"new": int(new), "old": int(old), "pairs": state.pairs(key)}
        for key in sorted(state.results) if key.startswith("progress/")
        for new, old in [key.split("/")[1].split("--")]
    ]

    gates = {}
    for key in sorted(k for k in state.results if k.startswith("gate/")):
        name, against = key.split("/")[1].split("--")
        about, log = read(f"nets/{name}.json"), Path(local[f"nets/{name}.log"]).read_text()
        width = about["set"].get("HIDDEN", constant(state.source(f"r{about['recipe']:04}-b0001"), "SETTINGS").get("HIDDEN", 128))
        gates[key] = {
            "name": name, "against": int(against), "pairs": state.pairs(key), "width": width, "recipe": about["recipe"],
            "gpu": about["device"] != "cpu", "seeds": len(about.get("seeds", [0])), "positions": about["positions"],
            "epochs": epochs(log), "validation": about["validation"], "time": when[f"nets/{name}.json"],
        }
    out["candidates"] = sorted(gates.values(), key=lambda g: g["time"])

    out["experiments"] = []
    for name in state.experiments():
        meta, runs = state.meta(name), state.runs(name)
        twins = state.twins(name)
        own = [r["loss"] for r in runs.values() if r["loss"]]
        base = [c for _, c in twins] or list(state.good_losses(meta["baseline"]).values())
        gain, error = stats.twins_gain(twins) if len(twins) > 1 else (sum(base) / len(base) - sum(own) / len(own), None)
        parts = {k: [r[k] for r in runs.values() if r.get(k)] for k in ("game_loss", "visited_loss")}
        out["experiments"].append({
            "id": name, "title": meta["title"], "baseline": meta["baseline"], "bench": meta["bench"], "set": meta["set"],
            "automatic": "screens" in meta, "loss": sum(own) / len(own), "base": sum(base) / len(base), "gain": gain,
            "error": error, "parts": {k: sum(v) / len(v) for k, v in parts.items() if v}, "verdict": state.judge(name),
            "pairs": state.pairs(state.experiment_key(name)), "time": when[f"experiments/{name}/meta.json"],
        })
    logs = [p for p in state.files if re.fullmatch(r"experiments/e0028/s\d+\.log", p)]
    scales = re.search(r"scale by pieces: (.*)", hub.fetch(logs[0]).read_text())[1] if logs else ""
    out["scales"] = [[int(n), float(x)] for n, x in (w.split(":") for w in scales.split())]

    # Screens: the first network of each has the settings of the recipe in use.
    out["screens"], out["trials"] = [], []
    for path in sorted(local):
        if path.startswith("screens/") or path.startswith("trials/"):
            first, *others = read(path)["members"]
            folder = "-".join(path.removesuffix(".json").split("-")[:-2])
            session = folder.split("/")[-1]
            for i, m in enumerate(others, 1):
                row = {"lr": m["set"]["LR"], "loss": m["loss"], "base": first["loss"], "time": when[path]}
                if path.startswith("screens/"):
                    out["screens"].append(row)
                else:
                    pairs = state.pairs(f"trial/{session}.{i}--0")
                    out["trials"].append({**row, "set": {k: m["set"].get(k) for k in state.tune()}, "pairs": pairs})

    out["data"] = [
        {"champion": int(p.split("/")[1]), "time": when[p], "positions": size // 16, "searches": p.endswith("_visited.bin")}
        for p, size in state.files.items() if p.startswith("data/")
    ]
    out["work"] = [{"kind": health.kind(w), "end": w.end, "seconds": w.seconds} for w in state.work]
    out["untimed"] = sum(p.startswith(("data/", "matches/")) for p in state.files) - sum(
        w.path.startswith(("data/", "matches/")) for w in state.work)
    out["sessions"] = list(state.sessions.values())
    out["batches"] = [  # seconds of matches with their pairs: what it costs to know
        {"kind": health.kind(w), "seconds": w.seconds, "pairs": sum(map(int, m[1].split("-")))}
        for w in state.work if (m := re.search(r"_([\d-]+)_\d+$", w.path)) and w.path.startswith("matches/")
    ]
    out["benches"] = [{"n": n, **{k: v for k, v in read(f"bench/{n:04}.json").items() if k not in ("train", "holdout")}}
                      for n in state.numbers("bench")]
    out["benches"] = [{**b, "time": when[f"bench/{b['n']:04}.json"]} for b in out["benches"]]
    out["recipes"] = [{"n": n, "title": read_json(hub, n)["title"], "time": when[f"recipes/{n:04}.json"]} for n in state.numbers("recipes", ".py")]
    number = max(state.numbers("tunes"), default=0)
    if number:
        doc = state.tune_doc(number)
        out["tune"] = {"games": 2 * sum(sum(p) for _, p in state.tune_batches(number)), "verdict": state.tune_verdict(number),
                       "wanted": 2 * doc["pairs"], "numbers": [p[0] for p in doc["parameters"]]}
    return out


if __name__ == "__main__":
    start = time.time()
    found = collect(lab.connect())
    assert found["champions"][0]["net"] == HANDCRAFTED
    (HERE / "research-data.json").write_text(json.dumps(found, separators=(",", ":")))
    print({k: len(v) if isinstance(v, list) else v for k, v in found.items() if k != "config"}, f"{time.time() - start:.0f} s")
