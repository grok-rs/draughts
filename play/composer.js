// Composes puzzles in the background, for puzzles.js: composer.wasm is made from wasm/composer. It never ends by itself. Now and
// then it tells how many boards it has tried, and the best proved puzzle when there is a better one. Asked without a length it only
// says which types can be wanted: a module that can aim at one has a list of them behind `types`, and `start` takes the
// place of one of them, from 1, as its third number.
const PATIENCE = 25000;  // ms without any proved puzzle after which it begins with other ideas

self.onmessage = async ({data: {seed, shortest, type}}) => {
  try {
    const answer = await fetch("/composer.wasm").catch(() => { throw new Error("The server cannot be reached. Please try again."); });
    if (!answer.ok) throw new Error(answer.status === 404 ? "The composer is not built, see play/README.md." : "The server does not answer.");
    const {start, search, prove, best, types, output, memory} = (await WebAssembly.instantiate(await answer.arrayBuffer())).instance.exports;
    const now = () => performance.now(), read = length => new TextDecoder().decode(new Uint8Array(memory.buffer, output(), length));
    const names = types ? JSON.parse(read(types())) : [], wanted = names.indexOf(type) + 1;
    if (!shortest) return postMessage({types: names});
    let tried = 0, told = "", since = now();
    start(seed, shortest, wanted);
    for (;;) {
      // Half of the time new boards, half of it proofs.
      const a = now(); while (now() - a < 400) { search(1000); tried += 1000; }
      const b = now(); while (now() - b < 400 && prove());
      const length = best(), text = read(length);
      postMessage({tried, puzzle: text && text !== told ? JSON.parse(text) : null});
      told = text;
      if (!length && now() - since > PATIENCE) { start(seed = (seed + 7919) >>> 0, shortest, wanted); since = now(); }
    }
  } catch (error) { postMessage({error: error.message}); }
};
