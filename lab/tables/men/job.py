"""A folder for Kaggle with the building of tables with men only. Sends nothing.

    python job.py 5v5 6v4 --name shashki-men-10 --out FOLDER
    python job.py 6v5 --name shashki-men-11 --after shashki-men-10 --plies 3 2 --out FOLDER
    python job.py 6v5 --name shashki-men-11b --after shashki-men-10 shashki-men-11 --out FOLDER      goes on where 11 was cut off
    python job.py 7v6 --parts 0-24 --name shashki-men-13-1 --after shashki-men-10 ... --out FOLDER      one class in parts, see README.md

The folder has `run.py` with all sources and `kernel-metadata.json`: private, processors only. To send it: kaggle kernels push -p FOLDER
The output is a folder `men` with *.eq2, for `stream --men` and `men --men`, and `men.json` with what was made. A class that the
session had no time for leaves a *.pass, and a job --after this one goes on with it. With --parts there are files *.eqm, one for each
part and side, and no *.pass: the same job --after this one builds the parts that are missing. If a check fails there is a file FAILED.txt.
A job takes only files that the job before has checked: those in its men.json, with the same sha256.
"""

import argparse
import base64
import io
import json
import tarfile
from pathlib import Path

HERE = Path(__file__).resolve().parent
OWNER = "dromix"
TABLES = f"{OWNER}/shashki-solved-tables"  # its output: tables-2-7.tar, tables-8.tar, tables-9.tar

