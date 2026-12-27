#!/usr/bin/env python3
"""TITLE=... title.py: does the title of a pull request say first what it is about? It becomes the title of the commit on main.
With a file it reads the message of a commit instead, for who wants that: prek install -t commit-msg"""
import os
import re
import sys

AREAS = "Engine|Endgame tables|Puzzles|Proofs|Website|Explore|Prove|Online|Lab|Collection|CI|README"  # as in CONTRIBUTING.md
FORM = rf'({AREAS})( and ({AREAS}))?: \S.{{0,99}}$|(Revert|Reapply) "'

if len(sys.argv) < 2:
    title = os.environ["TITLE"]
else:
    title = open(sys.argv[1], encoding="utf-8").readline().strip()
    FORM += "|Merge |(fixup|squash|amend)! "
if not re.match(FORM, title):
    text = f"{title!r} is not of the form `Area: what changes`, or too long. Areas: {AREAS.replace('|', ', ')}"
    sys.exit(("::error::" + text.replace("%", "%25")) if "GITHUB_ACTIONS" in os.environ else text)
