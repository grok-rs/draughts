"""The lab from your own computer. Nothing here trains or plays.

    python lab.py init USER/REPOSITORY     create the private hub and fill it
    python lab.py push                     upload engine and lab sources
    python lab.py status                   champions, data, what is going on
    python lab.py tune [NAME...]           tune numbers of the search, by default all it lists
    python lab.py pull [FILE]              download the champion's network
    python lab.py config [KEY VALUE]       show or change settings
    python lab.py launch cpu|gpu           create the Kaggle notebook, to be started there
    python lab.py launch cpu|gpu --smoke   run the test of a session on Kaggle

Research, see program.md:

    python lab.py propose TITLE [--set K=V] [--play]    queue recipe.py as an experiment
    python lab.py results [ID]                          all results, or one with its log
    python lab.py study [ID...]                         where networks are wrong, and why
    python lab.py wait ID...                            until they are decided
    python lab.py adopt ID                              make a winner the recipe in use
    python lab.py replace TITLE                         use recipe.py from now on, untested
    python lab.py recipe                                restore recipe.py to the recipe in use
    python lab.py rebench                               freeze newer data for experiments
"""

import argparse
import base64
import io
import json
import os
import subprocess
import sys
import tarfile
import tempfile
import time
from pathlib import Path

import health
import stats
from hub import open_hub
from planner import DEFAULTS, HANDCRAFTED, State, constant, new_experiment, to_json
from planner import adopt as adopt_recipe

LAB = Path(__file__).resolve().parent
ROOT = LAB.parent
SETTINGS = LAB / ".lab.json"
# The lab has its own Hugging Face login, apart from the one other programs use:
#     HF_HOME=~/.config/shashki-lab/huggingface hf auth login
os.environ["HF_HOME"] = str(Path.home() / ".config" / "shashki-lab" / "huggingface")


def bundle():
    """The sources a session needs, as a .tar.gz."""
    buffer = io.BytesIO()
    parts = ["shashki/Cargo.toml", "shashki/Cargo.lock", "shashki/src"]
    parts += ["lab/selfplay/Cargo.toml", "lab/selfplay/Cargo.lock", "lab/selfplay/src"]
    parts += [f"lab/{p.name}" for p in LAB.glob("*.py")]
    with tarfile.open(fileobj=buffer, mode="w:gz") as tar:
        for part in sorted(parts):
            tar.add(ROOT / part, arcname=part)
    return buffer.getvalue()


def connect():
    if not SETTINGS.is_file():
        sys.exit("no hub yet: python lab.py init USER/REPOSITORY")
    return open_hub(json.loads(SETTINGS.read_text())["hub"], Path.home() / ".cache" / "shashki-lab")


def init(a):
    if not a.hub.startswith("dir:"):
        from huggingface_hub import HfApi

        HfApi().create_repo(a.hub, repo_type="dataset", private=True, exist_ok=True)
    hub = open_hub(a.hub, Path.home() / ".cache" / "shashki-lab")
    if "champions/0000.json" in hub.files():
        print("the hub exists already; connecting to it")
    else:
        hub.put(
            {
                "config.json": to_json(DEFAULTS),
                "champions/0000.json": to_json({"net": HANDCRAFTED}),
                "recipes/0001.py": (LAB / "recipe.py").read_bytes(),
                "recipes/0001.json": to_json({"title": "initial recipe"}),
                "code/bundle.tar.gz": bundle(),
            },
            "new lab",
        )
    SETTINGS.write_text(json.dumps({"hub": a.hub}))
    print(f"hub: {a.hub}")


def push(a):
    content = bundle()
    connect().put({"code/bundle.tar.gz": content}, "new sources")
    print(f"uploaded {len(content) / 1e3:.0f} kB; sessions use it from their next start")


