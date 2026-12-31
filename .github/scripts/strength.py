#!/usr/bin/env python3
"""Is the engine of a pull request weaker than the one it would replace? strength.py BASE HEAD, as Markdown

BASE and HEAD are two checkouts in which shashki is built for release, with champion.bin and champion-endings.bin in shashki/nets of
HEAD. Both engines play as on the website: champion 6, its second network for endings, and no tables. The one option Champion sets
all that, so each engine has the settings of its own commit, and none are written here that could become old.
- The same search: only the speed can differ, so the time of a node is compared. Too slow is 5% or more, in the whole range of the pairs.
- Another search: games at 20 ms a move, so that a better search may cost time. They end when it is clear whether the change loses 5 Elo
  or nothing (a sequential test, wrong in 1 of 20 cases), or after GAMES games without an answer.
It fails for a weaker or slower engine, and for faults in games. It does not see a change that only spends the time of a move differently.
"""
from pathlib import Path
import os, re, subprocess, sys

ENGINE, WORSE, GAMES, SLOWER = 'shashki/target/release/shashki', -5, 4000, .05


def seconds(command):
    """The time of the processor for a node: it does not count the time in which others had the processor."""
    p = subprocess.Popen([str(c) for c in command], stdout=subprocess.PIPE, text=True)
    text = p.stdout.read()
    usage = os.wait4(p.pid, 0)
    if usage[1]: sys.exit(f'{command} failed')
    return usage[2].ru_utime/work(text)


def work(text):
    """How many nodes a bench searched, or how many positions self-play wrote."""
    return int(re.findall(r'(\d+) (?:nodes|positions)(?!/)', text)[-1])


def pairs(base, head, count):
    """How much more head(...) costs than base(...), measured side by side, each first in every other pair."""
    ratios = []
    for i in range(count):
        a, b = (seconds(command) for command in ((head, base) if i % 2 else (base, head)))
        ratios.append(a/b if i % 2 else b/a)
    return ratios


def middle(ratios):
    """The median of pairs, and between which two of them it lies in 19 of 20 cases: the ranks of the sign test."""
    r = sorted(ratios)
    k = int(len(r)/2 - .98*len(r)**.5)
    return [x - 1 for x in (r[len(r)//2], r[k], r[-1-k])]


def main(base, head, seed):
    champion = head/'shashki/nets/champion.bin'

    def match(*limits):
        """The change is the first engine. The program of the base keeps the rules and counts, so a change cannot do that for itself."""
        options = [w for i in '12' for w in (f'--option{i}', f'Champion={champion}')]
        command = [base/ENGINE, 'arena', '--engine', head/ENGINE, '--engine', base/ENGINE, *options, '--concurrency', 4, '--seed', seed, *limits]
        text = subprocess.run([str(c) for c in command], stdout=subprocess.PIPE, text=True, check=True).stdout
        print(text, file=sys.stderr)
        final = [line for line in text.splitlines() if line.startswith('final:')][-1]
        if 'FAULTS' in final: sys.exit(f'Illegal moves or crashes in games: {final}')
        return final, re.findall(r'^engine \d: (depth \S+ \d+ nodes)', text, re.M)

    bench = [[tree/ENGINE, 'bench', 11, '--network', champion] for tree in (base, head)]
    deeper = [[tree/ENGINE, 'bench', 15, '--network', champion] for tree in (base, head)]
    lines = [subprocess.run([str(c) for c in b], stdout=subprocess.PIPE, text=True, check=True).stdout.splitlines()[:-1] for b in deeper]
    # With the same search and as many nodes, both games of a pair go the same way: one point for each side, in every pair. But that can
    # also happen with two searches that differ in few positions, so both engines must have searched as deep and as much, too.
    final, searched = match('--nodes', 2500, '--games', 200) if lines[0] == lines[1] else ('', [])
    if 'pairs [0, 0, 100, 0, 0]' in final and len(searched) == 2 and searched[0] == searched[1]:
        cost, low, high = middle(pairs(*bench, 25))
        slow = low > SLOWER
        print(f'**{"Slower" if slow else "Not weaker"}.** The same search, and a node takes {cost:+.1%} of time ({low:+.1%} to {high:+.1%}).')
        return slow
    final, _ = match('--movetime', 20, '--games', GAMES, '--sprt', f'{WORSE},0')
    count, elo, margin, llr = re.search(r'final: (\d+) games .*Elo (\S+) ± (\S+)\s+LLR (\S+)', final).groups()
    # `arena` stops at an answer. The games still being played then count too, so the number itself may have gone back a little.
    clear = int(count) < GAMES or abs(float(llr)) > 2.94
    weak = clear and float(llr) < 0
    word = 'Weaker' if weak else 'Not weaker' if clear else 'No answer: a small loss is possible'
    print(f'**{word}.** Another search. In {count} games at 20 ms a move: Elo {elo} ± {margin}. The question was whether it loses {-WORSE} Elo or nothing, '
          'so this does not show that it is stronger. For that: `shashki arena --sprt 0,5`.')
    return weak


if __name__ == '__main__':
    sys.exit(main(Path(sys.argv[1]).resolve(), Path(sys.argv[2]).resolve(), int(os.environ.get('GITHUB_RUN_ATTEMPT', 1))))
