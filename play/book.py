"""Build a position-indexed shortlist with a fixed single-thread node budget."""
import argparse
import json
from pathlib import Path

from odds import CHAMP, engine, choices, start

HERE = Path(__file__).resolve().parent


def build(net, output, tables):
    e = engine(net, tables)
    try:
        positions = [start()] + [r[2] for r in json.loads((HERE/'openings.json').read_text())]
        book = {}
        for fen in dict.fromkeys(positions):
            state = e.state([], fen)
            if state['result'] == '*':
                options = choices(e, [], fen, state['moves'], nodes=40000)
                if not options:
                    raise RuntimeError(f'No opening choice for {fen}')
                book[fen] = options
        output.write_text(json.dumps(book, sort_keys=True, indent=1)+'\n')
        print(len(book), 'positions', sum(len(x)>1 for x in book.values()), 'with alternatives')
    finally:
        e.send('quit')
        e.process.wait()


if __name__ == '__main__':
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('--net', type=Path, default=CHAMP)
    parser.add_argument('--out', type=Path, default=HERE/'book.json')
    parser.add_argument('--no-tables', action='store_true')
    args = parser.parse_args()
    build(args.net, args.out, not args.no_tables)
