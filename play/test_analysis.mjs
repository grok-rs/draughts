// The page of the analysis without a browser: the rules that it plays by, how it puts together what the engine finds, what a line tells, and
// the signs in a game that is copied.
// wasm/check.mjs compares the rules with the engine, and wasm/check-pages.mjs uses the page itself.
import assert from "node:assert/strict";
import {readFileSync} from "node:fs";
import {runInNewContext} from "node:vm";

const source = name => readFileSync(new URL(name, import.meta.url), "utf8");
const {Known, Rules, Story, START, readGame, readText, writeGame, looks} = runInNewContext(`const T = (text, values = {}) => text.replace(/##.*$/, "").replace(/\\{(\\w+)(?:\\|([^}]*))?\\}/g, (_, name, forms) => forms ? forms.split("|")[values[name] === 1 ? 0 : 1] : values[name]);
  ${["board.js", "rvb.js", "rules.js", "known.js", "story.js"].map(source).join("\n")};({Known: {keyOf, known, knowledge, learn, raise, best, shows, share, step, verdictOf: k => k.level}, Rules, Story, START, readGame, readText, writeGame, looks})`);
const same = (a, b, note) => assert.equal(JSON.stringify(a), JSON.stringify(b), note), moves = fen => [...Rules.stateOf(Rules.keyOf(fen)).moves].sort();

// The rules: seven moves at the start, a capture has to be made and to its end, a man goes on as a king, and a side without a move has lost.
assert.equal(moves(START).length, 7);
same(moves("W:Wc3,a1:Bd4,h8"), ["c3:e5"]); same(moves("W:Wc3:Bd4,f6"), ["c3:e5:g7"]);
assert.ok(moves("W:Wf6:Be7,c7").every(m => m.startsWith("f6:d8:")), "crowned in the middle of a capture");
assert.equal(Rules.stateOf("W:W:Bh8").result, "Black wins"); assert.equal(Rules.stateOf("B:Wb6,c5:Ba7").result, "White wins");

// The position of Sergey Boyko: from the text to the line and back.
const fen = "W:Wa1,a3,a5,c1,e3,f4,g3,h2,g1:Ba7,b8,c7,e7,g7,h8,h6,d2";
let now = fen; for (const move of ["g1-f2", "d2-e1"]) now = Rules.follow(now, move);
assert.equal(looks(now), looks("W:Wa1,a3,a5,c1,e3,f4,g3,h2,f2:Ba7,b8,c7,e7,g7,h8,h6,Ke1"));
const line = "c1-b2 c7-b6 a5:c7 b8:d6 f4-e5 d6:f4:d2 g3-h4 e1:g3 h2:f4".split(" "), {states, doubt} = Rules.replay(now, line);
assert.equal(states.length, line.length + 1); assert.ok(!doubt);
const short = Rules.replay(now, ["c1b2", "c7b6", "a5c7"]); same(short.states.slice(1).map(s => s.move), ["c1-b2", "c7-b6", "a5:c7"]);
assert.equal(Rules.replay(now, ["c1-b2", "a1-h8"]).states.length, 2, "a move that is not possible ends it");
const strikes = Story.strikes(Story.stepsOf(now, line)), given = strikes.reduce((sum, s) => sum + s.gives.men, 0);
assert.ok(given >= 4 && strikes.some(s => s.takes.kings === 1), JSON.stringify(strikes)); assert.match(strikes.map(Story.tell).join(), /White gives \d men and takes .*king/);
assert.match(Story.diagram(now, "c1-b2", "W"), /^<svg/);

