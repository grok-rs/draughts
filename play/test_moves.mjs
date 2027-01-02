// Explore: what a move is worth, how it reads, and when its estimates are asked for.
import assert from "node:assert/strict";
import {readFileSync} from "node:fs";
import {runInNewContext} from "node:vm";

const source = name => readFileSync(new URL(name, import.meta.url), "utf8"), page = source("index.html");
const part = (from, to) => page.slice(page.indexOf(from), page.indexOf(to));
const asks = [], drawn = [], limits = [], sent = [], said = [], signals = [];
// As fetch() does: a question that is stopped fails at once, and an answer after that is not heard.
const hangsUp = (answer, signal) => new Promise((yes, no) => { signal?.addEventListener("abort", () => no(new Error("aborted"))); Promise.resolve(answer).then(yes, no); });
const world = runInNewContext(source("i18n.js").split("// From here on only for pages")[0] + source("words.js") + source("board.js").match(/^const within.*$/m)[0]
  + "\nlet node, exploring = true, root = 'W:Wa1:Bh8', answers = {}, moving = null, evaluated = null, run = 0, baseline = 14, editing = false, auto = true;\nconst $ = () => ({value: baseline});\nconst render = () => { said.length = 0; replies(); }, say = text => said.push(text()), cause = err => err.message;\nconst path = n => n.moves, wait = () => Promise.resolve(), replies = () => drawn.push(node.replies.map(r => r.move).join());\n"
  + "const ask = async (where, about, signal) => { asks.push(where + ' ' + about.moves.at(-1)); sent.push(about); signals.push(signal); const a = answers[where + ' ' + about.moves.at(-1)]; if (!a) throw new Error('busy'); return hangsUp(a, signal); };\n"
  + page.match(/^const inWords=.*$/m)[0] + "\n" + part("const LATE=", "// Fixed, and apart from")
  + part("function left(){", "async function each(") + "\nconst show = n => { run++; " + page.match(/^ *if\(deep&&n!==deep\.at\).*$/m)[0] + "};"
  + "\n;({compared, ended, searched, worth, reads, learn, proofAt, proofOf, evaluate, arrange, within, speak: code => { lang = code; }, on: (n, a) => { node = n; answers = a; left(); }, off: () => { exploring = false; }, deepens, due, reachedDepth, deepen, show, running: () => deep, set: n => { baseline = n; }, resume: () => { exploring = true; }})", {asks, drawn, sent, said, signals, hangsUp, AbortController, setTimeout: (end, ms) => limits.push({end, ms})});
const {compared, ended, searched, worth, reads, learn, proofAt, proofOf, evaluate, arrange, within, speak, on, off, deepens, due, reachedDepth, deepen, show, running, set, resume} = world;
const plain = value => JSON.parse(JSON.stringify(value));

// The engine speaks for the side that answers the move, the list for the side that makes it.
assert.deepEqual(plain(searched({kind: "cp", score: -12, pv: ["a1-b2"]})), {kind: "cp", score: 12});
assert.deepEqual(plain(searched({kind: "win", score: -4, pv: ["a", "b", "c", "d"]})), {kind: "win", score: 4, plies: 5});
assert.deepEqual(plain(searched({kind: "win", score: -9, pv: ["a"]})), {kind: "win", score: 9});  // from the tables
assert.deepEqual(plain(searched({kind: "win", score: 3})), {kind: "win", score: -3, plies: 4});   // the website sends no line
assert.equal(ended({result: "White wins"}).kind, "won"); assert.equal(ended({result: "Draw by repetition"}).kind, "drawn");

// Best first, and every kind in its place.
const order = [{kind: "won"}, {kind: "win", score: 2, plies: 3}, {kind: "win", score: 6, plies: 7}, {kind: "win", score: 1}, {kind: "method", score: 2600},
  {kind: "cp", score: 30}, {kind: "drawn"}, {kind: "cp", score: -30}, {kind: "method", score: -2600}, {kind: "win", score: -1}, {kind: "win", score: -6, plies: 7},
  {kind: "win", score: -2, plies: 3}, {kind: "failed"}];
assert.deepEqual([...order].reverse().sort((a, b) => worth(b) - worth(a)), order);
assert.deepEqual(order.map(e => reads(e)), ["Wins", "Win 3 ply", "Win 7 ply", "Wins", "Wins by method", "+0.30", "Draw", "-0.30", "Loses by method", "Loses",
  "Loss 7 ply", "Loss 3 ply", "No answer"]);
assert.equal(reads(undefined), "…");
speak("ru"); assert.equal(reads({kind: "cp", score: -30}), "−0,30"); assert.equal(reads({kind: "win", score: 2, plies: 3}), "Выигрыш за 3 полухода"); speak("en");

// A verdict is for the side that answers. Between the wins of the search and the estimates; all draws alike.
const cp = {kind: "cp", score: 30}, lost = {verdict: "loss", source: "tables"}, checked = {verdict: "draw", source: "proof"};
assert.equal(reads(cp, lost), "Win · tables"); assert.equal(reads(cp, {verdict: "win", source: "search"}), "Loss · search");
assert.equal(reads(cp, checked), "+0.30 draw ✓"); assert.equal(reads(cp, {verdict: "draw", source: "tables"}), "Draw · tables");
assert.equal(reads(cp, {verdict: "asking"}), "+0.30 …"); assert.equal(reads(cp, {verdict: "unknown"}), "+0.30 ?");
assert.ok(worth({kind: "win", score: 1}) > worth(cp, lost) && worth(cp, lost) > worth({kind: "method", score: 6500}));
assert.equal(worth(cp, checked), 0); assert.equal(worth(cp, {verdict: "unknown"}), 30); assert.equal(worth(cp, {verdict: "asking"}), 30);
// What settles a position is known wherever its fen and result are met again, at a move too and with the position deleted, but not before a win of the search.
// The rest stays with the question.
const quiet = {fen: "W:WKa1:BKh8:4", result: "*"}, position = {state: quiet}, move = {state: {...quiet}, estimate: cp, proof: {verdict: "unknown"}};
learn(position, {verdict: "asking"}); assert.equal(proofAt(position).verdict, "asking"); assert.equal(proofOf(move).verdict, "unknown");
learn(position, lost); assert.equal(proofOf(move), lost); assert.equal(proofAt({state: {...quiet}}), lost);
learn(move, undefined); assert.equal(proofOf(move), lost);
assert.equal(proofOf({...move, estimate: {kind: "win", score: 2, plies: 3}}), undefined);
for (const other of [{...quiet, fen: "W:WKa1:BKh8:6"}, {...quiet, fen: "W:WKa1:BKh8"}, {...quiet, result: "Draw by repetition"}]) assert.equal(proofAt({state: other}), undefined);

