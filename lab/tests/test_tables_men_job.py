"""The program that tables/men/job.py sends to Kaggle: which files of earlier jobs it takes, and what it writes down. Nothing is built."""

import importlib.util
import json
import sys
from pathlib import Path

import pytest

JOB = Path(__file__).resolve().parents[1] / "tables/men/job.py"


@pytest.fixture
def job(tmp_path, monkeypatch):
    """The names of run.py for three parts of 7v6, without its last lines that start it."""
    spec = importlib.util.spec_from_file_location("men_job", JOB)
    module = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(module)
    monkeypatch.setattr(sys, "argv", ["job.py", "7v6", "--parts", "0-2", "--name", "x", "--out", str(tmp_path / "job")])
    module.main()
    for name in ("INPUT", "OUT", "WORK"):
        (tmp_path / name).mkdir()
        monkeypatch.setenv(f"MEN_{name}", str(tmp_path / name))
    text, start, _ = (tmp_path / "job/run.py").read_text().partition("\ntry:\n    main()")
    assert start
    names = {}
    exec(compile(text, "run.py", "exec"), names)
    names["men"].mkdir()
    return names


def test_only_files_that_their_job_has_checked_are_taken(job):
    folder = job["INPUT"] / "men-13-1/men"
    folder.mkdir(parents=True)
    good, other = folder / "7m0k.6m0k.000.eqm", folder / "7m0k.6m0k.001.eqm"
    good.write_bytes(b"values")
    other.write_bytes(b"values")
    assert not job["checked"](good)  # its job ended without a list
    (folder.parent / "men.json").write_text(json.dumps({"files": {good.name: {"bytes": 6, "sha256": job["sha"](good)}}}))
    assert job["checked"](good) and not job["checked"](other)
    good.write_bytes(b"valuEs")
    with pytest.raises(SystemExit, match="damaged"):
        job["checked"](good)


@pytest.mark.parametrize("build, check, listed", [(0, 0, [0, 1]), (3, 0, [0, 1]), (101, 0, [0, 1]), (0, 1, [])])
def test_parts_are_written_down_after_their_check(job, build, check, listed):
    men = job["men"]
    # Half of part 0 came from a job before this one, and the program makes both files again.
    (job["INPUT"] / "half").write_bytes(b"old")
    (men / "7m0k.6m0k.000.eqm").symlink_to(job["INPUT"] / "half")
    asked = []

    def run(program, command, *words, good=(0,)):
        if command == "build":
            for part in (0, 1):
                for sides in ("7m0k.6m0k", "6m0k.7m0k"):
                    path = men / f"{sides}.{part:03}.eqm"
                    path.unlink(missing_ok=True)
                    path.write_bytes(b"new")
            (men / "7m0k.6m0k.002.eqm").write_bytes(b"stopped before the other side")
        else:
            asked.append(words[words.index("--parts") + 1])
        status = build if command == "build" else check
        if status not in good:
            raise SystemExit(f"{command} ended with {status}")
        return status, ""

    job.update(run=run, memory=lambda: 0.0)
    if build in (0, 3) and check == 0:
        job["parts"]("men", [])
        assert job["facts"]["whole"] == (build == 0)
    else:
        with pytest.raises(SystemExit):
            job["parts"]("men", [])
    assert asked == ["0,1"]
    names = [f"{sides}.{part:03}.eqm" for part in listed for sides in ("6m0k.7m0k", "7m0k.6m0k")]
    assert sorted(job["facts"].get("files", {})) == sorted(names)


def test_parts_do_not_copy_a_pass(job):
    folder = job["INPUT"] / "men-12/men"
    folder.mkdir(parents=True)
    (folder / "6v5.pass").write_bytes(bytes(40))
    (folder / "6m0k.5m0k.eq2").write_bytes(b"values")
    (folder.parent / "men.json").write_text(json.dumps({"files": {"6m0k.5m0k.eq2": {"sha256": job["sha"](folder / "6m0k.5m0k.eq2")}}}))
    with pytest.raises(SystemExit, match="no tables"):
        job["main"]()
    assert [p.name for p in job["men"].iterdir()] == ["6m0k.5m0k.eq2"]
