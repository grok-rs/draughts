"""Play against the engine in the browser. Runs on this computer only.

    python3 play/play.py [--port 8640] [--network FILE | --handcrafted] [--threads 4] [--no-browser]

The engine knows the rules: the page only shows the moves it lists. /puzzles has combinations to solve, see ../puzzles,
and /analysis looks at positions in the browser.
"""

import argparse
import base64
import diagram
import library
import os
import random
import survival
import json
import re
import select
import shutil
import socket
import subprocess
import sys
import threading
import webbrowser
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer
from pathlib import Path

HERE = Path(__file__).resolve().parent
SHASHKI = HERE.parent / "shashki"
PROVE = HERE.parent / "puzzles/target/release/prove"
RATINGS = library.PUZZLES / "ratings.json"
COPIED = HERE / "draughts.gif"
FILES = {
    "/openings.json": ("openings.json", "application/json"),
    "/women.json": ("women.json", "application/json"),
    "/": ("index.html", "text/html"),
    "/puzzles": ("puzzles.html", "text/html"),
    "/puzzles.js": ("puzzles.js", "text/javascript"),
    "/puzzles.css": ("puzzles.css", "text/css"),
    "/library.js": ("library.js", "text/javascript"),
    "/types.js": ("types.js", "text/javascript"),
    "/composer.js": ("composer.js", "text/javascript"),
    "/composer.wasm": ("wasm/target/site/public/composer.wasm", "application/wasm"),
    "/explorer.js": ("explorer.js", "text/javascript"),
    "/symbols.js": ("symbols.js", "text/javascript"),
    "/analysis": ("analysis.html", "text/html"),
    "/known.js": ("known.js", "text/javascript"),
    "/analysis.js": ("analysis.js", "text/javascript"),
    "/analysis.css": ("analysis.css", "text/css"),
    "/rules.js": ("rules.js", "text/javascript"),
    "/story.js": ("story.js", "text/javascript"),
    "/explorer.wasm": ("wasm/explorer/target/wasm32-unknown-unknown/release/explorer.wasm", "application/wasm"),
    "/explorer-plain.wasm": ("wasm/explorer/target/plain/wasm32-unknown-unknown/release/explorer.wasm", "application/wasm"),
    "/i18n.js": ("i18n.js", "text/javascript"),
    "/words.js": ("words.js", "text/javascript"),
    "/board.js": ("board.js", "text/javascript"),
    "/rvb.js": ("rvb.js", "text/javascript"),
    "/gif.js": ("gif.js", "text/javascript"),
    "/picture.js": ("picture.js", "text/javascript"),
    "/style.css": ("style.css", "text/css"),
}
# The networks of the analysis in the browser, by the name that lab.py gives them or by that of networks.py.
for path, other in (("champion.bin", "web-champion.bin"), ("champion-endings.bin", "web-endings.bin")):
    FILES["/" + path] = ("../shashki/nets/" + (path if (SHASHKI / "nets" / path).exists() else other), "application/octet-stream")
FEN = re.compile(r"[WB]:W[Ka-h1-8,]*:B[Ka-h1-8,]*")
MOVE = re.compile(r"[a-h][1-8]([-:][a-h][1-8])+")
WRITTEN = re.compile(r"#[1-9]\d{0,2}|[a-h][1-8]?([a-h][1-8]){1,12}")