// What a move gives away: against the best, only between estimates in men, and nothing where a settled draw makes moves equal.
const reply = (score, n) => ({estimate: {kind: "cp", score}, state: {fen: "W:WKc1:BKh8:" + n, result: "*"}});
const gaps = (all, settled) => plain(compared(all, settled).map(m => [m.best, m.gap]));
assert.deepEqual(gaps([reply(6, 1), reply(6, 2), reply(-6, 3), {estimate: {kind: "failed"}}]), [[true, 0], [true, 0], [false, 12], [false, null]]);
assert.deepEqual(gaps([{estimate: {kind: "win", score: 2, plies: 3}}, reply(6, 4)]), [[true, null], [false, null]]);
for (const proved of [0, 1]) {
  const two = [reply(0, 20 + proved), reply(0, 30 + proved), reply(-25, 7)]; learn(two[proved], checked);
  assert.deepEqual(gaps(two), [[true, proved === 0 ? null : 0], [true, proved === 1 ? null : 0], [false, 25]]);
}
assert.deepEqual(gaps([reply(80, 8), reply(45, 9), reply(0, 10), reply(-30, 11)], true), [[true, 0], [true, 0], [true, 0], [false, 30]]);
assert.deepEqual(gaps([{...reply(80, 40), proof: checked}, reply(-30, 41)], true), [[true, null], [false, 30]]);
assert.deepEqual(gaps([reply(30, 43), {...reply(-90, 44), proof: lost}]), [[false, null], [true, null]]);
assert.deepEqual(gaps([{...reply(30, 45), proof: {verdict: "asking"}}, {...reply(10, 46), proof: {verdict: "unknown"}}, {...reply(5, 47), proof: {verdict: "win", source: "search"}}]), [[true, 0], [false, 20], [false, null]]);
assert.deepEqual(gaps([{...reply(0, 48), estimate: {kind: "method", score: 2600}}, reply(6, 49)]), [[true, null], [false, null]]);

