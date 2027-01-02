"""The status in the README: its dates and its picture fit lab/status.json, and a plan is not told as done. Its words are not compared."""

import datetime
import json
import re
import sys
from pathlib import Path

import pytest

LAB = Path(__file__).resolve().parents[1]
sys.path.insert(0, str(LAB))
import charts

README = (LAB.parent / "README.md").read_text()
STATUS = json.loads((LAB / "status.json").read_text())
NOW = datetime.date.fromisoformat(STATUS["as_of"])


def test_the_text_has_the_date_of_the_picture():
    found = re.findall(r"(?i:as of|state of|state on) (\d+ [A-Z][a-z]+)(?: (\d{4}))?", README)
    assert len(found) >= 4  # the text of the picture for the blind is one of them
    assert {day for day, _ in found} == {f"{NOW.day} {NOW:%B}"}
    assert {year for _, year in found} <= {"", str(NOW.year)}


@pytest.mark.parametrize("theme", charts.THEMES)
def test_the_picture_is_the_one_of_the_data(theme, tmp_path):
    charts.status(theme, tmp_path)
    name = f"status-{theme}.svg"
    assert (tmp_path / name).read_text() == (charts.ASSETS / name).read_text(), "draw it again: python3 lab/charts.py"


def test_done_running_and_planned_fit_the_date():
    marks = [(b[0], b[1], b[3]) for lane in STATUS["lanes"] for b in lane.get("bars", [])]
    marks += [(d[0], d[0], d[2]) for lane in STATUS["lanes"] for d in lane.get("dots", [])]
    assert {kind for _, _, kind in marks} <= {"done", "running", "planned"}
    for begin, end, kind in marks:
        begin, end = datetime.date.fromisoformat(begin), datetime.date.fromisoformat(end)
        assert datetime.date.fromisoformat(STATUS["from"]) <= begin <= end < datetime.date.fromisoformat(STATUS["to"]), "outside the picture"
        assert {"done": end <= NOW, "running": begin <= NOW <= end, "planned": begin >= NOW}[kind], (begin, end, kind)
