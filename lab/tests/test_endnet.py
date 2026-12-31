"""The endgame experiment: reading champion 5 back for training, the teacher's distance targets, the bundle."""
import io
import json
import shutil
import subprocess
import sys
import tarfile

import numpy as np
import pytest

import designs
import endnet
import harness

needs_net = pytest.mark.skipif(not endnet.NET.is_file(), reason="requires the private network")


@needs_net
def test_engine_file_reads_back_exactly(tmp_path):
    plan = designs.from_engine_file(endnet.NET, tmp_path / "c5.npz")
    assert plan == {**designs.DESIGNS["centre+deep"], "width": 256}
    designs.engine_file(tmp_path / "c5.npz", tmp_path / "c5.bin")
    assert (tmp_path / "c5.bin").read_bytes() == endnet.NET.read_bytes()


def test_distance_targets(tmp_path):
    torch = pytest.importorskip("torch")
    rows = np.zeros(3, dtype=harness.RECORD)
    rows["score"] = [-900, 0, 300]
    rows["white"] = [1, 2, 4]
    rows.tofile(tmp_path / "teacher")
    fields, target = endnet.examples(tmp_path / "teacher", 900, 300)
    assert fields[0].tolist() == [1, 2, 4]
    assert torch.allclose(target, torch.sigmoid(torch.tensor([-9.0, 0.0, 3.0])))


@needs_net
def test_student_starts_as_champion_and_learns(tmp_path, monkeypatch):
    torch = pytest.importorskip("torch")
    recipe, group = endnet.student(endnet.NET, 1e-4, "cpu")
    out = endnet.export(group, tmp_path / "start.bin")
    assert out.read_bytes() == endnet.NET.read_bytes()
    monkeypatch.setitem(recipe.SETTINGS, "BATCH", 16)
    data = type("Mock", (), {})()
    data.size = 16
    data.visited = torch.arange(16) % 2 == 0
    fields = [torch.full((16,), i, dtype=torch.int32) for i in (15, 0x0F00_0000, 0)]
    half = torch.full((16,), 0.5)
    data.batch = lambda i: tuple(x[i] for x in (*fields, half, half))
    times = iter([0.0, 1.0])
    monkeypatch.setattr(harness.Clock, "progress", lambda self: next(times))
    teacher = ([torch.tensor([1 << 5]), torch.tensor([1 << 30]), torch.tensor([1 << 5 | 1 << 30])], torch.tensor([0.99]))
    endnet.teach(recipe, group, teacher, data, 1, 0.25, "cpu")
    assert group.steps == 1
    endnet.export(group, tmp_path / "after.bin")
    assert (tmp_path / "after.bin").read_bytes() != endnet.NET.read_bytes()


def test_a_session_runs_what_it_is_sent(tmp_path, monkeypatch):
    import lab

    def kaggle(*command):
        shutil.copytree(command[-1], tmp_path / "sent")
        return "sent"

    (tmp_path / "settings.json").write_text('{"hub": "someone/hub"}')
    monkeypatch.setattr(lab, "SETTINGS", tmp_path / "settings.json")
    monkeypatch.setattr(lab, "kaggle", kaggle)
    endnet.push("labels", ["lessons.py", "main", "--help"], gpu=False, kernels=["games", "other/games"])
    meta = json.loads((tmp_path / "sent/kernel-metadata.json").read_text())
    assert meta["is_private"] and not meta["enable_gpu"] and "machine_shape" not in meta
    assert meta["kernel_sources"] == ["someone/games", "other/games"] and meta["dataset_sources"] == []
    text = subprocess.run([sys.executable, "run.py"], cwd=tmp_path / "sent", check=True, capture_output=True, text=True).stdout
    assert "--collection" in text


def test_bundle_has_what_the_session_needs():
    with tarfile.open(fileobj=io.BytesIO(endnet.bundle()), mode="r:gz") as tar:
        names = set(tar.getnames())
    for name in ("lab/endnet.py", "lab/designs.py", "lab/netmatch.py", "lab/stats.py",
                 "lab/lessons.py", "lab/ends.py", "lab/exam/src/bin/lessons/solver.rs",
                 "lab/exam/Cargo.toml", "lab/exam/Cargo.lock", "lab/exam/src/main.rs", "lab/selfplay/src/teacher.rs",
                 "shashki/src/eval/endgame.rs"):
        assert name in names, name
    assert not any(n.endswith(".tbl") or "target/" in n for n in names)
    # Kaggle refuses scripts of 2.5 MB: the network comes from Hugging Face.
    assert "lab/web-champion.bin" not in names and len(endnet.bundle()) < 600_000


def test_reshape_keeps_order_and_sign():
    import numpy as np
    import endnet
    teacher = np.array([900, 300 + 29 * 600 // 29, 300 + 15 * 600 // 29, 300, 0, -900, -300], dtype=np.int16)
    new = endnet.reshape(teacher, 600, 150)
    assert new[0] == 600 and new[3] == 150 and new[4] == 0 and new[5] == -600 and new[6] == -150
    assert new[0] >= new[1] > new[2] > new[3] > 0