// The estimates of a position: asked for once at a time, sorted with the last one, and "No answer" stays.
const go = score => ({kind: "cp", score, pv: []}), open = {result: "*"};
const here = {moves: [], children: [], state: {moves: ["a", "b", "c"]}};
on(here, {"/state a": open, "/go a": go(10), "/state b": open, "/state c": {result: "Black wins"}});
const first = evaluate(here); assert.equal(evaluate(here), first);
await first;
assert.equal(here.estimates, null);
assert.deepEqual(here.replies.map(r => [r.move, r.estimate.kind]), [["c", "won"], ["a", "cp"], ["b", "failed"]]);
assert.equal(asks.length, 5); assert.equal(drawn.at(-1), "c,a,b");
// Without a depth the estimate depends on the computer, and without nodes play.py asks the engine of the game.
assert.deepEqual(plain(sent.find(q => q.depth)), {fen: "W:Wa1:Bh8", moves: ["a"], ms: 1500, depth: 14, nodes: 25000});
on(here, {"/state b": open, "/go b": go(-500)});
await evaluate(here); assert.equal(asks.length, 5);
assert.deepEqual(here.replies.map(r => r.move), ["c", "a", "b"]);
// A move that is proved to win before the estimates come stands first.
const proved = {fen: "W:WKa1:BKh8:9", result: "*"}, known = {moves: [], children: [], state: {moves: ["a", "b"]}};
learn({state: proved}, lost);
on(known, {"/state a": proved, "/go a": go(10), "/state b": open, "/go b": go(-10)}); await evaluate(known);
assert.deepEqual(known.replies.map(r => r.move), ["a", "b"]);
asks.length = 5;
// Nothing is asked about a position that is not on the board, or not explored.
const other = {moves: ["a"], children: [], state: {moves: ["d"]}};
await evaluate(other); assert.equal(other.replies[0].estimate, undefined); assert.equal(asks.length, 5);
// A position that is left and entered again while a request hangs: four new workers ask for what is open, at once.
const hung = () => { let answer, fail; const a = new Promise((yes, no) => { answer = yes; fail = no; }); a.catch(() => {}); return Object.assign(a, {answer, fail}); };
const turn = () => new Promise(done => setTimeout(done)), since = n => asks.slice(n).sort().join();
const back = {moves: [], children: [], state: {moves: ["a", "b", "c", "d", "e", "f"]}}, every = Object.fromEntries([..."abcdef"].map(m => ["/state " + m, open]));
const old = {...every, "/go a": hung(), "/go b": hung(), "/go c": hung(), "/go d": hung()};
on(back, old);
const stuck = evaluate(back); await turn();
assert.equal(since(5), "/go a,/go b,/go c,/go d,/state a,/state b,/state c,/state d");
// The questions of the position that was left are stopped: play.py would search them to the end, and the next ones would wait for that.
const stops = signals.slice(-8); assert.ok(stops.length === 8 && stops.every(s => !s.aborted));
on(here, {}); assert.equal(back.estimates, null); assert.ok(stops.every(s => s.aborted));
const again = {...every, "/go a": go(-10), "/go b": hung(), "/go c": go(-30), "/go d": go(-40), "/go e": hung(), "/go f": hung()};
on(back, again);
const fresh = evaluate(back); assert.notEqual(fresh, stuck); assert.equal(evaluate(back), fresh);
await turn();
// a, c and d were answered and their workers went on to e and f: all four work. Nothing of this needed the old requests.
assert.equal(since(13), "/go a,/go b,/go c,/go d,/go e,/go f,/state a,/state b,/state c,/state d,/state e,/state f");
assert.deepEqual(plain(back.replies.map(r => r.estimate?.score)), [10, null, 30, 40, null, null]);
// The old run ends without taking the new one with it, and a stopped question is not "No answer".
again["/go b"].answer(go(-20)); again["/go e"].answer(go(-50)); await turn();
const seen = drawn.length;
await stuck; assert.ok(signals.slice(-12).every(s => !s.aborted));
assert.equal(back.estimates, fresh); assert.equal(asks.length, 25); assert.equal(drawn.length, seen);
assert.deepEqual(plain(back.replies.map(r => [r.move, r.estimate?.score])), [["a", 10], ["b", 20], ["c", 30], ["d", 40], ["e", 50], ["f", null]]);
const shown = drawn.length;
again["/go f"].answer(go(-5)); await fresh;
assert.equal(back.estimates, null); assert.equal(drawn.length, shown + 1);
assert.deepEqual(back.replies.map(r => [r.move, r.estimate.score]), [["e", 50], ["d", 40], ["c", 30], ["b", 20], ["a", 10], ["f", 5]]);
// "No answer" is asked about again only when that is said, and then once.
const asked = asks.length;
on(here, {"/state b": open, "/go b": go(-500)}); await evaluate(here); assert.equal(asks.length, asked);
await evaluate(here, true); assert.deepEqual(asks.slice(asked), ["/state b", "/go b"]);
await evaluate(here); assert.equal(asks.length, asked + 2);
// Moves that are shown keep their places when "No answer" gets its answer, until the position is entered again.
const two = {moves: [], children: [], state: {moves: ["a", "b", "c"]}};
on(two, {"/state a": open, "/go a": go(10)}); await evaluate(two);
on(two, {"/state b": open, "/go b": go(-50), "/state c": open, "/go c": go(-60)}); drawn.length = 0; await evaluate(two, true);
assert.deepEqual([...new Set(drawn)], ["a,b,c"]); assert.deepEqual(two.replies.map(r => r.estimate.kind), ["cp", "cp", "cp"]);
assert.deepEqual(arrange(two).map(r => r.move), ["c", "b", "a"]);
// Moves that are not shown yet wait for the new answer too, and take their places with it.
const late = {moves: [], children: [], state: {moves: ["b", "a"]}, replies: [{move: "b"}, {move: "a", estimate: {kind: "failed"}}]};
on(late, {"/state a": open, "/go a": go(-90), "/state b": open, "/go b": go(-10)}); await evaluate(late, true);
assert.deepEqual(late.replies.map(r => r.move), ["a", "b"]);
// What came before the position was left stays, and only the rest is asked for again. A question that was stopped is not "No answer".
const away = {moves: [], children: [], state: {moves: ["a", "b"]}}, slow = {"/state a": open, "/state b": open, "/go a": go(-7), "/go b": hung()};
on(away, slow); const gone = evaluate(away); await turn(); on(here, {}); await gone;
assert.deepEqual(plain(away.replies), [{move: "a", state: open, line: "", estimate: {kind: "cp", score: 7}}, {move: "b", state: open}]);
const left = asks.length; on(away, {...slow, "/go b": hung()}); const rest = evaluate(away); await turn(); assert.deepEqual(asks.slice(left), ["/state b", "/go b"]);
// The limit of time holds beside the stop, and that is "No answer".
assert.equal(limits.at(-1).ms, 15000); limits.at(-1).end(); await turn(); assert.equal(signals.at(-1).aborted, true); await rest;
assert.deepEqual(plain(away.replies.map(r => [r.move, r.estimate.kind])), [["a", "cp"], ["b", "failed"]]);
// It ends only its own question, also one about the state of a move.
const limited = {moves: [], children: [], state: {moves: ["a", "b"]}}, beside = hung(); on(limited, {"/state a": hung(), "/state b": open, "/go b": beside});
const half = evaluate(limited); await turn(); const [stateA, , goB] = signals.slice(-3);
limits.at(-3).end(); await turn(); assert.deepEqual([stateA.aborted, goB.aborted], [true, false]); beside.answer(go(-3)); await half;
assert.deepEqual(limited.replies.map(r => [r.move, r.estimate.kind]), [["b", "cp"], ["a", "failed"]]);
const before = asks.length; on(away, {}); await evaluate(away); assert.equal(asks.length, before);
// Switching Explore off stops the run too.
on(back, {}); const last = evaluate(back); off(); on(back, {}); assert.equal(back.estimates, null); await last;
on(other, {}); await evaluate(other); assert.equal(asks.length, before);
// The website, where one request brings the estimates of all moves.
{
  const asked = [], drawn = [], one = {}, next = () => { const a = one.next; one.next = undefined; if (!a) throw new Error("busy"); return a; };
  const {evaluate, on, off} = runInNewContext("let node, exploring = true, moving = null, evaluated = null;\nconst root = 'W:Wa1:Bh8', path = n => n.moves, wait = () => Promise.resolve(), within = (ms, given) => given ? 'stopped' : ms, replies = () => drawn.push(node.replies.map(r => r.move).join());\n"
    + part("const LATE=", "// Fixed, and apart from").replace("const TOGETHER=false", "const TOGETHER=true") + part("function left(){", "async function each(")
    + "\n;({evaluate, on: n => { node = n; left(); }, off: () => { exploring = false; }})", {drawn, AbortController, ask: async (...question) => { asked.push(plain(question)); return next(); }});
  const a = {move: "a", state: open, ...go(-10)}, b = {move: "b", state: open, kind: "win", score: -2}, c = {move: "c", state: {result: "Draw"}}, all = [a, b, c];
  const position = () => ({moves: ["m"], children: [], state: {moves: ["a", "b", "c"]}}), read = n => plain(n.replies.map(r => [r.move, r.estimate]));
  const good = [["b", {kind: "win", score: 2, plies: 3}], ["a", {kind: "cp", score: 10}], ["c", {kind: "drawn"}]];
  const here = position(); one.next = all; on(here); const run = evaluate(here); assert.equal(evaluate(here), run); await run;
  assert.deepEqual(asked, [["/moves", {fen: "W:Wa1:Bh8", moves: ["m"]}, 15000]]); assert.deepEqual(read(here), good); assert.deepEqual(drawn, ["b,a,c"]); assert.equal(here.estimates, null); assert.equal(here.replies[0].state, open);
  await evaluate(here, true); assert.equal(asked.length, 1);
  // It fails for all moves alike. Whoever comes back asks again, and then the moves stand in their order.
  const lost = position(), other = position(); on(lost); await evaluate(lost); assert.deepEqual(read(lost).map(([, e]) => e.kind), ["failed", "failed", "failed"]); await evaluate(lost); assert.equal(asked.length, 2);
  one.next = all; await evaluate(lost, true); assert.equal(asked.length, 3); assert.deepEqual(read(lost).sort(), [...good].sort());
  assert.deepEqual(lost.replies.map(r => r.move), ["a", "b", "c"], "a move that is shown has left its place"); assert.deepEqual(arrange(lost).map(r => r.move), ["b", "a", "c"]);
  // A position that is left while its request hangs is asked about again at once. An answer that comes late is kept, a late failure is not.
  const slow = hung(), slower = hung(), left = position(); one.next = slow; on(left); const gone = evaluate(left); await turn(); on(other); assert.equal(left.estimates, null);
  one.next = slower; on(left); const back = evaluate(left); await turn(); assert.equal(asked.length, 5); on(other); slow.answer(all); await gone; assert.deepEqual(read(left).sort(), [...good].sort()); slower.fail(new Error("late")); await back; assert.deepEqual(read(left).sort(), [...good].sort());
  on(left); await evaluate(left, true); assert.equal(asked.length, 5);
  // The first answer stays: a proof may already stand on it.
  const first = hung(), twice = position(); one.next = first; on(twice); const old = evaluate(twice); await turn(); on(other); one.next = all; on(twice); await evaluate(twice);
  const kept = read(twice); first.answer(all.map(r => ({...r, score: -99}))); await old; assert.deepEqual(read(twice), kept); assert.deepEqual(kept, good); asked.length = 5;
  // Whoever leaves and is back before the first question was asked asks once.
  const soon = position(); on(soon); const early = evaluate(soon); on(other); on(soon); one.next = all; await Promise.all([early, evaluate(soon)]); assert.equal(asked.length, 6); assert.deepEqual(read(soon), good); asked.length = 5;
  // Nothing is asked about a position that is only passed, or not explored.
  const passed = position(); on(passed); const quick = evaluate(passed); on(other); await quick; off(); on(other); await evaluate(other); assert.equal(asked.length, 5);
}
// The thought of the computer. What drops it hangs up as well, because play.py stops a search only then, and the next move waits for it.
{
  const asked = [], said = [];
  const world = runInNewContext(part("let run=0;", "let broken=") + "let node, broken = false, sending = 0, auto = true, checked = null, deep = null;\n"
    + "const root = 'W:Wa1:Bh8', path = n => n.moves, side = () => 'W', over = () => node.over, computer = () => true, forced = () => false, players = () => 'pc', board = {}, wait = async () => {}, load = wait;\n"
    + "const $ = id => ({id, value: '1000', checked: true}), T = text => text, inWords = T, render = () => {}, cause = err => err.message, write = (el, text) => said.push(el.id + ' ' + text()), say = text => said.push(text());\n"
    + "const enter = async (n, id) => { if (id === run) node = n; }, child = (n, move) => ({moves: [...n.moves, move], state: {moves: []}, over: true});\n"
    + part("async function show(n){", "// Longer than the longest") + "\n;({show, anew, check: color => { checked = color; }, now: () => ({node, auto, checked})})",
    {asked, said, AbortController, performance, ask: (where, about, signal) => new Promise((answer, fail) => { asked.push({where, about: plain(about), signal, answer, fail}); signal?.addEventListener("abort", () => fail(signal.reason)); })});
  const {show, anew, check, now} = world, at = (...moves) => ({moves, state: {moves: ["a", "b"]}}), gone = () => asked.map(q => q.signal?.aborted);
  // Going back, Pause and Explore show a position, and that asks anew. The question before is given up, and says nothing on the page.
  const first = show(at("m")); await turn(); assert.deepEqual(gone(), [false]);
  const second = show(at()); await first; await turn(); assert.deepEqual(gone(), [true, false]); assert.deepEqual(asked[1].about.moves, []);
  assert.equal(now().auto, true); assert.deepEqual(said, []);
  asked[1].answer({move: "a", source: "x"}); await second; assert.deepEqual(plain(now().node.moves), ["a"]); assert.equal(asked.length, 2);
  // A new game, or another one, asks nothing at once.
  asked.length = 0; const third = show(at("m")); await turn(); anew(); await third; assert.deepEqual(gone(), [true]); assert.equal(now().auto, true); assert.deepEqual(said, []);
  // A question about the checked strategy that is given up does not end the strategy, and no search follows it. One that fails does both.
  asked.length = 0; check("W"); const fourth = show(at("m")); await turn(); assert.equal(asked[0].about.verified, true);
  const fifth = show(at("m")); await fourth; await turn(); assert.deepEqual(gone(), [true, false]); assert.equal(now().checked, "W"); assert.deepEqual(said, []);
  asked[1].fail(new Error("Outside verified strategy")); await turn(); assert.equal(now().checked, null); assert.equal(said.length, 1);
  assert.deepEqual(asked.map(q => q.about.verified), [true, true, undefined]); anew(); await fifth; assert.deepEqual(gone(), [true, true, true]);
  // Nothing in the page begins a new run without `anew`, or its thought would go on.
  assert.deepEqual(page.match(/.*(\+\+run\b|\brun\s*(\+\+|\+?=(?!=))).*/g).filter(line => !line.startsWith("let run=0;")), [part("const anew=", "let broken=").trim()]);
}
// The page itself: entering a position, looking for proofs of its moves, the line of the position, and the list of the moves.
{
  // As much of an element as the list of the moves needs. `touched` counts how often its children were put in or taken out.
  const element = () => ({
    children: [], touched: 0, classes: new Set(), querySelectorAll: () => [],  // "Deeper" has no buttons here
    get classList() { return {toggle: (name, on) => { this.classes[on ? "add" : "delete"](name); }}; },
    get firstChild() { return this.children[0]; }, get lastChild() { return this.children.at(-1); },
    append(...all) { this.touched++; for (const child of all) if (typeof child === "object") { child.remove = () => { this.touched++; this.children.splice(this.children.indexOf(child), 1); }; this.children.push(child); } },
  });
  const asks = [], signals = [], stops = {}, elements = {replies: element()}, header = element(), list = elements.replies;
  header.append(element()); list.append(header);
  const world = runInNewContext(source("i18n.js").split("// From here on only for pages")[0] + source("words.js") + source("board.js").match(/^const within.*$/m)[0]
    + "\nlet node = null, exploring = true, root = 'W:Wa1:Bh8', answers = {}, moving = null, evaluated = null, run = 1, sending = 0, broken = false;\nconst wait = () => new Promise(done => setTimeout(done)), $ = id => elements[id] ??= document.createElement(), board = {point() {}};\n"
    + "const ask = async (where, about, signal) => { const name = where + ' ' + about.moves.at(-1); asks.push(name); stops[name] = signal; if (where === '/settle') signals.push(signal); const a = await answers[name]; if (!a) throw new Error('busy'); return a; };\n"
    + "const render = () => { left(); if (exploring && !over()) evaluate(node); replies(); };\n"
    + ["texts", "cause", "inWords"].map(name => page.match(new RegExp(`^const ${name}=.*$`, "m"))[0]).join("\n") + "\n" + part("function path(n)", "// Shows a position, then plays on") + part("const LATE=", "function render(){")
    + part("let offered=false", "function tree(){") + part("const told=(at,proof)=>", '$("settle").onclick')
    + "\n;({learn, told, each, replies, enter: (n, id = run) => enter(n, id), here: () => node, on: n => { node = n; left(); }, say: a => { answers = a; }, moving: () => moving, line: () => $('settled').textContent})",
    {asks, signals, stops, elements, document: {createElement: element}, AbortController, setTimeout: (end, ms) => ms === 15000 || setTimeout(end)});
  const {learn, told, each, replies, enter, here, on, say, moving, line} = world;
  let fens = 0;
  const state = (...moves) => ({fen: `W:WKa1:BKh8:${++fens}`, result: "*", moves}), place = (...moves) => ({parent: null, children: [], state: state(...moves)});
  const go = score => ({kind: "cp", score, pv: []}), since = n => asks.slice(n).sort().join(), moves = at => at.replies.map(r => r.move).join("");
  const buttons = () => list.children.slice(1), settled = {verdict: "draw", source: "proof"};

  // "No answer" is asked about again when its position is entered, not when it is drawn, and the new answer then takes its place.
  const at = place("a", "b"), aside = place(), a = state("x"), b = state("x");
  say({"/state a": a, "/go a": go(-10), "/state b": b});
  await enter(at); await at.estimates;
  assert.equal(moves(at), "ab"); assert.equal(at.replies[1].estimate.kind, "failed");
  let n = asks.length; say({"/state b": b, "/go b": go(-50)});
  world.replies(); await turn(); assert.equal(since(n), "");
  await enter(aside); await enter(at); await at.estimates;
  assert.equal(since(n), "/go b,/state b"); assert.equal(at.replies[1].estimate.score, 50); assert.equal(moves(at), "ab");
  await enter(at); assert.equal(moves(at), "ba"); assert.deepEqual(buttons().map(b => b.value), ["b", "a"]);
  // Another position stops the questions of the one before, also where the next ones go out before it is drawn.
  const gone = place("x"), x = hung(); say({"/state x": state("x"), "/go x": x}); await enter(gone); while (!stops["/go x"]) await turn();
  assert.equal(stops["/go x"].aborted, false); await enter(aside); assert.equal(stops["/go x"].aborted, true); await aside.estimates;
  // While questions are out it waits for the last of them.
  const early = place("a", "b"), slow = hung(); say({"/state a": a, "/go a": slow, "/state b": b});
  await enter(early); const out = early.estimates; while (!early.replies?.[1].estimate) await turn();
  n = asks.length; await enter(early); await turn(); assert.equal(since(n), "");
  say({"/state b": b, "/go b": go(-50)}); slow.answer(go(-10)); await out; await turn(); await early.estimates;
  assert.equal(since(n), "/go b,/state b"); assert.equal(early.replies.find(r => r.move === "b").estimate.score, 50);

  // A position that loads late, for a run that is over, is not shown over the new one.
  await enter(place(), 0); assert.ok(here() === early);

  // The buttons of the moves stay, for a press that has begun: a proof changes only what they say, and other places move them.
  await enter(at); const kept = buttons(), touched = list.touched;
  learn(at.replies[1], settled); replies();
  assert.equal(list.touched, touched); assert.equal(kept[1].children[0].textContent, "+0.10 draw ✓"); assert.ok(kept[0].classes.has("best"));
  at.replies.reverse(); replies(); assert.deepEqual(buttons(), [...kept].reverse()); assert.ok(buttons()[1] === kept[0]); assert.ok(list.firstChild === header);

  // Proofs of the moves: after the estimates, and only of moves that the search left open and that have no answer yet.
  const many = place(..."abcdefg"), proof = Object.fromEntries([..."abcdefg"].map(m => [m, state("x")])), known = place();
  known.state = {...proof.c}; learn(known, settled);
  const ready = hung();
  say({...Object.fromEntries([..."abcdefg"].map(m => ["/state " + m, proof[m]])), "/state f": {fen: "", result: "Draw", moves: []}, "/go a": ready, "/go b": go(-20), "/go c": go(-30), "/go d": {kind: "win", score: -2}, "/go g": go(-5),
    "/settle a": settled, "/settle b": {verdict: "unknown"}, "/settle g": {verdict: "loss", source: "tables"}});
  await enter(many); while (many.replies.filter(r => r.estimate).length < 6) await turn();
  n = asks.length; const proving = each(many); await turn(); await turn(); assert.equal(since(n), "");
  ready.answer(go(-10)); await proving;
  assert.equal(since(n), "/settle a,/settle b,/settle g"); assert.equal(moving(), null);
  assert.deepEqual(plain(many.replies.filter(r => r.proof).map(r => [r.move, r.proof.verdict]).sort()), [["a", "draw"], ["b", "unknown"], ["g", "loss"]]);
  assert.equal(buttons().find(b => b.value === "a").children[0].textContent, "+0.10 draw ✓");
  n = asks.length; await each(many); assert.equal(since(n), "");
  // They also wait for a move whose "No answer" is being asked about again.
  const again = place("a", "b"), later = hung(), open = state("x"); say({"/state a": open, "/go a": go(-10), "/state b": b}); await enter(again); await again.estimates;
  say({"/state b": b, "/go b": later, "/settle a": settled, "/settle b": settled}); await enter(again); await turn();
  n = asks.length; const both = each(again); await turn(); await turn(); assert.equal(since(n), "");
  later.answer(go(-50)); await both; assert.equal(since(n), "/settle a,/settle b");
  // After a failure the rest is not asked about, and nothing stays "asking". Whoever leaves the position hangs up.
  const failing = place(..."abcd"); failing.replies = [..."abcd"].map(move => ({move, state: state("x"), estimate: {kind: "cp", score: 0}}));
  say({}); on(failing); n = asks.length; await each(failing); assert.equal(since(n), "/settle a,/settle b"); assert.ok(failing.replies.every(r => !r.proof));
  say({"/settle a": hung(), "/settle b": hung()}); each(failing); const mine = moving().stop.signal; await turn();
  assert.deepEqual(buttons().map(b => b.children[0].textContent), ["0.00 …", "0.00 …", "0.00", "0.00"]);
  assert.equal(signals.at(-1), mine); assert.equal(mine.aborted, false); on(many); assert.equal(mine.aborted, true); assert.equal(moving(), null);

  // The answer about a position is written in the line of an equal one that is on the board, but only an answer that settles it.
  const asked = place(), equal = place(), different = place(); equal.state = {...asked.state};
  on(asked); told(asked, {verdict: "asking"}); assert.equal(line(), "Looking for a proof…");
  on(equal); told(asked, {verdict: "unknown"}); assert.equal(line(), "Looking for a proof…");
  told(asked, settled); assert.equal(line(), "Proven draw");
  on(different); told(asked, {verdict: "win", source: "tables"}); assert.equal(line(), "Proven draw");
}
// A request is given up at its limit.
assert.ok(limits.length && limits.every(l => l.ms === 15000));
const signal = within(20); assert.equal(signal.aborted, false); limits.at(-1).end(); assert.equal(signal.aborted, true);
// Or before it, where somebody can stop it.
const giver = new AbortController(), sooner = within(20, giver.signal); assert.equal(sooner.aborted, false); giver.abort(); assert.equal(sooner.aborted, true);

