"""Play against the engine in the browser. Runs on this computer only.

    python3 play/play.py [--port 8640] [--network FILE | --handcrafted] [--threads 4] [--no-browser]

The engine knows the rules: the page only shows the moves it lists. /puzzles has combinations to solve, see ../puzzles.
"""

import argparse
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
        self.until("readyok")

    def state(self, moves, fen):
        with self.lock:
            self.position(moves, fen)
            self.send("d")
            lines = self.until("moves:")
        return {"fen": lines[-2], "moves": lines[-1].split()[1:]}

    def go(self, moves, fen, ms):
        with self.lock:
            self.position(moves, fen)
            self.send(f"go movetime {ms}")
            lines = self.until("bestmove")
        answer = {"move": lines[-1].split()[1]}
        infos = [line for line in lines if re.match(r"info depth \d+ score ", line)]
        if infos:
            words = infos[-1].split()
            answer |= {"depth": int(words[2]), "kind": words[4], "score": int(words[5]), "nodes": int(words[7])}
        return answer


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
            if self.path == "/state":
                result = self.server.engine.state(moves, fen)
            elif self.path == "/go":
                result = self.server.engine.go(moves, fen, min(max(int(request["ms"]), 10), 60000))
            else:
                return self.answer(404, "text/plain", b"not found")
            self.answer(200, "application/json", json.dumps(result).encode())
        except (ValueError, KeyError, TypeError) as error:
            self.answer(400, "application/json", json.dumps({"error": str(error)}).encode())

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
    p.add_argument("--network", type=Path, default=SHASHKI / "nets/champion.bin")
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
