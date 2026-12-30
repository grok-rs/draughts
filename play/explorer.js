// Analyses positions in the background, for as long as somebody looks at them: explorer.wasm is made from wasm/explorer, and the two
// networks of the champion are files beside it. The page and this worker say to each other:
//   {type:"analyse", id, fen, moves, lines}  the best `lines` moves after `fen` and `moves`, in the place of what was asked before.
//                                            For a position that it was at last it goes on where it stopped.
//   {type:"lines", lines}                    another number of them, without beginning again
//   {type:"stop"}
//   {type:"loading", loaded, total}          bytes so far; `total` is 0 while nobody knows it
//   {type:"ready", name, table}              the name of the champion, and the MB of the table. Whoever asks before gets his answer after it
//   {type:"info", id, depth, nodes, nps, ms, lines, done}  again and again; the last one has `done`: "solved" when every line leads
//                                            to the end of the game, "deepest" at the largest depth of the engine, "over" when the game
//                                            is over already, "stopped" after a stop. A question that another one replaces gets no last one.
//   {type:"error", id, error}
// A line is {move, kind, score, depth, pv}, best first, for the side to move: `kind` "cp" is a chance, +100 is 73% of the points; "win" has the
// half-moves to the end, below 0 for a loss, and "method" a win that is known but not counted. With at most five pieces that has `plies` too: about
// how long. In the middle of a depth some lines are still from the one before.
// For tests: explorer.js?table=16 for the size of the table, &slices as in a browser that cannot suspend, &plain for the second module.
const ask = new URLSearchParams(location.search), NETWORKS = ["/champion.bin", "/champion-endings.bin"];
// (module (func (result v128) … i8x16.relaxed_swizzle)): valid where the browser has the relaxed vector instructions. The same with
// i8x16.swizzle says whether it has any.
const tiny = (...code) => new Uint8Array([0, 97, 115, 109, 1, 0, 0, 0, 1, 5, 1, 96, 0, 1, 123, 3, 2, 1, 0, 10, 13 + code.length, 1, 11 + code.length, 0, 65, 1, 253, 15, 65, 2, 253, 15, 253, ...code, 11]);
const RELAXED = tiny(128, 2), VECTORS = tiny(14);
// A browser with promises for WebAssembly suspends the search while messages are read. Elsewhere it is cut in slices, in ms. Every
// cut costs about 10,000 positions, so only the first ones are short.
const suspends = "Suspending" in WebAssembly && "promising" in WebAssembly && !ask.has("slices"), FIRST = 60, SLICE = 250, YOUNG = 1000;
const TOLD = 100;  // ms between two reports, and five times as many if only the positions are more

const now = () => performance.now();
const {port1, port2} = new MessageChannel(), turn = () => new Promise(done => { port1.onmessage = done; port2.postMessage(0); });
let task = null, running = null;  // what the page wants now, and what the search is about
let ended = null;                 // the last task if it came to its end by itself
let at = null;                    // the position that the engine is at
let began, before, spent;         // of this run: its start, and the positions and the ms that came before it
let nodes, base, until;           // the positions so far; those before this call of the search, and when it has to end
let state;                        // 0 if the position could not be read, 1 if there is something to find in it, 2 if the game is over
let told, fresh;                  // when the page heard last, and whether there is something that it has not heard
let text, found;                  // what was found last, as it came and read

const report = (done, id = running.id) => {
  const ms = spent + now() - began;
  told = now(); fresh = false;
  postMessage({type: "info", id, depth: found.depth, nodes, nps: Math.round((nodes - before) / Math.max(now() - began, 1) * 1000), ms: Math.round(ms), lines: found.lines, done});
};
function hear(engine, place, length, more) {
  nodes = base + more;
  const news = new TextDecoder().decode(new Uint8Array(engine.memory.buffer, place, length));
  if (news && news !== text) { text = news; found = JSON.parse(news); fresh = true; }
}

function give({memory, input}, bytes) {
  const place = input(bytes.length);  // first of all: the memory may grow for it, and that takes the old buffer away
  new Uint8Array(memory.buffer, place).set(bytes);
}