class Engine:
    def __init__(self, options):
        self.lock = threading.Lock()
        self.process = subprocess.Popen(
            [SHASHKI / "target/release/shashki"], stdin=subprocess.PIPE, stdout=subprocess.PIPE, text=True, bufsize=1
        )
        try:
            for name, value in options.items():
                self.send(f"setoption name {name} value {value}")
            self.send("isready")
            self.until("readyok")
        except Exception:
            # Engines for estimates start while the server runs: without this, each question would leave a process behind.
            self.process.kill()
            self.process.wait()
            raise

    def send(self, line):
        self.process.stdin.write(line + "\n")

    def until(self, start):
        """Lines up to the one that begins with `start`."""
        lines = []
        for line in self.process.stdout:
            if line.startswith("info string error"):
                raise ValueError(line.strip())
            lines.append(line.strip())
            if line.startswith(start):
                return lines
        raise RuntimeError("the engine ended")

    def position(self, moves, fen):
        self.send(("position fen " + fen if fen else "position startpos") + (" moves " + " ".join(moves) if moves else ""))
        self.send("isready")
        try:
            self.until("readyok")
        except ValueError:
            self.until("readyok")
            raise

    def state(self, moves, fen):
        with self.lock:
            self.position(moves, fen)
            self.send("result")
            outcome = self.until("result ")[-1][7:]
            self.send("d")
            lines = self.until("moves:")
        return {"result": outcome, "fen": lines[-2], "moves": lines[-1].split()[1:]}

    def search(self, command, page=None):
        """The lines of a search. None if `page`, the connection of the page that asks, was closed first: nobody waits for that move,
        but the next question waits for this engine, so the search is stopped."""
        if page is None:
            self.send(command)
            return self.until("bestmove")
        left, (over, end) = [], socket.socketpair()

        def watch():
            if page in select.select([page, over], [], [])[0]:
                left.append(page)
                self.send("stop")

        # A thread, and not one select() for the page and the engine: on Windows that knows connections, but not the pipe of a program.
        watcher = threading.Thread(target=watch)
        self.send(command)
        watcher.start()
        try:
            # Also a search that is stopped ends with its move. That is read here, so that nothing of it is left for the next question.
            lines = self.until("bestmove")
        finally:
            # The caller holds the lock until the thread has ended: a "stop" after that would end the search of somebody else.
            # One that comes when the move is already there does nothing.
            end.close()
            watcher.join()
            over.close()
        return None if left else lines

    def go(self, moves, fen, ms, nodes=None, depth=None, page=None):
        """The move and what it is worth. None if `page` hung up, see `search`."""
        with self.lock:
            if depth:
                # What an earlier search left in the table would change the estimate: the same question has to get the same answer.
                self.send("ucinewgame")
            self.position(moves, fen)
            # With several kings a depth can take very long, and a search that the time ends can end elsewhere each time.
            # A deeper search asks for more.
            command = f"go depth {depth} nodes {max(nodes or 0, 1000000)} movetime {ms}" if depth else f"go nodes {nodes}" if nodes else f"go movetime {ms}"
            lines = self.search(command, page)
        if lines is None:
            return None
        answer = {"move": lines[-1].split()[1]}
        infos = [line for line in lines if re.match(r"info depth \d+ score ", line)]
        if infos:
            words = infos[-1].split()
            answer |= {"depth": int(words[2]), "kind": words[4], "score": int(words[5]), "nodes": int(words[7])}
            # The page tells a win known only from the endgame tables by this line: it is shorter than the count.
            answer["pv"] = words[words.index("pv") + 1:] if "pv" in words else []
        return answer


class Estimates:
    """Engines of one thread for the estimates: a question takes one that is free, or starts one, and waits only when `most` are busy.
    The page asks about four moves at a time, so they are searched side by side. Each engine answers as the single one did."""

    def __init__(self, options, most):
        self.options, self.free, self.room = options, [], threading.Semaphore(most)

    def go(self, *question, **limits):
        with self.room:
            try:
                engine = self.free.pop()
            except IndexError:
                engine = Engine(self.options)
            try:
                return engine.go(*question, **limits)
            except (RuntimeError, OSError):
                # It ended, and would fail every question that takes it. Its process may not be gone yet, so that is not asked.
                # Where no file or thread was left to watch the page it still runs, and nobody else would end it.
                engine.process.kill()
                engine = None
                raise
            finally:
                if engine:
                    self.free.append(engine)


