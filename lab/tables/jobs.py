"""Folders for Kaggle with the trainings on solved tables. Sends nothing.

    python tables/jobs.py smoke --out FOLDER          ten minutes of training: speed, memory, reuse, a file that the engine loads
    python tables/jobs.py first --out FOLDER          the arms `only` and `mix`
    python tables/jobs.py long --out FOLDER           the arms `mix` and `today`, all night
    python tables/jobs.py marks --out FOLDER          the arms `marks`, exact values for our own rows, and `today`
    python tables/jobs.py long --out FOLDER --after SLUG        goes on with the states that the job SLUG left
    python tables/jobs.py first --out FOLDER -- --steps 200000 --how "uniform --pieces 7-9"      with other arguments for train.py
    python tables/jobs.py session ...                 what the packed file does on Kaggle

A folder has `run.py`, one file with all sources, and `kernel-metadata.json`, private, with two T4. To send it:
kaggle kernels push -p FOLDER --accelerator NvidiaTeslaT4

The boards of the truth set stay out of every training. They depend on the held jobs alone, so a session draws them itself, as the job of
judge.py does, which needs hours only for the truth about them, and leaves them in never.rec. `--truth SLUG` takes them from truth.npz of a
job instead, and `--truth none` does without. A session ends at once if one of its inputs is not there.

`--men SLUG` adds the tables with men only that a job of men/ made.

A session builds the crate stream/ and the engine, unpacks the tables of the job that fetched them to /tmp, lets some of their
values follow from others, trains, and asks the engine for a move with every network. An arm that fails does not take what the
others made with it: the session only ends as failed if there is nothing to keep. So look for the word FAILED in the log and for
the file FAILED.txt.
"""

import argparse
import base64
import hashlib
import io
import json
import os
import shlex
import subprocess
import sys
import tarfile
import time
import urllib.request
from concurrent.futures import ThreadPoolExecutor
from pathlib import Path

HERE = Path(__file__).resolve().parent
ROOT = HERE.parents[1]
sys.path[:0] = [str(HERE), str(HERE.parent)]

OWNER = "dromix"
TABLES = f"{OWNER}/shashki-solved-tables"  # its output: tables-2-7.tar, tables-8.tar, tables-9.tar
DATA = [f"{OWNER}/russian-draughts-self-play-positions-{x}-{i:03}" for x in ("part", "colab") for i in (1, 2, 3, 4)]  # recipe 1
RECENT = [f"{OWNER}/shashki-big-{i:05}" for i in range(34, 73) if i != 45]  # recipes 2 and 3, each job with an output of its own
HELD = "50111,50112,34,63"  # the first two are in DATA; the truth set is made of all four
ROWS = {"public": [x for x in RECENT if x.endswith(("-00034", "-00063"))], "all": RECENT}
# Champion 6.1, which the website plays, in the revision of play/wasm/release.json.
TEACHER = "champion6.1.bin"
TEACHER_URL = f"https://huggingface.co/dromix/shashki/resolve/af152e9d9e4f5f8ac741fe999943eebecc7cc1cc/{TEACHER}"
TEACHER_HASH = "45bd7d159d8f98d509b453211dfa9d72a5db6cb7c113318623a644e3f44b3a6d"

ONLY = "only: --only-tables"
MIX = "mix: --share-tables 0.5 --min-pieces 10"
TODAY = "today:"
# {work} is the folder of the session and {input} that of the attached files. Walks from our own games have their pieces and kings.
COMMON = ["--seeds", "0", "--reuse", "6", "--teacher", f"{{work}}/{TEACHER}", "--how", "walk:{input} --pieces 7-9"]
PLANS = {  # hours of the whole session, arms, and what all of them get
    # With a full window, so that the card holds what it holds in a long run.
    "smoke": (0.8, [ONLY, MIX], "--steps 8000 --passes 1 --pieces 136"),
    "first": (3.5, [ONLY, MIX], "--steps 300000 --passes 1"),
    "long": (11.3, [MIX, TODAY], "--steps 1800000 --passes 5"),
    "marks": (3.5, ["marks: --marks", TODAY], "--steps 300000 --passes 1"),
}
RESERVE = 0.15  # hours after the training, for the engine and for Kaggle to store the files
SESSION = "/tmp/solved"


