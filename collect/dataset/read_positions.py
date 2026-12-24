"""Read the positions: python read_positions.py FILE.zst     (needs numpy and zstandard)

    from read_positions import read, show
    positions = read("champion5-starter-00.zst")
"""
import sys

import numpy as np
import zstandard

RECORD = np.dtype([("white", "<u4"), ("black", "<u4"), ("kings", "<u4"), ("score", "<i2"), ("result", "i1"), ("visited", "u1")])


def read(path):
    """All positions of a file as a numpy array of RECORD."""
    with open(path, "rb") as f:
        planes = np.frombuffer(zstandard.ZstdDecompressor().decompress(f.read()), np.uint8)
    return np.ascontiguousarray(planes.reshape(16, -1).T).view(RECORD).reshape(-1)


def square(file, rank):
    """The bit of a dark square; files a to h and ranks 1 to 8 count from 0. Each diagonal step always adds the same number."""
    return ((file + rank) // 2 + 7 * ((rank + 8 - file) // 2)) & 31


def show(p):
    """One position as text, seen by the side to move, which is always White. w, b: men; W, B: kings."""
    rows = []
    for rank in range(7, -1, -1):
        row = ["."] * 8
        for file in range(rank % 2, 8, 2):
            bit = 1 << square(file, rank)
            piece = "w" if int(p["white"]) & bit else "b" if int(p["black"]) & bit else "."
            row[file] = piece.upper() if int(p["kings"]) & bit else piece
        rows.append(f"{rank + 1} " + " ".join(row))
    return "\n".join(rows + ["  a b c d e f g h"])


if __name__ == "__main__":
    positions = read(sys.argv[1])
    print(f"{len(positions):,} positions, {positions['visited'].mean():.0%} from inside searches")
    for p in positions[np.random.default_rng(1).integers(len(positions), size=2)]:
        print(show(p), "\nscore", p["score"], "| result", "none" if p["visited"] else p["result"], "\n")
