"""Integration tests for the built Rust engine, survival solver and Lean checker."""
import json
import socket
import subprocess
import sys
import tempfile
import threading
import time
import unittest
import urllib.error
import urllib.request
from pathlib import Path
from types import SimpleNamespace
from unittest import mock

import diagram
from odds import WHITE, BLACK, start
import play
from play import Engine, HERE, Prover, SHASHKI, clip, replay, winning_move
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

    def test_library(self):
        library = json.loads((HERE/'openings.json').read_text())
        self.assertEqual(len(set(r[0] for r in library)),780)
        for fen in [start()] + [r[2] for r in library]:
            self.assertEqual(self.engine.state([],fen)['fen'],fen)

    @unittest.skipUnless((HERE/'book.json').is_file(), 'needs the opening book, made by book.py')
    def test_book(self):
        book = json.loads((HERE/'book.json').read_text())
        for fen in [start()] + [r[2] for r in json.loads((HERE/'openings.json').read_text())]:
            state = self.engine.state([],fen)
            self.assertTrue(book[fen])
            self.assertLessEqual(set(book[fen]),set(state['moves']))

    def test_line_after_a_move(self):
        answer = self.engine.go(['c1-d2'], 'W:Wa1,c1:Bh8', 0, 25000)
        self.assertEqual((answer['kind'], answer['score']), ('win', -6))
        self.assertEqual(len(answer['pv']), 6)
        self.assertEqual(answer['pv'][0], answer['move'])

    @unittest.skipUnless((SHASHKI/'db').is_dir(), 'needs the endgame tables in shashki/db')
    def test_line_of_a_table_win(self):
        engine = Engine({'Tables': SHASHKI/'db'})
        self.addCleanup(engine.process.__exit__, None, None, None)
        self.addCleanup(engine.send, 'quit')
        answer = engine.go(['c1-d2'], 'W:Wa1,c1:Bh8', 0, 25000)
        # The tables count to the next capture or man move, so the line is shorter than the count.
        self.assertEqual((answer['kind'], answer['score'], answer['pv']), ('win', -2, ['h8-g7']))

    def read(self, *replies, page=None):
        """What diagram.py makes of these replies of Claude, one after the other, and how many it asked for. A text is an error."""
        asked = []

        def ask(model, _):
            asked.append(model)
            reply = replies[len(asked)-1]
            if isinstance(reply, str):
                raise ValueError(reply)
            return reply and {name: reply.get(name, []) for name in diagram.LISTS}

        with mock.patch.object(diagram, 'ask', ask):
            try:
                result = diagram.read('', page)
            except ValueError as error:
                result = str(error)
        self.assertEqual(asked, list(diagram.MODELS[:len(asked)]))
        return result, len(asked)

    def test_picture(self):
        sure = {'white': ['a3', 'Kh4'], 'black': ['c5', 'd8']}
        doubt, position = sure | {'unsure': ['d8']}, {'fen': 'W:Wa3,Kh4:Bc5,d8', 'unsure': []}
        self.assertEqual(self.read(sure), (position, 1))
        # Opus is asked when Sonnet is not sure, and a square on which they differ is to be checked even if Opus is sure.
        self.assertEqual(self.read(doubt, sure), (position, 2))
        self.assertEqual(self.read({'white': ['a3', 'Kh4', 'c5'], 'black': ['d8'], 'unsure': ['d8']}, sure), (position | {'unsure': ['c5']}, 2))
        self.assertEqual(self.read({'white': ['a3', 'h4'], 'black': ['c5', 'd8'], 'unsure': ['d8']}, sure), (position | {'unsure': ['h4']}, 2))
        self.assertEqual(self.read(doubt, sure | {'unsure': ['a3', 'Kh4', 'a4', 'no board']}), (position | {'unsure': ['a3', 'h4']}, 2))
        # It is asked, too, when Sonnet gives no position: nothing, a light square, one square twice, a man where it would be a king, no black piece.
        for wrong in (None, sure | {'white': ['a4']}, sure | {'white': ['c5']}, sure | {'white': ['b8']}, sure | {'black': ['c1']}, {'white': ['a3']}, sure | {'white': ['']}):
            self.assertEqual(self.read(wrong, sure), (position, 2), wrong)
            self.assertEqual(self.read(wrong, wrong), ('No position was found in the picture.', 2), wrong)
        # What Sonnet saw is better than nothing.
        self.assertEqual(self.read(doubt, None), (position | {'unsure': ['d8']}, 2))
        self.assertEqual(self.read(doubt, 'busy'), (position | {'unsure': ['d8']}, 2))
        self.assertEqual(self.read('busy'), ('busy', 1))
        self.assertEqual(self.read(None, 'busy'), ('busy', 2))

    def test_a_page_that_hangs_up_does_not_pay_for_opus(self):
        page, browser = socket.socketpair()
        self.addCleanup(page.close)
        doubt = {'white': ['a3'], 'black': ['d8'], 'unsure': ['d8']}
        self.assertEqual(self.read(doubt, doubt, page=page)[1], 2)
        browser.close()
        self.assertEqual(self.read(doubt, doubt, page=page), (None, 1))

    def test_picture_errors(self):
        # The classes of the package, which is not needed for the tests, as they follow from each other there.
        base = type('AnthropicError', (Exception,), {})
        status, connection = type('APIStatusError', (base,), {}), type('APIConnectionError', (base,), {})
        kinds = {'AnthropicError': base, 'APIConnectionError': connection, 'APITimeoutError': type('APITimeoutError', (connection,), {}), 'CredentialsError': type('CredentialsError', (base,), {})}
        kinds |= {name: type(name, (status,), {}) for name in ('RateLimitError', 'InternalServerError', 'AuthenticationError')}
        create = mock.Mock()
        package = SimpleNamespace(**kinds, Anthropic=lambda **_: SimpleNamespace(messages=SimpleNamespace(create=create)))
        with mock.patch.dict(sys.modules, anthropic=package):
            for error, text in ((kinds['APITimeoutError'](), 'in time'), (connection(), 'cannot be reached'), (kinds['RateLimitError'](), 'busy'), (kinds['InternalServerError'](), 'busy'),
                                (kinds['AuthenticationError'](), 'needs a sign-in'), (kinds['CredentialsError'](), 'needs a sign-in'), (TypeError('Could not resolve authentication method'), 'needs a sign-in'),
                                (TypeError("unexpected keyword argument 'output_config'"), 'pip install -U'), (status('The picture is too large'), 'too large'),
                                (status('400 Your credit balance is too low to access the Anthropic API.'), 'used up'), (status('400 You have reached your specified API usage limits'), 'used up'),
                                (status('402 Payment failed (type: billing_error)'), 'used up'), (kinds['RateLimitError']('429 You have reached your API usage limits'), 'used up')):
                create.side_effect = error
                with self.assertRaisesRegex(ValueError, text):
                    diagram.ask('', '')
            create.side_effect = None
            create.return_value = SimpleNamespace(stop_reason='end_turn', content=[SimpleNamespace(type='thinking'), SimpleNamespace(type='text', text='{"white": []}')])
            self.assertEqual(diagram.ask('', ''), {'white': []})
            create.return_value.stop_reason = 'refusal'
            self.assertIsNone(diagram.ask('', ''))
        with mock.patch.dict(sys.modules, anthropic=None), self.assertRaisesRegex(ValueError, 'pip install'):
            diagram.ask('', '')

    def test_puzzles(self):
        with tempfile.TemporaryDirectory() as folder, mock.patch.object(play, 'RATINGS', Path(folder)/'ratings.json'):
            puzzles = play.Puzzles()
            index, first = puzzles.get('index'), puzzles.get('first')
            self.assertEqual(index['ratings'], {})
            [(number, puzzle)] = first.items()
            self.assertEqual(puzzles.get(str(int(number)//play.library.PART))[number], puzzle)
            self.assertIsNone(puzzles.get('../play'))
            # Also when the server has begun anew and the page asks for nothing else.
            puzzles = play.Puzzles()
            self.assertEqual(puzzles.rate(puzzle['fen'], 9), {puzzle['fen']: 5})
            self.assertEqual(puzzles.get('index')['ratings'], {puzzle['fen']: 5})
            self.assertNotIn('ratings', puzzles.files['index'])
            self.assertRaises(ValueError, puzzles.rate, 'W:Wa1:Bc3', 3)
            for part in puzzles.files:
                for one in puzzles.get(part).values() if part.isdigit() else ():
                    end = self.engine.state(one['moves'], one['fen'])
                    if 'answers' not in one:
                        self.assertEqual(end['result'], 'White wins', one['fen'])
                        continue
                    # Zugzwang: Black still has moves, and each of them has an answer that is possible.
                    self.assertEqual(sorted(one['answers']), sorted(end['moves']), one['fen'])
                    for move, answer in one['answers'].items():
                        self.assertIn(answer, self.engine.state([*one['moves'], move], one['fen'])['moves'], one['fen'])

    def test_short_win_and_loss(self):
        fen='W:Wa1:Bc3'
        self.assertEqual(solve(fen,'W')[0],'Proven loss')
        self.assertEqual(solve(fen,'B')[0],'Proven win')
        self.assertEqual(winning_move(self.engine,fen,['a1-b2'],'B',3),'c3:a1')
        self.assertEqual(self.engine.state(['a1-b2','c3:a1'],fen)['result'],'Black wins')

    def test_settle(self):
        prover = Prover({'tables': str(SHASHKI/'db'), 'network': str(SHASHKI/'nets/champion.bin')})
        page, browser = socket.socketpair()
        self.addCleanup(page.close)
        self.addCleanup(browser.close)
        settle = lambda fen, ms, moves=(): prover.settle(self.engine.state(list(moves), fen), ms, page)
        self.assertEqual(settle('W:Wa1:Bc3', 1000), {'verdict': 'loss', 'source': 'tables', 'move': ''})
        self.assertEqual(settle('B:Wa1:Bc3', 1000)['verdict'], 'win')
        self.assertEqual(settle('W:WKa1:BKh6', 1000)['verdict'], 'draw')
        self.assertEqual(settle('W:We1,d2,a3,c3,b4,f4:Bb6,d6,h6,a7,b8,h8', 5000), {'verdict': 'win', 'source': 'search', 'move': 'f4-e5'})
        self.assertEqual(settle('W:Wb4,a5,h6,Kf8:Bd4,Kf4,Kg5,a7', 40000), {'verdict': 'draw', 'source': 'proof', 'move': ''})
        self.assertEqual(settle(start(), 1)['verdict'], 'unknown')
        # A win of the tables that no longer fits into the plies without progress that the game has left.
        kings, game = 'W:WKa3,Kc1,Ke1:BKh2', 'a3-b2 h2-g1 c1-g5 g1-c5 g5-h6 c5-e7 b2-d4 e7-h4 e1-a5 h4-e1 d4-a1 e1-f2 a1-c3 f2-h4 a5-b6 h4-e1 c3-h8 e1-a5 b6-f2 a5-e1 f2-d4 e1-g3 h8-g7 g3-d6 h6-d2 d6-b8 g7-f6 b8-c7'.split()
        self.assertEqual(settle(kings, 1000, game), {'verdict': 'draw', 'source': 'tables', 'move': ''})
        self.assertEqual(settle(self.engine.state(game, kings)['fen'].rsplit(':', 1)[0], 1000)['verdict'], 'win')
        # After the last move there is nothing to prove, and the prover is not asked.
        self.assertEqual(settle('W:Wa1:Bc3', 1000, ['a1-b2', 'c3:a1']), {'verdict': 'loss', 'source': 'rules', 'move': ''})
        with self.assertRaisesRegex(ValueError, 'endgame tables'):
            Prover({}).settle(self.engine.state([], start()), 1000, page)
        # A prover that panics ends with a signal, as one that is stopped does.
        with tempfile.TemporaryDirectory() as empty, self.assertRaisesRegex(ValueError, 'The prover failed'):
            Prover({'tables': empty}).settle(self.engine.state([], start()), 1000, page)

    def test_proofs_run_side_by_side(self):
        prover, answers = Prover({'tables': str(SHASHKI/'db'), 'network': str(SHASHKI/'nets/champion.bin')}), []
        page, browser = socket.socketpair()
        self.addCleanup(page.close)
        self.addCleanup(browser.close)
        ask = lambda: answers.append(prover.settle(self.engine.state([], start()), 1000, page)['verdict'])
        # No clock, which a crowded machine bends: a prover that has started is held until the other has started too.
        # One after another, the first would be held until the barrier gives up.
        both, popen = threading.Barrier(2, timeout=5), subprocess.Popen

        def held(*args, **kwargs):
            process = popen(*args, **kwargs)
            try:
                both.wait()
            except threading.BrokenBarrierError:
                pass
            return process

        threads = [threading.Thread(target=ask) for _ in range(2)]
        with mock.patch.object(play.subprocess, 'Popen', held):
            for thread in threads:
                thread.start()
            for thread in threads:
                thread.join()
        self.assertFalse(both.broken)
        self.assertEqual(answers, ['unknown'] * 2)

    def test_a_page_that_hangs_up_stops_its_proof(self):
        prover, answers = Prover({'tables': str(SHASHKI/'db'), 'network': str(SHASHKI/'nets/champion.bin')}), []
        page, browser = socket.socketpair()
        self.addCleanup(page.close)
        thread = threading.Thread(target=lambda: answers.append(prover.settle(self.engine.state([], start()), 5000, page)))
        began = time.monotonic()
        thread.start()
        time.sleep(0.3)
        browser.close()
        thread.join()
        self.assertEqual(answers, [None])
        self.assertLess(time.monotonic() - began, 2)

    def served(self, *network):
        """Starts play.py and gives `ask`: the status and the answer of one question."""
        with socket.socket() as free:
            free.bind(('127.0.0.1', 0))
            port = free.getsockname()[1]
        server = subprocess.Popen([sys.executable, HERE/'play.py', *(network or ['--handcrafted']), '--no-browser', '--port', str(port)], stdout=subprocess.PIPE, text=True)
        self.addCleanup(server.wait)
        self.addCleanup(server.kill)
        self.addCleanup(server.stdout.close)
        server.stdout.readline()

        def ask(path, body, seconds):
            request = urllib.request.Request(f'http://127.0.0.1:{port}{path}', body and json.dumps(body).encode(), {'Content-Type': 'application/json'})
            try:
                with urllib.request.urlopen(request, timeout=seconds) as reply:
                    return reply.status, json.load(reply)
            except urllib.error.HTTPError as refused:
                return refused.code, None
            except OSError:  # the server is stopped with the thought unanswered
                return None, None

        return ask

    def test_only_a_move_waits_for_the_thought(self):
        ask = self.served()
        thought = threading.Thread(target=ask, args=('/go', {'moves': [], 'ms': 20000}, 30), daemon=True)
        thought.start()
        time.sleep(0.5)
        # 400 is an answer too: no such puzzle, and a proof without its solver. A question that waits for the thought has none in 10 s.
        for path, body, status in [('/state', {'moves': ['c3-d4']}, (200,)), ('/line', {'moves': ['c3d4', 'f6g5']}, (200,)),
                                   ('/go', {'moves': ['c3-d4'], 'ms': 150, 'nodes': 25000}, (200,)), ('/library/index.json', None, (200,)),
                                   ('/rate', {'fen': 'no puzzle', 'stars': 3}, (400,)), ('/prove', {'moves': [], 'fen': 'W:Wa1,c1:Bh8', 'side': 'W'}, (200, 400))]:
            self.assertIn(ask(path, body, 10)[0], status, path)
        self.assertTrue(thought.is_alive())

    def test_a_page_that_hangs_up_stops_its_search(self):
        ask = self.served()
        # `ask` hangs up at its limit. The search would go on for 20 s, and the next question waits for the one engine of the game.
        self.assertEqual(ask('/go', {'moves': [], 'ms': 20000}, 0.5), (None, None))
        status, answer = ask('/go', {'fen': 'W:Wa1,c1:Bh8', 'moves': ['c1-d2'], 'ms': 100}, 10)
        self.assertEqual((status, answer and answer['move']), (200, 'h8-g7'))

    def test_a_page_that_hangs_up_stops_its_estimate(self):
        # There are several engines for estimates, so the next question says nothing: a free one answers it while the search goes on.
        # But a search that does not know its page ends with a move, here after 2 s, and that is sent.
        estimates, body = play.Estimates({}, 1), json.dumps({'moves': [], 'ms': 2000, 'nodes': 25000})
        self.addCleanup(lambda: [(e.process.kill(), e.process.communicate()) for e in estimates.free])
        page, browser = socket.socketpair()
        self.addCleanup(page.close)
        head = f'POST /go HTTP/1.1\r\nHost: here\r\nContent-Type: application/json\r\nContent-Length: {len(body)}\r\n\r\n'
        browser.sendall((head + body).encode())
        browser.close()
        with mock.patch.object(play.Handler, 'answer') as answer:
            play.Handler(page, None, mock.Mock(hosts={'here'}, rules=self.engine, estimates=estimates))
        answer.assert_not_called()

    def test_a_stop_never_reaches_the_next_search(self):
        page, browser = socket.socketpair()
        self.addCleanup(page.close)
        browser.close()
        sent, send = [], self.engine.send

        def late(line):  # the search has ended by its time long before the "stop" goes out
            if line == 'stop':
                time.sleep(0.3)
            sent.append(line.split()[0])
            send(line)

        with mock.patch.object(self.engine, 'send', late):
            self.assertIsNone(self.engine.go([], None, 20, page=page))
            self.assertEqual(self.engine.go(['c1-d2'], 'W:Wa1,c1:Bh8', 20)['move'], 'h8-g7')
        self.assertEqual(sent, ['position', 'isready', 'go', 'stop', 'position', 'isready', 'go'])

    def test_an_answer_to_a_page_that_is_gone_is_no_error(self):
        question = b'POST /state HTTP/1.1\r\nHost: here\r\nContent-Type: application/json\r\nContent-Length: 12\r\n\r\n{"moves":[]}'
        for sent in (question, question[:-3]):  # hung up while the answer was made, and within the question
            page, browser = socket.socketpair()
            self.addCleanup(page.close)
            browser.sendall(sent)
            browser.close()
            # An error would come out here, and in play.py go to the terminal.
            play.Handler(page, None, mock.Mock(hosts={'here'}, rules=self.engine))

    def test_an_estimate_has_its_depth_and_is_the_same_each_time(self):
        ask = self.served()
        estimate = lambda move: ask('/go', {'moves': [move], 'ms': 5000, 'depth': 8, 'nodes': 25000}, 10)[1]
        began = time.monotonic()
        first = estimate('c3-d4')
        self.assertEqual(first['depth'], 8)
        self.assertLess(time.monotonic() - began, 2)
        estimate('e3-f4')
        self.assertEqual(estimate('c3-d4'), first)

    def test_an_estimate_does_not_wait_for_another(self):
        ask = self.served()
        estimate = lambda move, depth, ms: ask('/go', {'moves': [move], 'ms': ms, 'depth': depth, 'nodes': 25000}, 10)[1]
        first = estimate('c3-d4', 8, 5000)
        long = threading.Thread(target=ask, args=('/go', {'moves': ['e3-f4'], 'ms': 20000, 'depth': 60, 'nodes': 10**9}, 30), daemon=True)
        long.start()
        time.sleep(0.5)
        # Another engine answers, as the first did. A question that waits for the long search has no answer in 10 s.
        self.assertEqual(estimate('c3-d4', 8, 5000), first)
        self.assertTrue(long.is_alive())

    def test_an_engine_for_estimates_that_ended_is_not_asked_again(self):
        estimates = play.Estimates({}, 2)
        first = estimates.go([], None, 5000, depth=8)
        ended = estimates.free[0]
        self.addCleanup(lambda: [(e.process.kill(), e.process.communicate()) for e in [ended] + estimates.free])
        ended.process.kill()
        ended.process.wait()
        with self.assertRaises((OSError, RuntimeError)):
            estimates.go([], None, 5000, depth=8)
        self.assertEqual(estimates.free, [])
        self.assertEqual(estimates.go([], None, 5000, depth=8), first)

    def test_an_engine_that_cannot_start_leaves_no_process(self):
        engine = Engine.__new__(Engine)
        with self.assertRaises(ValueError):
            engine.__init__({'EvalFile': HERE/'gone.bin'})
        self.addCleanup(engine.process.communicate)
        self.addCleanup(engine.process.kill)
        self.assertIsNotNone(engine.process.returncode)

    def test_no_more_engines_for_estimates_than_allowed(self):
        estimates = play.Estimates({}, 2)
        self.addCleanup(lambda: [(e.process.kill(), e.process.communicate()) for e in estimates.free])
        threads = [threading.Thread(target=estimates.go, args=([], None, 200)) for _ in range(5)]
        for thread in threads:
            thread.start()
        for thread in threads:
            thread.join()
        self.assertLessEqual(len(estimates.free), 2)

    def test_engines_for_estimates_follow_the_cores(self):
        for cores, most in ((1, 2), (3, 3), (18, 6)):
            with mock.patch.multiple(play, Engine=mock.DEFAULT, Estimates=mock.DEFAULT, ThreadingHTTPServer=mock.DEFAULT) as made, \
                    mock.patch.object(play.os, 'sched_getaffinity', lambda _: range(cores), create=True), \
                    mock.patch.object(sys, 'argv', ['play.py', '--handcrafted', '--no-browser']), mock.patch('builtins.print'):
                play.main()
            self.assertEqual(made['Estimates'].call_args.args[1], most)

    def test_an_estimate_stops_at_its_nodes_and_at_its_time(self):
        depth = lambda ms: self.engine.go([], 'W:WKa1:BKh6', ms, depth=60)['depth']
        # No speed decides here: no time at all ends the search at its first look at the clock, and 60 depths take two million nodes.
        cut, whole = depth(0), depth(10000)
        self.assertLess(cut, whole)
        self.assertLess(whole, 60)
        # "Deeper" asks for more nodes, and gets them. The 25000 of an estimate only choose the engine.
        ask = self.served()
        for nodes, reached in ((10**9, 60), (25000, whole)):
            self.assertEqual(ask('/go', {'fen': 'W:WKa1:BKh6', 'moves': [], 'ms': 10000, 'depth': 60, 'nodes': nodes}, 20)[1]['depth'], reached)

    @unittest.skipUnless((SHASHKI/'nets/champion-endings.bin').is_file(), 'needs the networks of champion 6')
    def test_an_estimate_of_a_single_move_has_its_depth(self):
        # Champion 6 switches on `pace`, which with a limit in nodes stops at depth 1 where there is one move.
        ask = self.served('--network', SHASHKI/'nets/champion.bin')
        self.assertEqual(ask('/go', {'moves': ['c3-b4', 'd6-c5'], 'ms': 5000, 'depth': 8, 'nodes': 25000}, 10)[1]['depth'], 8)

    def test_whole_games(self):
        """The same as in wasm/check.mjs."""
        read = lambda fen, moves: (lambda r: (' '.join(s['move'] for s in r['states'][1:]), r['doubt']))(replay(self.engine, fen, moves))
        self.assertEqual(read('W:Wa1:Bc3', ['ab2','c3a1']), ('a1-b2 c3:a1', None))
        self.assertEqual(read('W:Wa1:Bc3', ['a1b2','c3e5']), ('a1-b2', None))
        self.assertEqual(read('W:Wa1,g1:Bc3', ['#9']), ('', None))
        both = 'W:Wb6:Bc7,e7,f4,g3,b4'
        self.assertEqual(read(both, ['b6a5','f4e3']), ('b6:d8:h4:e1:a5 f4-e3', None))
        self.assertEqual(read(both, ['b6a5','g3f2']), ('b6:d8:g5:d2:a5 g3-f2', None))
        self.assertEqual(read(both, ['b6a5'])[1], 1)
        numbers = ('1,1,1,4,4,8,9,1,2,6,3,2,1,3,7,8,4,5,1,1,5,1,1,5,2,2,1,7,7,6,5,1,1,5,4,1,5,5,1,1,3,1,1,5,1,4,1,1,1,6,'
                   '1,2,5,1,1,1,4,1,3,4,3,4,9,4,2,6,1,9,1,3,3,4,4,2,10,4,8,2,2,4,5,3,6,2,8,2,9,4,9,11,2,1,2,1,3')
        text, _ = read('B:Wh4,a3,c3,e3,g3,b2,d2,h2,a1,c1,e1,g1:Bb8,d8,f8,h8,a7,c7,e7,g7,b6,f6,h6,c5', ['#' + n for n in numbers.split(',')])
        self.assertTrue(text.endswith('c5-a7 g3-f2 g1:e3 h2-g1 e3-d4 h8:a1'))
        for bad in (['a1b9'], ['#0'], ['a1:c3'], [1], ['a1b2']*513):
            self.assertRaises(ValueError, replay, self.engine, 'W:Wa1:Bc3', bad)

    def test_copying_a_gif(self):
        """Without touching the clipboard of whoever runs the tests."""
        with tempfile.TemporaryDirectory() as folder, mock.patch.object(play, 'COPIED', Path(folder)/'a b.gif'), \
                mock.patch.object(play.subprocess, 'run') as run, mock.patch.object(play.shutil, 'which', lambda name: name == 'xclip'):
            with mock.patch.dict(play.os.environ, WAYLAND_DISPLAY='x', DISPLAY=':9'):
                clip(b'GIF89a...')
            self.assertEqual(run.call_args.args[0], ['xclip','-selection','clipboard','-t','text/uri-list'])
            self.assertEqual(run.call_args.kwargs['input'], f'file://{folder}/a%20b.gif\r\n'.encode())
            self.assertEqual(play.COPIED.read_bytes(), b'GIF89a...')
            self.assertRaises(ValueError, clip, b'<svg>')
            with mock.patch.dict(play.os.environ, clear=True):
                self.assertRaises(ValueError, clip, b'GIF89a...')
            self.assertEqual(run.call_count, 1)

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
