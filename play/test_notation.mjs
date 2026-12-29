// Reading and writing games as text.
import assert from "node:assert/strict";
import {readFileSync} from "node:fs";
import {runInNewContext} from "node:vm";

const source = name => readFileSync(new URL(name, import.meta.url), "utf8");
const {START, writeGame, readGame, readPosition, readFile, readText} = runInNewContext(
  source("i18n.js").split("// From here on only for pages")[0] + source("board.js") + source("rvb.js") + "\n;({START, writeGame, readGame, readPosition, readFile, readText})", {TextDecoder});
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
for (const bad of ["hello", "1. c3-b9", "(1. c3-b4)", "1. c3-b4 (1. g3-f4", "1. c3-b4 )", '[FEN "W:W33:B2"]', "W:Wa9:Bc3"])
  assert.throws(() => readGame(bad), undefined, bad);
const many = readText(`[White "A \\"B\\""]\r\n[Black "C"]\r\n[Result "0-1"]\r\n\r\n1. c3-b4 f6xh4 ... 0-1 {resigned}\r\n
[White "D"]\n\n1.22-17 {[Event "no"] 1-0} (1. g3-f4 1-0) 11-16 2. b4-a5\n\n1. a3-b4 1-1 1. c3-d4 *`);
same(many.map(g => [g.tags.White, g.result]), [['A "B"', "0-1"], ["D", "1-1"], [undefined, "*"]]);
same(shape(many[0].read().first), [null, null, [["c3-b4", null, [["f6xh4", "resigned", []]]]]]);
assert.equal(many[1].read().first.children.length, 2); assert.equal(many.length, 3);
assert.throws(() => readGame('[GameType "20"] 1. 32-28'));
assert.equal(readGame("1.22-18 11-16").first.children[0].children[0].move, "f6-g5");
assert.equal(readPosition("W:W32,K1:B8,21"), "W:Wg1,Kb8:Bg7,a3");
assert.equal(readPosition("W:W31-32,K1-2:B1"), readPosition("W:W31,32,K1,K2:B1")); assert.throws(() => readPosition("W:W31-33:B1"));
assert.equal(readGame(writeGame(START, readGame("1. c3-b4").first, "1-1", {White: 'A "B" \\'})).tags.White, 'A "B" \\');
const cyrillic = new Uint8Array([...'[White "'].map(c => c.charCodeAt()).concat([0xc8, 0xe2, 0xe0, 0xed], [...'"] 1. c3-b4 *'].map(c => c.charCodeAt())));
assert.equal(readFile(cyrillic)[0].tags.White, "Иван");
const noted = readGame("1. c3-b4"); noted.first.children[0].comment = "a } b { c";
assert.equal(readGame(writeGame(noted.root, noted.first)).first.children[0].comment, "a ) b ( c");
console.log("Passed reading and writing of games, positions, notes and moves.");