// Deeper. Every estimate remembers the depth that was reached; the baseline is sent with the question.
resume(); set(16);
const at = n => ({fen: "W:WKe1:BKh8:" + n, result: "*"}), deepGo = (score, depth) => ({kind: "cp", score, depth, pv: []});
const d = {moves: [], children: [], state: {moves: ["a", "b", "c", "d", "e"]}};
on(d, {"/state a": at(1), "/go a": deepGo(-30, 16), "/state b": at(2), "/go b": deepGo(-20, 15), "/state c": at(3), "/go c": deepGo(-10, 16),
  "/state d": at(4), "/go d": {kind: "win", score: -4, depth: 16, pv: ["x", "y", "z", "w"]}, "/state e": {result: "Black wins"}});
await evaluate(d); set(14);
assert.ok(sent.filter(q => q.depth).slice(-4).every(q => q.depth === 16 && q.ms === 1500 && q.nodes === 25000));
assert.deepEqual(d.replies.map(r => [r.move, r.depth, r.tried]), [["e", undefined, undefined], ["d", 16, undefined], ["a", 16, undefined], ["b", 15, undefined], ["c", 16, undefined]]);
// Only an estimate in men is searched deeper: not the end of the game, not a forced win, not a settled move. "?" and "…" from Prove settle nothing.
const [, , ra, rb, rc] = d.replies;
// The depth is said only where a move has less than was asked: here b, once the baseline is 16 again.
assert.equal(reachedDepth(d), ""); set(16); assert.equal(reachedDepth(d), "Depth 15–16 of 16"); assert.equal(reachedDepth({replies: [ra, rc]}), ""); set(14); assert.equal(reachedDepth({}), "");
ra.proof = {verdict: "unknown"}; rb.proof = {verdict: "asking"};
assert.deepEqual(d.replies.map(deepens), [false, false, true, true, true]);
// The baseline had 1.5 s for each move and a deeper search has more: b, cut short at 15, can still be searched to 16.
assert.deepEqual(due(d, 16).map(r => r.move), ["b"]); assert.deepEqual(due(d, 18).map(r => r.move), ["a", "b", "c"]);
// A click: the moves are asked about at the same time, on the engines for estimates, and a move settled meanwhile keeps what it has.
const q18 = {"/go a": hung(), "/go b": hung(), "/go c": deepGo(5, 17)};
on(d, q18); let n = asks.length; said.length = 0;
deepen(d, 18); await turn();
assert.deepEqual(asks.slice(n), ["/go a", "/go b", "/go c"]); assert.deepEqual(plain(sent.at(-3)), {fen: "W:Wa1:Bh8", moves: ["a"], ms: 8000, depth: 18, nodes: 1e9});
assert.equal(running().at, d); assert.equal(running().depth, 18);
learn(rb, lost); q18["/go b"].answer(deepGo(-50, 18)); await turn(); assert.equal(running().at, d);
q18["/go a"].answer(deepGo(-40, 18)); await turn();
assert.deepEqual(asks.slice(n), ["/go a", "/go b", "/go c"]); assert.equal(running(), null);
// Sorted with the proofs when it ends: b is proved to win and stands above the estimates, whatever its own estimate.
assert.deepEqual(d.replies.map(r => [r.move, r.depth, r.tried]), [["e", undefined, undefined], ["d", 16, undefined], ["b", 15, undefined], ["a", 18, 18], ["c", 17, 18]]);
assert.equal(reachedDepth(d), "Time ran out: depth 17 of 18");
// c ended at its limit below 18: the same click asks nothing again.
n = asks.length; deepen(d, 18); await turn(); assert.equal(asks.length, n); assert.equal(running(), null); assert.deepEqual(due(d, 20).map(r => r.move), ["a", "c"]);
// A failure stops the search, says its cause once, and leaves the button to try again; the next search writes the status anew.
on(d, {}); n = asks.length;
deepen(d, 20); await turn();
assert.deepEqual(asks.slice(n), ["/go a", "/go c"]); assert.deepEqual(said, ["busy"]); assert.equal(running(), null); assert.deepEqual(due(d, 20).map(r => r.move), ["a", "c"]);
{ const q = {"/go a": hung(), "/go c": hung()}; on(d, q); deepen(d, 20); await turn(); assert.deepEqual(said, []); on(here, {}); q["/go a"].fail(new Error("aborted")); q["/go c"].fail(new Error("aborted")); await turn(); assert.deepEqual(said, []); }
// A search that was stopped ends without taking the next one with it.
{ const q = {"/go a": hung(), "/go c": hung()}, q2 = {"/go a": hung(), "/go c": hung()}; on(d, q); deepen(d, 20); await turn();
  on(here, {}); on(d, q2); deepen(d, 20); await turn(); const second = running();
  for (const m of "ac") q["/go " + m].fail(new Error("aborted")); await turn(); assert.equal(running(), second);
  on(here, {}); for (const m of "ac") q2["/go " + m].fail(new Error("aborted")); await turn(); }
