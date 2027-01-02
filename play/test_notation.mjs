// Reading and writing games as text.
import assert from "node:assert/strict";
import {mkdtempSync, readFileSync, rmSync} from "node:fs";
import {tmpdir} from "node:os";
import {join} from "node:path";
import {DatabaseSync} from "node:sqlite";
import {runInNewContext} from "node:vm";

const source = name => readFileSync(new URL(name, import.meta.url), "utf8");
const {START, looks, writeGame, readGame, readPosition, readFile, readText, pictureIn} = runInNewContext(
  source("i18n.js").split("// From here on only for pages")[0] + source("board.js") + source("rvb.js") + source("picture.js") + "\n;({START, looks, writeGame, readGame, readPosition, readFile, readText, pictureIn})", {TextDecoder});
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
// An office program puts a picture of the text beside it.
const picture = {type: "image/png"}, clipboard = (text, ...files) => ({getData: () => text, files});
for (const game of ["1. c3-d4 d6-c5", "W:Wa1:Bh8", "b: b1–12: w 21–32", '[White "x"]\n1. c3-d4 *']) assert.equal(pictureIn(clipboard(game, picture)), undefined);
for (const other of ["", " ", "board 1.png", "Diagram 5"]) assert.equal(pictureIn(clipboard(other, {type: "text/plain"}, picture)), picture);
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
// Positions as people and programs write them. The editor and the search of the puzzles take them by readPosition(). In Import they stand
// in a header, by themselves, or before the moves.
const line = ({first}) => { const moves = []; for (let [n] = first.children; n; [n] = n.children) moves.push(n.move); return moves.join(" "); };
for (const [text, root] of [
  ["W:W21-32:B1-12", "W:Wa3,c3,e3,g3,b2,d2,f2,h2,a1,c1,e1,g1:Bb8,d8,f8,h8,a7,c7,e7,g7,b6,d6,f6,h6"], ["w:wa1:bc3", "W:Wa1:Bc3"], ["W:Wa1, c1:Bc3", "W:Wa1,c1:Bc3"],
  ["W:Bc3:Wa1", "W:Wa1:Bc3"], ["W:Wa1:Bc3:H3:F5", "W:Wa1:Bc3"], ["W:Wa1:Bc3,", "W:Wa1:Bc3"], ["W:W21,22,K5:B1,2", "W:Wa3,c3,Ka7:Bb8,d8"], ["W:WK29:B 12", "W:WKa1:Bh6"], ["W:WK29 : B 1-2", "W:WKa1:Bb8,d8"],
  ["b : b 1 – 3, k5 : w K 29,\n30 : H0 : F1.", "B:WKa1,c1:Bb8,d8,f8,Ka7"], ["В:Wа1,Кc1:Вс3,е5:Н0", "B:Wa1,Kc1:Bc3,e5"],  // В, а, К, с, е and Н are Cyrillic
]) {
  assert.equal(readPosition(text), root); assert.equal(readGame(`[FEN "${text}"]`).root, root);
  for (const [tail, moves] of [["", ""], [" 1. a1-b2 c3:a1 *", "a1-b2 c3:a1"], ["\n1.32-28", "g1-h2"], [" ab2", "ab2"]]) {
    const game = readGame(text + tail); assert.equal(game.root, root, text + tail); assert.equal(line(game), moves, text + tail);
  }
}
assert.equal(readGame("W:Wa1:Bc3,21").root, "W:Wa1:Bc3,a3"); assert.throws(() => readGame("W:W21:B1,33"), /“33” is not a square/);
// Long dashes and Cyrillic letters in moves and results. Headers and comments stay as they are.
const [typed] = readText('[White "Ас — Хан"]\n1. с3–d4 {с3–d4: хорошо} d6—с5 2. С3−В4 fхe5 2–0\n1. a3-b4');
same([typed.tags.White, typed.result, typed.read().first.children[0].comment, line(typed.read())], ["Ас — Хан", "2-0", "с3–d4: хорошо", "c3-d4 d6-c5 c3-b4 fxe5"]);
const cyrillic = new Uint8Array([...'[White "'].map(c => c.charCodeAt()).concat([0xc8, 0xe2, 0xe0, 0xed], [...'"] 1. c3-b4 *'].map(c => c.charCodeAt())));
assert.equal(readFile(cyrillic)[0].tags.White, "Иван");
const noted = readGame("1. c3-b4"); noted.first.children[0].comment = "a } b { c";
assert.equal(readGame(writeGame(noted.root, noted.first)).first.children[0].comment, "a ) b ( c");

// A database as the other program writes it, with who won, the day, and names in tables of their own. It has more games than fit on
// one page of the file, and one game that is longer than a page.
{
  const folder = mkdtempSync(join(tmpdir(), "rvb-")), file = join(folder, "games.rvb"), base = new DatabaseSync(file), COUNT = 100, LONG = 50;
  const moves = i => i === LONG ? Array(5000).fill(3) : [1 + i % 7, 2, 5];
  base.exec(`BEGIN; CREATE TABLE P_name (Code INTEGER PRIMARY KEY, Name TEXT); CREATE TABLE Event (Code INTEGER PRIMARY KEY, Name TEXT); CREATE TABLE Site (Code INTEGER PRIMARY KEY, Name TEXT);
    CREATE TABLE BParty (Code INTEGER PRIMARY KEY, w_name INTEGER, b_name INTEGER, Event_name INTEGER, Site_name INTEGER, data INTEGER, rnd INTEGER, result INTEGER, Pos_mas BLOB, Kom_name TEXT);
    INSERT INTO P_name VALUES (1, 'Белов'), (2, 'Black'); INSERT INTO Event VALUES (7, 'Cup'); INSERT INTO Site VALUES (3, 'Kyiv')`);
  const add = base.prepare("INSERT INTO BParty VALUES (?, 1, 2, 7, 3, ?, ?, ?, ?, 'a note@')");
  // The men, a bit for each square from b8 to g1: White's, where the bit of b8 says that White begins, and Black's. Then no kings, and the
  // moves, with a sign for the note after the second one.
  for (let i = 1; i <= COUNT; i++)
    add.run(i, 2026 << 20 | 1 + i % 12 << 16 | 29 << 11, 4 << 8 | 2, [0, 1, 2, 4][i % 4], new Uint8Array([1, 0, 0xf0, 0xff, 0xff, 0x0f, 0, 0, ...Array(8).fill(0), ...moves(i).toSpliced(2, 0, 0xfd)]));
  base.exec("COMMIT"); base.close();
  const games = readFile(new Uint8Array(readFileSync(file)));
  rmSync(folder, {recursive: true});
  assert.equal(games.length, COUNT);
  for (const [k, {tags, result, read}] of games.entries()) {
    const i = k + 1, {root, first, rest} = read(), line = [];
    for (let [n] = first.children; n; [n] = n.children) line.push(n);
    assert.deepEqual({...tags}, {Event: "Cup", Site: "Kyiv", Date: `2026.${String(1 + i % 12).padStart(2, "0")}.29`, Round: "4.2", White: "Белов", Black: "Black"});
    assert.equal(result, ["*", "2-0", "1-1", "0-2"][i % 4]);  // "White wins" is 1 in the file, a draw 2 and "Black wins" 4
    assert.equal(looks(root), looks(START)); assert.equal(root[0], "W"); assert.equal(rest, 0);
    assert.deepEqual(line.map(n => n.move), moves(i).map(n => "#" + n)); assert.equal(line[1].comment, "a note");
  }
}
console.log("Passed reading and writing of games, positions, notes and moves, and a database.");
