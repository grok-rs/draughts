// Analyses positions in the background, for as long as somebody looks at them: explorer.wasm is made from wasm/explorer, and the two
// networks of the champion are files beside it. The page says:
//   {type:"analyse", id, fen, moves, lines, also}  the best `lines` moves after `fen` and `moves`, in the place of what was asked before.
//                                            Also the line of the move `also`, if there is one. A position that was searched before goes on
//                                            where it stopped, whatever came between.
//   {type:"lines", lines}                    another number of them, without beginning again
//   {type:"stop"}                            the end of that question. A game goes on then
//   {type:"game", id, fen, moves}            every position of a game, round after round, each deeper than the one before. It waits while a
//                                            position is asked about, and goes on afterwards. The same game with more moves keeps what is known
//   {type:"stop-game"}
// and hears:
//   {type:"loading", loaded, total}          bytes so far; `total` is 0 while nobody knows it
//   {type:"ready", name, table}              the name of the champion, and the MB of the table. Whoever asks before gets his answer after it
//   {type:"info", id, depth, nodes, nps, ms, at, lines, all, past, done}  again and again; the last one has `done`: "solved" when every line
//                                            leads to the end of the game, "deepest" at the largest depth of the engine, "over" when the game
//                                            is over already, "stopped" after a stop. A question that another one replaces gets no last one.
//   {type:"game", id, round, depth, count, of, ply, nps, place, done}  `count` positions of `of` have the depth of this round, and `ply` is
//                                            the one that was searched. With a `place` it is ready: {depth, nodes, lines, all, past, done}, its
//                                            lines being those of the move that was played and of the best other one. The last message has `done`:
//                                            "solved" when nothing is left to be found, or "stopped". A game that another one replaces gets none.
//   {type:"error", id, error}
// A line is {move, kind, score, depth, pv}, best first, for the side to move: `kind` "cp" is an estimate on the scale of the page for playing,
// which shows score / 100: +100 is an expected result of 73% by the scale of the engine, not a man. Signs.points of symbols.js makes chances of
// it that fit the games of the champion. "win" has the half-moves to the end, below 0 for a loss, and "method" is a win that is known but not
// counted. With at most five pieces that has `plies` too: about how long. In the middle of a depth some lines are still from the one before.
// `all` has {move, kind, score, depth} for every move. Down to depth 8 these are exact, deeper the moves without a line are up to four half-moves
// behind; `most` says that the move is worth so much or less. `past` is [{depth, all}] for each finished depth that this question has not heard
// about, so together they are all of them: see Signs.history. `at` is [so many moves, of so many] that the next depth has behind it.
// For tests: explorer.js?table=16 for the size of the table, &slices as in a browser that cannot suspend, &plain for the second module.
importScripts("/symbols.js");
const ask = new URLSearchParams(location.search), NETWORKS = ["/champion.bin", "/champion-endings.bin"];
// (module (func (result v128) … i8x16.relaxed_swizzle)): valid where the browser has the relaxed vector instructions. The same with
// i8x16.swizzle says whether it has any.
const tiny = (...code) => new Uint8Array([0, 97, 115, 109, 1, 0, 0, 0, 1, 5, 1, 96, 0, 1, 123, 3, 2, 1, 0, 10, 13 + code.length, 1, 11 + code.length, 0, 65, 1, 253, 15, 65, 2, 253, 15, 253, ...code, 11]);
const RELAXED = tiny(128, 2), VECTORS = tiny(14);
// A browser with promises for WebAssembly suspends the search while messages are read. Elsewhere it is cut in slices, in ms. Every
// cut costs about 10,000 positions, so only the first ones are short.
const suspends = "Suspending" in WebAssembly && "promising" in WebAssembly && !ask.has("slices"), FIRST = 60, SLICE = 250, YOUNG = 1000, ASIDE = 120;  // the last for a game: a reader must not wait
const TOLD = 100;  // ms between two reports, and five times as many if only the positions are more
const DEEPEST = 127, FOR_EVERY = 8;
// The depths of a game: after the first round one can see where something happens, and from the second and the third on the signs of
// symbols.js are shown and sure.
const goal = round => Math.min([FOR_EVERY, 13, 16][round - 1] ?? 16 + 2 * (round - 3), DEEPEST);