async function fetched(url, progress) {
  const answer = await fetch(url).catch(() => { throw new Error("The server cannot be reached. Please try again."); });
  if (!answer.ok) throw new Error(answer.status === 404 ? "The analysis is not built, see play/README.md." : "The server does not answer.");
  const parts = [], reader = answer.body.getReader();
  progress(0, +answer.headers.get("Content-Length"));
  for (let part; !(part = await reader.read()).done;) { parts.push(part.value); progress(part.value.length, 0); }
  // The website keeps them packed: its server packs only what it knows to be text.
  const file = new Blob(parts), [a, b] = new Uint8Array(await file.slice(0, 2).arrayBuffer());
  return new Response(a === 0x1f && b === 0x8b ? file.stream().pipeThrough(new DecompressionStream("gzip")) : file).arrayBuffer();
}

// The search finds as much when the table is full many times over, and a small one is a little faster. A phone may end a page that takes much.
const room = () => +ask.get("table") || (/Android|iPhone|iPad|Mobi/.test(navigator.userAgent) || navigator.deviceMemory < 4 ? 64 : 128);

async function load() {
  if (!WebAssembly.validate(VECTORS)) throw new Error("This browser is too old for the analysis.");
  let loaded = 0, total = 0, last = 0;
  const progress = (more, all) => { loaded += more; total += all; if (now() - last > 100) { last = now(); postMessage({type: "loading", loaded, total}); } };
  const module = WebAssembly.validate(RELAXED) && !ask.has("plain") ? "/explorer.wasm" : "/explorer-plain.wasm";
  const [code, ...networks] = await Promise.all([module, ...NETWORKS].map(url => fetched(url, progress)));
  const rest = (place, length, more) => {
    hear(engine, place, length, more);
    if (now() - told > (fresh ? TOLD : 5 * TOLD)) report(false);
    return suspends ? turn().then(() => +(task !== running)) : +(now() >= until);
  };
  const engine = (await WebAssembly.instantiate(code, {page: {now, rest: suspends ? new WebAssembly.Suspending(rest) : rest}})).instance.exports;
  for (const [i, network] of networks.entries()) {
    give(engine, new Uint8Array(network));
    if (!engine.network(i)) throw new Error("The server does not answer.");
  }
  let table = room();
  while (!engine.open(table << 10, 1)) if ((table >>= 1) < 1) throw new Error("There is not enough memory for the analysis.");
  postMessage({type: "ready", name: "{{CHAMPION}}", table});
  return {...engine, analyse: suspends ? WebAssembly.promising(engine.analyse) : engine.analyse};
}
let engine = load();
engine.catch(() => { engine = null; });  // it is said, and tried again, when somebody asks

async function work() {
  const e = await (engine ??= load());
  while (task) {
    running = task; ended = null;
    const key = [running.fen, ...running.moves].join("\n");
    if (key !== at) {
      give(e, new TextEncoder().encode(at = key));
      state = e.position();
      text = ""; found = {depth: 0, lines: []}; spent = nodes = 0;
      told = -TOLD;  // the first answer at once
    }
    began = now(); before = nodes;
    let end = ["not a position", "", "over"][state];
    while (!end && task === running) {
      base = nodes; until = now() + (now() - began < YOUNG ? FIRST : SLICE);
      end = ["", "solved", "deepest"][await e.analyse(running.lines)];
      hear(e, e.output(), e.length(), 0);
      nodes = found.nodes;
      if (!suspends) await turn();
    }
    if (task === running) { ended = task; task = null; }
    if (!state) postMessage({type: "error", id: running.id, error: end});
    else if (!task) report(end || "stopped");
    spent += now() - began;
  }
  running = null;
}

self.onmessage = async ({data}) => {
  const {type, id, fen, moves = [], lines = 3} = data;
  if (type === "analyse") task = {id, fen, moves, lines};
  else if (type === "stop") task = null;
  else if (type === "lines" && (task || ended)) task = {...(task ?? ended), lines};
  if (!task || running) return;
  running = task;  // so that nobody begins a second time while the files are on their way
  try { await work(); }
  catch (error) {
    // Whatever has gone wrong, the next question begins with a new module.
    postMessage({type: "error", id: task?.id, error: error.message});
    task = running = ended = at = engine = null;
  }
};