# On this computer.


def sources():
    """What a session needs of the repository, as {name: path}."""
    listed = subprocess.run(["git", "ls-files", "shashki"], cwd=ROOT, check=True, capture_output=True, text=True).stdout.split()
    lab = [f"lab/{n}.py" for n in ("bigtrain", "designs", "engine", "harness", "netmatch", "recipe", "stats", "tables/jobs", "tables/judge", "tables/train")]
    crate = [str(p.relative_to(ROOT)) for p in sorted((HERE / "stream").rglob("*")) if p.is_file() and "target" not in p.relative_to(HERE).parts]
    return {name: ROOT / name for name in [*listed, *lab, *crate] if Path(name).suffix not in (".bin", ".tbl")}


SCRIPT = '''
import base64, io, subprocess, sys, tarfile
tarfile.open(fileobj=io.BytesIO(base64.b64decode(SOURCES))).extractall(FOLDER + "/repo", filter="data")
subprocess.run([sys.executable, "-u", FOLDER + "/repo/lab/tables/jobs.py", "session", "--work", FOLDER, *ARGUMENTS], check=True)
'''


def pack(out, given, hours=11.3, work=SESSION, more=()):
    """A session in one file. `given`: arguments of train.py. `more`: those of the session itself."""
    import train

    # Says at once what is wrong with them. The program and the tables are only there on Kaggle.
    there = ["--stream", "x", "--tables", "x"]
    arms = train.arms_of(train.arguments(["run", *given, *there]).arms)
    for own in [["--arms", "", "--arm", name, *rest] for name, rest in arms] or [[]]:
        train.share_of(train.arguments(["run", *given, *there, *own]))
    packed = io.BytesIO()
    with tarfile.open(fileobj=packed, mode="w:gz") as tar:
        for name, path in sources().items():
            tar.add(path, name, filter=lambda t: t.replace(uid=0, gid=0, uname="", gname="", deep=False))
    arguments = ["--hours", str(hours), *more, "--", *given]
    about = f'"""A training on solved tables, by lab/tables/train.py. Arguments: {shlex.join(given)}"""\n'
    text = about + f"SOURCES = {base64.b64encode(packed.getvalue()).decode()!r}\nFOLDER = {str(work)!r}\nARGUMENTS = {arguments!r}" + SCRIPT
    Path(out).write_text(text)
    return text


def folder(a):
    """The folder of one job."""
    hours, arms, given = PLANS[a.command]
    hours = a.hours or hours
    job = a.truth if a.truth not in ("draw", "none") else None
    more = [*(["--never", "truth.npz"] if job else []), *(["--men", "{input}"] if a.men else [])]
    given = [*COMMON, *given.split(), "--held", HELD, *more, "--arms", "; ".join(arms), *(["--resume"] if a.after else []), *a.given]
    slug = a.slug or f"shashki-tables-{a.command}"
    if a.after == slug:
        raise SystemExit("a job cannot go on with itself: give it a --slug of its own")
    out = Path(a.out)
    out.mkdir(parents=True, exist_ok=True)
    kernels = [TABLES, *ROWS[a.rows], *(f"{OWNER}/{x}" for x in (job, a.men, a.after) if x)]
    own = ["--need", ",".join(x.partition("/")[2] for x in [*DATA, *kernels]), *(["--draw", HELD] if a.truth == "draw" else [])]
    text = pack(out / "run.py", given, hours, more=own)
    about = {"id": f"{OWNER}/{slug}", "title": slug, "code_file": "run.py", "language": "python", "kernel_type": "script", "is_private": True,
             "enable_gpu": True, "enable_tpu": False, "enable_internet": True, "machine_shape": "NvidiaTeslaT4", "dataset_sources": DATA,
             "competition_sources": [], "model_sources": [], "kernel_sources": kernels}
    (out / "kernel-metadata.json").write_text(json.dumps(about, indent=1) + "\n")
    print(f"{out}: {slug}, {len(text) / 1e6:.2f} MB, {len(about['dataset_sources'] + about['kernel_sources'])} inputs, at most {hours} hours")
    print(shlex.join(given))
    if a.truth == "none":
        print("Nothing keeps the boards of the truth set out of this training: do not judge its networks with judge.py score.")