class Prover:
    """Runs puzzles/src/bin/prove.rs in its own process, so that the engine stays free for the game meanwhile."""

    def __init__(self, files):
        self.files = files

    def settle(self, state, ms, page):
        """What is settled about a position, for the side to move: win, draw, loss or unknown, and the source of the answer.
        None if `page`, the connection of the page that asks, was closed first."""
        if state["result"] != "*":
            return {"verdict": "loss" if state["result"].endswith("wins") else "draw", "source": "rules", "move": ""}
        if not PROVE.exists():
            raise ValueError("Build the prover first: cd puzzles && cargo build --release")
        if "tables" not in self.files:
            raise ValueError("Proofs need the endgame tables in shashki/db")
        # The position goes through a pipe: Ctrl+C during a proof would leave a file behind.
        command = [PROVE, "/dev/stdin", "--ms", str(ms)] + [word for name, path in self.files.items() for word in ("--" + name, path)]
        with subprocess.Popen(command, stdin=subprocess.PIPE, stdout=subprocess.PIPE, text=True) as process:
            process.stdin.write(state["fen"] + "\n")
            process.stdin.close()
            # The prover writes once, its answer, and a page sends nothing after its question. So the prover can be read when it
            # answered or failed, and the page when it hung up: it left the position, and the proof would run to its limit for nobody.
            # Opening the tables and the network takes 0.03 s when they were read before; the rest is for a cold disk.
            ready = select.select([process.stdout, page], [], [], ms / 1000 + 10)[0]
            if page in ready or not ready:
                process.kill()
            output = process.stdout.read()
        if page in ready:
            return None
        if not ready:
            raise ValueError("The prover did not answer in time")
        # Both stops have returned above, so this is a failure: puzzles is built with panic = "abort", which ends with a signal too.
        if process.returncode:
            raise ValueError("The prover failed. What it wrote is in the terminal of play.py")
        row = json.loads(output)
        return {"verdict": row["verdict"], "source": row["source"], "move": row["move"]}


