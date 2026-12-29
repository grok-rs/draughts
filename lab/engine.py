"""Builds the Rust programs on the machine at hand and runs them."""

import os
import re
import subprocess
import urllib.request
from pathlib import Path

LAB = Path(__file__).resolve().parent


def cpus():
    return len(os.sched_getaffinity(0))


def slow_pext():
    """AMD before Zen 3 (family 19h) has a pext instruction too slow to use."""
    text = Path("/proc/cpuinfo").read_text()
    family = re.search(r"cpu family\s*:\s*(\d+)", text)
    return "AuthenticAMD" in text and family is not None and int(family[1]) < 0x19


def describe_cpu():
    model = re.search(r"model name\s*:\s*(.*)", Path("/proc/cpuinfo").read_text())
    return f"{cpus()} x {model[1] if model else 'unknown CPU'}"


class Programs:
    """The engine, and other crates that are built with it."""

    def __init__(self, work, crates=(LAB / "selfplay",)):
        self.work = Path(work)
        self.work.mkdir(parents=True, exist_ok=True)
        self.tables = None
        target = self.work / "target"
        self.shashki = target / "release" / "shashki"
        self.selfplay = target / "release" / "selfplay"
        flags = "-C target-cpu=native" + (" --cfg slow_pext" if slow_pext() else "")
        environment = {**os.environ, "CARGO_TARGET_DIR": str(target), "RUSTFLAGS": flags}
        environment["PATH"] = f"{Path.home()}/.cargo/bin:{environment['PATH']}"
        self._install_rust(environment)
        for crate in (LAB.parent / "shashki", *crates):
            subprocess.run(["cargo", "build", "--release", "--quiet"], cwd=crate, env=environment, check=True)

    def _install_rust(self, environment):
        try:
            subprocess.run(["cargo", "--version"], env=environment, check=True, capture_output=True)
        except (FileNotFoundError, subprocess.CalledProcessError):
            script = self.work / "rustup-init.sh"
            urllib.request.urlretrieve("https://sh.rustup.rs", script)
            subprocess.run(["sh", str(script), "-y", "-q", "--profile", "minimal"], check=True, env=environment)

    def build_tables(self, pieces):
        folder = self.work / "tables"
        command = [self.shashki, "tables", "build", "--pieces", pieces, "--threads", cpus(), "--out", folder]
        self._run(command)
        self.tables = folder

    def generate(self, network, positions, nodes, threads, out, visited=0, visited_nodes=2000):
        """Plays games; returns positions per second, those visited by the searches included."""
        seed = int.from_bytes(os.urandom(8), "little")
        command = [self.selfplay, "generate", "--out", out, "--positions", positions, "--nodes", nodes]
        command += ["--threads", threads, "--seed", seed, "--tables", self.tables]
        command += ["--visited", visited, "--visited-nodes", visited_nodes]
        text = self._run(command + (["--network", network] if network else []))
        return float(re.search(r"([\d.]+)/s\s*$", text)[1])

    def match(self, first, second, pairs, concurrency, config):
        """Plays pairs of games; returns the pair counts, the faults and a report."""
        command = [self.shashki, "arena", "--games", 2 * pairs, "--concurrency", concurrency]
        command += ["--movetime", config["movetime_ms"], "--random-plies", config["opening_plies"]]
        command += ["--opening-bias", config["opening_bias"], "--seed", int.from_bytes(os.urandom(4), "little")]
        for option, network in (("--option1", first), ("--option2", second)):
            command += ["--engine", self.shashki, option, "Hash=16", option, f"Tables={self.tables}"]
            command += [option, f"EvalFile={network}"] if network else []
        text = self._run(command)
        final = text[text.rindex("final:") :]
        counts = [int(x) for x in re.search(r"pairs \[([\d, ]+)\]", final)[1].split(",")]
        faults = re.search(r"FAULTS (\d+)", final)
        return counts, int(faults[1]) if faults else 0, final

    def _run(self, command):
        command = [str(c) for c in command]
        done = subprocess.run(command, stdout=subprocess.PIPE, text=True)
        if done.returncode:
            raise RuntimeError(f"{Path(command[0]).name} {command[1]} failed with status {done.returncode}: {done.stdout[-500:]}")
        return done.stdout