def status(a):
    state = State(connect())
    print("\n".join(health.report(state)))
    total = 0.0
    print("\nchampion  network            Elo over the one before   positions")
    for n in state.numbers("champions"):
        doc = state.hub.fixed_json(f"champions/{n:04}.json")
        gain = ""
        if n:
            elo, margin = stats.elo(doc["pairs"])
            total += elo
            gain = f"{elo:+7.1f} ± {margin:.1f}"
        print(f"{n:8}  {doc['net']:<18} {gain:<24} {state.positions(n):>11,}")
    if state.champion:
        print(f"sum {total:+.0f} Elo, optimistic because winners were selected; independent re-matches:")
    for key in sorted(k for k in state.results if k.startswith("progress/")):
        elo, margin = stats.elo(state.pairs(key))
        new, old = key.split("/")[1].split("--")
        print(f"  champion {int(new)} against {int(old)}: {elo:+.1f} ± {margin:.1f}")
    need = (state.attempts_due() + 1) * state.attempt_size()
    print(f"\nnext training at {need:,} positions of champion {state.champion}; it has {state.positions(state.champion):,}")
    print(f"{state.visited_positions():,} positions are in files with positions from searches")
    if state.bench_is_outdated():
        print(f"the benchmark has none of them: research waits until there are {state.config['bench_positions'] // 2:,} for a new one")
    for number in state.numbers("tunes"):
        games = 2 * sum(sum(pairs) for _, pairs in state.tune_batches(number))
        centre = state.tune_centre(number)
        moved = [f"{p} {start} -> {now:.0f}" for (p, start, *_), now in zip(state.tune_doc(number)["parameters"], centre)]
        print(f"tune {number}: {games:,} games, {state.tune_verdict(number)}: {', '.join(moved) or 'no parameters'}")
    if state.bench():
        print(f"screens of recipe {state.recipe()}: {len(state.screens())}, "
              f"{len(state.screens()) - len(state.played())} wait for games, {state.screens_since()} played since the last experiment")
    for task in state.training_tasks() + state.experiment_tasks():
        claim = state.in_work(task.claims()[0])
        what = f"in work until {time.strftime('%H:%M', time.localtime(claim['until']))}" if claim else "waiting for a GPU"
        print(f"{what}: {task.kind} {task.name} {task.detail}")
    for name in state.candidates():
        key = state.gate_key(name)
        elo, margin = stats.elo(state.pairs(key))
        print(f"candidate {name}: {sum(state.pairs(key))} pairs, {elo:+.1f} ± {margin:.1f}, {state.verdict(key, 'gate') or 'undecided'}")
    size = sum(state.files.values())
    print(f"\n{len(state.files)} files, {size / 1e9:.1f} GB, {state.total_positions():,} positions")


def tune(a):
    state = State(connect())
    number = max(state.numbers("tunes"), default=0) + 1
    state.hub.put({f"tunes/{number:04}.request": to_json({"names": a.names})}, f"request tune {number}")
    print(f"CPU sessions will play {state.config['tune_pairs']:,} pairs of games for tune {number}, then a match")


def pull(a):
    state = State(connect())
    name = state.champion_net(state.champion)
    if name == HANDCRAFTED:
        sys.exit("no network has beaten the hand-written evaluation yet")
    target = Path(a.file or ROOT / "shashki" / "nets" / "champion.bin")
    target.parent.mkdir(parents=True, exist_ok=True)
    target.write_bytes(Path(state.hub.fetch(f"nets/{name}.bin")).read_bytes())
    print(f"champion {state.champion} ({name}) -> {target}\nuse it with: setoption name EvalFile value {target}")


def config(a):
    hub = connect()
    current = {**DEFAULTS, **(hub.json("config.json") or {})}
    if a.key is None:
        print(json.dumps(current, indent=1))
        return
    if a.key not in DEFAULTS or a.value is None:
        sys.exit(f"usage: config KEY VALUE, with a KEY of {', '.join(DEFAULTS)}")
    value = json.loads(a.value)
    if not isinstance(value, type(DEFAULTS[a.key])) and not (
        isinstance(value, (int, float)) and isinstance(DEFAULTS[a.key], (int, float))
    ):
        sys.exit(f"{a.key} looks like {json.dumps(DEFAULTS[a.key])}")
    current[a.key] = value
    hub.put({"config.json": to_json(current)}, f"config {a.key} = {a.value}")


def kaggle(*arguments, check=True):
    """Runs the Kaggle tool next to this Python, else the one on the PATH."""
    beside = Path(sys.executable).parent / "kaggle"
    command = [str(beside) if beside.is_file() else "kaggle", *map(str, arguments)]
    done = subprocess.run(command, capture_output=True, text=True)
    if check and done.returncode:
        sys.exit(f"kaggle {arguments[0]} failed: {(done.stdout + done.stderr).strip()[-600:]}")
    return done.stdout + done.stderr


def notebook(hub, smoke):
    """The Kaggle notebook with its settings filled in. The smoke test carries
    the sources itself, so it needs neither the hub nor a secret."""
    book = json.loads((LAB / "notebooks" / "kaggle.ipynb").read_text())
    text = json.dumps(book).replace("USER/REPOSITORY", hub)
    if smoke:
        text = text.replace("SMOKE = False", "SMOKE = True", 1)
        text = text.replace('BUNDLE = \\"\\"', f'BUNDLE = \\"{base64.b64encode(bundle()).decode()}\\"', 1)
    return text


