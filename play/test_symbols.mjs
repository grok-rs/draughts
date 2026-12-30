// The signs of moves.
import assert from "node:assert/strict";
import {readFileSync} from "node:fs";
import {runInNewContext} from "node:vm";

const source = name => readFileSync(new URL(name, import.meta.url), "utf8");
const S = runInNewContext(source("symbols.js") + "\n;Signs"), {LIMITS, points, chain, looked, restless, signOf, signsOf} = S;
const WORDS = runInNewContext(source("words.js") + "\n;WORDS");
const same = (a, b, note) => assert.equal(JSON.stringify(a), JSON.stringify(b), note);
const cp = (score, depth = 20) => ({kind: "cp", score, depth}), win = n => ({kind: "win", score: n, depth: 20});
const sign = (about, before) => signOf({moves: 6, move: "c3-d4", looked: {found: 1, wrong: 0, since: 1}, ...about, other: about.other && {move: "a1-b2", ...about.other}}, before);
const is = (wanted, about, note) => { const said = sign(about); assert.equal(said.sign, wanted, note ?? JSON.stringify(about)); for (const [text, values] of said.why) {
  assert.ok(Object.hasOwn(WORDS, text), "No words: " + text);
  for (const [, name] of text.matchAll(/\{(\w+)/g)) assert.ok(Object.hasOwn(values, name), `${text}: no ${name}`);
} return said; };

// Points: symmetrical, always rising, and flat where the result is settled.
for (let v = -3000; v < 3000; v += 10) { assert.ok(points(cp(v)) <= points(cp(v + 10))); assert.ok(Math.abs(points(cp(v)) + points(cp(-v)) - 1) < 1e-9); }
assert.ok(points(cp(500)) - points(cp(200)) < .03); assert.ok(points(cp(200)) - points(cp(0)) > .45);
same([win(9), win(-9), {kind: "method", score: 300}].map(points), [1, 0, 1]);

// Errors: the result changes, or a good part of the chances goes.
is("??", {played: cp(-6), other: cp(477)}); is("??", {played: cp(-400), other: cp(0)}); is("??", {played: win(-12), other: win(20)}); is("??", {played: win(-12), other: cp(500)});
is("?", {played: cp(10), other: cp(85)}); is("", {played: cp(0), other: cp(40)});
is("", {played: cp(200), other: cp(600)}, "won is won"); is("", {played: win(60), other: win(8)}, "a slower win is no error"); is("", {played: win(-8), other: cp(-400)}, "nothing is left to lose");
same(is("??", {played: cp(-6), other: cp(477)}).why, [["Gives away the win: {move} was winning", {move: "a1-b2"}]]);
same(is("?", {played: cp(10), other: cp(85), chain: {given: 1, short: 1, gain: -1, king: false, stays: true, moves: ["c3-d4", "e5:c3"]}}).why, [["Loses {n} {n|man|men} after {line}: {move} was better", {n: 1, line: "e5:c3", move: "a1-b2"}]]);

// An only move gets a sign if it is not obvious.
const only = {played: cp(0), other: cp(-400)}, late = {found: 6, wrong: 0, since: 6};
is("", {...only, moves: 1, other: undefined}); is("", only); assert.equal(sign(only).why[0][0], "The only move that does not lose");
is("", {played: cp(0), other: cp(0)}, "to keep a draw is nothing special if others do it, too");
is("!", {...only, looked: late}); is("", {...only, looked: late, move: "c3:e5", taken: 1}, "taking back"); is("!", {...only, looked: late, move: "c3:e5"}, "which way to capture");
const strike = {given: 1, short: 0, gain: 1, king: false, moves: []}, gives = n => ({given: 1, short: n, gain: 0, king: false, moves: []});
is("!", {...only, chain: strike}); is("", {...only, chain: strike, taken: 1}, "only wins back what was taken"); is("", {...only, chain: {...strike, gain: 0}}, "a plain exchange");
is("!", {...only, chain: gives(1)}); is("!!", {...only, chain: gives(2)}); is("!!", {...only, chain: gives(1), looked: late});
is("!!", {...only, looked: {found: 14, wrong: 10, since: 14}}); is("!", {...only, looked: {found: 14, wrong: 6, since: 14}});
is("!", {...only, idle: cp(-300)}); is("!!", {played: cp(400), other: cp(0), idle: cp(0), looked: {found: 8, wrong: 0, since: 8}});
is("!", {...only, idle: cp(-300), looked: {found: 8, wrong: 0, since: 8}}, "a draw that needs the opponent to move is no zugzwang that wins");
is("!", {...only, chain: gives(2), planned: true}); is("", {...only, chain: strike, planned: true});
is("!", {...only, chain: gives(2), planned: "!!"}); is("!!", {...only, chain: gives(2), planned: "!"}, "the hard move of a combination that began with an easier one");
// `why` says what the sign rests on.
same(sign({...only, chain: gives(2), looked: {found: 12, wrong: 9, since: 12}}).why.map(w => w[0]), ["The only move that does not lose", "Gives {n} {n|man|men}", "At first it looks like an error"]);

// When a sign is shown.
const when = (depth, since, more = {}) => sign({played: cp(-400, depth), other: cp(0, depth), looked: {found: Infinity, wrong: depth, since}, ...more}).state;
same([when(12, 1), when(13, 12), when(13, 11), when(15, 13), when(15, 12), when(31, 29)], ["wait", "wait", "likely", "likely", "sure", "likely"]);
assert.equal(when(14, 1), "likely");
assert.equal(when(3, 1, {played: win(-5), other: {...cp(0, 3), exact: true}}), "sure", "what is proved needs no depth");
assert.equal(sign({played: cp(10, 13), other: cp(85, 13)}).sign, "", "no pale ?"); assert.equal(sign({played: cp(10, 15), other: cp(85, 15)}).sign, "?");
// A sign that was sure is pale while the comparison comes out new, and gone only when it is another one.
{
  const at = (depth, since, a, b) => ({moves: 6, move: "c3-d4", played: cp(a, depth), other: {move: "a1-b2", ...cp(b, depth)}, looked: {found: Infinity, wrong: depth, since}}), shown = s => [s.sign, s.state];
  const sure = signOf(at(15, 1, -400, 0)), again = signOf(at(17, 17, -400, 0), sure), still = signOf(at(18, 18, -400, 0), again);
  same([sure, again, still, signOf(at(17, 17, -400, 0))].map(shown), [["??", "sure"], ["??", "likely"], ["??", "likely"], ["??", "wait"]]); same(shown(signOf(at(18, 18, 0, 0), again)), ["", "wait"]);
  const bad = signOf(at(15, 1, 10, 85)); same(shown(signOf(at(16, 16, 10, 85), bad)), ["?", "likely"]);
}
// A sign stays when the value moves a little around its limit.
const edge = {played: cp(0), other: cp(-115), looked: late};
assert.ok(points(edge.played) - points(edge.other) < LIMITS.changed); assert.equal(sign(edge).sign, ""); assert.equal(sign(edge, {sign: "!"}).sign, "!"); assert.equal(sign({...edge, other: cp(-40)}, {sign: "!"}).sign, "");

// Chains: an exchange, a strike, a man given for nothing at once, a king, a crowning in the middle of a capture.
const cut = c => [c.given, c.short, c.gain, c.king, c.moves.length];
same(cut(chain("W:Wc3,b2:Bd6,e7", ["c3-d4", "e7-f6"])), [0, 0, 0, false, 0]);
same(cut(chain("W:Wc3,b2,d2:Be5,f6", ["c3-d4", "e5:c3", "b2:d4", "f6-g5"])), [1, 0, 0, false, 3]);
same(cut(chain("W:Wc3,h2:Be5,h8", ["c3-d4", "e5:c3", "h2-g3", "h8-g7"])), [1, 1, -1, false, 2]);
same(cut(chain("W:WKc3,h2:Be5,h8", ["c3-d4", "e5:c3", "h2-g3"])), [1, 3, -3, true, 2]);
same(cut(chain("W:Wc3,d2,h2:Bb4,e7,f6", ["c3:a5", "f6-g5"])), [0, 0, 1, false, 1]);
same(cut(chain("W:Wd4,h2:Be5,g7,b8", ["d4:f6", "g7:e5"])), [0, 0, 0, false, 2]);  // the opponent takes back: nothing was offered
same(cut(chain("W:We5,a1:Bd6,b6,h6", ["e5:c7:a5", "h6-g5"])), [0, 0, 2, false, 1]);
same(cut(chain("W:Wf6:Be7,b6,h2", ["f6:d8:a5"])), [0, 0, 4, false, 1]);

// Men that come back a little later were not lost: the reason says so only if they are still gone some moves on, and if so many are known.
{
  const fen = "W:Wa3,c3,b2,h2:Bb8,d6,g7", lost = ["c3-d4", "d6-e5", "d4:f6", "g7:e5"], stays = (...more) => chain("W:Wc3,b2,h2,a1:Be5,h8,b8,a5", ["c3-d4", "e5:c3", ...more]).stays;
  assert.equal(stays(), false, "nothing is known after it"); assert.equal(stays("h2-g3", "h8-g7", "b2:d4", "b8-a7", "g3-f4", "g7-h6", "f4-g5"), false, "one comes back");
  assert.equal(stays("h2-g3", "h8-g7", "a1-b2", "g7-h6", "b2-a3", "b8-a7", "g3-h4", "a7-b6"), true); assert.equal(chain(fen, lost).stays, false);
}
is("?", {played: cp(10), other: cp(85), chain: {given: 1, short: 1, gain: -1, king: false, stays: false, moves: ["c3-d4", "e5:c3"]}});

// The way to a result.
const way = list => list.map(([depth, a, b]) => ({depth, played: cp(a), other: cp(b)}));
same(looked(way([[8, -250, 0], [9, -200, 0], [10, 0, 0], [11, 300, 0], [12, 310, 0]])), {found: 11, wrong: 9, since: 11});
same(looked(way([[12, 310, 0], [11, 300, 0], [10, 320, 0]])), {found: 10, wrong: 0, since: 10});
assert.equal(looked(way([[5, 0, 0]])).found, Infinity); assert.equal(looked([]).since, Infinity);
assert.equal(restless(way([[6, 0, -5], [7, 3, 0], [8, 1, 0]])), false); assert.equal(restless(way([[6, 600, 580], [8, 650, 640]])), false);
assert.equal(restless(way([[6, 0, -5], [8, 90, 0]])), true); assert.equal(restless(way([[6, -300, 0], [8, 0, 0]])), true); assert.equal(restless([]), true);

// From what explorer.js sends: the best other move at each depth, and a move that is not there yet is left out.
const sent = [{depth: 1, all: [{move: "a1-b2", ...cp(9, 1)}]}, {depth: 2, all: [{move: "a1-b2", ...cp(9, 2)}, {move: "c1-d2", ...win(-3)}, {move: "e1-d2", ...cp(-700, 2)}]}];
same(S.history(sent, "c1-d2").map(h => [h.depth, h.played.kind, h.other.move]), [[2, "win", "a1-b2"]]); same(S.history(sent, "a1-b2").map(h => h.other.move), ["a1-b2", "e1-d2"]);

// The position of Sergey Boyko as champion 6.1 saw it in the search without tables, one depth after the other. The depths
// in the file do not count the move itself.
const owner = JSON.parse(source("boyko.json"));
const worth = ([kind, score]) => kind === "cp" ? score : Math.sign(score) * (8000 - Math.abs(score));
function shown(ply, move) {
  const {fen, moves, lines, depths} = owner[ply], history = [], seen = []; let before;
  for (const [i, all] of depths.entries()) {
    const value = m => ({kind: all[m][0], score: all[m][1], depth: all[m][2] + 1});
    const other = Object.keys(all).filter(m => m !== move).reduce((a, b) => worth(all[b]) > worth(all[a]) ? b : a);
    history.push({depth: i + 2, played: value(move), other: value(other)});
    before = signOf({moves, move, played: value(move), other: {move: other, ...value(other)}, looked: looked(history), chain: chain(fen, lines[move])}, before);
    const now = before.state === "wait" ? "" : before.sign; if (now !== (seen.at(-1) ?? "")) seen.push(now);
  }
  return {seen, last: before};
}
same(shown(0, "g1-f2").seen, ["!"]); same(shown(2, "c1-b2").seen, ["!!"]); same(shown(2, "f4-g5").seen, ["??"]); same(shown(6, "f4-e5").seen, ["!!"]);
same(shown(2, "f4-g5").last.why, [["Gives away the win: {move} was winning", {move: "c1-b2"}]]);
assert.ok(shown(2, "c1-b2").last.why.some(([text]) => text === "At first it looks like an error"));

// In a game the later moves of a combination get less than the first, but only if the game goes the way that was shown.
const step = (move, line) => ({about: {moves: 5, move, ...only, other: {move: "h2-g3", ...only.other}, looked: {found: 1, wrong: 0, since: 1}, chain: gives(2)}, line});
const reply = move => ({about: {moves: 1, move}}), first = ["a1-b2", "c3:a1", "e3-d4", "c5:e3", "g3-f4"];
same(signsOf([step("a1-b2", first), reply("c3:a1"), step("e3-d4", first.slice(2)), reply("c5:e3"), step("g3-f4", ["g3-f4"])]).map(s => s.sign), ["!!", "", "!", "", "!"]);
same(signsOf([step("a1-b2", first), reply("h8-g7"), step("e3-d4", ["e3-d4"])]).map(s => s.sign), ["!!", "", "!!"]);

console.log("Passed the signs of moves.");
