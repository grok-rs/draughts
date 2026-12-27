#!/usr/bin/env python3
"""Is ci.yml complete? Its job `rust` has to know every crate, and its last job has to wait for all others: a job that is
missing there could fail and the check `CI` would be green. And do mise.toml and .envrc.example name its Rust?"""
import re
import subprocess
import sys

CI = ".github/workflows/ci.yml"
text = open(CI, encoding="utf-8").read()
bad = []

lists = re.findall(r"^\s*CRATES: (.+)|for crate in ([^$;]+);", text, re.M)
known = {crate for pair in lists for crate in " ".join(pair).split()}
for file in subprocess.run(["git", "ls-files", "*Cargo.toml"], check=True, capture_output=True, text=True).stdout.split():
    if file.removesuffix("/Cargo.toml") not in known:
        bad.append(f"{file}: ci.yml does not know this crate. Add it to CRATES in the job rust, and its folder to .github/scripts/changes.sh")

jobs = re.split(r"^  (?=[^\s#])", text.split("\njobs:\n")[1], flags=re.M)[1:]
names = {job.split(":")[0]: job for job in jobs}
needs = set(re.search(r"^    needs: \[(.+)\]$", names.pop("ci"), re.M)[1].split(", "))
if needs != set(names):
    bad.append(f"{CI}: the job ci has to need every other job. Not the same: {', '.join(sorted(needs ^ set(names)))}")

rust = re.search(r"^  RUSTUP_TOOLCHAIN: (\S+)", text, re.M)[1]
for file, form in ("mise.toml", r'^rust = "(.+?)"'), (".envrc.example", r"^export RUSTUP_TOOLCHAIN=(\S+)"):
    found = re.search(form, open(file, encoding="utf-8").read(), re.M)
    if not found or found[1] != rust:
        bad.append(f"{file}: Rust has to be {rust}, as in {CI}")

sys.exit("\n".join(bad) or None)
