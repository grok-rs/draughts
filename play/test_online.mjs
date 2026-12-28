// The pages work out by themselves what a move does to the position. Here are their answers next to those of the
// engine, in random games. Run play/wasm/build.py first.
import assert from "node:assert/strict";
import {readFileSync} from "node:fs";
import {fileURLToPath} from "node:url";
import {runInNewContext} from "node:vm";

const source = name => readFileSync(new URL(name, import.meta.url), "utf8"), page = source("online.js"), part = page.slice(page.indexOf("const sorted = fen"), page.indexOf("let line = {key"));
const {START, after, sorted} = runInNewContext(source("i18n.js").split("// From here on only for pages")[0] + source("board.js") + '\n' + part + "\n;({START, after, sorted})");
const openings = JSON.parse(source("openings.json"));
process.chdir(fileURLToPath(new URL("wasm/target/site", import.meta.url)));
const {game} = await import("./wasm/target/site/api/game.mjs");

// The same games every time, so that a failure can be looked at.
let seed = 1;
const random = n => (seed = seed * 48271 % 2147483647) % n;
let plies = 0, crowned = 0, long = 0;
for (let i = 0; i < 150; i++) {
  const start = i % 3 ? openings[5 * i][2] : START, moves = [];
  for (let fen = start, state; moves.length < 160 && (state = game("state", {fen: start, moves})).result === "*"; plies++) {
    assert.equal(sorted(fen), sorted(state.fen), start + " " + moves.join(" "));
    // Every second time the longest move, so that there are long captures and kings.
    const move = random(2) ? state.moves.reduce((a, b) => b.length > a.length ? b : a) : state.moves[random(state.moves.length)];
    const next = after(fen, move), kings = text => text.split("K").length;
    if (kings(next) > kings(fen)) crowned++;
    if (move.split(":").length > 3) long++;
    moves.push(move); fen = next;
  }
}
assert.ok(crowned > 50 && long > 10);
console.log(`Passed ${plies} positions, with ${crowned} new kings and ${long} captures of three or more.`);