// A move on the board stops it before anything else is asked; so does leaving, and switching Explore off.
for (const leave of [() => show({}), () => on(here, {}), () => { off(); on(d, {}); resume(); }]) {
  const q = {"/go a": hung(), "/go c": hung()}; on(d, q); n = asks.length;
  deepen(d, 20); await turn(); const stops = signals.slice(-2);
  leave(); assert.equal(running(), null); assert.deepEqual(stops.map(s => s?.aborted), [true, true]);
  q["/go a"].fail(new Error("aborted")); q["/go c"].answer(deepGo(1, 20)); await turn();
  assert.deepEqual(asks.slice(n), ["/go a", "/go c"]); assert.equal(ra.tried, 18); assert.equal(rc.tried, 18);
}
// Showing the position that is on the board again does not stop it.
{ const q = {"/go a": hung(), "/go c": deepGo(1, 20)}; on(d, q); n = asks.length;
  deepen(d, 20); await turn(); const same = running(); show(d); assert.equal(running(), same);
  q["/go a"].answer(deepGo(-41, 20)); await turn();
  assert.deepEqual(asks.slice(n), ["/go a", "/go c"]); assert.equal(running(), null); assert.equal(ra.depth, 20); assert.equal(rc.depth, 20); }
// Another depth while it runs: the question on its way is not given up, and the next ones have the new depth.
{ const q = {"/go a": hung(), "/go c": deepGo(2, 22)}; on(d, q); n = sent.length;
  deepen(d, 21); await turn(); const first = running();
  deepen(d, 22); assert.equal(running(), first); assert.equal(first.depth, 22); assert.equal(first.stop.signal.aborted, false); assert.equal(sent.length, n + 2);
  q["/go a"].answer(deepGo(-42, 21)); await turn();
  assert.deepEqual(sent.slice(n).map(s => s.moves.at(-1) + s.depth), ["a21", "c21", "a22"]);
  assert.equal(running(), null); assert.equal(ra.tried, 22); assert.equal(rc.depth, 22); }
