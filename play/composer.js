// Composes puzzles in the background, for puzzles.html: composer.wasm is made from wasm/composer. It never ends by
// itself. Now and then it tells how many boards it has tried, and the best proved puzzle when there is a better one.
const PATIENCE = 25000;  // ms without any proved puzzle after which it begins with other ideas

self.onmessage = async ({data: {seed, shortest}}) => {
  try {
    const answer = await fetch("/composer.wasm");
    if (!answer.ok) throw new Error("The composer is not built, see play/README.md.");
    const {start, search, prove, best, output, memory} = (await WebAssembly.instantiate(await answer.arrayBuffer())).instance.exports;
    const now = () => performance.now();
    let tried = 0, told = "", since = now();
    start(seed, shortest);
    for (;;) {
      // Half of the time new boards, half of it proofs.
      const a = now(); while (now() - a < 400) { search(1000); tried += 1000; }
      const b = now(); while (now() - b < 400 && prove());
      const length = best(), text = new TextDecoder().decode(new Uint8Array(memory.buffer, output(), length));
      postMessage({tried, puzzle: text && text !== told ? JSON.parse(text) : null});
      told = text;
      if (!length && now() - since > PATIENCE) { start(seed = (seed + 7919) >>> 0, shortest); since = now(); }
    }
  } catch (error) { postMessage({error: error.message}); }
};