// What the engine finds, for the side to move, is kept for White: a position that Black wins, with Black to move, is good for Black.
const node = (fen, parent = null, move) => ({state: Rules.stateOf(Rules.keyOf(fen)), parent, move}), on = (n, move) => node(Rules.follow(n.state.fen, move), n, move);
const cp = (move, score, depth, more = {}) => ({move, kind: "cp", score, depth, ...more});
const past = (from, to, make) => Array.from({length: to - from + 1}, (_, i) => ({depth: from + i, all: make(from + i)}));
const tell = (n, past, more = {}) => { const {depth, all} = past.at(-1), k = Known.knowledge(n); return [Known.learn(k, {depth, nodes: 1, at: null, lines: all.map(v => ({...v, pv: [v.move]})), all, past, ...more}), k][1]; };
{
  const black = tell(node("B:Wa1:Bh8,f8"), past(1, 9, d => [{move: "h8-g7", kind: "win", score: 7, depth: d}, cp("f8-e7", 5, d)]));
  same([black.order[0], Known.best(black).score, Known.share(Known.best(black)), Known.verdictOf(black)], ["h8-g7", -7, 0, -3]);
  const start = node(START), k = tell(start, past(1, 12, d => [cp("c3-d4", 10, d), cp("c3-b4", 4, d)]));
  // A search that begins again says less at first, and nothing is lost by that. Every move of the engine is good for the side that makes it.
  assert.equal(Known.learn(k, {depth: 3, nodes: 1, at: null, lines: [{move: "c3-d4", pv: ["c3-d4", "h6-g5"]}], all: [], past: past(1, 3, d => [cp("c3-b4", 900, d)])}), false); same([k.depth, k.order[0], Known.best(k).score, k.chains.get("c3-d4")], [12, "c3-d4", 10, ["c3-d4"]]);
  // What is found after a move, by a deeper search, is what the move is worth, up to the first position.
  const after = on(start, "c3-d4"); tell(after, past(1, 15, d => [cp("d6-c5", 300, d), cp("b6-a5", 20, d)])); Known.raise(after);
  same([Known.best(k), k.order[0], k.all.get("c3-d4")], [{kind: "cp", score: 4, depth: 12}, "c3-b4", {kind: "cp", score: -300, depth: 16}]);
  // The words wait until a value is past its limit by a margin or for a second depth. The number does not.
  const calm = node("W:Wc3:Bf6"), at = (d, score) => { const k = tell(calm, past(d, d, d => [cp("c3-d4", score, d)])); return [Known.verdictOf(k), Known.best(k).score]; };
  same([at(1, 30), at(2, 45), at(3, 30), at(4, 45), at(5, 45), at(6, 125), at(7, 95), at(8, 260), at(9, 90)], [[0, 30], [0, 45], [0, 30], [0, 45], [1, 45], [2, 125], [2, 95], [2, 260], [2, 90]]);
  // A position that is solved at once is shown at once.
  const won = node("W:WKg1,Kh2:BKd4"), solved = [{depth: 1, all: [{move: "g1:e3", kind: "win", score: 3, depth: 1}]}]; assert.ok(!Known.shows(tell(won, solved))); assert.ok(Known.shows(tell(won, solved, {done: "solved"}), 8));
}
// With kings the draw rules count the moves before, so the same pieces after another game are another position. Elsewhere the way does not matter.
{
  const game = (fen, ...moves) => moves.reduce(on, node(fen)), kings = game("W:WKa1:BKb8", "a1-b2", "b8-a7", "b2-a1", "a7-b8"), again = [kings, game("W:WKa1:BKb8", "a1-b2", "b8-a7", "b2-a1", "a7-b8", "a1-b2", "b8-a7", "b2-a1", "a7-b8"), node("W:WKa1:BKb8")];
  assert.equal(new Set(again.map(n => n.state.fen)).size, 1); assert.equal(new Set(again.map(Known.keyOf)).size, 3); assert.notEqual(Known.knowledge(again[0]), Known.knowledge(again[2]));
  assert.equal(Known.keyOf(again[2]), again[2].state.fen); assert.equal(Known.keyOf(game("W:Wa1,c1:Bh8", "a1-b2", "h8-g7", "c1-d2")), Known.keyOf(game("W:Wa1,c1:Bh8", "c1-d2", "h8-g7", "a1-b2")));
}

// Signs go out with a game and come back: beside the move, after a blank, and as the numbers that other programs write.
const signs = text => { const out = []; (function walk(n) { for (const c of n.children) { out.push(c.move + (c.sign ?? "")); walk(c); } })(readGame(text).first); return out; };
const game = `[FEN "${fen}"] 1. g1-f2! d2-e1 2. f4-g5?? (2. c1-b2!! {gives men first} 2... c7-b6) 2... h6:f4:d2 *`;
const all = ["g1-f2!", "d2-e1", "f4-g5??", "h6:f4:d2", "c1-b2!!", "c7-b6"];
same(signs(game), all); same(signs(game.replace("f2!", "f2 !").replace("g5??", "g5 $4").replace("b2!!", "b2 $3")), all);
const read = readText(game)[0].read(), copied = writeGame(read.root, read.first); same(signs(copied), all); assert.ok(copied.includes("{gives men first}"));

console.log("Passed the rules, what is known, the stories and the signs of the page of the analysis.");
