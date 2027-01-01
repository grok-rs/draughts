"""Does the module think like the engine that the tests of shashki look at? Run after build.py: python3 play/wasm/check-native.py

The evaluation has code of its own for WebAssembly, which no other test runs: a fault there only makes the website play
worse. Here the same requests go to the module and to the same crate built for this machine, where the evaluation is the
portable one. Every answer has to be the same to the last node.
Settings that are wrong on both sides stay unseen there, so the tests of the crate come first: they look at who each bot is.
"""
import ctypes
import json
from pathlib import Path
import subprocess

HERE = Path(__file__).resolve().parent
ROOT = HERE.parents[1]
# The answers of the module: one line for each request.
NODE = '''const {readFileSync} = require("node:fs"), compiled = new WebAssembly.Module(readFileSync(process.argv[1]));
for (const [name, text, ...number] of JSON.parse(readFileSync(0, "utf8"))) {
  const wasm = new WebAssembly.Instance(compiled, {host: {now: () => performance.now()}}).exports, bytes = Buffer.from(text);
  new Uint8Array(wasm.memory.buffer, wasm.input(), bytes.length).set(bytes);
  const length = wasm[name](bytes.length, ...number);  // before the memory is looked at: a search makes it grow
  console.log(JSON.stringify(Buffer.from(wasm.memory.buffer, wasm.output(), length).toString()));
}'''


def main():
    subprocess.run(['cargo', '+1.100.1', 'test', '--locked'], cwd=HERE, check=True)
    subprocess.run(['cargo', '+1.100.1', 'build', '--locked', '--release'], cwd=HERE, check=True)
    library = ctypes.CDLL(str(HERE/'target/release/libchampion.so'))
    library.input.restype = library.output.restype = ctypes.c_void_p
    library.run.restype = library.think.restype = library.explore.restype = ctypes.c_size_t
    library.run.argtypes = [ctypes.c_size_t, ctypes.c_uint32]
    library.think.argtypes = [ctypes.c_size_t, ctypes.c_size_t, ctypes.c_size_t]
    library.explore.argtypes = [ctypes.c_size_t]
    openings = [row[2] for row in json.loads((ROOT/'play/openings.json').read_text())[::20]]
    puzzles = json.loads((ROOT/'puzzles/puzzles.json').read_text())
    # Openings, and puzzles before and in the middle of their solution, where kings appear and few pieces are left.
    positions = openings + ['\n'.join([p['fen'], *p['moves'][:k]]) for p in puzzles for k in (0, len(p['moves']) // 2)]
    requests = [('run', text, 25000) for text in positions] + [('think', text, bot, 0) for bot in range(9) for text in positions[bot::9]]
    requests += [('explore', text) for text in positions[::9]]
    requests += [('run', text, 500000) for text in positions[::len(positions) // 8]]  # these take a second look
    module = HERE/'target/site/private/champion.wasm'
    done = subprocess.run(['node', '-e', NODE, module], input=json.dumps(requests), stdout=subprocess.PIPE, text=True, check=True)
    answered = 0
    for (name, text, *number), line in zip(requests, done.stdout.splitlines(), strict=True):
        ctypes.memmove(library.input(), text.encode(), len(text))
        length = getattr(library, name)(len(text), *number)
        here, there = ctypes.string_at(library.output(), length).decode(), json.loads(line)
        assert here == there, f'{name} {number} {text!r}: {here!r} on this machine, {there!r} in the module'
        answered += bool(here)
    assert answered > len(requests) * .9
    print(f'Passed {answered} answers of the module that are those of the engine built for this machine.')


if __name__ == '__main__':
    main()
