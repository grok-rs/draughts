"""Play against the engine in the browser. Runs on this computer only.

    python3 play/play.py [--port 8640] [--network FILE | --handcrafted] [--threads 4] [--no-browser]

The engine knows the rules: the page only shows the moves it lists. /puzzles has combinations to solve, see ../puzzles.
"""

import argparse
import random
import survival
import json
import re
import subprocess
import sys
import threading
import webbrowser
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer
from pathlib import Path

HERE = Path(__file__).resolve().parent
SHASHKI = HERE.parent / "shashki"
PUZZLES = HERE.parent / "puzzles" / "puzzles.json"
RATINGS = PUZZLES.with_name("ratings.json")
FILES = {
    "/openings.json": ("openings.json", "application/json"),
    "/": ("index.html", "text/html"),
    "/puzzles": ("puzzles.html", "text/html"),
    "/board.js": ("board.js", "text/javascript"),
    "/style.css": ("style.css", "text/css"),
}
FEN = re.compile(r"[WB]:W[Ka-h1-8,]*:B[Ka-h1-8,]*")
MOVE = re.compile(r"[a-h][1-8]([-:][a-h][1-8])+")


class Engine:
    def __init__(self, options):
        self.lock = threading.Lock()
        self.process = subprocess.Popen(
            [SHASHKI / "target/release/shashki"], stdin=subprocess.PIPE, stdout=subprocess.PIPE, text=True, bufsize=1
        )
        for name, value in options.items():
            self.send(f"setoption name {name} value {value}")
        self.send("isready")
        self.until("readyok")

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

    def go(self, moves, fen, ms, nodes=None):
        with self.lock:
            self.position(moves, fen)
            self.send(f"go nodes {nodes}" if nodes else f"go movetime {ms}")
            lines = self.until("bestmove")
        answer = {"move": lines[-1].split()[1]}
        infos = [line for line in lines if re.match(r"info depth \d+ score ", line)]
        if infos:
            words = infos[-1].split()
            answer |= {"depth": int(words[2]), "kind": words[4], "score": int(words[5]), "nodes": int(words[7])}
        return answer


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


class Handler(BaseHTTPRequestHandler):
    def answer(self, code, kind, body):
        self.send_response(code)
        self.send_header("Content-Type", kind)
        self.send_header("Content-Length", str(len(body)))
        self.send_header("Cache-Control", "no-store")
        self.end_headers()
        self.wfile.write(body)

    def local(self):
        """Other websites must not reach the engine through the browser."""
        return self.headers.get("Host") in self.server.hosts

    def do_GET(self):
        if not self.local() or self.path not in FILES:
            return self.answer(404, "text/plain", b"not found")
        name, kind = FILES[self.path]
        page = (HERE / name).read_text().replace("{{OPPONENT}}", self.server.opponent)
        self.answer(200, kind + "; charset=utf-8", page.encode())

    def do_POST(self):
        if not self.local() or self.headers.get("Content-Type") != "application/json":
            return self.answer(403, "text/plain", b"forbidden")
        try:
            request = json.loads(self.rfile.read(int(self.headers["Content-Length"])))
            if self.path in ("/list", "/rate"):
                return self.answer(200, "application/json", json.dumps(self.puzzles(request)).encode())
            moves, fen = request["moves"], request.get("fen")
            if fen is not None and not FEN.fullmatch(fen):
                raise ValueError("not a position")
            if not all(isinstance(m, str) and MOVE.fullmatch(m) for m in moves):
                raise ValueError("not a list of moves")
            if self.path == "/prove":
                if moves or not fen or request["side"] not in ("W","B"):
                    raise ValueError("Check the initial position before playing")
                canonical = self.server.engine.state([],fen)["fen"]
                verdict, nodes = survival.solve(canonical,request["side"])
                if nodes is not None:
                    self.server.proofs[canonical,request["side"]] = verdict,nodes
                result = {"verdict": verdict}
            elif self.path == "/state":
                result = self.server.engine.state(moves, fen)
            elif self.path == "/go":
                result = self.choose(moves,fen,request)
            else:
                return self.answer(404, "text/plain", b"not found")
            self.answer(200, "application/json", json.dumps(result).encode())
        except (ValueError, KeyError, TypeError, subprocess.SubprocessError) as error:
            self.answer(400, "application/json", json.dumps({"error": str(error)}).encode())

    def choose(self, moves, fen, request):
        engine = self.server.engine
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
        return engine.go(moves,fen,min(max(int(request["ms"]),10),60000))

    def puzzles(self, request):
        puzzles = json.loads(PUZZLES.read_text()) if PUZZLES.exists() else []
        with self.server.engine.lock:
            ratings = json.loads(RATINGS.read_text()) if RATINGS.exists() else {}
            if self.path == "/list":
                return {"puzzles": puzzles, "ratings": ratings}
            if request["fen"] not in {p["fen"] for p in puzzles}:
                raise ValueError("no such puzzle")
            ratings[request["fen"]] = min(max(int(request["stars"]), 1), 5)
            RATINGS.write_text(json.dumps(ratings, indent=1))
            return ratings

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
    options = {"Hash": 256, "Threads": a.threads}
    if (SHASHKI / "db").is_dir():
        options["Tables"] = SHASHKI / "db"
    if not a.handcrafted and not a.network.exists():
        print(f"no network at {a.network}, so the engine uses its hand-written evaluation")
        a.handcrafted = True
    if not a.handcrafted:
        options["EvalFile"] = a.network.resolve()
    server = ThreadingHTTPServer(("127.0.0.1", a.port), Handler)
    server.hosts = {f"127.0.0.1:{a.port}", f"localhost:{a.port}"}
    server.opponent = "hand-written evaluation" if a.handcrafted else f"network {a.network.name}"
    server.proofs = {}
    book = HERE / "book.json"
    server.book = json.loads(book.read_text()) if book.exists() and not a.handcrafted and a.network.name == "champion4.bin" else {}
    server.engine = Engine(options)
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