def listed(fen, legal):
    """Legal moves in the order of the program that writes .rvb files, see `listed` in wasm/game.mjs."""
    kings, white = {k[1:] for k in re.findall("K[a-h][1-8]", fen)}, fen[0] == "W"
    at = lambda sq: (ord(sq[0]) - 97, int(sq[1]) - 1)

    def bit(sq):
        x, y = at(sq)
        return (7 * (x + y) // 2 + (y - x) // 2) % 32

    def way(a, b):  # 0 up left, 1 up right, 2 down left, 3 down right
        return (0 if at(b)[1] > at(a)[1] else 2) + (at(b)[0] > at(a)[0])

    far = lambda a, b: abs(at(a)[0] - at(b)[0])

    def key(m):
        path = re.split("[-:]", m)
        start, to, d, king = path[0], path[1], way(*path[:2]), path[0] in kings
        if ":" in m:
            turns = [v for a, b in zip(path, path[1:]) for v in ((0, 2, 3, 1)[way(a, b)], far(a, b) if king else 0)]
            return (1, bit(start), *turns) if king else (0, turns[0], bit(to), *turns)
        if king:
            return (1, bit(start), (3, 0, 1, 2)[d], -far(start, to) if d == 3 else far(start, to))
        return (0, d % 2, bit(to)) if white else (0, 1 - d % 2, bit(start))

    return sorted(legal, key=key)


def replay(engine, fen, written):
    """The states of a game as people and programs write it, see `line` in wasm/game.mjs."""
    if len(written) > 512 or not all(isinstance(m, str) and WRITTEN.fullmatch(m) for m in written):
        raise ValueError("not a list of moves")
    found = {"best": [], "whole": None, "doubt": None, "left": 4 * len(written) + 100}

    def walk(states):
        here = states[-1]
        at = len(states) - 1
        if len(states) > len(found["best"]):
            found["best"] = states
        if at == len(written):
            if found["whole"] is None:
                found["whole"] = states
            elif found["doubt"] is None:
                found["doubt"] = next((i for i, (a, b) in enumerate(zip(states, found["whole"])) if a.get("move") != b.get("move")), -1)
            return
        if here["result"] != "*":
            return
        text, seen = written[at], set()
        if text[0] == "#":
            fits = listed(here["fen"], here["moves"])[int(text[1:]) - 1:][:1]
        else:
            form = re.compile("(..)*".join(s if s[1:] else s + "[1-8]" for s in re.findall("[a-h][1-8]|[a-h]", text)))
            plain = {m: re.sub("[-:]", "", m) for m in here["moves"]}
            fits = [m for m, p in plain.items() if p == text] or [m for m, p in plain.items() if form.fullmatch(p)]
        for move in fits:
            if found["doubt"] is not None or found["left"] <= 0:
                return
            found["left"] -= 1
            after = {"move": move} | engine.state([s["move"] for s in states[1:]] + [move], fen)
            if after["fen"] not in seen:
                seen.add(after["fen"])
                walk(states + [after])

    walk([engine.state([], fen)])
    return {"states": found["whole"] or found["best"], "doubt": found["doubt"]}


def winning_move(engine, fen, moves, side, depth):
    """Reconstruct the short forcing tree checked by Lean."""
    state = engine.state(moves, fen)
    if not state["moves"]:
        return state["fen"][0] != side
    if depth <= 0:
        return False
    if state["fen"][0] == side:
        return next((m for m in state["moves"] if winning_move(engine,fen,moves+[m],side,depth-1)), False)
    return all(winning_move(engine,fen,moves+[m],side,depth-1) for m in state["moves"])


def clip(gif):
    """Puts a GIF on the clipboard as a file, like a file manager, because browsers let no page copy a GIF."""
    if not gif.startswith(b"GIF89a"):
        raise ValueError("not a GIF")
    # Not in /tmp: programs from snap and flatpak have a /tmp of their own.
    COPIED.write_bytes(gif)
    for screen, command in (("WAYLAND_DISPLAY", ["wl-copy"]), ("DISPLAY", ["xclip", "-selection", "clipboard"])):
        if os.environ.get(screen) and shutil.which(command[0]):
            # It stays in the background until something else is copied, also after Ctrl+C here.
            subprocess.run(command + ["-t", "text/uri-list"], input=f"{COPIED.as_uri()}\r\n".encode(), check=True, timeout=5,
                           stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL, start_new_session=True)
            return
    raise ValueError("needs wl-copy or xclip")


class Puzzles:
    """What library.py makes of the collection, made again when a file has changed, and the stars that somebody gave."""

    def __init__(self):
        self.lock, self.made, self.files = threading.Lock(), None, {}

    def read(self):
        sources = library.sources()
        now = [(file, file.stat().st_mtime_ns) for file in sources]
        if now != self.made:
            self.files, self.made = library.files(sources), now
        return self.files

    def get(self, name):
        with self.lock:
            part = self.read().get(name)
            return part | {"ratings": self.ratings()} if name == "index" else part

    def ratings(self):
        return json.loads(RATINGS.read_text()) if RATINGS.exists() else {}

    def rate(self, fen, stars):
        with self.lock:
            if fen not in {p["fen"] for name, part in self.read().items() if name != "index" for p in part.values()}:
                raise ValueError("no such puzzle")
            ratings = self.ratings() | {fen: min(max(stars, 1), 5)}
            RATINGS.write_text(json.dumps(ratings, indent=1))
            return ratings


class Handler(BaseHTTPRequestHandler):
    def answer(self, code, kind, body):
        self.send_response(code)
        self.send_header("Content-Type", kind)
        self.send_header("Content-Length", str(len(body)))
        self.send_header("Cache-Control", "no-store")
        try:
            self.end_headers()
            self.wfile.write(body)
        except ConnectionError:
            pass  # The page hung up just before, or within its question. Nobody reads this, and nothing is wrong.

    def local(self):
        """Other websites must not reach the engine through the browser."""
        return self.headers.get("Host") in self.server.hosts

    def do_GET(self):
        path = self.path.partition("?")[0]
        if self.local() and path.startswith("/library/"):
            part = self.server.puzzles.get(path[9:-5]) if path.endswith(".json") else None
            return self.answer(404 if part is None else 200, "application/json", json.dumps(part).encode())
        if not self.local() or path not in FILES:
            return self.answer(404, "text/plain", b"not found")
        name, kind = FILES[path]
        if not (HERE / name).exists():
            return self.answer(404, "text/plain", b"not built")
        # The name of a file is no text to translate, so it stands apart from the word before it.
        page = (HERE / name).read_bytes().replace(b"{{OPPONENT}}", self.server.opponent.replace("network ", "network</span> <span>").encode())
        page = page.replace(b"{{CHAMPION}}", b"champion.bin")
        self.answer(200, kind + ("" if kind in ("application/wasm", "application/octet-stream") else "; charset=utf-8"), page)

    def do_POST(self):
        if not self.local() or self.headers.get("Content-Type") != "application/json":
            return self.answer(403, "text/plain", b"forbidden")
        try:
            request = json.loads(self.rfile.read(int(self.headers["Content-Length"])))
            if self.path == "/rate":
                return self.answer(200, "application/json", json.dumps(self.server.puzzles.rate(request["fen"], int(request["stars"]))).encode())
            if self.path == "/clip":
                clip(base64.b64decode(request["gif"], validate=True))
                return self.answer(200, "application/json", b"{}")
            if self.path == "/picture":
                read = diagram.read(request["picture"], self.connection)
                return read and self.answer(200, "application/json", json.dumps(read).encode())
            moves, fen = request["moves"], request.get("fen")
            if fen is not None and not FEN.fullmatch(fen):
                raise ValueError("not a position")
            if self.path == "/line":
                return self.answer(200, "application/json", json.dumps(replay(self.server.rules, fen, moves)).encode())
            if not all(isinstance(m, str) and MOVE.fullmatch(m) for m in moves):
                raise ValueError("not a list of moves")
            if self.path == "/prove":
                if moves or not fen or request["side"] not in ("W","B"):
                    raise ValueError("Check the initial position before playing")
                canonical = self.server.rules.state([],fen)["fen"]
                verdict, nodes = survival.solve(canonical,request["side"])
                if nodes is not None:
                    self.server.proofs[canonical,request["side"]] = verdict,nodes
                result = {"verdict": verdict}
            elif self.path == "/settle":
                result = self.server.prover.settle(self.server.rules.state(moves, fen), min(max(int(request["ms"]), 100), 60000), self.connection)
            elif self.path == "/state":
                result = self.server.rules.state(moves, fen)
            elif self.path == "/go":
                result = self.choose(moves,fen,request)
            else:
                return self.answer(404, "text/plain", b"not found")
            # Nobody reads the answer to a page that hung up during a proof or a search.
            if result is not None:
                self.answer(200, "application/json", json.dumps(result).encode())
        except (ValueError, KeyError, TypeError, subprocess.SubprocessError) as error:
            self.answer(400, "application/json", json.dumps({"error": str(error)}).encode())

    def choose(self, moves, fen, request):
        engine = self.server.rules
        state = engine.state(moves,fen)
        if state["result"] != "*":
            raise ValueError("Game already finished")
        side = state["fen"][0]
        if request.get("verified"):
            root = engine.state([],fen)["fen"]
            verdict,nodes = self.server.proofs[root,side]
            if verdict == "Proven survival":
                for m in state["moves"]:
                    if survival.key(engine.state(moves+[m],fen)["fen"]) in nodes:
                        return {"move":m,"source":"Verified defence"}
                raise ValueError("Outside verified strategy")
            if verdict == "Proven win":
                move = winning_move(engine,fen,moves,side,4-len(moves))
                if not move:
                    raise ValueError("Outside verified win")
                return {"move":move,"source":"Verified win"}
        if request.get("vary") and len(moves)<8:
            book = [m for m in self.server.book.get(state["fen"],[]) if m in state["moves"]]
            if book:
                return {"move":random.choice(book),"source":"Opening book"}
        # An estimate, a deeper search or the answer to a puzzle does not wait for the thought about a move, only for each other.
        engine = self.server.estimates if "nodes" in request else self.server.engine
        depth = min(max(int(request["depth"]),1),60) if request.get("depth") else None
        return engine.go(moves,fen,min(max(int(request["ms"]),10),60000),nodes=int(request.get("nodes",0)) if depth else None,depth=depth,page=self.connection)

    def log_message(self, *_):
        pass


def main():
    p = argparse.ArgumentParser()
    p.add_argument("--port", type=int, default=8640)
    p.add_argument("--network", type=Path, default=SHASHKI / ("nets/champion4.bin" if (SHASHKI / "nets/champion4.bin").exists() else "nets/champion.bin"))
    p.add_argument("--handcrafted", action="store_true", help="without a network")
    p.add_argument("--threads", type=int, default=4)
    p.add_argument("--no-browser", action="store_true")
    a = p.parse_args()

    if not (SHASHKI / "target/release/shashki").exists():
        sys.exit("build the engine first: cd shashki && cargo +1.100.1 build --release")
    options, files = {"Hash": 256, "Threads": a.threads}, {}
    if (SHASHKI / "db").is_dir():
        options["Tables"] = files["tables"] = SHASHKI / "db"
    if not a.handcrafted and not a.network.exists():
        print(f"no network at {a.network}, so the engine uses its hand-written evaluation")
        a.handcrafted = True
    if not a.handcrafted:
        files["network"] = a.network.resolve()
        endings = a.network.with_name(a.network.stem + "-endings.bin")
        if endings.exists():
            files["endings"] = endings.resolve()
        # Champion 6 plays with a second network and settings of its own, as on the website.
        options["Champion" if "endings" in files else "EvalFile"] = files["network"]
    server = ThreadingHTTPServer(("127.0.0.1", a.port), Handler)
    server.hosts = {f"127.0.0.1:{a.port}", f"localhost:{a.port}"}
    server.opponent = "hand-written evaluation" if a.handcrafted else f"network {a.network.name}"
    server.proofs = {}
    server.puzzles = Puzzles()
    server.prover = Prover({name: str(path) for name, path in files.items()})
    book = HERE / "book.json"
    server.book = json.loads(book.read_text()) if book.exists() and not a.handcrafted and a.network.name == "champion4.bin" else {}
    server.engine = Engine(options)
    # The engine answers one question at a time, so while it thinks about a move a proof would wait for its position.
    server.rules = Engine({"Hash": 1})
    # One for each core that this process may use, and two at least: the time of a search is limited too, and one that shares a core ends
    # less deep.
    # Six are enough, because a browser sends at most six questions at a time.
    # Champion 6 spends a limit in nodes by its pace, which stops at depth 1 where only one move is possible.
    cores = len(os.sched_getaffinity(0)) if hasattr(os, "sched_getaffinity") else os.cpu_count() or 2
    server.estimates = Estimates(options | {"Threads": 1, "Hash": 32, "pace": 0}, min(6, max(2, cores)))
    url = f"http://127.0.0.1:{a.port}/"
    print(f"{url}  ({server.opponent}; Ctrl+C ends it)", flush=True)
    if not a.no_browser:
        webbrowser.open(url)
    try:
        server.serve_forever()
    except KeyboardInterrupt:
        pass


if __name__ == "__main__":
    main()