SCRIPT = '''
"""Tables with men only, built on the endgame tables of V. Naumik and V. Naumik, arXiv 2612.47009, doi 10.5281/zenodo.25689544, CC BY 4.0."""
import base64, hashlib, io, json, os, re, shutil, struct, subprocess, tarfile, time
from pathlib import Path

E = os.environ.get
INPUT, OUT, WORK = Path(E("MEN_INPUT", "/kaggle/input")), Path(E("MEN_OUT", "/kaggle/working")), Path(E("MEN_WORK", "/tmp/men"))
BORDER, HOURS, TOOLCHAIN = int(E("MEN_BORDER", "9")), float(E("MEN_HOURS", "11.5")), E("MEN_TOOLCHAIN", "1.100.1")
began = time.time()
men = OUT / "men"
facts = {"classes": CLASSES, "parts": PARTS, "border": BORDER, "log": []}


def say(*x):
    line = f"{(time.time() - began) / 60:7.1f} min  " + " ".join(map(str, x))
    print(line, flush=True)
    facts["log"].append(line)


def run(*command, good=(0,)):
    """Runs the program, shows every line at once, and returns its exit status and text."""
    lines = []
    with subprocess.Popen([str(x) for x in command], stdout=subprocess.PIPE, stderr=subprocess.STDOUT, text=True) as p:
        for line in p.stdout:
            say(line.rstrip())
            lines.append(line)
    if p.returncode not in good:
        raise SystemExit(f"{command[:3]} ended with {p.returncode}")
    return p.returncode, "".join(lines)


def sha(path):
    with path.open("rb") as file:
        return hashlib.file_digest(file, "sha256").hexdigest()


def checked(path):
    """Whether the job that made a file has checked it and written it down in its men.json. Stops if the file is another one now."""
    about = path.parent.parent / "men.json"
    files = json.loads(about.read_text()).get("files", {}) if about.exists() else {}
    if path.name not in files:
        say(path, "passed over: its job did not check it")
        return False
    if sha(path) != files[path.name]["sha256"]:
        raise SystemExit(f"{path} is damaged: not the file that its job has made")
    return True


def stamps(pattern):
    return {p: p.lstat().st_mtime_ns for p in men.glob(pattern) if not p.is_symlink()}


def memory():
    return int(re.search(r"MemAvailable: *(\\\\d+)", Path("/proc/meminfo").read_text())[1]) / 1e6


def main():
    for folder in (men, WORK / "tables"):
        folder.mkdir(parents=True, exist_ok=True)
    # Anything that earlier jobs made is used from where it is.
    # Of two passes of a class the one that has come further: the fifth number in the file says how many levels are done.
    found = sorted(INPUT.rglob("*.pass"), key=lambda p: -struct.unpack("<5Q", p.open("rb").read(40))[4])
    # Parts have no use for a pass, which can be 14 GB.
    ours = [*INPUT.rglob("*m0k.*m0k.eq2"), *INPUT.rglob("*m0k.*m0k.*.eqm"), *([] if PARTS else found)]
    for path in [p for p in ours if "men" in p.parts]:
        if (men / path.name).exists() or path.suffix != ".pass" and not checked(path):
            continue
        if PARTS:
            # Captures read all over these files, and the input may be a disk far away.
            (WORK / "ours").mkdir(exist_ok=True)
            path = Path(shutil.copyfile(path, WORK / "ours" / path.name))
        (men / path.name).symlink_to(path)
    if PARTS:
        say("copied", len(list(men.iterdir())), "files of ours")
    tars = {p.name: p for p in INPUT.rglob("tables-*.tar")}
    say("tables", sorted(tars), "memory", round(memory(), 1), "GB, processors", os.cpu_count(), "room", shutil.disk_usage(WORK).free // 10**9, "GB")
    if not tars:
        raise SystemExit("no tables-*.tar in the input")
    for path in tars.values():
        with tarfile.open(path) as t:
            t.extractall(WORK / "tables", filter="data")
    say("unpacked", len(list((WORK / "tables").rglob("*.eq2"))), "files")

    with tarfile.open(fileobj=io.BytesIO(base64.b64decode(SOURCES))) as t:
        t.extractall(WORK / "source", filter="data")
    env = {**os.environ, "PATH": os.path.expanduser("~/.cargo/bin") + ":" + os.environ["PATH"], "RUSTFLAGS": "-C target-cpu=native"}
    version = subprocess.run("cargo --version", shell=True, env=env, capture_output=True, text=True).stdout
    if [int(n) for n in re.findall(r"\\d+", version)[:2]] < [1, 100]:
        # Elsewhere the installer would change the toolchain that everything else on the computer is built with.
        if not Path("/kaggle/working").exists():
            raise SystemExit("needs Rust 1.100: set RUSTUP_TOOLCHAIN to one that is installed")
        installer = f"curl -sSf --retry 5 https://sh.rustup.rs | sh -s -- -y --profile minimal --default-toolchain {TOOLCHAIN}"
        subprocess.run(installer, shell=True, check=True, stdout=subprocess.DEVNULL)
    subprocess.run(["cargo", "build", "--release", "--locked", "--target-dir", str(WORK / "target")], cwd=WORK / "source/men", env=env, check=True)
    say("built")

    program = WORK / "target/release/men"
    common = ["--tables", WORK / "tables", "--men", men, "--border", BORDER, "--threads", os.cpu_count()]
    if PARTS:
        return parts(program, common)
    there = {p.name for p in men.glob("*.eq2")}
    passes = {p.stem: struct.unpack("<5Q", p.open("rb").read(40)) for p in men.glob("*.pass")}
    started = [passes[c][0] for c in CLASSES if c in passes]
    # As deep as the time allows; but a pass goes on as it began.
    plies = started[0] if started else None
    for deep in [] if started else PLIES:
        _, text = run(program, "time", *CLASSES, *common, "--plies", deep, "--every", EVERY)
        hours = sum(float(h) for h in re.findall(r"about ([0-9.]+) hours", text))
        say(f"{deep} plies after a promotion: about {hours:.2f} hours")
        plies = deep
        if hours < WITHIN:
            break
    facts["plies"] = plies
    common += ["--plies", plies]
    # Three bits a position, and the published tables once more in huge pages if that fits.
    most = max(int(n) for n in re.findall(r"(\\\\d+) positions", run(program, "size", *CLASSES, *common)[1]))
    room = most * 8 / 21 / 1e9
    size = sum(p.stat().st_size for p in (WORK / "tables").rglob("*.eq2")) / 1e9
    ours = sum(p.stat().st_size for p in men.glob("*.eq[2m]")) / 1e9
    huge = ["--huge"] if memory() > room + size + ours + 3 else []
    say(f"{room:.1f} GB for the pass, {size:.1f} and {ours:.1f} GB of tables, {memory():.1f} GB free", *huge)
    # The files of a class are written after its pass: 100 (6v6) to 170 ns (5v5) of a laptop's thread for a position. A session that
    # Kaggle ends after 12 hours leaves nothing at all.
    left = HOURS - (time.time() - began) / 3600 - 0.1 - most * 250e-9 / os.cpu_count() / 3600
    status, _ = run(program, "build", *CLASSES, *common, *huge, "--hours", round(max(left, 0), 3), good=(0, 3))
    facts["whole"] = status == 0
    made = sorted(p for p in men.glob("*.eq2") if p.name not in there)
    names = {c: [f"{a}m0k.{b}m0k.eq2" for a, b in (c.split("v"), c.split("v")[::-1])] for c in CLASSES}
    done = [c for c in CLASSES if {men / n for n in names[c]} & set(made)]
    if done:
        run(program, "check", *done, *common, "--count", COUNT)
        facts["checked"] = done
    facts["files"] = {p.name: {"bytes": p.stat().st_size, "sha256": sha(p)} for p in made}
    say("whole" if status == 0 else "cut off, go on with another job --after this one", *facts["files"])


def parts(program, common):
    """Builds the parts that are not there yet. Each is written when it is done, so nothing but the last one is lost at the end."""
    there = stamps("*.eqm")
    facts["plies"] = PLIES[0]
    common += ["--plies", PLIES[0], "--largest", LARGEST]
    size = sum(p.stat().st_size for p in [*(WORK / "tables").rglob("*.eq2"), *men.glob("*.eq*")]) / 1e9
    # A part of 3.4 billion positions, the largest cell there is, takes 1.3 GB and its file as much again while it is written.
    huge = ["--huge"] if memory() > size + 6 else []
    say(f"{size:.1f} GB of tables, {memory():.1f} GB free", *huge)
    left = HOURS - (time.time() - began) / 3600 - 0.3
    try:
        status, _ = run(program, "build", *CLASSES, "--parts", PARTS, *common, *huge, "--hours", round(max(left, 0), 3), good=(0, 3))
        facts["whole"] = status == 0
    finally:
        # Also after a failure: the parts that were done before it are good if the check says so, and only then another job takes them.
        made = [p for p, stamp in stamps("*.eqm").items() if there.get(p) != stamp]
        numbers = [int(p.name.split(".")[2]) for p in made]
        whole = sorted(n for n in set(numbers) if numbers.count(n) == len(set(CLASSES[0].split("v"))))
        if whole:
            run(program, "check", *CLASSES, "--parts", ",".join(map(str, whole)), *common, "--count", COUNT)
            facts["checked"] = whole
            made = sorted(p for p, n in zip(made, numbers) if n in whole)
            facts["files"] = {p.name: {"bytes": p.stat().st_size, "sha256": sha(p)} for p in made}
    say("all parts are there" if status == 0 else "cut off, go on with the same job --after this one", len(facts.get("files", {})), "new files")


try:
    main()
except BaseException as e:
    (OUT / "FAILED.txt").write_text(repr(e) + "\\\\n")
    say("FAILED", repr(e))
    raise
finally:
    for path in men.iterdir() if men.exists() else []:
        if path.is_symlink() or path.suffix == ".part":
            path.unlink()
    (OUT / "men.json").write_text(json.dumps(facts, indent=1))
'''.replace("\\\\", "\\")


