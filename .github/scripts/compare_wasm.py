# /// script
# requires-python = ">=3.12"
# dependencies = ["wasmtime==51.0.0"]
# ///
"""The website's engine before and after, as JSON for compare.py: uv run --script compare_wasm.py BASE.wasm HEAD.wasm

Every bot answers every position. Then four requests of 25,000 nodes, each in a new instance as on the site, in executed WebAssembly
instructions. That number repeats to the last digit; the time of the same requests in Node differs by 10% from one run to the next.
"""
from wasmtime import Config, Engine, Func, FuncType, Instance, Module, Store, ValType
import json, sys

FENS = ['W:Wa1,c1,e1,g1,b2,d2,f2,h2,a3,c3,e3,g3:Bb6,d6,f6,h6,a7,c7,e7,g7,b8,d8,f8,h8', 'W:Wc3,e3,g3,b4,f4,d2,h2,e1:Ba5,d6,f6,h6,c7,e7,b8,g7',
        'B:Wa3,c3,d2,e3,f2,g3,h4,e1,g1:Ba5,b6,c5,d6,f6,h6,e7,g7,f8', 'B:WKc1,d2,f2,h4,a3:BKe7,a5,g7,h6', 'B:WKe1,Kc3,c1:BKh8,a7', 'W:WKd4,g1,a3:BKh8,b6,a7']
PLENTY = 10**15
config = Config()
config.consume_fuel = True
engine = Engine(config)


def ask(module, name, fen, number):
    """The answer of `run` or `think` in src/lib.rs, and how many instructions it took."""
    store = Store(engine)
    store.set_fuel(PLENTY)
    # Since bots can think longer the module asks for the time, and `think` for a place in `Bot::nodes`: 0 is the usual one.
    clock = [Func(store, FuncType([], [ValType.f64()]), lambda: 0.0) for _ in module.imports]
    wasm, text = Instance(store, module, clock).exports(store), fen.encode()
    memory = wasm['memory']
    memory.write(store, text, wasm['input'](store))
    length = wasm[name](store, len(text), number, *[0] * (len(wasm[name].type(store).params) - 2))
    start = wasm['output'](store)
    return memory.read(store, start, start + length).decode(), PLENTY - store.get_fuel()


modules = [Module.from_file(engine, path) for path in sys.argv[1:3]]
answers = [[ask(module, 'think', fen, bot)[0] for fen in FENS for bot in range(9)] for module in modules]
costs = [sum(ask(module, 'run', fen, 25000)[1] for fen in FENS[:4]) for module in modules]
print(json.dumps(dict(asked=len(answers[0]), other=sum(a != b for a, b in zip(*answers)), costs=costs)))
