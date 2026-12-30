// The page of the analysis without a browser: the rules that it plays by, what a line tells, and the signs in a game that is copied.
// wasm/check.mjs compares the rules with the engine, and wasm/check-pages.mjs uses the page itself.
import assert from "node:assert/strict";
import {readFileSync} from "node:fs";
import {runInNewContext} from "node:vm";

const source = name => readFileSync(new URL(name, import.meta.url), "utf8");
const {Rules, Story, START, readGame, readText, writeGame, looks} = runInNewContext(`const T = (text, values = {}) => text.replace(/##.*$/, "").replace(/\\{(\\w+)(?:\\|([^}]*))?\\}/g, (_, name, forms) => forms ? forms.split("|")[values[name] === 1 ? 0 : 1] : values[name]);
  ${["board.js", "rvb.js", "rules.js", "story.js"].map(source).join("\n")};({Rules, Story, START, readGame, readText, writeGame, looks})`);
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

// Signs go out with a game and come back: beside the move, after a blank, and as the numbers that other programs write.
const signs = text => { const out = []; (function walk(n) { for (const c of n.children) { out.push(c.move + (c.sign ?? "")); walk(c); } })(readGame(text).first); return out; };
const game = `[FEN "${fen}"] 1. g1-f2! d2-e1 2. f4-g5?? (2. c1-b2!! {gives men first} 2... c7-b6) 2... h6:f4:d2 *`;
const all = ["g1-f2!", "d2-e1", "f4-g5??", "h6:f4:d2", "c1-b2!!", "c7-b6"];
same(signs(game), all); same(signs(game.replace("f2!", "f2 !").replace("g5??", "g5 $4").replace("b2!!", "b2 $3")), all);
const read = readText(game)[0].read(), copied = writeGame(read.root, read.first); same(signs(copied), all); assert.ok(copied.includes("{gives men first}"));

console.log("Passed the rules, the stories and the signs of the page of the analysis.");