def sources():
    """Both crates, without what a build leaves there."""
    buffer = io.BytesIO()
    with tarfile.open(fileobj=buffer, mode="w:gz") as t:
        for crate in (HERE, HERE.parent / "stream"):
            files = [crate / "Cargo.toml", crate / "Cargo.lock", *sorted((crate / "src").rglob("*.rs"))]
            for path in files:
                t.add(path, f"{crate.name}/{path.relative_to(crate)}", filter=lambda i: i.replace(uid=0, gid=0, uname="", gname="", deep=False))
    return base64.b64encode(buffer.getvalue()).decode()


def main():
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    parser.add_argument("classes", nargs="+", metavar="CLASS")
    parser.add_argument("--name", required=True, help="the name of the job on Kaggle")
    parser.add_argument("--after", nargs="*", default=[], help="jobs whose files are needed")
    parser.add_argument("--out", type=Path, required=True)
    parser.add_argument("--parts", help="of one class: all, or numbers as 0-12,15, see `men parts` and `men plan`")
    parser.add_argument("--largest", type=float, default=2000, help="million positions in a part, the same in all jobs of a class")
    parser.add_argument(
        "--plies", type=int, nargs="+", help="4 3 2: the first that is done --within hours is taken, or the last. With --parts only one: 2"
    )
    parser.add_argument("--within", type=float, default=6, help="hours")
    parser.add_argument("--every", type=int, default=400, help="the measurement of the time takes one set of men in so many")
    parser.add_argument("--count", type=int, default=20_000_000, help="random positions in the check of a class")
    a = parser.parse_args()
    a.plies = a.plies or ([2] if a.parts else [4, 3, 2])
    if a.parts and (len(a.classes) != 1 or len(a.plies) != 1):
        parser.error("--parts are those of one class, and all are built with the same --plies")
    a.out.mkdir(parents=True, exist_ok=True)
    values = {"CLASSES": a.classes, "PLIES": a.plies, "WITHIN": a.within, "EVERY": a.every, "COUNT": a.count, "PARTS": a.parts, "LARGEST": a.largest, "SOURCES": sources()}
    (a.out / "run.py").write_text("".join(f"{k} = {v!r}\n" for k, v in values.items()) + SCRIPT)
    meta = {"id": f"{OWNER}/{a.name}", "title": a.name, "code_file": "run.py", "language": "python", "kernel_type": "script", "is_private": True}
    meta |= {"enable_gpu": False, "enable_tpu": False, "enable_internet": True, "dataset_sources": [], "competition_sources": [], "model_sources": []}
    meta["kernel_sources"] = [TABLES, *(f"{OWNER}/{name}" for name in a.after)]
    (a.out / "kernel-metadata.json").write_text(json.dumps(meta, indent=1) + "\n")
    print(f"{a.out}: {' '.join(a.classes)}{f' parts {a.parts}' if a.parts else ''}, {(a.out / 'run.py').stat().st_size // 1000} kB")


if __name__ == "__main__":
    main()