const now = () => performance.now();
const {port1, port2} = new MessageChannel(), turn = () => new Promise(done => { port1.onmessage = done; port2.postMessage(0); });
let task = null, running = null;  // the question of the page, and what the search is about: that or a position of the game
let ended = null;                 // the last question if it came to its end by itself
let game = null;                  // the game that is looked through
let at = null;                    // the position that the engine is at, as it was given
let began, before, spent;         // of this run: its start, and the positions and the ms that came before it
let nodes, base, until;           // the positions so far; those before this call of the search, and when it has to end
let state;                        // 0 if the position could not be read, 1 if there is something to find in it, 2 if the game is over
let told, fresh;                  // when the page heard last, and whether there is something that it has not heard
let text, found;                  // what was found last, as it came and read
const times = new Map();          // the ms that each position took so far

const wanted = () => task === running || !task && !!running.game && running.game === game;
const read = ({memory}, place, length) => new TextDecoder().decode(new Uint8Array(memory.buffer, place, length));
const speed = () => Math.round((nodes - before) / Math.max(now() - began, 1) * 1000);
// What every move was worth at the depths that `about` has not heard of.
function news(e, about) {
  const length = e.past(about.heard), past = JSON.parse(read(e, e.past_output(), length));
  about.heard = past.at(-1)?.depth ?? about.heard;
  return past;
}
const report = (e, done, about = running) => {
  told = now(); fresh = false;
  const {depth, at, lines, all} = found;
  postMessage({type: "info", id: about.id, depth, nodes, nps: speed(), ms: Math.round(spent + now() - began), at, lines, all, past: news(e, about), done});
};
const tell = (about, more) => {
  told = now(); fresh = false;
  postMessage({type: "game", id: about.id, round: about.round, depth: about.depth, count: about.places.length - about.left.length, of: about.places.length, ...more});
};
function hear(e, place, length, more) {
  nodes = base + more;
  const latest = read(e, place, length);
  if (latest && latest !== text) { text = latest; found = JSON.parse(latest); fresh = true; }
}

function give({memory, input}, bytes) {
  const place = input(bytes.length);  // first of all: the memory may grow for it, and that takes the old buffer away
  new Uint8Array(memory.buffer, place).set(bytes);
}

async function fetched(url, progress) {
  const answer = await fetch(url).catch(() => { throw new Error("The server cannot be reached. Please try again."); });
  if (!answer.ok) throw new Error(answer.status === 404 ? "The analysis is not built, see play/README.md." : "The server does not answer.");
  // The length is that of what was sent, so of a file that the server has packed more comes out than it says, and some come without one:
  // these count when they are there. So there is never more than all of it.
  const parts = [], reader = answer.body.getReader(), length = +answer.headers.get("Content-Length");
  let left = length, size = 0;
  progress(0, length);
  for (let part; !(part = await reader.read()).done;) { parts.push(part.value); size += part.value.length; const more = Math.min(left, part.value.length); left -= more; if (more) progress(more, 0); }
  if (left || !length) progress(left || size, length ? 0 : size);
  // The website keeps them packed: its server packs only what it knows to be text.
  const file = new Blob(parts), [a, b] = new Uint8Array(await file.slice(0, 2).arrayBuffer());
  return new Response(a === 0x1f && b === 0x8b ? file.stream().pipeThrough(new DecompressionStream("gzip")) : file).arrayBuffer();
}

// The search finds as much when the table is full many times over, and a small one is a little faster. A phone may end a page that takes much.
const room = () => +ask.get("table") || (/Android|iPhone|iPad|Mobi/.test(navigator.userAgent) || navigator.deviceMemory < 4 ? 64 : 128);