def push_notebook(user, slug, gpu, smoke):
    hub = json.loads(SETTINGS.read_text())["hub"]
    with tempfile.TemporaryDirectory() as folder:
        Path(folder, "kaggle.ipynb").write_text(notebook(hub, smoke))
        meta = {
            "id": f"{user}/{slug}",
            "title": slug,
            "code_file": "kaggle.ipynb",
            "language": "python",
            "kernel_type": "notebook",
            "is_private": True,
            "enable_internet": True,
            "enable_gpu": gpu,
            **({"machine_shape": "NvidiaTeslaT4"} if gpu else {}),
        }
        Path(folder, "kernel-metadata.json").write_text(json.dumps(meta))
        print(kaggle("kernels", "push", "-p", folder, *([] if smoke else ["--no-run"])).strip())


def launch(a):
    """Runs the smoke test, or creates the notebook without running it.

    A run started through Kaggle's API does not get the notebook's secrets, so
    real sessions must be started on the website. Its scheduler passes secrets
    on, but gives no GPU.
    """
    if a.user is None:
        if not SETTINGS.exists():
            sys.exit("say --user NAME, or run `python lab.py init USER/REPOSITORY` first")
        a.user = json.loads(SETTINGS.read_text())["hub"].split("/")[0]
    connect()
    slug = f"shashki-lab-{'smoke-' if a.smoke else ''}{a.kind}"
    push_notebook(a.user, slug, a.kind == "gpu", a.smoke)
    if not a.smoke:
        page = f"https://www.kaggle.com/code/{a.user}/{slug}"
        print(f"not started. Attach the secret HF_TOKEN once: {page}/edit, Add-ons, Secrets")
        print("then start it there: Save Version, Save & Run All")
        if a.kind == "cpu":
            print(f"or let Kaggle start it every day: {page}/settings")


# Research.


def parse_settings(items):
    return {k: json.loads(v) for k, v in (i.split("=", 1) for i in items)}


def propose(a):
    hub = connect()
    state = State(hub)
    if not state.bench():
        sys.exit(f"no benchmark yet: it is made at {state.config['bench_positions']:,} positions")
    source = (LAB / "recipe.py").read_bytes()
    compile(source, "recipe.py", "exec")
    settings = {**state.meta(state.baseline())["set"], **parse_settings(a.set)}
    if source == hub.read(f"recipes/{state.recipe():04}.py") and not a.set:
        sys.exit("recipe.py equals the recipe in use and nothing is --set")
    if set(constant(source, "TUNE")) - set(constant(source, "SETTINGS")):
        sys.exit("TUNE names something that SETTINGS does not have, or SETTINGS is not written out")
    about = {"play": a.play}
    if a.next_bench:
        number = state.bench() + 1
        about |= {"bench": number, "baseline": f"r{state.recipe():04}-b{number:04}"}
    print(new_experiment(hub, state, source, a.title, settings, **about))


def describe(state, name):
    judgement = state.judge(name)
    losses = [x for x in state.losses(name).values() if x is not None]
    loss = f"{1e6 * sum(losses) / len(losses):9.1f}" if losses else " " * 9
    key = f"experiment/{name}--{state.meta(name)['baseline']}"
    elo, margin = stats.elo(state.pairs(key))
    match = f"{elo:+6.1f} ± {margin:4.1f}" if sum(state.pairs(key)) else ""
    twins = state.twins(name)
    gain = "{:+7.1f} ± {:4.1f}".format(*(1e6 * x for x in stats.twins_gain(twins))) if len(twins) > 1 else ""
    return judgement, f"{name:<12} {loss}  {gain:<15} {match:<14} {judgement:<11} {state.meta(name)['title']}"


def results(a):
    state = State(connect())
    if a.id:
        print(json.dumps(state.meta(a.id), indent=1))
        for seed in range(state.seeds(a.id)):
            for kind in ("json", "log"):
                if content := state.hub.read(f"experiments/{a.id}/s{seed}.{kind}"):
                    print(f"--- seed {seed} {kind}\n{content.decode()[-3000:]}")
        return
    if not state.bench():
        sys.exit("no benchmark yet")
    base = state.baseline()
    losses = [1e6 * x for x in state.losses(base).values() if x is not None]
    print("id            loss e-6  better by       Elo            verdict     title")
    if losses:
        print(f"{base:<12} {sum(losses) / len(losses):9.1f}  seeds {min(losses):.1f} to {max(losses):.1f}   recipe in use")
    for name in state.experiments():
        print(describe(state, name)[1])