// Four questions at a time: the fifth goes out when one of them is answered, and the search ends with the last answer.
const six = [..."abcdef"], hangs = () => Object.fromEntries(six.map(m => ["/go " + m, hung()])), all = depth => Object.fromEntries(six.map(m => ["/go " + m, deepGo(0, depth)]));
const wide = async () => { const w = {moves: [], children: [], state: {moves: six}};
  on(w, Object.fromEntries(six.flatMap((m, i) => [["/state " + m, at(50 + i)], ["/go " + m, deepGo(-i, 14)]]))); await evaluate(w); return w; };
{ const w = await wide(), q = hangs(); on(w, q); n = asks.length;
  deepen(w, 16); await turn(); assert.deepEqual(asks.slice(n), ["/go f", "/go e", "/go d", "/go c"]);
  // Its new estimate is the best, and is shown at once, but the moves keep their places until the end: somebody may be about to click one.
  const before = drawn.length; q["/go d"].answer(deepGo(-99, 16)); await turn(); assert.deepEqual(asks.slice(n + 4), ["/go b"]);
  assert.deepEqual(drawn.slice(before), ["f,e,d,c,b,a"]);
  for (const m of "abcef") q["/go " + m].answer(deepGo(0, 16)); await turn();
  assert.deepEqual(asks.slice(n + 4), ["/go b", "/go a"]); assert.equal(running(), null); assert.ok(w.replies.every(r => r.depth === 16 && r.tried === 16));
  // Another depth when only two questions are on their way: the moves that are due now make it four again.
  const p = hangs(); on(w, p); n = sent.length; const tags = () => sent.slice(n).map(s => s.moves.at(-1) + s.depth); deepen(w, 18); await turn();
  const first = tags().map(t => t[0]); for (const m of first) p["/go " + m].answer(deepGo(0, 18)); await turn(); assert.equal(tags().length, 6);
  const late = tags().slice(4).map(t => p["/go " + t[0]]), next = hangs(); Object.assign(p, next);
  deepen(w, 20); assert.deepEqual(tags().slice(6), first.slice(0, 2).map(m => m + 20));
  Object.assign(p, all(20)); for (const a of late) a.answer(deepGo(0, 18)); await turn(); assert.equal(running()?.depth, 20);
  for (const m of first.slice(0, 2)) next["/go " + m].answer(deepGo(0, 20)); await turn();
  assert.equal(tags().length, 12); assert.equal(running(), null); assert.ok(w.replies.every(r => r.depth === 20 && r.tried === 20)); }
