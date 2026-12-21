"""Integration tests for the built Rust engine, survival solver and Lean checker."""
import json
import subprocess
import tempfile
import unittest
from pathlib import Path

from odds import WHITE, BLACK, start
from play import Engine, HERE, winning_move
from survival import CERT, key, solve


class PlayTests(unittest.TestCase):
    @classmethod
    def setUpClass(cls):
        cls.engine = Engine({})

    @classmethod
    def tearDownClass(cls):
        cls.engine.send('quit')
        cls.engine.process.wait()

    def test_handicaps(self):
        starts = {start(sq) for sq in WHITE + BLACK}
        self.assertEqual(len(starts),24)
        for fen in starts:
            state = self.engine.state([],fen)
            self.assertEqual(state['result'],'*')
            self.assertEqual(state['fen'],fen)
            self.assertEqual(fen.count(','),21)

    def test_library_and_book(self):
        library = json.loads((HERE/'openings.json').read_text())
        book = json.loads((HERE/'book.json').read_text())
        self.assertEqual(len(set(r[0] for r in library)),780)
        for fen in [start()] + [r[2] for r in library]:
            state = self.engine.state([],fen)
            self.assertEqual(state['fen'],fen)
            self.assertTrue(book[fen])
            self.assertLessEqual(set(book[fen]),set(state['moves']))

    def test_short_win_and_loss(self):
        fen='W:Wa1:Bc3'
        self.assertEqual(solve(fen,'W')[0],'Proven loss')
        self.assertEqual(solve(fen,'B')[0],'Proven win')
        self.assertEqual(winning_move(self.engine,fen,['a1-b2'],'B',3),'c3:a1')
        self.assertEqual(self.engine.state(['a1-b2','c3:a1'],fen)['result'],'Black wins')

    def test_one_king_against_two(self):
        fen = 'W:WKa1:BKb6,Kd8'
        verdict, nodes = solve(fen, 'W')
        self.assertEqual(verdict, 'Proven survival')
        # Reconstruct a legal defence and test that removing one opposing
        # response from its certificate invalidates the proof.
        defence = next(m for m in self.engine.state([],fen)['moves']
                       if key(self.engine.state([m],fen)['fen']) in nodes)
        replies = self.engine.state([defence],fen)['moves']
        self.assertGreater(len(replies), 1)
        missing = key(self.engine.state([defence,replies[0]],fen)['fen'])
        self.assertIn(missing, nodes)
        with tempfile.NamedTemporaryFile('w') as f:
            f.write('\n'.join(sorted(nodes-{missing}))+'\n')
            f.flush()
            self.assertEqual(subprocess.run([CERT,'W',key(fen),f.name]).returncode,1)

    def test_incomplete_proof(self):
        fen='W:WKa1:BKh6'
        self.assertEqual(solve(fen,'W',1)[0],'Unresolved')
        verdict, nodes = solve(fen,'W')
        self.assertEqual(verdict,'Proven survival')
        self.assertIn(key(fen),nodes)
        # Missing every White response, missing every opponent reply, missing root.
        for side, line in [('W',key(fen)),('B',key(fen)),('W','0 0 0 0')]:
            with tempfile.NamedTemporaryFile('w') as f:
                f.write(line+'\n')
                f.flush()
                self.assertEqual(subprocess.run([CERT,side,key(fen),f.name]).returncode,1)


if __name__=='__main__':
    unittest.main()