# On Kaggle.


def rust(work):
    """The environment to build in. Installs Rust if there is none."""
    import engine

    flags = "-C target-cpu=native" + (" --cfg slow_pext" if engine.slow_pext() else "")
    environment = {**os.environ, "CARGO_TARGET_DIR": str(work / "target"), "RUSTFLAGS": flags, "PATH": f"{Path.home()}/.cargo/bin:{os.environ['PATH']}"}
    programs = engine.Programs.__new__(engine.Programs)
    programs.work = work
    programs._install_rust(environment)
    return environment


def unpack(path, to):
    """An archive of the published tables."""
    with tarfile.open(path, copybufsize=1 << 22) as tar:
        tar.extractall(to, filter="data")


def teacher(path):
    for wait in (5, 20, 60, None):
        if path.exists():
            break
        try:
            urllib.request.urlretrieve(TEACHER_URL, path.with_suffix(".part"))
            path.with_suffix(".part").replace(path)
        except OSError as problem:
            if wait is None:
                raise
            print(f"{path.name}: {problem}", flush=True)
            time.sleep(wait)
    if hashlib.sha256(path.read_bytes()).hexdigest() != TEACHER_HASH:
        raise SystemExit(f"{path.name} is not the network that it should be")


def drawn(held, folder, path):
    """The boards of the truth set, from the files of the held jobs."""
    command = [sys.executable, "-u", str(HERE / "judge.py"), "boards", "--jobs", held, "--input", folder, "--out", str(path)]
    done = subprocess.run(command, stdout=subprocess.PIPE, stderr=subprocess.STDOUT, text=True)
    print(done.stdout, end="", flush=True)
    if done.returncode:
        raise SystemExit("the boards of the truth set could not be drawn")


def move_of(program, net, nodes=200_000):
    """The engine's first move with a network. An error if it does not take the file: then it would play without one."""
    with subprocess.Popen([program], stdin=subprocess.PIPE, stdout=subprocess.PIPE, stderr=subprocess.STDOUT, text=True) as job:
        job.stdin.write(f"setoption name EvalFile value {net}\nposition startpos\ngo nodes {nodes}\n")
        job.stdin.flush()
        last = ""
        for line in job.stdout:
            if "error" in line:
                job.kill()
                raise RuntimeError(line.strip())
            if line.startswith("bestmove"):
                job.kill()
                return line.split()[1], last
            last = line.strip()
    raise RuntimeError(f"the engine ended without a move: {last}")


def summary(out):
    """What a job was for, in a few lines: the speeds, and how long other trainings would take."""
    for path in sorted(out.glob("history-*.json")):
        rows = [r for r in json.loads(path.read_text())["history"] if r.get("speed")]
        if not rows:
            continue
        r = rows[-1]
        text = f"{path.stem.removeprefix('history-')}: {r['speed']} steps a second without the reports, {1e6 / r['speed'] / 3600:.2f} hours for a million; {r.get('memory', 0)} GB of the card"
        if "tables" in r:
            t = r["tables"]
            text += f"; each solved row {t['reuse']} times, {t['speed']} million new ones a second, waited {t['waited']} s, teacher {t['teacher']} s a million"
        yield text


