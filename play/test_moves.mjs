// Explore: what a move is worth, how it reads, and when its estimates are asked for.
import assert from "node:assert/strict";
import {readFileSync} from "node:fs";
import {runInNewContext} from "node:vm";

const source = name => readFileSync(new URL(name, import.meta.url), "utf8"), page = source("index.html");
const part = (from, to) => page.slice(page.indexOf(from), page.indexOf(to));
const asks = [], drawn = [];
const world = runInNewContext(source("i18n.js").split("// From here on only for pages")[0] + source("words.js")
  + "\nlet node, exploring = true, root = 'W:Wa1:Bh8', answers = {};\nconst path = n => n.moves, wait = () => Promise.resolve(), replies = () => drawn.push(node.replies.map(r => r.move).join());\n"
  + "const ask = async (where, about) => { asks.push(where + ' ' + about.moves.at(-1)); const a = answers[where + ' ' + about.moves.at(-1)]; if (!a) throw new Error('busy'); return a; };\n"
  + page.match(/^const inWords=.*$/m)[0] + "\n" + part("const LATE=", "// Fixed, and apart from")
  + "\n;({ended, searched, worth, reads, evaluate, speak: code => { lang = code; }, on: (n, a) => { node = n; answers = a; }, off: () => { exploring = false; }})", {asks, drawn, AbortSignal});
const {ended, searched, worth, reads, evaluate, speak, on, off} = world;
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

// The estimates of a position: asked for once at a time, sorted with the last one, and "No answer" stays.
const go = score => ({kind: "cp", score, pv: []}), open = {result: "*"};
const here = {moves: [], children: [], state: {moves: ["a", "b", "c"]}};
on(here, {"/state a": open, "/go a": go(10), "/state b": open, "/state c": {result: "Black wins"}});
const first = evaluate(here); assert.equal(evaluate(here), first);
await first;
assert.equal(here.estimates, null);
assert.deepEqual(here.replies.map(r => [r.move, r.estimate.kind]), [["c", "won"], ["a", "cp"], ["b", "failed"]]);
assert.equal(asks.length, 5); assert.equal(drawn.at(-1), "c,a,b");
on(here, {"/state b": open, "/go b": go(-500)});
await evaluate(here); assert.equal(asks.length, 5);
assert.deepEqual(here.replies.map(r => r.move), ["c", "a", "b"]);
// Nothing is asked about a position that is not on the board, or not explored.
const other = {moves: ["a"], children: [], state: {moves: ["d"]}};
await evaluate(other); assert.equal(other.replies[0].estimate, undefined); assert.equal(asks.length, 5);
on(other, {}); off(); await evaluate(other); assert.equal(asks.length, 5);
console.log("Passed the estimates and proofs of the possible moves.");
