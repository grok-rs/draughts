// The page of the analysis. The worker explorer.js looks at one position without an end, or through a whole game; this page keeps what is
// found, for every position by itself, and shows it so that it can be read while it changes. The rules for that are at `learn` and `later`.
// It asks no server: the rules are in rules.js, the signs in symbols.js, and what a line tells in story.js.
const $ = id => document.getElementById(id);
const calm = matchMedia("(prefers-reduced-motion: reduce)");
// What the code writes on the page is kept as a function, so that it can be written again in another language.
const texts = new Map(), write = (el, text = () => "") => { texts.set(el, text); const now = text(); if (el.textContent !== now) el.textContent = now; };
const make = (tag, text = "", kind = "") => { const el = document.createElement(tag); if (kind) el.className = kind; if (text) el.textContent = text; return el; };
const esc = text => text.replace(/[&<"]/g, c => ({"&": "&amp;", "<": "&lt;", '"': "&quot;"})[c]);
const cause = error => error.text?.() ?? T(error.message);

// ---- The game: a tree of {move, parent, children, state, own, sign, comment, next, said}, as in the page for playing. `node` is the position
// on the board; looking around never changes the first line. `own` says that the state is from rules.js and not from the server, and `sign` is
// one that came with the text of a game. `over` is there when the engine says that the game has ended by the rules, as a draw.
let root = START, node = null, below = "W", lines = 3;
let walk = null;    // {at, move, chain, fens, k}: a chain that is being followed. The game stays where it is.
let glance = null;  // {fen, last, sign}: what the pointer rests on
let setup = null;   // {at, tool, first}: the pieces of the position editor while it is open
const grown = (move, parent, state) => ({move, parent, children: [], state, own: true});
function child(n, move) {
  const found = n.children.find(c => c.move === move);
  if (found) return found;
  // The same capture can be written with other fields on its way.
  const fen = Rules.follow(n.state.fen, move);
  return n.children.find(c => Rules.keyOf(c.state.fen) === fen) ?? grown(move, n, Rules.stateOf(fen));
}
const path = n => { const moves = []; for (; n.parent; n = n.parent) moves.unshift(n.move); return moves; };
const firstOf = n => { while (n.parent) n = n.parent; return n; };
const mainline = () => { const all = [firstOf(node)]; while (all.at(-1).children.length) all.push(all.at(-1).children[0]); return all; };
const ply = n => { let i = 0; for (; n.parent; n = n.parent) i++; return i; }, late = () => root[0] === "B" ? 1 : 0;
const number = i => ((i + late()) >> 1) + 1 + ((i + late()) % 2 ? "…" : ".");  // of the move that is played after i half-moves
const named = n => number(ply(n) - 1) + " " + n.move;
const ended = n => n.over || n.state.result !== "*";
const following = n => n.next && n.children.includes(n.next) ? n.next : n.children[0];

// ---- Values. The engine counts for the side to move; everything on this page counts for White, and says so once.
const sideOf = fen => fen[0] === "W" ? 1 : -1;
const flip = v => ({...v, score: -v.score});
const facing = (v, side) => side > 0 ? v : flip(v);
const worth = ({kind, score}) => kind === "win" ? Math.sign(score) * (1e5 - Math.abs(score)) : kind === "method" ? Math.sign(score) * 5e4 + score : score;
// White's part of the bar and the graph: the result to be expected on the scale of the engine, see score.rs.
const share = v => v.kind !== "cp" ? (v.score > 0 ? 1 : 0) : Math.max(.015, Math.min(.985, 1 / (1 + Math.exp(-v.score / 100))));
const comma = text => (lang === "en" ? text : text.replace(".", ",")).replace("-", "−");
// Beyond ten a number says nothing more.
const signed = score => Math.abs(score) >= 1000 ? (score > 0 ? "> +10" : "< −10") : (score > 0 ? "+" : "") + comma((score / 100).toFixed(2));
const reads = v => v.kind === "win" ? T(v.score > 0 ? "White wins in {n} {n|half-move|half-moves}" : "Black wins in {n} {n|half-move|half-moves}", {n: Math.abs(v.score)})
  : v.kind === "method" ? T(v.score > 0 ? "White wins by a known method" : "Black wins by a known method") : signed(v.score);
const short = v => v.kind === "cp" ? signed(v.score) : T(v.score > 0 ? "White wins##value" : "Black wins##value");
// From 1.00 on it is a win for symbols.js, because the champion won most of such games against itself, and from 2.50 on nearly all.
const LEVELS = [40, 100, 250];
function verdict(v) {
  if (v.kind !== "cp") return reads(v);
  const s = v.score, a = Math.abs(s);
  return a < LEVELS[0] ? T("The game is equal") : a < LEVELS[1] ? T(s > 0 ? "White is better" : "Black is better")
    : a < LEVELS[2] ? T(s > 0 ? "White should win" : "Black should win") : T(s > 0 ? "White is winning" : "Black is winning");
}

// ---- What is known of a position, by its text, so that stepping away and back loses nothing.
//   past    [{depth, all}] from depth 1 on, as the worker sends it: for the side to move
//   below   move -> [{depth, kind, score}] what the position after it has shown, where that goes deeper, see `raise`
//   all     move -> its value now, for White                    chains  move -> its moves, that one first
//   answers move -> {answer: its moves} that the engine expected at an earlier depth
//   order   the moves, best first                               turns   [{depth, move}] since when a move is the best
//   fresh   the last change of the best move, until the reader has done something
const known = new Map();
let clock = 0;  // goes up with everything that is learned
function knowledge(n) {
  const fen = Rules.keyOf(n.state.fen);
  if (!known.has(fen)) known.set(fen, {fen, depth: 0, asked: 0, past: [], below: new Map(), all: new Map(), chains: new Map(), answers: new Map(), order: [], turns: [], fresh: null, signs: new Map(), nodes: 0, ms: 0, at: null, done: "", of: 0});
  return known.get(fen);
}
const best = k => k.all.get(k.order[0]);
// A move that is ahead by less than this is not a new best move but an equal one: the older one stays in front, unless the lead lasts for
// a second depth. Without that two equal moves would change places for ever.
const EVEN = 15, FIRST = 6;  // and the depth before which nothing is shown: that takes well under a second
function learn(k, a) {
  k.nodes = Math.max(k.nodes, a.nodes); k.asked = a.depth; k.at = a.at;
  if (a.ms) k.ms = Math.max(k.ms, a.ms);
  // A search that begins again, after the page was loaded again, first repeats what is known. Nobody sees less than was there before.
  if (a.depth < k.depth) return false;
  clock++;
  for (const {move, pv} of a.lines) if (pv?.length) {
    const old = k.chains.get(move);
    if (old?.[1] && old[1] !== pv[1] && k.depth >= 12) { if (!k.answers.has(move)) k.answers.set(move, {}); k.answers.get(move)[old[1]] = old; }
    k.chains.set(move, pv);
  }
  const deeper = a.past.filter(p => p.depth > k.depth);
  for (const p of deeper) step(k, p);
  if (deeper.length) return true;
  // The same depth, and more lines than before: moves of which only the most was known have their value now.
  const last = k.past.at(-1), better = new Map((a.all ?? []).filter(v => v.depth <= k.depth && !v.most).map(v => [v.move, v]));
  if (!last?.all.some(v => v.depth < k.depth || v.most ? better.get(v.move)?.depth > v.depth || v.most && better.has(v.move) : false)) return !!a.done;
  last.all = last.all.map(v => { const b = better.get(v.move); return b && (v.most || b.depth > v.depth) ? b : v; });
  sort(k);
  return true;
}
function step(k, p) {
  const before = k.order[0], leader = k.leader;
  k.past.push(p); k.depth = p.depth;
  sort(k, before, leader);
}
// What every move was worth at each depth. Where the position after a move was searched deeper than the move was here, that counts.
function pastOf(k) {
  if (!k.below.size) return k.past;
  const top = Math.max(k.depth, ...[...k.below.values()].map(list => list.at(-1).depth));
  return Array.from({length: top}, (_, i) => {
    const {all} = k.past[Math.min(i, k.past.length - 1)];
    return {depth: i + 1, all: all.map(v => {
      const deep = k.below.get(v.move)?.findLast(b => b.depth <= i + 1);
      return deep && (deep.depth > v.depth || v.most || i + 1 === top && deep.refutes >= v.depth) ? {...deep, move: v.move} : v;
    })};
  });
}
function sort(k, before = k.order[0], leader = k.leader) {
  const side = sideOf(k.fen), past = k.all;
  k.all = new Map(pastOf(k).at(-1).all.map(({move, ...v}) => [move, facing(v, side)]));
  const value = move => side * worth(k.all.get(move)), exact = move => k.all.get(move).most ? 0 : 1;
  k.order = [...k.all.keys()].sort((x, y) => value(y) - value(x) || exact(y) - exact(x));
  k.leader = k.order[0];
  if (before && k.leader !== before && value(k.leader) - value(before) < EVEN && leader !== k.leader) {
    k.order.splice(k.order.indexOf(before), 1); k.order.unshift(before);
  }
  if (k.order[0] === k.turns.at(-1)?.move) return;
  if (k.turns.at(-1)?.depth === k.depth) k.turns.pop();
  if (k.turns.at(-1)?.move !== k.order[0]) k.turns.push({depth: k.depth, move: k.order[0]});
  // News is only what matters: not the first second, when the best move changes with every depth, and not one of two moves that are worth
  // almost the same. The ruler shows those, too.
  if (before && k.depth >= 10 && value(k.order[0]) - value(before) >= 2 * EVEN) { k.fresh = {depth: k.depth, move: k.order[0], old: before, was: past.get(before)}; k.news = true; }
}
// What is found in a position is also what the move that leads there is worth. So whoever goes along a line, looks deeper there and comes
// back, finds the earlier positions corrected, up to the first one.
const topOf = all => all.filter(v => !v.most).reduce((a, b) => worth(b) > worth(a) ? b : a, all[0]);
const worthOf = (all, depth) => { const {kind, score} = topOf(all); return {kind, score: -score - (kind === "win" ? Math.sign(score) : 0), depth: depth + 1}; };
function raise(n) {
  for (; n.parent; n = n.parent) {
    const k = knowledge(n), up = knowledge(n.parent), old = up.all.get(n.move);
    if (!old || k.depth < 8) return;
    const answer = up.chains.get(n.move)?.[1];
    // It also counts when it refutes the very answer on which the older value stood, however deep that was.
    const refuted = answer && answer !== k.order[0] && k.below.get(answer)?.at(-1).depth;
    const list = k.past.map(({depth, all}) => worthOf(all, depth)), all = pastOf(k).at(-1).all, now = worthOf(all, Math.max(k.depth, Math.min(...all.map(v => v.depth))));
    // One move that was searched deeper says only that the position is worth at least so much, and not that the others are as well known.
    const top = topOf(all), side = sideOf(n.parent.state.fen);
    if (top.depth >= now.depth && worth(now) < side * worth(old)) now.depth = top.depth + 1;
    if (now.depth <= old.depth && up.below.get(n.move)?.at(-1).depth !== now.depth && !(refuted > 0)) return;
    if (refuted) now.refutes = refuted + 1;
    list[list.length - 1] = now;
    const was = up.below.get(n.move)?.at(-1);
    if (was && was.depth === now.depth && was.score === now.score && was.kind === now.kind) return;
    up.below.set(n.move, list);
    if (k.chains.has(k.order[0])) up.chains.set(n.move, [n.move, ...k.chains.get(k.order[0])]);
    clock++; sort(up);
  }
}

// ---- The signs, see symbols.js. `at` is the position before the move.
const KINDS = {"!": "s1", "!!": "s2", "?": "s3", "??": "s4"};
const count = fen => Object.values(pieces(fen)).reduce((sum, p) => sum + (p.king ? 3 : 1), 0);
function judge(at, move) {
  const k = knowledge(at), before = k.signs.get(move);
  if (before?.clock === clock) return before.said;
  if (!k.depth || !k.all.has(move)) return null;
  const history = Signs.history(pastOf(k), move);
  if (!history.length) return null;
  const {depth: top, played, other} = history.at(-1), looked = Signs.looked(history), least = Math.min(...[played, other].map(v => v.kind === "win" ? Infinity : v.depth));
  // One of both was searched deeper by going along it. How long the comparison has held is counted from there.
  if (k.below.size && least < top) looked.since = least - (top - looked.since);
  const said = Signs.signOf({moves: at.state.moves.length, move, played, other, looked, chain: Signs.chain(k.fen, k.chains.get(move) ?? [move]),
    taken: at.move?.includes(":") ? count(at.parent.state.fen) - count(at.state.fen) : 0, planned: planned(at, move)}, before?.said);
  said.wrong = looked.wrong; said.history = history;
  k.signs.set(move, {clock, said});
  return said;
}
// The sign of the combination to which the move belongs: it was foreseen when that began.
function planned(at, move) {
  const way = [move];
  let sign = "";
  for (let n = at; n.parent && way.length < 40; ) {
    way.unshift(n.move); n = n.parent;
    if (way.length % 2 === 0) continue;
    const chain = knowledge(n).chains.get(way[0]);
    if (chain?.length >= way.length && way.every((m, i) => m === chain[i]) && judge(n, way[0])?.sign.includes("!")) sign = judge(n, way[0]).sign;
    if (sign === "!!") break;
  }
  return sign;
}
// What is shown of it: {sign, kind, why}, or null. A sign that came with the game stands where the engine has none.
function signAt(at, move, given = "") {
  const said = judge(at, move);
  if (said?.sign && said.state !== "wait") return {sign: said.sign, kind: KINDS[said.sign] + (said.state === "likely" ? " likely" : ""), why: because(at, move, said)};
  return given ? {sign: given, given: true, kind: (KINDS[given] ?? "s0") + " given", why: T("This sign came with the game.")} : null;
}
const signOn = n => n.parent && signAt(n.parent, n.move, n.sign);
const badge = ({sign, kind}) => make("i", sign, kind);
// Why a sign stands there, in a sentence or three.
function because(at, move, {sign, why, wrong, history}) {
  const cost = sign[0] === "!" && !why.some(([text]) => text.startsWith("Gives")) ? price(at, move) : [];
  const out = why.map(([text, values]) => {
    if (text !== "At first it looks like an error") return T(text, values) + ".";
    // The worst it looked in the four depths before: at the last of them it may already have been on its way up.
    const seen = history.filter(h => h.depth <= wrong && h.depth > wrong - 4).map(h => h.played).reduce((a, b) => worth(b) < worth(a) ? b : a);
    return T("Up to depth {depth} it looked worse: {value}.", {depth: "" + wrong, value: reads(facing(seen, sideOf(at.state.fen)))});
  });
  return [out[0], ...cost, ...out.slice(1)].filter(Boolean).join(" ");
}
// What the move costs later on: symbols.js looks only at the captures with which a line begins. Also where the engine has expected another
// answer before, if that takes more: the player at the board may well take.
function price(at, move) {
  const k = knowledge(at), i = ply(at), lost = s => s ? s.gives.men + 3 * s.gives.kings : 0;
  const first = chain => Story.strikes(Story.stepsOf(k.fen, chain.slice(0, 14))).find(s => !s.even && lost(s) && s.takes.men + s.takes.kings);
  const now = k.chains.get(move) ?? [move], here = first(now), out = [];
  if (here) out.push(T("{what} ({move}).", {move: number(i + here.from) + " " + now[here.from], what: Story.tell(here)}));
  const [other] = Object.values(k.answers.get(move) ?? {}).filter(chain => chain[1] !== now[1]).map(chain => ({chain, s: first(chain)})).filter(({s}) => lost(s) > lost(here)).sort((a, b) => lost(b.s) - lost(a.s));
  if (other) out.push(T("{what}, if {move}.", {move: number(i + 1) + " " + other.chain[1], what: Story.tell(other.s)}));
  return out;
}

// ---- The engine: one worker. The position on the board comes first, and a whole game goes on when nobody asks about one.
const engine = {worker: null, got: null, trouble: null, on: false, busy: false, id: 0, n: null, asleep: false, rested: false};
const game = {on: false, id: 0, sent: "", nodes: [], round: 0, depth: 0, count: 0, of: 0, over: false, begun: false};
function start() {
  if (engine.worker) return true;
  if (typeof WebAssembly === "undefined" || typeof Worker === "undefined") { fail("This browser is too old for the analysis."); return false; }
  // The settings of explorer.js for tests can stand in the address of the page.
  const here = new URLSearchParams(location.search), asked = new URLSearchParams(["table", "slices", "plain"].filter(name => here.has(name)).map(name => [name, here.get(name)]));
  engine.got = {loaded: 0, total: 0};
  engine.worker = new Worker("/explorer.js" + (asked.size ? "?" + asked : ""));
  engine.worker.onmessage = ({data}) => hear(data);
  // The script itself did not come, or could not begin.
  engine.worker.onerror = event => { event.preventDefault(); drop(); fail("The server cannot be reached. Please try again."); };
  return true;
}
function drop() { engine.worker?.terminate(); Object.assign(engine, {worker: null, busy: false}); game.sent = ""; }
function fail(text) { engine.trouble = text; engine.got = null; engine.busy = false; game.sent = ""; paint(); }
function hear(data) {
  if (data.type === "loading") { engine.got = data; drive(); }
  else if (data.type === "ready") { engine.got = null; paint(); }
  else if (data.type === "error" && (data.id === engine.id || data.id === game.id || data.id === undefined)) { fail(data.error); if (!navigator.onLine) announce(cause({message: data.error})); }
  else if (data.type === "info" && data.id === engine.id) {
    const n = engine.n, k = knowledge(n), more = learn(k, data);
    engine.got = null;
    if (more) raise(n);
    if (data.done && data.done !== "stopped") {
      engine.busy = false;
      if (data.done === "over") n.over = true; else { k.done = data.done; k.of = data.lines.length; }
      return later(true);
    }
    more ? later(k.news) : pulse();
  } else if (data.type === "game" && data.id === game.id) {
    Object.assign(game, {round: data.round, depth: data.depth, count: data.count, of: data.of});
    engine.got = null;
    if (data.place) {
      const n = game.nodes[data.ply], k = knowledge(n);
      if (data.place.done === "over") n.over = n.state.result === "*";
      if (learn(k, data.place)) raise(n);
    }
    if (data.done === "solved") { game.on = false; game.over = true; announce(T("The whole game is analysed.")); }
    later();
  }
}
const resting = k => k.done === "deepest" || k.done === "solved" && k.of >= Math.min(lines, k.all.size);
const halt = () => { if (engine.busy) engine.worker?.postMessage({type: "stop"}); engine.busy = false; };
// Points the engine at what it has to do now.
function aim() {
  if (engine.asleep || engine.trouble || !engine.on && !game.on) return void (engine.worker && (halt(), endGame()));
  if (!start()) return;
  // The game first: it waits as long as somebody asks about a position.
  if (!game.on) endGame();
  else {
    const nodes = mainline(), moves = path(nodes.at(-1)), text = [root, ...moves].join(" ");
    if (game.sent !== text) {
      Object.assign(game, {id: ++engine.ids, sent: text, nodes, begun: true, over: false, count: 0, of: nodes.length});
      engine.worker.postMessage({type: "game", id: game.id, fen: root, moves});
    }
  }
  const k = knowledge(node);
  if (!engine.on || ended(node) || resting(k)) return halt();
  // The move that was played gets a line as well, so that its sign comes as early as the others.
  const also = following(node)?.move, about = [root, ...path(node), also].join(" ");
  if (engine.busy && engine.about === about) return;
  Object.assign(engine, {id: ++engine.ids, n: node, busy: true, about});
  engine.worker.postMessage({type: "analyse", id: engine.id, fen: root, moves: path(node), lines, also});
}
engine.ids = 0;
function endGame() { if (game.sent) engine.worker?.postMessage({type: "stop-game"}); game.sent = ""; }
function analyse(on) { engine.on = on; engine.trouble = null; engine.rested = false; aim(); render(); }
function analyseGame(on) { game.on = on; engine.trouble = null; if (on) { engine.on = false; $("tale").open = true; } aim(); render(); }
document.addEventListener("visibilitychange", () => {
  if (document.hidden) hold();
  if (document.hidden && $("hidden").checked || document.hidden === engine.asleep) return;
  engine.asleep = document.hidden;
  if (engine.on || game.on) engine.rested = true;
  aim(); titled(); if (!document.hidden) render();
});
// A connection that was lost comes back by itself, and so does the analysis.
addEventListener("online", () => { if (engine.trouble && (engine.on || game.on)) { engine.trouble = null; aim(); render(); } });
$("retry").onclick = () => { drop(); engine.on ||= !game.on; engine.trouble = null; aim(); render(); };

// ---- When something is drawn. New results wait until half a second has passed since the last ones, so that a sentence can be read, and
// what the pointer or the focus is on does not move at all: it is brought up to date when they leave.
let timer = 0, painted = 0;
const PACE = 500;
function later(now) {
  if (now) { clearTimeout(timer); timer = 0; return paint(); }
  timer ||= setTimeout(() => { timer = 0; paint(); }, Math.max(0, painted + PACE - performance.now()));
}
// Between two depths only the counter goes on, once a second, and the open field at the end of the ruler fills.
let pulsed = 0;
function pulse() {
  if (performance.now() - pulsed < 1000) return;
  pulsed = performance.now(); drive();
  const k = knowledge(node), part = $("ruler").querySelector(".part"), open = $("ruler").querySelector(".open");
  if (part && k.at?.[1] && k.asked === k.depth) part.style.width = (open.getAttribute("width") - 2) * k.at[0] / k.at[1] + "px";
}
let held = false;
function keepStill(on) { if (held === on) return; held = on; $("lines").classList.toggle("held", on); if (!on) paint(); }
function paint() { painted = performance.now(); if (setup) return drive(); seal(); answer(); bar(); chains(); ruler(); arrows(); graph(); tree(); moments(); tale(); drive(); titled(); }
function render() { write($("told")); show(); paint(); walked(); $("note").value = node.comment || ""; }

// The board: what the pointer rests on, or the chain that is followed, or the game.
class Bench extends Table {
  slide(before, move) { if (!glance && !this.jump && !setup) super.slide(before, move); }
}
const board = new Bench($("board"), move => {
  if (walk) keep(walk.k + 1, true);  // a move made on the board of a chain goes on from there
  go(child(node, move));
});
board.unsure = square => write($("told"), () => T("Several captures end on {square}. Show the way square by square.", {square}));
const onBoard = () => glance ?? (walk ? {fen: walk.fens[walk.k], last: walk.chain[walk.k]} : {fen: node.state.fen, last: node.move});
function show() {
  if (setup) { board.show({fen: placed(), below}); $("frame").className = "setting"; return; }
  const here = onBoard(), legal = glance || !walk && ended(node) ? [] : walk ? Rules.stateOf(here.fen).moves : node.state.moves;
  if (board.now?.fen !== here.fen || board.now.below !== below || board.now.last !== here.last || board.now.legal.length !== legal.length) board.show({fen: here.fen, last: here.last, below, legal});
  $("frame").className = glance ? "glance" : walk ? "walking" : "";
  seal(here);
}
// The sign of the move that was just made, on its piece. It can come or change later than the move.
function seal(here = onBoard()) {
  const s = glance ? glance.sign : walk ? walk.k ? null : signAt(node, walk.move) : signOn(node), to = here.last?.slice(-2);
  $("seal").hidden = !s || !to || !!setup;
  if ($("seal").hidden) return;
  let x = to.charCodeAt(0) - 97, y = 8 - to[1];
  if (below === "B") { x = 7 - x; y = 7 - y; }
  Object.assign($("seal"), {textContent: s.sign, className: s.kind}); $("seal").style.left = 12.5 * (x + 1) + "%"; $("seal").style.top = 12.5 * y + "%";
  $("seal").classList.toggle("edge", x === 7);
}
const look = here => { if (setup || glance?.fen === here?.fen && glance?.last === here?.last) return; glance = here; show(); arrows(); };
function go(n) {
  if (!n) return;
  if (n.parent && !n.parent.children.includes(n)) n.parent.children.push(n);
  if (n.parent) n.parent.next = n;
  if (n !== node) knowledge(node).fresh = null;
  node = n; walk = glance = null; stopFilm(); held = false; engine.rested = false;
  aim(); render(); spoken(n);
}
// For a screen reader: where the board is now. What the engine finds is told only when it changes, see `answer`.
function spoken(n) {
  const k = knowledge(n), v = best(k), s = signOn(n);
  announce([n.parent ? named(n) + (s?.sign ?? "") : T("First position"), v && k.depth >= FIRST ? verdict(v) + ", " + k.order[0] : ""].filter(Boolean).join(". "));
  k.said = v && k.depth >= 10 ? verdict(v) + k.order[0] : "";
}

// ---- The answer in words.
const announce = text => write($("aloud"), () => text);
function answer() {
  const k = knowledge(node), {result} = node.state, first = best(k), {trouble} = engine;
  $("answer").classList.toggle("fresh", !!k.fresh && !ended(node)); $("help").hidden = !trouble;
  $("answer").classList.toggle("bad", !!trouble); $("drive").hidden = !!trouble;
  if (trouble) {
    write($("verdict"), () => T("The analysis does not run"));
    return write($("why"), () => [cause({message: trouble}), T("The board, the moves and what was found stay as they are.")].join(" "));
  }
  if (ended(node)) { write($("verdict"), () => result === "*" ? T("Draw") : T(result)); return write($("why"), () => T("The game is over.") + (result === "*" ? " " + T("It is a draw by the rules.") : "")); }
  if (!first || k.depth < FIRST) {
    write($("verdict"), () => engine.on && !engine.got ? T("First look…") : T("Analysis"));
    return write($("why"), () => engine.got ? T("The engine comes to your browser once, about 8 MB. After that it starts at once.")
      : engine.on ? "" : T("Shows the best lines from this position and looks deeper and deeper until you stop it. It runs on your own device; the first time it fetches about 8 MB."));
  }
  const move = k.order[0], s = signAt(node, move), says = [verdict(first), number(ply(node)), move, s?.sign, s?.kind].join(" ");
  // A button that is made anew between press and release is no click, so it is made only when it says something else.
  if ($("verdict").dataset.says !== says || texts.has($("verdict"))) {
    $("verdict").dataset.says = says;
    texts.delete($("verdict"));  // relabel() draws it again with everything else
    $("verdict").replaceChildren(make("span", verdict(first)), " ", chip(move, s));
  }
  write($("why"), () => {
    const out = [], said = judge(node, move);
    if (k.fresh) out.push(T("New best move at depth {depth}: {move} instead of {old}.", {move: k.fresh.move, old: k.fresh.old, depth: "" + k.fresh.depth}));
    else if (k.done === "solved") out.push(T("Solved: the win is counted to its end."));
    else if (k.done === "deepest") out.push(T("The largest depth is reached, {n} half-moves: there is nothing left to look for.", {n: k.depth}));
    if (said?.why.length && said.state !== "wait") out.push(because(node, move, said));
    else if (k.all.size === 1) out.push(T("The only possible move."));
    else {
      const next = k.order[1], v = k.all.get(next), same = k.order.filter(m => Math.abs(worth(k.all.get(m)) - worth(first)) < EVEN).length;
      if (first.kind !== "cp" && k.done !== "solved") out.push(T("Found by the search."));
      else if (first.kind !== "cp") out.push();
      else if (same > 2) out.push(T("{n} {n|move is|moves are} equally good.", {n: same}));
      else if (same === 2) out.push(T("{move} is just as good.", {move: next}));
      else out.push(T("The next best is {move}: {value}.", {move: next, value: (v.most ? sideOf(k.fen) > 0 ? "≤ " : "≥ " : "") + reads(v)}));
    }
    if (!k.fresh && k.turns.length > 1 && k.turns.at(-1).depth > FIRST) out.push(T("Best since depth {depth}.", {depth: "" + k.turns.at(-1).depth}));
    return out.join(" ");
  });
  // Said aloud is only another best move or another verdict, once it has stayed for two seconds: in the first ones it changes with every depth.
  const now = verdict(first) + move, news = k.depth >= 10 && k.said !== now && (k.news || k.done || !k.said || !k.said.startsWith(verdict(first)));
  if (news) {
    k.said = now; clearTimeout(speech);
    speech = setTimeout(at => { if (at === node && !walk && !engine.trouble) announce(`${$("verdict").innerText.replace(/\s+/g, " ")}. ${$("why").textContent}`); }, 2000, node);
  }
  k.news = false;
}
let speech = 0;
function titled() {
  const k = knowledge(node), move = k.order[0], idle = engine.asleep && (engine.on || game.on);
  document.title = (idle ? T("Paused") + " · " : "") + (move && k.depth >= FIRST && !ended(node) ? `${number(ply(node))} ${move}${signAt(node, move)?.sign ?? ""} ${short(best(k))}` : T("Analysis: Russian draughts"));
}
// The best move beside the verdict. A click walks along it.
function chip(move, s) {
  const b = make("button", number(ply(node)) + " " + move, "chip");
  if (s) b.append(badge(s));
  b.onclick = () => stroll(move, 0);
  return b;
}
const megabytes = bytes => comma((bytes / 1e6).toFixed(1));
function drive() {
  const k = knowledge(node), {got, on} = engine, b = $("go"), rests = resting(k) && !ended(node);
  b.disabled = !!got || ended(node) || rests || !!setup;
  b.classList.toggle("on", on && !b.disabled); b.classList.toggle("fetching", !!got); b.classList.toggle("solved", rests); b.style.setProperty("--got", got?.total ? Math.min(1, got.loaded / got.total) : got ? 0 : 1);
  write(b, () => got ? got.total ? T("Fetching: {n} of {all} MB", {n: megabytes(got.loaded), all: megabytes(got.total)}) : T("Fetching…") : rests ? k.done === "solved" ? T("Solved") : T("Finished")
    : on ? T("Stop") : k.depth ? T("Go on") : T("Analyse"));
  write($("depth"), () => k.depth ? T("Depth {depth}", {depth: "" + k.depth}) : "");
  write($("speed"), () => {
    if (!k.depth) return engine.rested && on ? T("rested while the tab was hidden") : "";
    const many = new Intl.NumberFormat(lang === "en" ? "en" : LOCALES[lang], {notation: "compact", maximumFractionDigits: 1}).format(k.nodes), s = Math.round(k.ms / 1000);
    const out = [s ? T("{n} positions in {time}", {n: many, time: (s / 60 | 0) + ":" + String(s % 60).padStart(2, "0")}) : T("{n} positions##count", {n: many})];
    if (on && k.asked < k.depth && engine.busy) out.push(T("catching up: depth {depth}", {depth: "" + k.asked}));
    else if (on && engine.rested) out.push(T("rested while the tab was hidden"));
    else if (!on && game.on) out.push(T("the engine is on the whole game"));
    return out.join(", ");
  });
  document.body.classList.toggle("thinking", engine.busy && !got && !engine.asleep);
  const all = node.state.moves.length;
  $("fewer").disabled = lines < 2; $("more").disabled = $("every").disabled = lines >= all;
  write($("many"), () => "" + Math.min(lines, all || 1));
}

// ---- The bar beside the board: whoever sits below has the lower part.
const under = part => below === "W" ? part : 1 - part;
const outcome = n => n.state.result === "White wins" ? {kind: "win", score: 1} : n.state.result === "Black wins" ? {kind: "win", score: -1} : n.over || n.state.result !== "*" ? {kind: "cp", score: 0} : null;
const valueAt = (n, least) => outcome(n) ?? (knowledge(n).depth >= least ? best(knowledge(n)) : null);
function bar() {
  const v = valueAt(node, FIRST), part = v ? share(v) : .5, el = $("value"), k = knowledge(node);
  el.classList.toggle("none", !v); el.classList.toggle("black", below === "B");
  el.style.setProperty("--part", under(part)); el.style.setProperty("--white", part);
  write($("figure"), () => !v ? "" : v.kind === "cp" ? signed(v.score) : v.kind === "win" && Math.abs(v.score) > 1 ? "" + Math.abs(v.score) : "●");
  $("figure").className = (v && under(part) >= .5 ? "low" : "high") + (part >= .5 ? " onwhite" : " onblack");
  const was = k.fresh?.was;
  $("ghost").hidden = !was; if (was) el.style.setProperty("--was", under(share(was)));
  el.setAttribute("aria-label", v ? T("Value: {value}. A plus is good for White.", {value: reads(v)}) : T("No value yet"));
}

// ---- The lines. A row belongs to a move and keeps its element, so it can be seen going up or down.
const rows = new Map();
let strolled = false;  // whoever has walked along a line once needs no hint any more
function chains() {
  const k = knowledge(node), box = $("lines"), size = Math.min(lines, node.state.moves.length), none = k.depth < FIRST || ended(node);
  box.style.setProperty("--count", size); box.classList.toggle("many", size > 4);
  if (box.of !== k || none && box.children.length !== size) { rows.clear(); box.replaceChildren(); box.of = k; held = false; box.classList.remove("held"); }
  write($("hint"), () => held && !none ? T("New results wait while you point here.") : none || strolled ? "" : matchMedia("(hover:hover)").matches ? T("Point at a move to see it, click to walk along the line.") : T("Tap a move to walk along the line."));
  if (held) return;
  // Empty rows show where the lines will come, and keep the room for them.
  if (none) { if (!box.children.length && !ended(node)) for (let i = 0; i < size; i++) { const li = row(""); li.classList.add("blank"); li.children[0].textContent = i + 1; li.setAttribute("aria-hidden", "true"); box.append(li); } return; }
  for (const li of box.querySelectorAll(".blank")) li.remove();
  const shown = k.order.slice(0, size);
  if (walk && !shown.includes(walk.move)) shown[shown.length - 1] = walk.move;
  const from = new Map([...rows].map(([move, li]) => [move, li.offsetTop]));
  for (const [move, li] of rows) if (!shown.includes(move)) { li.remove(); rows.delete(move); }
  shown.forEach((move, i) => {
    let li = rows.get(move);
    if (!li) { li = row(move); rows.set(move, li); }
    fill(li, k, move, i);
    if (box.children[i] !== li) box.insertBefore(li, box.children[i] ?? null);
  });
  for (const li of rows.values()) if (li.check) { li.check = false; li.classList.toggle("long", li.children[2].scrollHeight > li.children[2].clientHeight + 4); }
  if (walk) { const b = rows.get(walk.move)?.querySelector("[aria-current]"), c = b?.closest(".chain"); if (b) { const y = b.offsetTop, h = b.offsetHeight; if (y < c.scrollTop || y + h > c.scrollTop + c.clientHeight) c.scrollTop = y - h; } }
  if (!calm.matches && from.size) for (const [move, li] of rows) {
    const y = from.get(move), now = li.offsetTop;
    if (y === undefined) li.animate([{transform: "translateY(18px)", opacity: 0}, {transform: "none", opacity: 1}], {duration: 420, easing: "ease-out"});
    else if (y !== now) li.animate([{transform: `translateY(${y - now}px)`}, {transform: "none"}], {duration: 520, easing: "cubic-bezier(.3,.1,.2,1)"});
  }
}
function row(move) {
  const li = make("li", "", "line");
  li.move = move;
  li.append(make("span", "", "rank"), make("div", "", "val"), make("div", "", "chain"), make("p", "", "reason"));
  li.children[1].append(make("b"), make("small"));
  return li;
}
function fill(li, k, move, i) {
  const v = k.all.get(move), [rank, val, chain, reason] = li.children, s = signAt(node, move), on = walk?.move === move, bad = i > 0 && s?.sign[0] === "?";
  li.classList.toggle("best", i === 0); li.classList.toggle("fresh", k.fresh?.move === move); li.classList.toggle("walked", on); li.classList.toggle("told", bad && !on);
  rank.textContent = i + 1;
  reason.textContent = bad ? s.why : ""; reason.className = "reason " + (bad ? s.kind : ""); li.title = lines > 4 && s ? s.why : "";
  val.className = "val " + (v.kind === "cp" ? "" : v.score > 0 ? "white" : "black");
  val.title = reads(v) + (v.kind === "cp" ? " " + T("(a plus is good for White)") : "");
  val.children[0].textContent = v.kind === "cp" ? (v.most ? sideOf(k.fen) > 0 ? "≤ " : "≥ " : "") + signed(v.score) : T("wins##value");
  val.children[1].textContent = v.kind === "win" ? T("in {n}##half-moves", {n: "" + Math.abs(v.score)}) : T("depth {depth}##line", {depth: "" + v.depth});
  // The chain that somebody follows stays as it was.
  const moves = on ? walk.chain : k.chains.get(move) ?? [move], text = [...moves, s?.sign, s?.kind, bad, on, lang].join(" ");
  if (li.text !== text) {
    li.text = text;
    const at = ply(node), out = [];
    moves.forEach((m, n) => {
      const white = (at + n + late()) % 2 === 0, b = make("button", m, "mv"), pair = make("span", "", "nb");
      b.value = n; b.tabIndex = n ? -1 : 0;
      if (!n && s) b.append(badge(s));
      if (white || !n) pair.append(make("span", number(at + n), "no"));
      pair.append(b); out.push(pair, " ");
    });
    chain.replaceChildren(...out); chain.scrollTop = 0;
    li.check = true;  // whether it is cut off can be seen only when it stands in the page
  }
  for (const b of li.querySelectorAll(".mv")) { if (on && +b.value === walk.k) b.setAttribute("aria-current", "true"); else b.removeAttribute("aria-current"); }
}
const fensOf = (fen, chain) => { const out = []; for (const m of chain) { fen = Rules.follow(fen, m); if (!fen) break; out.push(fen); } return out; };
const chainOf = move => walk?.move === move ? walk.chain : knowledge(node).chains.get(move) ?? [move];
{
  const box = $("lines"), at = e => { const b = e.target.closest?.(".mv"); return b && {move: b.closest("li").move, n: +b.value}; };
  const glimpse = a => { const chain = chainOf(a.move), fens = fensOf(node.state.fen, chain.slice(0, a.n + 1)); look({fen: fens[a.n], last: chain[a.n], sign: a.n ? null : signAt(node, a.move)}); };
  box.addEventListener("pointerover", e => { if (e.pointerType !== "mouse") return; keepStill(true); const a = at(e); a ? glimpse(a) : look(null); shine(e.target.closest("li")?.move); });
  box.addEventListener("pointerleave", e => { shine(); if (e.pointerType !== "mouse") return; look(null); if (!box.contains(document.activeElement) || !document.activeElement.matches(":focus-visible")) keepStill(false); });
  box.addEventListener("focusin", e => { if (e.target.matches(":focus-visible")) keepStill(true); });
  box.addEventListener("focusout", e => { if (!box.contains(e.relatedTarget) && !box.matches(":hover")) keepStill(false); });
  box.addEventListener("click", e => { const a = at(e); if (a) stroll(a.move, a.n, true); });
}

// ---- Walking along a chain. The game waits where it is, and the search goes on for the game's position.
function stroll(move, k = 0, clicked) {
  if (setup) return;
  const chain = chainOf(move), fens = fensOf(node.state.fen, chain);
  walk = {move, chain: chain.slice(0, fens.length), fens, k: Math.min(k, fens.length - 1)}; glance = null; knowledge(node).fresh = null;
  if (!clicked) stopFilm();
  strolled = true;
  strode();
}
// The rows that wait under the pointer are still drawn for a step of the reader's own.
function strode() { show(); walked(); arrows(); bar(); answer(); const was = held; held = false; chains(); held = was; moments(); announce(number(ply(node) + walk.k) + " " + walk.chain[walk.k]); }
function stride(by) {
  if (by < 0 && walk.k === 0) return leave();
  walk.k = Math.max(0, Math.min(walk.chain.length - 1, walk.k + by)); glance = null;
  strode();
}
function leave() { walk = glance = null; stopFilm(); held = false; show(); walked(); paint(); }
function walked() {
  $("walk").hidden = !walk || !!setup; document.body.classList.toggle("walks", !!walk);
  steps();
  if (!walk) return;
  const at = ply(node), {k: n, chain, move} = walk, i = knowledge(node).order.indexOf(move) + 1;
  write($("where"), () => T("Line {i}, move {n} of {all}: {move}. The game waits.", {i: "" + i, n: "" + (n + 1), all: "" + chain.length, move: number(at + n) + " " + chain[n]}));
  write($("film"), () => filming ? T("Pause") : T("Show the moves"));
}
let filming = 0;
function stopFilm() { clearInterval(filming); filming = 0; }
$("film").onclick = () => {
  if (filming) { stopFilm(); return walked(); }
  if (walk.k === walk.chain.length - 1) { walk.k = 0; show(); }
  filming = setInterval(() => { if (!walk || walk.k >= walk.chain.length - 1) { stopFilm(); return walk && walked(); } stride(1); }, 950);
  walked();
};
// Puts the chain into the game as a variation, up to and with its n-th move, and stays or goes there.
function keep(n = walk.chain.length, away = false) {
  let to = node;
  for (const move of walk.chain.slice(0, n)) { const next = child(to, move); if (!to.children.includes(next)) to.children.push(next); to = next; }
  const name = number(ply(node)) + " " + walk.move, told = () => T("Kept as a variation: {move}", {move: name});
  if (away) { walk = null; go(to); } else { aim(); tree(); write($("told"), told); write($("where"), told); }
}
const lineText = (from, chain, sign = "") => chain.map((m, n) => ((from + n + late()) % 2 === 0 || !n ? number(from + n).replace("…", "...") + " " : "") + m + (n ? "" : sign)).join(" ");
async function copy(text, told) {
  try { await navigator.clipboard.writeText(text); write($("told"), told); if (walk) write($("where"), told); }
  catch { $("bringing").open = true; $("paste").value = text; $("paste").select(); write($("told"), () => T("The browser did not allow copying. The text is selected above.")); }
}
$("playto").onclick = () => keep(walk.k + 1, true);
$("keepline").onclick = () => keep();
$("copyline").onclick = () => copy(lineText(ply(node), walk.chain, signAt(node, walk.move)?.sign), () => T("Line copied."));
$("leave").onclick = leave;

// ---- The key moments of the line that is followed, or of the best one: small boards, only for who wants them.
const FORESEEN = 24;  // the end of a longer chain is close to a guess
function moments() {
  const box = $("strip"), k = knowledge(node), move = walk?.move ?? k.order[0];
  $("moments").hidden = !move || k.depth < FIRST || ended(node);
  if ($("moments").hidden || !$("moments").open || held && !walk) return;
  const chain = chainOf(move).slice(0, FORESEEN), key = [k.fen, below, lang, ...chain].join(" "), at = ply(node);
  if (box.key !== key) {
    box.key = key;
    const all = Story.stepsOf(node.state.fen, chain);
    box.replaceChildren(...Story.scenes(all, 5).map(({kind, at: i, from, to, strike}) => {
      const fen = all[i]?.before ?? all.at(-1).fen, b = make("button", "", "scene"), words = make("span", "", "words");
      const name = n => number(at + n).replace("…", ".").slice(0, -1), span = name(from) === name(to) ? name(from) : name(from) + "–" + name(to);
      words.append(make("b", kind === "strike" ? span + ". " : kind === "move" ? number(at) + " " + chain[0] : ""), " " + (kind === "strike" ? Story.tell(strike) : kind === "move" ? all[0].takes ? T("A capture") : T("A quiet move") : T("What is left")));
      if (kind === "end") words.append(remains(fen));
      b.innerHTML = Story.diagram(fen, all[i]?.move, below); b.append(words);
      b.n = Math.min(i, all.length - 1);
      b.onclick = () => stroll(move, b.n);
      return b;
    }));
  }
  const near = walk && [...box.children].findLast(b => b.n <= walk.k);
  for (const b of box.children) { if (b === near) b.setAttribute("aria-current", "true"); else b.removeAttribute("aria-current"); }
}
function remains(fen) {
  const {W, B} = Story.left(fen), box = make("span", "", "left"), put = (n, kind, name) => { if (n) box.append(Object.assign(make("i", "", "p " + kind), {ariaLabel: name, role: "img"}), "" + n + " "); };
  put(W.kings, "w k", T("white king")); put(W.men, "w", T("white man")); put(B.kings, "b k", T("black king")); put(B.men, "b", T("black man"));
  return box;
}
$("moments").ontoggle = () => { store(); moments(); };

// ---- Arrows for the best moves, with the numbers of their rows; along a chain only the next move.
const spot = sq => { let x = sq.charCodeAt(0) - 97, y = 8 - sq[1]; if (below === "B") { x = 7 - x; y = 7 - y; } return [x + .5, y + .5]; };
function arrow(move, wide, kind, label) {
  const way = squares(move).map(spot), [a, b] = way, long = Math.hypot(b[0] - a[0], b[1] - a[1]), u = [(b[0] - a[0]) / long, (b[1] - a[1]) / long];
  const from = [a[0] + u[0] * .36, a[1] + u[1] * .36], [p, q] = [way.at(-2), way.at(-1)], l2 = Math.hypot(q[0] - p[0], q[1] - p[1]), w = [(q[0] - p[0]) / l2, (q[1] - p[1]) / l2];
  const head = wide * 1.7 + .1, neck = [q[0] - w[0] * (head - .06), q[1] - w[1] * (head - .06)], tip = [q[0] + w[0] * .06, q[1] + w[1] * .06];
  const text = points => points.map(p => p.map(c => c.toFixed(3)).join()).join(" "), pts = text([from, ...way.slice(1, -1), neck]);
  const wing = text([[neck[0] - w[1] * head * .62, neck[1] + w[0] * head * .62], tip, [neck[0] + w[1] * head * .62, neck[1] - w[0] * head * .62]]);
  const at = long > 1.5 ? .5 : .56, mid = [a[0] + (b[0] - a[0]) * at, a[1] + (b[1] - a[1]) * at];
  return `<g class="${kind}" data-move="${move}"><polyline class="edge" points="${pts}" stroke-width="${wide + .05}"/><polygon class="edge" points="${wing}" stroke-width=".05"/><polyline points="${pts}" stroke-width="${wide}"/><polygon points="${wing}"/>`
    + (label ? `<circle cx="${mid[0]}" cy="${mid[1]}" r=".15"/><text x="${mid[0]}" y="${mid[1] + .075}">${label}</text>` : "") + "</g>";
}
function arrows() {
  const k = knowledge(node), svg = $("arrows");
  let html = "";
  if (glance || setup || !$("pointing").checked) html = "";
  else if (walk) { const next = walk.chain[walk.k + 1]; if (next) html = arrow(next, .1, "next", ""); }
  else if (k.depth >= FIRST && node.state.moves.length > 1 && !ended(node)) html = k.order.slice(0, Math.min(3, lines)).map((m, i) => arrow(m, [.17, .1, .07][i], "a" + (i + 1), i + 1)).reverse().join("");
  if (svg.kept === html) return;
  const drawn = svg.querySelector(".a1")?.dataset.move;
  svg.kept = html; svg.innerHTML = html;
  // A new best arrow is drawn once, from its piece to its field.
  const first = svg.querySelector(".a1");
  if (first && drawn && first.dataset.move !== drawn && !calm.matches) for (const l of first.querySelectorAll("polyline")) { const n = l.getTotalLength(); l.animate([{strokeDasharray: n, strokeDashoffset: n}, {strokeDasharray: n, strokeDashoffset: 0}], {duration: 700, easing: "ease-out"}); }
}

// ---- The ruler: how deep it is, which move was the best at each depth, and how the values of the shown lines came about.
const disc = (x, y, kind) => `<circle class="${kind}" cx="${x}" cy="${y}" r="4"/>`;
function ruler() {
  const el = $("ruler"), k = knowledge(node), W = el.clientWidth, L = 16, TOP = 6, H = 58, BAND = 72, solved = !!k.done, side = sideOf(k.fen);
  el.classList.toggle("empty", !k.depth);
  if (!W) return;
  const last = Math.max(12, k.depth + (solved ? 2 : 3)), wide = (W - L) / last, x = d => L + (d - .5) * wide, y = v => TOP + (1 - under(share(v))) * H;
  const turns = k.turns.map((t, i) => ({...t, to: k.turns[i + 1]?.depth ?? k.depth + 1})), out = [];
  out.push(`<line class="even" x1="${L}" x2="${W}" y1="${TOP + H / 2}" y2="${TOP + H / 2}"/>`, disc(5, TOP + 5, below === "W" ? "wh" : "bl"), disc(5, TOP + H - 5, below === "W" ? "bl" : "wh"));
  const turned = turns.length > 1 && turns.at(-1).depth >= FIRST ? turns.at(-1).depth : 0, edge = L + (turned - 1) * wide;
  if (turned) out.push(`<line class="turn" x1="${edge}" x2="${edge}" y1="0" y2="${BAND}"/>`);
  const shown = k.depth ? k.order.slice(0, Math.min(lines, 5)) : [], marks = [];
  for (const move of [...shown].reverse()) {
    const pts = k.past.flatMap(({depth, all}) => { const v = depth === k.depth ? k.all.get(move) : all.find(v => v.move === move); return v ? [[x(depth), y(depth === k.depth ? v : facing(v, side))]] : []; }), kind = move === shown[0] ? "first" : "";
    if (!pts.length) continue;
    out.push(`<polyline class="trace ${kind}" data-move="${move}" points="${pts.map(p => p.map(c => c.toFixed(1)).join()).join(" ")}"/>`, `<circle class="dot ${kind}" cx="${pts.at(-1)[0]}" cy="${pts.at(-1)[1]}" r="${kind ? 4 : 3}"/>`);
    marks.push({move, kind, y: pts.at(-1)[1], x: pts.at(-1)[0] + 8});
  }
  marks.sort((a, b) => a.y - b.y);
  for (let i = 1; i < marks.length; i++) marks[i].y = Math.max(marks[i].y, marks[i - 1].y + 13);
  for (let i = marks.length - 1, room = TOP + H + 1; i >= 0; i--, room -= 13) marks[i].y = Math.min(marks[i].y, room);
  const brief = m => { const s = squares(m); return s.length > 2 ? s[0] + ":" + s.at(-1) : m; };
  for (const m of marks) out.push(`<text class="name ${m.kind}" x="${m.x}" y="${m.y + 4}">${brief(m.move)}</text>`);
  // The band: who was the best, for how long.
  for (const t of turns) {
    const a = L + (t.depth - 1) * wide, w = (t.to - t.depth) * wide, now = t.move === k.order[0];
    out.push(`<rect class="seg ${now ? "now" : ""}" x="${a + .5}" y="${BAND}" width="${Math.max(1, w - 1)}" height="18" rx="3"/>`);
    if (w > 46) out.push(`<text class="who ${now ? "now" : ""}" x="${a + w / 2}" y="${BAND + 13}">${brief(t.move)}</text>`);
  }
  if (k.depth && !solved) {
    const a = L + k.depth * wide, part = k.at?.[1] && k.asked === k.depth ? k.at[0] / k.at[1] : 0;
    out.push(`<rect class="open" x="${a + 1}" y="${BAND + .5}" width="${wide - 2}" height="17" rx="3"/>`, `<rect class="part" x="${a + 2}" y="${BAND + 1.5}" style="width:${Math.max(0, (wide - 4) * part).toFixed(1)}px" height="15" rx="2"/>`);
  }
  if (solved) out.push(`<path class="stop" d="M${L + k.depth * wide + 3} ${BAND - 3}v24"/>`);
  const every = [5, 10, 20, 50].find(n => n * wide > 30) ?? 50;
  for (let d = every; d <= last; d += every) if (Math.abs(d - turned) * wide > 18 && Math.abs(d - k.depth) * wide > 18) out.push(`<text class="tick" x="${x(d)}" y="${BAND + 31}">${d}</text>`);
  if (turned && (k.depth - turned) * wide > 18) out.push(`<text class="tick here" x="${x(turned)}" y="${BAND + 31}">${turned}</text>`);
  if (k.depth) out.push(`<text class="tick here" x="${x(k.depth)}" y="${BAND + 31}">${k.depth}</text>`);
  if (!turned || x(turned) > 90) out.push(`<text class="tick word" x="0" y="${BAND + 31}">${esc(T("depth##ruler"))}</text>`);
  el.innerHTML = `<svg width="${W}" height="${BAND + 35}" aria-hidden="true">${out.join("")}</svg>`;
  el.setAttribute("aria-label", k.depth ? T("Best move by depth: {list}", {list: turns.map(t => T("{move} from depth {depth}", {move: t.move, depth: "" + t.depth})).join(", ")}) : T("No depth yet"));
}
function shine(move) { for (const t of $("ruler").querySelectorAll(".trace")) t.classList.toggle("lit", t.dataset.move === move); }

// ---- The whole game: the bar of every position side by side. Signs of the upper player stand above it, those of the lower one below.
const SEEN = 8;  // the first round of a game goes to this depth
let turning = [];  // the moves with a sign that changes something: {n, s}
function graph() {
  const el = $("graph"), all = mainline(), W = el.clientWidth, TOP = 15, H = 56, N = all.length, w = W / N, signs = [];
  turning = all.flatMap(n => { const s = signOn(n); return s && !s.given ? [{n, s}] : []; });
  if (W) {
    const out = [`<defs><pattern id="todo" width="5" height="5" patternUnits="userSpaceOnUse" patternTransform="rotate(45)"><path d="M0 0V5"/></pattern><clipPath id="round"><rect x="0" y="${TOP}" width="${W}" height="${H}" rx="7"/></clipPath></defs>`];
    let light = "", dark = "", none = "", done = 0;
    all.forEach((n, i) => {
      const v = valueAt(n, SEEN), x = i * w, s = signOn(n);
      if (s) { const white = sideOf(n.parent.state.fen) > 0; signs.push({x: Math.max(8, Math.min(W - 8, x + w / 2)), low: white === (below === "W"), s}); }
      if (!v) { none += `M${x} ${TOP}h${w}v${H}h${-w}z`; return; }
      done++;
      const h = Math.round(under(share(v)) * H), up = `M${x} ${TOP}h${w + .3}v${H - h}h${-w - .3}z`, down = `M${x} ${TOP + H - h}h${w + .3}v${h}h${-w - .3}z`;
      light += below === "W" ? down : up; dark += below === "W" ? up : down;
    });
    out.push(`<g clip-path="url(#round)"><path class="lt" d="${light}"/><path class="dk" d="${dark}"/><path class="none" d="${none}"/><line class="mid" x1="0" x2="${W}" y1="${TOP + H / 2}" y2="${TOP + H / 2}"/></g>`);
    let at = node, i; while ((i = all.indexOf(at)) < 0) at = at.parent;
    out.push(`<rect class="cur ${at === node ? "" : "off"}" x="${Math.max(1.5, Math.min(W - 1.5 - Math.max(w, 5), i * w + w / 2 - Math.max(w, 5) / 2))}" y="${TOP - 2}" width="${Math.min(Math.max(w, 5), W - 3)}" height="${H + 4}" rx="2"/>`);
    // Of signs that would cover each other the later one gives way.
    const free = {true: -99, false: -99};
    for (const {x, low, s} of signs) if (x - free[low] > 9) { free[low] = x; out.push(`<text class="g ${s.kind}" x="${x}" y="${low ? TOP + H + 13 : TOP - 4}">${s.sign}</text>`); }
    for (let i = 1; i < N; i++) { const m = i - 1 + late(); if (m % 2 === 0 && ((m >> 1) + 1) % 10 === 0) out.push(`<text class="tick" x="${(i + .5) * w}" y="${TOP + H + 25}">${(m >> 1) + 1}</text>`); }
    const html = `<svg width="${W}" height="${TOP + H + 28}" aria-hidden="true">${out.join("")}</svg>`;
    if (el.kept !== html) { el.kept = html; el.innerHTML = html; }
    el.setAttribute("aria-label", T("Value of the whole game, {k} of {n} positions analysed. The turning points stand below as buttons.", {k: "" + done, n: "" + N}));
  }
  const some = turning.filter(({s}) => s.sign !== "!"), list = $("turning"), names = [...some.map(({n, s}) => named(n) + s.sign + s.kind + (n === node)), lang, game.round > 1, game.over].join("|");
  if (list.kept !== names) {
    list.kept = names;
    list.replaceChildren(...some.length ? [make("span", T("Turning points")), ...some.map(({n, s}) => {
      const b = make("button", named(n), "mv"); b.append(badge(s)); b.title = s.why; b.onclick = () => go(n); if (n === node) b.setAttribute("aria-current", "true"); return b;
    })] : [make("span", game.round > 1 || game.over ? T("No turning points so far.") : "")]);
  }
  const {on, over, begun} = game;
  $("whole").classList.toggle("on", on); $("whole").disabled = N < 2 || !!engine.got || !!setup; $("playhere").disabled = !!setup;
  write($("whole"), () => on ? T("Stop") : over || !begun ? T("Analyse the whole game") : T("Go on with the game"));
  write($("progress"), () => over ? T("The whole game is analysed.") : !begun || !game.round ? "" : (on && engine.busy ? T("The game waits.") + " " : "") + T("Round {r}, depth {depth}: {k} of {n}", {r: "" + game.round, depth: "" + game.depth, k: "" + game.count, n: "" + game.of}));
  $("progress").style.setProperty("--done", begun && !over && game.of ? game.count / game.of : 0);
}
{
  const at = e => { const all = mainline(), box = $("graph").getBoundingClientRect(); return all[Math.max(0, Math.min(all.length - 1, Math.floor((e.clientX - box.left) / box.width * all.length)))]; };
  $("graph").onpointermove = e => { if (e.pointerType !== "mouse" || walk) return; const n = at(e); look(n === node ? null : {fen: n.state.fen, last: n.move, sign: signOn(n)}); };
  $("graph").onpointerleave = () => look(null);
  $("graph").onclick = e => { if (!setup) go(at(e)); };
}
$("whole").onclick = () => analyseGame(!game.on);

// ---- The game told by its turning points: a small board and a reason for each, and one line for what lies between them.
function tale() {
  const box = $("tale"), all = mainline(), seen = all.filter(n => valueAt(n, SEEN)).length;
  box.hidden = !(turning.length || game.begun) || all.length < 2;
  if (box.hidden || !box.open) return;
  const level = n => { const v = valueAt(n, SEEN); return v ? Math.sign(worth(v)) * LEVELS.filter(l => Math.abs(worth(v)) >= l).length : ""; };
  const key = [lang, below, seen, game.over, all.map(level), ...turning.map(({n, s}) => named(n) + s.sign + s.kind + s.why + short(valueAt(n, 1) ?? {kind: "cp", score: 0}))].join("|");
  if ($("story").key === key) return;
  $("story").key = key;
  const out = [], big = turning.filter(({s}) => s.sign !== "!").length;
  out.push(make("p", seen < all.length ? T("The engine goes from the last position to the first, and then deeper.") : big ? T("{n} {n|move has|moves have} turned the game.", {n: big}) : T("No turning points so far."), "head"));
  const quiet = (from, to) => {  // the moves between two signs, by their half-moves
    if (to - from < 1) return;
    const values = all.slice(from, to + 1).map(n => valueAt(n, SEEN)).filter(Boolean).map(worth), no = i => "" + (((i - 1 + late()) >> 1) + 1);
    if (!values.length) return;
    const least = Math.min(...values), most = Math.max(...values), what = least >= LEVELS[1] ? T("White is winning all the way") : most <= -LEVELS[1] ? T("Black is winning all the way") : most < LEVELS[0] && least > -LEVELS[0] ? T("equal all the way") : most >= LEVELS[1] && least < LEVELS[0] || least <= -LEVELS[1] && most > -LEVELS[0] ? T("the result changes here; the engine is still looking for the move") : T("the advantage grows or shrinks, but no move decides");
    out.push(make("p", no(from + 1) === no(to) ? T("Move {a}: {what}", {a: no(to), what}) : T("Moves {a} to {b}: {what}", {a: no(from + 1), b: no(to), what}), "quiet"));
  };
  let last = 0;
  for (const {n, s} of turning) {
    const i = all.indexOf(n), item = make("div", "", "point" + (s.sign === "!" ? " small" : "")), words = make("div"), head = make("h3", named(n)), v = valueAt(n, 1), top = knowledge(n.parent).order[0];
    quiet(last, i - 1); last = i;
    head.append(badge(s));
    if (v) head.append(make("small", short(v)));
    words.append(head, make("p", s.why));
    const to = s.sign[0] === "?" && top !== n.move ? make("button", T("Show {move}", {move: top}), "more") : make("button", T("Look at it"), "more");
    to.onclick = () => { if (s.sign[0] === "?" && top !== n.move) { go(n.parent); stroll(top, 0); } else go(n); $("square").scrollIntoView({block: "nearest"}); };
    words.append(to);
    if (s.sign !== "!") {
      const b = make("button", "", "scene"); b.innerHTML = Story.diagram(n.parent.state.fen, n.move, below); b.ariaLabel = named(n);
      b.onclick = () => { go(n); $("square").scrollIntoView({block: "nearest"}); };
      item.append(b);
    }
    item.append(words); out.push(item);
  }
  quiet(last, all.length - 1);
  $("story").replaceChildren(...out);
}
$("tale").ontoggle = tale;

// ---- The moves, as in a book: the whole game in one look, variations in their own paragraphs.
function tree() {
  const list = $("list"), top = firstOf(node), all = [];
  const link = n => {
    const s = signOn(n), b = make("button", n.move, "mv");
    if (s) { b.append(badge(s)); b.title = s.why; }
    if (n === node) b.setAttribute("aria-current", "true");
    if (n.comment) { b.classList.add("noted"); b.title = n.comment + (b.title ? "\n" + b.title : ""); }
    b.n = n;
    return b;
  };
  const pair = (n, i, first) => { const p = make("span", "", "nb"); if ((i + late()) % 2 === 0 || first) p.append(make("span", number(i), "no")); p.append(link(n)); return p; };
  const text = (from, i) => {
    const box = make("div", "", "var");
    for (let n = from; n; n = n.children[0], i++) { box.append(pair(n, i, n === from), " "); if (n !== from) for (const o of n.parent.children.slice(1)) box.append(text(o, i)); }
    return box;
  };
  let fresh = true;
  for (let n = top.children[0], i = 0; n; n = n.children[0], i++) {
    all.push(pair(n, i, fresh), " "); fresh = false;
    for (const o of n.parent.children.slice(1)) { all.push(text(o, i)); fresh = true; }
  }
  if (!all.length) all.push(make("p", T("No moves yet. Make one on the board, or play one from a line.")));
  $("example").hidden = !!top.children.length || root !== START;
  const html = all.map(e => e.outerHTML ?? "").join("");
  if (list.kept !== html || list.of !== top) {
    list.kept = html; list.of = top;
    const y = list.scrollTop, focus = list.contains(document.activeElement);
    list.replaceChildren(...all); list.scrollTop = y;
    const here = list.querySelector("[aria-current]");
    if (here) { const a = list.getBoundingClientRect(), b = here.getBoundingClientRect(); if (b.bottom > a.bottom - 6) list.scrollTop += b.bottom - a.bottom + 6; else if (b.top < a.top + 6) list.scrollTop += b.top - a.top - 6; if (focus) here.focus({preventScroll: true}); }
  }
  write($("names"), () => credit(top));
  // The move that led here, and why it has its sign.
  const s = signOn(node), box = $("judged"), top1 = node.parent && knowledge(node.parent).order[0], why = s ? named(node) + s.sign + " " + s.why : "";
  if (box.kept !== why) {
    box.kept = box.textContent = why;
    if (s && !s.given && s.sign[0] === "?") { const b = make("button", T("Show {move}", {move: top1}), "more"); b.onclick = () => { go(node.parent); stroll(top1, 0); }; box.append(" ", b); }
  }
  box.className = s?.kind ?? "";
}
$("list").onclick = e => { const b = e.target.closest(".mv"); if (b) go(b.n); };
// Who played, or who composed the position. That of the example is known by its pieces, however it came here.
const EXAMPLE = {root: "W:Wa1,a3,a5,c1,e3,f4,g3,h2,g1:Ba7,b8,c7,e7,g7,h8,h6,d2", moves: ["g1-f2", "d2-e1"]};
function credit(top) {
  const {White, Black, Event} = top.tags ?? {};
  if (Rules.keyOf(root) === Rules.keyOf(EXAMPLE.root)) return T("A position by Sergey Boyko");
  return [White || Black ? (White || "?") + " – " + (Black || "?") : "", Event].filter(Boolean).join(", ");
}
$("show").onclick = () => {
  let first = null, at = null;
  for (const move of [null, ...EXAMPLE.moves]) { const n = {move, parent: at, children: []}; if (at) at.children.push(n); first ??= n; at = n; }
  const read = grow({root: EXAMPLE.root, first}); open(read.root, read.end, {on: true});
};
function steps() {
  const k = walk && walk.k;
  $("begin").disabled = $("back").disabled = !!setup || (walk ? false : !node.parent);
  $("ahead").disabled = $("end").disabled = !!setup || (walk ? k >= walk.chain.length - 1 : !node.children.length);
}
$("begin").onclick = () => walk ? stride(-Infinity) : go(firstOf(node));
$("back").onclick = () => walk ? stride(-1) : go(node.parent);
$("ahead").onclick = () => walk ? stride(1) : go(following(node));
$("end").onclick = () => { if (walk) return stride(Infinity); let n = node; while (n.children.length) n = following(n); go(n); };
$("rotate").onclick = () => { below = below === "W" ? "B" : "W"; board.jump = true; show(); board.jump = false; paint(); };
$("go").onclick = () => analyse(!engine.on);
function setLines(n) {
  lines = Math.max(1, Math.min(node.state.moves.length || 1, n)); store();
  const k = knowledge(node);
  if (engine.busy) engine.worker.postMessage({type: "lines", lines}); else { if (!resting(k)) k.done = ""; aim(); }
  paint();
}
$("fewer").onclick = () => setLines(Math.min(lines, node.state.moves.length) - 1); $("more").onclick = () => setLines(lines + 1); $("every").onclick = () => setLines(Infinity);
$("pointing").onchange = () => { store(); arrows(); }; $("hidden").onchange = () => store();
$("note").oninput = () => { node.comment = $("note").value; tree(); };
$("cut").onclick = () => { const {parent} = node; if (parent) { parent.children.splice(parent.children.indexOf(node), 1); go(parent); } };
$("copyboard").onclick = () => copy(Rules.keyOf(onBoard().fen), () => T("Board copied."));
$("copy").onclick = () => {
  // The signs go with the moves, as in every book.
  const twin = n => { const c = {move: n.move, sign: signOn(n)?.sign, comment: n.comment}; c.children = n.children.map(x => Object.assign(twin(x), {parent: c})); return c; };
  const end = mainline().at(-1), {result} = end.state;
  copy(writeGame(root, twin(firstOf(node)), result === "White wins" ? "2-0" : result === "Black wins" ? "0-2" : result === "*" && !end.over ? end.said ?? "*" : "1-1", firstOf(node).tags), () => T("Game copied."));
};
$("share").onclick = () => copy(location.origin + "/analysis#fen=" + Rules.keyOf(onBoard().fen), () => T("Link copied. It opens this position."));

// A button that the mouse has pressed keeps the focus, but who then takes to the keys does not mean it.
let pressed = null;
document.addEventListener("pointerdown", e => { pressed = e.target.closest?.("button,summary"); });
document.addEventListener("focusin", e => { if (e.target !== pressed) pressed = null; });
document.addEventListener("keydown", e => {
  if (e.altKey || e.ctrlKey || e.metaKey || e.target.matches("select,textarea,input:not([type=checkbox])")) return;
  if (setup) { if (e.key === "Escape") { e.preventDefault(); shut(); } return; }
  // By the place of the key, so that it is the same one on a Ukrainian and a Russian keyboard.
  const press = id => () => $(id).disabled || $(id).click(), digit = /^(?:Digit|Numpad)([1-9])$/.exec(e.code)?.[1], onButton = e.target.matches("button,summary,a,input") && e.target !== pressed;
  if (board.picks && (e.key === "Escape" || e.key === "Enter")) return;
  const k = knowledge(node), shown = Math.min(lines, k.order.length), among = by => () => { const i = k.order.indexOf(walk.move) + by; if (i >= 0 && i < shown) stroll(k.order[i], walk.k); };
  const does = digit ? k.depth >= FIRST && digit <= shown && (() => stroll(k.order[digit - 1], 0)) : {
    ArrowLeft: press("back"), ArrowRight: press("ahead"), Home: press("begin"), End: press("end"), Space: onButton ? null : press("go"),
    ArrowUp: walk && among(-1), ArrowDown: walk && among(1), Enter: onButton ? null : walk ? press("playto") : k.depth >= FIRST && !ended(node) && (() => go(child(node, k.order[0]))),
    Escape: walk && leave, KeyK: walk && press("keepline"), KeyC: walk && press("copyline"), KeyG: press("whole"), KeyF: press("rotate"), KeyM: () => { $("moments").open = !$("moments").open; },
    KeyT: turning.length && (() => { const some = turning.filter(({s}) => s.sign !== "!"), here = ply(node); if (some.length) go((some.find(({n}) => ply(n) > here) ?? some[0]).n); }),
    Equal: press("more"), NumpadAdd: press("more"), Minus: press("fewer"), NumpadSubtract: press("fewer"),
  }[e.code];
  if (!does) return;
  e.preventDefault(); does();
});

// ---- The position editor, on the same board.
const FULL = 12;
const placed = () => { const list = c => Object.keys(setup.at).filter(sq => setup.at[sq].color === c).map(sq => (setup.at[sq].king ? "K" : "") + sq).join(","); return `${setup.first}:W${list("W")}:B${list("B")}`; };
const refuse = text => write($("wrong"), text);
function edit() {
  if (walk) leave();
  setup = {at: pieces(onBoard().fen), tool: "W", first: node.state.fen[0]}; glance = null;
  halt(); board.setup = put;
  $("editor").hidden = false; document.body.classList.add("sets"); $("first").value = setup.first;
  refuse(); drawn(); choose("W"); graph(); drive(); steps();
  $("square").scrollIntoView({block: "nearest"});
}
function drawn() { $("input").value = placed(); show(); seal(); arrows(); }
function choose(tool) { setup.tool = tool; for (const b of $("tools").children) b.setAttribute("aria-pressed", b.dataset.tool === tool); }
function put(sq) {
  const {at, tool} = setup, here = at[sq];
  refuse();
  if (tool && !(here && here.color === tool[0] && here.king === (tool.length === 2))) {
    if (tool.length === 1 && sq[1] === (tool === "W" ? "8" : "1")) return refuse(() => T("Use a king on the promotion rank."));
    if (here?.color !== tool[0] && Object.values(at).filter(p => p.color === tool[0]).length >= FULL) return refuse(() => T("Remove a piece first. Each side can have up to 12."));
    at[sq] = {color: tool[0], king: tool.length === 2};
  } else delete at[sq];
  drawn();
}
function shut() { setup = null; board.setup = null; board.now = null; $("editor").hidden = true; document.body.classList.remove("sets"); aim(); render(); }
// A position that somebody has written has to be one of the game.
function fits(fen) {
  const all = Object.entries(pieces(fen));
  for (const c of ["W", "B"]) {
    const own = all.filter(([, p]) => p.color === c);
    if (!own.length) throw fault(() => T("Both sides need at least one piece."));
    if (own.length > FULL) throw fault(() => T("Remove a piece first. Each side can have up to 12."));
    if (own.some(([sq, p]) => !p.king && sq[1] === (c === "W" ? "8" : "1"))) throw fault(() => T("Use a king on the promotion rank."));
    if (own.some(([sq]) => (sq.charCodeAt(0) - 97 + +sq[1]) % 2 === 0)) throw fault(() => T("The pieces stand on the dark squares only."));
  }
  return Rules.keyOf(fen);
}
$("edit").onclick = edit; $("drop").onclick = shut;
$("tools").onclick = e => { const b = e.target.closest("button"); if (b) choose(b.dataset.tool); };
$("clear").onclick = () => { setup.at = {}; refuse(); drawn(); }; $("fillup").onclick = () => { setup.at = pieces(START); refuse(); drawn(); };
$("first").onchange = () => { setup.first = $("first").value; drawn(); };
const typed = () => {
  const fen = readPosition($("input").value);
  if (!fen) throw fault(() => T("This is no position. One is written like W:Wa1,c1:Bb8,Kh2."));
  return fits(fen);
};
$("input").onchange = () => { try { const fen = typed(); setup.at = pieces(fen); setup.first = $("first").value = fen[0]; refuse(); drawn(); } catch (error) { refuse(() => cause(error)); } };
$("take").onclick = () => {
  let fen;
  try { fen = typed(); } catch (error) { return refuse(() => cause(error)); }
  setup = null; board.setup = null; $("editor").hidden = true; document.body.classList.remove("sets");
  open(fen, {...grown(undefined, null, Rules.stateOf(fen))}, {on: true});
};

// ---- A game comes in: from the page for playing, from a link, or from a text.
// `tree` is a game as readGame() gives it. Every line is replayed, because a move may be written in many ways. What does not fit is left
// out, and `problem` says what.
function grow({root: fen, first, rest}) {
  const from = fits(fen), top = {...grown(undefined, null, Rules.stateOf(from)), comment: first.comment}, all = [], told = new Set();
  const spread = (n, way) => { if (!n.children.length) all.push(way); for (const c of n.children) spread(c, [...way, c]); };
  spread(first, []);
  const black = from[0] === "B" ? 1 : 0, place = i => (((i + black) >> 1) + 1) + ((i + black) % 2 ? "…" : ".");
  let problem = null, end = top;
  all.forEach((way, i) => {
    const {states, doubt} = Rules.replay(from, way.map(n => n.move)), used = states.length - 1;
    let to = top;
    states.slice(1).forEach(({move, fen, moves, result}, k) => {
      const written = way[k];
      let n = to.children.find(c => c.move === move);
      if (!n) { n = grown(move, to, {fen, moves, result}); to.children.push(n); }
      if (!told.has(written)) { told.add(written); if (written.comment) n.comment = n.comment ? n.comment + "\n" + written.comment : written.comment; if (written.sign) n.sign = written.sign; }
      to = n;
    });
    if (!i) end = to;
    if (used < way.length) {
      const {move} = way[used];
      if (!used && !i && move[0] !== "#") throw fault(() => T("The first move “{move}” is not possible in this position.", {move}));
      problem ??= () => T("Read up to move {place}: “{move}” is not possible there, so the rest is left out.", {place: place(used), move});
    } else if (doubt > 0) problem ??= () => T("Move {place} can be read in two ways. “{move}” was taken.", {place: place(doubt - 1), move: states[doubt].move});
  });
  if (rest) problem ??= () => T("The end of this game has signs that cannot be read, so it is left out.");
  return {root: from, top, end, problem};
}
function open(fen, at, {on = engine.on, side = below, mine = true} = {}) {
  halt(); endGame();
  root = fen; node = at; below = side; walk = glance = null; board.now = null; stopFilm(); held = false;
  if (mine) desk.shared = null;
  Object.assign(game, {on: false, round: 0, begun: false, over: false, count: 0});
  Object.assign(engine, {on, trouble: null, rested: false});
  aim(); render();
}
let library = [];
const entry = ({tags, result}, i) => [i + 1 + ".", tags.White || tags.Black ? (tags.White || "?") + " – " + (tags.Black || "?") : tags.Event || T("Game"), result === "*" ? "" : result, tags.Date ? "· " + tags.Date : ""].filter(Boolean).join(" ");
function choice(i) {
  const game = library[i];
  try {
    const read = grow(game.read()); read.top.tags = game.tags;
    if (game.result !== "*") read.end.said = game.result;
    open(read.root, read.end, {on: true});
    $("bringing").open = false; $("paste").value = "";
    write($("told"), () => [read.end.parent ? T("Game imported") : T("Board imported"), read.problem?.()].filter(Boolean).join(". "));
  } catch (error) { write($("told"), () => library.length > 1 ? T("Game {number}: {why}", {number: "" + (i + 1), why: cause(error)}) : cause(error)); }
  $("games").value = i;
}
function bring(read) {
  try {
    const games = read();
    if (!games.length) throw fault(() => T("Paste a game or a position, or open a file."));
    library = games; $("choice").hidden = games.length < 2; $("games").replaceChildren(...games.map((g, i) => new Option(entry(g, i), i)));
  } catch (error) { return write($("told"), () => cause(error)); }
  choice(0);
}
$("bring").onclick = () => bring(() => readText($("paste").value));
$("open").onclick = () => $("file").click();
$("file").onchange = async () => { const [file] = $("file").files; if (file) { const bytes = new Uint8Array(await file.arrayBuffer()); bring(() => readFile(bytes)); } $("file").value = ""; };
$("games").onchange = () => choice(+$("games").value);

// ---- What stays. The game of the page for playing is kept in this tab under "game", see `hold` in index.html. Whoever analyses it writes
// variations, notes and signs into the same tree, and Play finds it where it stood. A game from elsewhere stays here, under "analysis".
const desk = {shared: null};  // what Play has written beside the tree, if this is its game
const pack = ({move, state, own, sign, over, comment, said, next, children}) => ({move, state, own, sign, over, comment, said, next: children.indexOf(next), children: children.map(pack)});
function unpack({next, children, ...rest}, parent = null) {
  const n = {...rest, parent, children: []};
  n.children = children.map(c => unpack(c, n)); n.next = n.children[next];
  return n;
}
const placeIn = (top, place) => { let n = top; for (const move of place ?? []) { const next = n.children.find(c => c.move === move); if (!next) break; n = next; } return n; };
const session = {get: name => { try { return JSON.parse(sessionStorage.getItem(name)); } catch { return null; } }, set: (name, value) => { try { sessionStorage.removeItem(name); if (value) sessionStorage.setItem(name, JSON.stringify(value)); return true; } catch { return false; } }};
// What was found, as short as it can be said: a position takes about 8 KB. The last ones that were looked at come first.
const KEPT = 150;
const brief = v => [v.move, v.kind[0], v.score, v.depth, v.most ? 1 : 0].join(" ");
const found = () => [...known.values()].filter(k => k.depth >= SEEN).slice(-KEPT).map(k => [k.fen, k.nodes, k.ms, k.done, k.of, k.past.map(p => p.all.map(brief).join()), [...k.chains.values()].map(c => c.join(" ")), [...k.answers.values()].flatMap(a => Object.values(a)).map(c => c.join(" ")), [...k.below].map(([move, list]) => [move, ...list.map(v => brief(v) + " " + (v.refutes ?? 0))])]);
function recall(list = []) {
  for (const [fen, nodes, ms, done, of, past, lines, answers, deeper] of list) {
    const k = knowledge({state: {fen}});
    if (k.depth) continue;
    Object.assign(k, {nodes, ms, done, of}); k.chains = new Map(lines.map(l => [l.split(" ")[0], l.split(" ")]));
    for (const chain of answers.map(l => l.split(" "))) { if (!k.answers.has(chain[0])) k.answers.set(chain[0], {}); k.answers.get(chain[0])[chain[1]] = chain; }
    const value = text => { const [move, kind, score, depth, most, refutes] = text.split(" "); return {move, kind: {c: "cp", w: "win", m: "method"}[kind], score: +score, depth: +depth, ...+most && {most: true}, ...+refutes && {refutes: +refutes}}; };
    k.below = new Map(deeper.map(([move, ...list]) => [move, list.map(value)]));
    past.forEach((all, i) => step(k, {depth: i + 1, all: all.split(",").map(value)}));
    k.fresh = null; k.news = false;
  }
  clock++;
}
function hold() {
  if (!node) return;
  const top = firstOf(node), tree = {root, tags: top.tags, top: pack(top)}, here = {place: path(node), below, on: engine.on};
  if (desk.shared) {
    // The place where Play stood may have been deleted here.
    const place = path(placeIn(top, desk.shared.place));
    session.set("game", {...desk.shared, ...tree, place});
  }
  const mine = {...here, shared: !!desk.shared, ...!desk.shared && tree};
  session.set("analysis", {...mine, known: found()}) || session.set("analysis", mine);  // without room for all of it the game counts more
}
addEventListener("pagehide", hold);
$("playhere").onclick = () => {
  // From here the game goes on, in Play. The computer moves if it is its turn.
  const {choices = []} = desk.shared ?? session.get("game") ?? {};
  desk.shared = {below, auto: true, checked: null, choices, place: path(node)};
  hold();
  location.href = "/";
};
// How somebody likes the page. It stays on the device.
const store = () => { try { localStorage.setItem("bench", JSON.stringify({lines, pointing: $("pointing").checked, hidden: $("hidden").checked, moments: $("moments").open})); } catch {} };
function arrive() {
  let hash = location.hash; try { hash = decodeURIComponent(hash); } catch {}  // a link that was cut within a letter
  const [, kind, text] = /^#(fen|game|go)=?(.*)$/s.exec(hash) ?? [], saved = session.get("analysis"), played = session.get("game");
  if (hash) history.replaceState(history.state, "", location.pathname + location.search);
  try { recall(saved?.known); } catch { known.clear(); }  // written by another version of this page
  const fresh = () => { const fen = Rules.keyOf(START); open(START, grown(undefined, null, Rules.stateOf(fen))); };
  const take = ({top, ...rest}, place, options) => { const first = unpack(top); first.tags = rest.tags; open(rest.root, placeIn(first, place), {mine: false, ...options}); };
  try {
    if (kind === "fen") { const fen = fits(readPosition(text) ?? ""); return open(fen, grown(undefined, null, Rules.stateOf(fen)), {on: true}); }
    if (kind === "game") { fresh(); return bring(() => readText(text)); }
    if (played && (kind === "go" || !saved || saved.shared)) {
      const {top, root, tags, ...rest} = played, on = kind === "go" || !!saved?.on, here = kind === "go" || !saved ? rest : saved;
      desk.shared = rest;
      return take(played, here.place, {on, side: here.below ?? "W"});
    }
    if (saved && !saved.shared) return take(saved, saved.place, {on: saved.on, side: saved.below});
  } catch (error) { desk.shared = null; fresh(); if (kind) write($("told"), () => error.text ? cause(error) : T("This link has no position that can be read.")); return; }
  fresh();
}
try { const liked = JSON.parse(localStorage.getItem("bench")); if (liked) { lines = Math.max(1, +liked.lines || 3); $("pointing").checked = liked.pointing !== false; $("hidden").checked = !!liked.hidden; $("moments").open = !!liked.moments; } } catch {}
function relabel() {
  for (const li of rows.values()) li.text = "";
  $("turning").kept = $("list").kept = $("judged").kept = $("strip").key = $("story").key = $("verdict").dataset.says = "";
  for (const [el, text] of texts) write(el, text);
  library.forEach((g, i) => { $("games").options[i].text = entry(g, i); });
  board.draw(); held = false; paint(); walked();
}
addEventListener("hashchange", () => { if (/^#(fen|game)=/.test(location.hash)) { hold(); arrive(); } });
// Shown again as the browser kept it: Play may have gone on meanwhile.
addEventListener("pageshow", e => { if (e.persisted) { engine.asleep = document.hidden; arrive(); } });
arrive();
new ResizeObserver(() => { ruler(); graph(); }).observe($("desk").parentElement);