def session(a):
    began, work, out = time.monotonic(), Path(a.work).resolve(), Path(a.out)
    say = lambda *words: print(f"{(time.monotonic() - began) / 60:6.1f}", *words, flush=True)
    given = [x.replace("{work}", str(work)).replace("{input}", a.input) for x in a.given]
    for path in (work, out):
        path.mkdir(parents=True, exist_ok=True)
    subprocess.run("nvidia-smi -L; free -g; df -h /tmp; nproc", shell=True)
    try:
        import zstandard  # noqa: F401
    except ImportError:
        subprocess.run([sys.executable, "-m", "pip", "install", "-q", "zstandard"], check=True)
    # Kaggle leaves out what it cannot attach and says so only to who sends the job. Files lie below a folder with the name of their input.
    there = {part for kind in ("big-*.zst", "tables-*.tar", "truth.npz", "state-*.pt", "*m0k.*m0k.eq2") for p in Path(a.input).rglob(kind) for part in p.parts}
    if missing := [name for name in a.need if name not in there]:
        raise SystemExit(f"nothing of use below {a.input} from {', '.join(missing)}: not attached, or not ended yet?")
    tars = [] if a.tables else sorted(Path(a.input).rglob("tables-*.tar"))
    if not a.tables and len(tars) != 3:
        raise SystemExit(f"{len(tars)} archives of tables below {a.input}, not 3: is the job {TABLES} attached, and has it ended?")
    tables, environment = Path(a.tables or work / "tables"), rust(work)
    with ThreadPoolExecutor() as pool:
        tasks = [pool.submit(unpack, path, tables) for path in tars]
        if any(TEACHER in x for x in given):
            tasks.append(pool.submit(teacher, work / TEACHER))
        if a.draw:
            # Kept, so that the truth set can be compared with it: all of its boards have to be in there.
            tasks.append(pool.submit(drawn, a.draw, a.input, out / "never.rec"))
            given = ["--never", str(out / "never.rec"), *given]
        for crate in (HERE / "stream", ROOT / "shashki"):  # one after the other, as they share a folder
            subprocess.run(["cargo", "build", "--release", "--quiet", "--locked"], cwd=crate, env=environment, check=True)
        say("built")
        for task in tasks:
            task.result()
    say("the tables, the teacher and the boards of the truth set are there")
    stream, engine = (str(work / "target" / "release" / name) for name in ("stream", "shashki"))
    for pieces in a.follow:
        subprocess.run([stream, "follow", str(pieces), "2000", "--tables", str(tables)], check=True)
    say("the tables agree with themselves")
    hours = a.hours - (time.monotonic() - began) / 3600 - RESERVE
    command = [sys.executable, "-u", str(HERE / "train.py"), "run", "--input", a.input, "--out", a.out, "--stream", stream, "--tables", str(tables)]
    status = subprocess.run([*command, "--hours", f"{hours:.3f}", *given]).returncode
    faults = [f"the training ended with status {status}, see above"] if status else []
    nets = sorted(out.glob("*.bin"))
    for net in nets:
        try:
            move, last = move_of(engine, net)
            say(f"the engine plays {move} with {net.name}: {last}")
        except (RuntimeError, OSError) as e:
            faults.append(f"{net.name}: {e}")
    for line in summary(out):
        say("SUMMARY", line)
    states = sorted(p.name for p in out.glob("state-*.pt"))
    say("networks:", ", ".join(n.name for n in nets) or "none", "| to go on with:", ", ".join(states) or "nothing")
    for fault in faults:
        say("FAILED:", fault)
    if faults:
        (out / "FAILED.txt").write_text("\n".join(faults) + "\n")
        if not nets and not states:
            raise SystemExit("nothing to keep")


def main():
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    commands = parser.add_subparsers(dest="command", required=True)
    for name in PLANS:
        p = commands.add_parser(name)
        p.add_argument("--out", required=True)
        p.add_argument("--rows", choices=ROWS, default="all", help="of our own: the public datasets, or also the jobs since then")
        p.add_argument("--slug", help="name of the job")
        p.add_argument("--hours", type=float, help="of the session")
        p.add_argument("--after", help="a job whose states this one goes on with")
        p.add_argument("--truth", default="draw", help="boards that nobody may learn from: draw works them out in the session, a job has them in truth.npz; or none")
        p.add_argument("--men", help="a job with tables with men only")
    p = commands.add_parser("session")
    p.add_argument("--work", default=SESSION)
    p.add_argument("--input", default="/kaggle/input")
    p.add_argument("--out", default="/kaggle/working")
    p.add_argument("--tables", help="a folder with the tables, if they are unpacked already")
    p.add_argument("--need", type=lambda text: text.split(","), default=[], help="names of the inputs; without files from each of them the session ends at once")
    p.add_argument("--draw", help="jobs whose boards of the truth set are to be worked out and kept out of the training")
    p.add_argument("--follow", type=lambda text: [int(x) for x in text.split(",")], default=[7, 8, 9], help="numbers of pieces to test the tables with")
    p.add_argument("--hours", type=float, default=11.3)
    for p in commands.choices.values():
        p.add_argument("given", nargs="*", help="after --: arguments for train.py")
    a = parser.parse_args()
    session(a) if a.command == "session" else folder(a)


if __name__ == "__main__":
    main()
