// Reading and writing games as text.
import assert from "node:assert/strict";
import {readFileSync} from "node:fs";
import {runInNewContext} from "node:vm";

const {START, writeGame, readGame, readPosition, findMove} = runInNewContext(
  readFileSync(new URL("board.js", import.meta.url), "utf8") + "\n;({START, writeGame, readGame, readPosition, findMove})");
const shape = n => [n.move, n.comment, n.children.map(shape)];
const same = (a, b) => assert.equal(JSON.stringify(a), JSON.stringify(b));

const text = "{before} 1. c3-b4 {good\nmove} (1. g3-f4 f6-g5 (1... b6-a5 2. b2-c3) 2. f4-e5) 1... b6-a5 2. b4-c5 (2. g3-h4) *";
for (const head of ["", '[Event "x"]\n[GameType "25"]\n\n', `[FEN "${START.replace("W:", "B:")}"]\n`]) {
  const game = readGame(head + text), again = readGame(writeGame(game.root, game.first));
  assert.equal(again.root, game.root);
  same(shape(again.first), shape(game.first));
  assert.equal(game.first.children.length, 2);
  assert.equal(game.first.children[0].children[0].children.length, 2);
  assert.equal(game.first.comment, "before");
}
assert.equal(readGame("1.c3-b4 f6-g5! 2.g3-f4?! 1-1 [Event \"next\"] 1. a3-b4").first.children[0].children[0].children[0].move, "g3-f4");
const old = readGame("W:Wa1:Bc3 a1-b2 c3:a1");  // what the page copied before
assert.equal(old.root, "W:Wa1:Bc3"); assert.equal(old.first.children[0].children[0].move, "c3:a1");
assert.equal(readPosition(" b:bKC3, a7 : wA1:H0:F1. "), "B:Wa1:BKc3,a7");
assert.equal(readGame("B:W a1, Kc1 : B c3").root, "B:Wa1,Kc1:Bc3");
assert.equal(readGame("W:Wa1:Bc3.").first.children.length, 0);
for (const bad of ["hello", "1. c3-b9", "(1. c3-b4)", "1. c3-b4 (1. g3-f4", "1. c3-b4 )", '[FEN "W:W1:B2"]', "W:Wa9:Bc3"])
  assert.throws(() => readGame(bad), undefined, bad);
const legal = ["c3-d4", "c3-b4", "a3-b4", "e3:g5:e7", "a1:c3:e5", "a1:c3:g7", "a5:c7:e5", "a5:c3:e5"];
for (const [written, move] of [["c3-d4", "c3-d4"], ["c3d4", "c3-d4"], ["cd4", "c3-d4"], ["cb4", "c3-b4"], ["e3xe7", "e3:g5:e7"],
  ["a1xe5", "a1:c3:e5"], ["a5:e5", null], ["a5:c3:e5", "a5:c3:e5"], ["c3-e5", null]]) assert.equal(findMove(written, legal), move, written);
const noted = readGame("1. c3-b4"); noted.first.children[0].comment = "a } b { c";
assert.equal(readGame(writeGame(noted.root, noted.first)).first.children[0].comment, "a ) b ( c");
console.log("Passed reading and writing of games, positions, notes and moves.");