def study(a):
    """Averages over the seeds of the numbers `harness.study` took, one column per recipe."""
    state = State(connect())
    if not state.bench():
        sys.exit("no benchmark yet")
    names = [state.baseline(), *(a.id or [])]
    columns = {}
    for name in names:
        runs = [state.hub.fixed_json(f"experiments/{name}/s{s}.json").get("study") for s in state.good_losses(name)]
        runs = [flatten(r) for r in runs if r]
        columns[name] = {k: sum(r[k] for r in runs) / len(runs) for k in (runs[0] if runs else {}) if all(k in r for r in runs)}
    print(" " * 34 + "".join(f"{n:>14}" for n in names))
    for key in dict.fromkeys(k for c in columns.values() for k in c):
        print(f"{key:<34}" + "".join(f"{c[key]:14.5g}" if key in c else " " * 14 for c in columns.values()))
    # Does a lower loss mean more Elo? Only matches can tell.
    points = []
    for name in state.experiments():
        base, losses = state.good_losses(state.meta(name)["baseline"]), state.good_losses(name)
        pairs = state.pairs(state.experiment_key(name))
        if base and losses and sum(pairs):
            gain = 1e6 * (sum(base.values()) / len(base) - sum(losses.values()) / len(losses))
            points.append((gain, stats.elo(pairs)[0], name))
    if points:
        print("\nloss gained e-6      Elo   experiment")
        for gain, elo, name in sorted(points):
            print(f"{gain:14.1f} {elo:+8.1f}   {name} {state.meta(name)['title']}")
    if len(points) >= 5:
        print(f"correlation {stats.correlation([p[:2] for p in points]):+.2f}")


def flatten(tree, prefix=""):
    flat = {}
    for key, value in tree.items():
        flat |= flatten(value, f"{prefix}{key} ") if isinstance(value, dict) else {f"{prefix}{key}": value}
    return flat


def wait(a):
    hub = connect()
    while True:
        state = State(hub)
        lines = [describe(state, name) for name in a.id]
        if all(judgement not in ("running", "playing") for judgement, _ in lines):
            print("\n".join(line for _, line in lines))
            return
        time.sleep(120)


def adopt(a):
    hub = connect()
    state = State(hub)
    meta, judgement = state.meta(a.id), state.judge(a.id)
    if judgement != "better":
        sys.exit(f"{a.id} is '{judgement}': only a recipe that won its match is adopted")
    if meta["baseline"][:5] != f"r{state.recipe():04}":
        sys.exit(f"{a.id} was compared with an older recipe; propose it again on top of the current one")
    number = adopt_recipe(hub, state, a.id)
    if number is None:
        sys.exit("somebody else adopted a recipe just now")
    (LAB / "recipe.py").write_bytes(state.source(a.id))
    print(f"recipe {number} is in use: {meta['title']} {meta['set']}")


def replace(a):
    """For changes that cannot hurt, such as more speed. Everything else has to win: propose, adopt."""
    hub = connect()
    state = State(hub)
    number, source = state.recipe() + 1, (LAB / "recipe.py").read_bytes()
    known = constant(source, "SETTINGS")
    settings = {k: v for k, v in state.meta(state.baseline())["set"].items() if k in known}
    about = to_json({"title": a.title, "set": settings})
    if not hub.create(f"recipes/{number:04}.json", about, f"recipe {number}", {f"recipes/{number:04}.py": source}):
        sys.exit("somebody else adopted a recipe just now")
    print(f"recipe {number} is in use: {a.title} {settings}")


def recipe(a):
    state = State(connect())
    (LAB / "recipe.py").write_bytes(state.hub.read(f"recipes/{state.recipe():04}.py"))
    print(f"recipe.py is recipe {state.recipe()}, settings {state.meta(state.baseline())['set']}")


def rebench(a):
    state = State(connect())
    number = state.bench() + 1
    state.hub.put({f"bench/{number:04}.request": b""}, f"request benchmark {number}")
    print(f"a CPU session will make benchmark {number}; experiments then start from a new baseline")


def main():
    p = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    commands = p.add_subparsers(dest="command", required=True, metavar="COMMAND")

    def command(action, *arguments):
        c = commands.add_parser(action.__name__)
        for names, options in arguments:
            c.add_argument(*names, **options)
        c.set_defaults(action=action)

    command(init, (["hub"], {}))
    command(push)
    command(status)
    command(tune, (["names"], {"nargs": "*"}))
    command(pull, (["file"], {"nargs": "?"}))
    command(config, (["key"], {"nargs": "?"}), (["value"], {"nargs": "?"}))
    user = (["--user"], {"help": "Kaggle user name, by default that of the hub"})
    command(launch, (["kind"], {"choices": ["cpu", "gpu"]}), user, (["--smoke"], {"action": "store_true"}))
    flag = {"action": "store_true"}
    command(propose, (["title"], {}), (["--set"], {"action": "append", "default": []}), (["--play"], flag), (["--next-bench"], flag))
    command(results, (["id"], {"nargs": "?"}))
    command(study, (["id"], {"nargs": "*"}))
    command(wait, (["id"], {"nargs": "+"}))
    command(adopt, (["id"], {}))
    command(replace, (["title"], {}))
    command(recipe)
    command(rebench)
    a = p.parse_args()
    a.action(a)


if __name__ == "__main__":
    main()