// A failure among four: nothing more is asked and the others are given up at once, so the next click starts a search of its own.
{ const w = await wide(), q = hangs(); on(w, q); n = asks.length;
  deepen(w, 16); await turn(); const stop = running().stop.signal;
  q["/go f"].fail(new Error("engine error")); await turn();
  assert.deepEqual(said, ["engine error"]); assert.equal(running(), null); assert.equal(stop.aborted, true);
  q["/go e"].answer(deepGo(0, 16)); for (const m of "dc") q["/go " + m].fail(new Error("aborted")); await turn();
  assert.deepEqual(asks.slice(n), ["/go f", "/go e", "/go d", "/go c"]); assert.deepEqual(said, ["engine error"]); assert.ok(w.replies.every(r => r.depth === 14 && !r.tried));
  Object.assign(q, all(18)); deepen(w, 18); await turn(); assert.equal(asks.length, n + 10); assert.deepEqual(said, []); assert.ok(w.replies.every(r => r.depth === 18)); }
// An answer with less depth than the move has does not take its place, and the move is not asked for that depth again.
on(d, {"/go a": deepGo(-99, 20), "/go c": deepGo(-3, 24)}); deepen(d, 24); await turn();
assert.deepEqual([ra.depth, ra.tried, ra.estimate.score], [21, 24, 42]); assert.deepEqual([rc.depth, rc.estimate.score], [24, 3]); assert.equal(due(d, 24).length, 0);
// A move that no deeper search has asked about did not run out of time.
assert.equal(reachedDepth({replies: [{...ra, depth: 14, tried: undefined}, {...ra, depth: 21, tried: 22}]}), "Time ran out: depth 21 of 22");
// A higher baseline searches the moves on the board at once, a lower one nothing. A search that runs there is not changed by it.
{ const began = [], box = {value: "14", selectedIndex: 0}, at = {replies: [{estimate: {}}]};
  const choose = (i, deep = null) => { began.length = 0; Object.assign(box, {value: ["14", "16"][i], selectedIndex: i}); runInNewContext(page.match(/^\$\("depth"\)\.onchange=.*$/m)[0] + "\nbox.onchange();",
    {$: () => box, box, deep, node: at, exploring: true, over: () => false, replies() {}, deepen: (n, depth) => began.push(depth)}); return began.join(); };
  assert.equal(choose(1), "16"); assert.equal(choose(0), ""); assert.equal(choose(1, {}), ""); }