async function load() {
  if (!WebAssembly.validate(VECTORS) || typeof DecompressionStream === "undefined" || !Array.prototype.toSorted) throw new Error("This browser is too old for the analysis.");
  let loaded = 0, total = 0, last = 0;
  const progress = (more, all) => { loaded += more; total += all; if (now() - last > 100) { last = now(); postMessage({type: "loading", loaded, total}); } };
  const module = WebAssembly.validate(RELAXED) && !ask.has("plain") ? "/explorer.wasm" : "/explorer-plain.wasm";
  const [code, ...networks] = await Promise.all([module, ...NETWORKS].map(url => fetched(url, progress)));
  const rest = (place, length, more) => {
    hear(engine, place, length, more);
    if (running.game) { if (now() - told > 5 * TOLD) tell(running.game, {ply: running.ply, nps: speed(), done: false}); }
    else if (now() - told > (fresh ? TOLD : 5 * TOLD)) report(engine, false);
    return suspends ? turn().then(() => +!wanted()) : +(now() >= until);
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

// The next position of the game. The last ones come first: what is found there is in the table for those before them. From the second round
// on those come first where a sign or the value may still change.
function next() {
  while (game && !game.left.length) {
    const open = game.places.filter(place => !place.done);
    if (!open.length) { tell(game, {done: "solved"}); game = null; break; }
    game.depth = goal(++game.round);
    game.left = open.toSorted((a, b) => b.restless - a.restless || b.ply - a.ply);
  }
  return game && game.left[0];
}
// A depth is behind: what the page gets of it, and how much is open.
function settle(e, place, end) {
  const {game} = place, past = news(e, place), {depth, lines, all = []} = found;
  place.past.push(...past);
  place.restless = Signs.restless(Signs.history(place.past, place.also ?? all[0]?.move));
  if (["solved", "deepest", "over"].includes(end)) place.done = end;
  game.left.shift();
  tell(game, {ply: place.ply, nps: speed(), place: {depth, nodes, lines, all, past, done: place.done}, done: false});
}

async function work() {
  const e = await (engine ??= load());
  while ((running = task ?? next())) {
    if (task) ended = null;
    const {fen, moves, also, game: whole} = running, name = [fen, ...moves].join("\n"), key = also ? `${name}\n\n${also}` : name;
    if (key !== at) {
      give(e, new TextEncoder().encode(at = key));
      state = e.position();
      text = ""; found = {depth: 0, at: [0, 0], lines: [], all: []}; spent = nodes = base = 0;
      if (!state) at = null;
      else if (e.length()) { hear(e, e.output(), e.length(), 0); nodes = found.nodes; spent = times.get(name) ?? 0; }
      if (!whole) told = -TOLD;  // the first answer at once
    }
    began = now(); before = nodes;
    let end = ["not a position", "", "over"][state];
    while (!end && wanted()) {
      base = nodes; until = now() + (whole ? ASIDE : now() - began < YOUNG ? FIRST : SLICE);
      // In the first round of a game every move has its value, which costs little there.
      end = ["", "solved", "deepest", "depth"][await e.analyse(whole ? 1 : running.lines, whole ? whole.depth : DEEPEST, !whole || whole.depth <= FOR_EVERY)];
      hear(e, e.output(), e.length(), 0);
      nodes = found.nodes;
      if (!suspends) await turn();
    }
    if (whole) {
      if (!state) { postMessage({type: "error", id: whole.id, error: end}); if (game === whole) game = null; }
      else if (end && game === whole) settle(e, running, end);
    } else {
      if (task === running) { ended = task; task = null; }
      if (!state) postMessage({type: "error", id: running.id, error: end});
      else if (!task) report(e, end || "stopped");
    }
    spent += now() - began;
    if (state) times.set(name, spent);
  }
}

self.onmessage = async ({data}) => {
  const {type, id, fen, moves = [], lines = 3, also} = data;
  if (type === "analyse") task = {id, fen, moves, lines, also, heard: 0};
  else if (type === "stop") task = null;
  else if (type === "lines" && (task || ended)) task = {...(task ?? ended), lines};
  else if (type === "game") {
    game = {id, round: 0, depth: 0, left: []};
    game.places = [...moves, undefined].map((move, ply) => ({game, ply, fen, moves: moves.slice(0, ply), also: move, heard: 0, past: [], restless: true}));
  } else if (type === "stop-game" && game) { tell(game, {done: "stopped"}); game = null; }
  if (!task && !game || running) return;
  running = task ?? game;
  try { await work(); }
  catch (error) {
    // Whatever has gone wrong, the next question begins with a new module.
    // Its own errors have words for the reader, and those of the browser have not.
    postMessage({type: "error", id: (task ?? game)?.id, error: error.constructor === Error ? error.message
      : error instanceof RangeError ? "There is not enough memory for the analysis." : "The analysis has stopped. Please try again."});
    task = running = ended = at = engine = game = null;
    times.clear();
  }
};