// The baseline keeps the focus after a choice. Left and right would change it back on some systems; the other keys are needed to choose.
{ const pressed = [], depth = {matches: () => true}, other = {matches: () => true}; let key, kept;
  runInNewContext(part('document.addEventListener("keydown"', "// Not a `task`: the game goes on"),
    {document: {addEventListener: (_, f) => { key = f; }}, editing: false, $: id => id === "depth" ? depth : {click: () => pressed.push(id)}});
  const press = (target, name) => { pressed.length = 0; kept = true; key({key: name, target, preventDefault() { kept = false; }}); return pressed.join() + (kept ? "" : " taken"); };
  assert.deepEqual(["ArrowLeft", "ArrowRight", "ArrowUp", "ArrowDown", "Home", "End"].map(k => press(depth, k)), ["back taken", "ahead taken", "", "", "", ""]);
  assert.equal(press(other, "ArrowLeft"), ""); }
// Nothing about depth outside the part that the website hides.
const inside = id => page.indexOf('id="proving"') < page.indexOf('id="' + id + '"') && page.indexOf('id="' + id + '"') < page.indexOf('id="settled"');
assert.ok(["base", "depth", "reached", "deeper"].every(inside)); assert.ok(!/id="base"[^>]*hidden/.test(page));
// The move on the board hangs up before its position is asked for.
assert.ok(page.indexOf("if(deep&&n!==deep.at)") < page.indexOf("await enter(n,id)"));
console.log("Passed the estimates and proofs of the possible moves.");
