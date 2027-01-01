// The analysis that runs in the browser, after build.py: explorer.js as the built site has it, with its files, and here a page that
// listens. Node can suspend a module, as Chrome does; check-pages.mjs asks once in a real browser.
import assert from "node:assert/strict";
import {readFileSync} from "node:fs";
import {fileURLToPath} from "node:url";
process.chdir(fileURLToPath(new URL("./target/site/", import.meta.url)));

const source = readFileSync("public/explorer.js", "utf8"), LONGEST = 60_000;
assert.ok(!source.includes("{{"), "a name was left out");
const Signs = new Function(readFileSync("public/symbols.js", "utf8") + "\nreturn Signs;")();
const file = url => readFileSync("public" + url.split("?")[0]);

// A worker with this query, and what it says. `ask` sends a message, `until` waits for one that fits, from those that nobody has waited for.
function worker(query, files = file, length = () => "") {
  const said = [], self = {}; let look = () => {};
  new Function("self", "location", "navigator", "fetch", "postMessage", "Signs", "importScripts", source)(self, {search: query}, {userAgent: "check", deviceMemory: 1},
    async url => { try { const size = length(url); return new Response(files(url), size ? {headers: {"Content-Length": "" + size}} : {}); } catch { return new Response("", {status: 404}); } }, message => { said.push(message); look(); }, Signs, () => {});
  const until = (what, fits) => new Promise((done, fail) => {
    const late = setTimeout(() => fail(new Error(`${query}: never ${what}. Last: ${JSON.stringify(said.at(-1))}`)), LONGEST);
    look = () => { for (let m; (m = said.shift());) if (fits(m)) { clearTimeout(late); look = () => {}; return done(m); } };
    look();
  });
  return {ask: message => self.onmessage({data: message}), until};
}
const isInfo = (id, more = () => true) => m => { if (m.type === "error") throw new Error(m.error); return m.type === "info" && m.id === id && more(m); };
const values = info => Object.fromEntries(info.lines.map(l => [l.move, [l.kind, l.score, l.pv.length]]));

// The position is by Sergey Boyko.
const BOYKO = {fen: "W:Wa1,a3,a5,c1,e3,f4,g3,h2,g1:Ba7,b8,c7,e7,g7,h8,h6,d2", moves: ["g1-f2", "d2-e1"]};
for (const query of ["?table=16", "?table=16&slices", "?table=16&slices&plain"]) {
  const {ask, until} = worker(query);
  // A question before the files are there is answered after them. A win is counted to its end, and the line leads there.
  ask({type: "analyse", id: 1, fen: "W:Wa1,c1:Bh8", moves: [], lines: 2});
  const {name, table} = await until("ready", m => m.type === "ready");
  assert.deepEqual([name, table], [JSON.parse(readFileSync(new URL("release.json", import.meta.url))).name, 16]);
  const solved = await until("solved", isInfo(1, m => m.done));
  assert.equal(solved.done, "solved");
  assert.deepEqual(values(solved), {"c1-d2": ["win", 7, 7], "a1-b2": ["win", 11, 11]});  // the third move, c1-b2, is a draw
  // No game, a game that is over, and one with nothing to win: the depth has an end.
  ask({type: "analyse", id: 2, fen: "W:Wa9:Bh8", moves: []});
  assert.equal((await until("an error", m => m.type === "error")).id, 2);
  ask({type: "analyse", id: 3, fen: "W:Wa1:Bc3", moves: ["a1-b2", "c3:a1"]});
  const over = await until("over", isInfo(3, m => m.done));
  assert.deepEqual([over.done, over.lines], ["over", []]);
  ask({type: "analyse", id: 4, fen: "W:WKa1:BKh6", moves: [], lines: 2});
  const deepest = await until("the largest depth", isInfo(4, m => m.done));
  assert.deepEqual([deepest.done, deepest.depth, deepest.lines.map(l => l.score)], ["deepest", 127, [0, 0]]);

  // The only move that wins gives up pieces: f4-g5 looks better for a long time. Then somebody else is asked about, and nothing more is
  // said about the first.
  ask({type: "analyse", id: 5, ...BOYKO, lines: 3});
  const found = await until("c1-b2", isInfo(5, m => m.lines[0]?.move === "c1-b2" && m.lines[0].score > 100 && m.lines[0].depth >= 14));
  assert.ok(found.nodes < 5e6 && found.lines.length === 3 && found.lines.every((l, i) => !i || l.score <= found.lines[i - 1].score), JSON.stringify(found));
  assert.ok(found.lines[0].pv.length > 14 && Math.abs(found.lines.find(l => l.move === "f4-g5").score) < 100, JSON.stringify(found));
  // Another number of lines goes on at the same depth, and so does the same question after a stop.
  ask({type: "lines", lines: 5});
  const five = await until("five lines", isInfo(5, m => m.lines.length === 5));
  assert.ok(five.depth >= found.depth && five.nodes > found.nodes);
  ask({type: "stop"});
  const stopped = await until("a stop", isInfo(5, m => m.done));
  assert.equal(stopped.done, "stopped");
  ask({type: "analyse", id: 6, ...BOYKO, lines: 5});
  const again = await until("more", isInfo(6));
  assert.ok(again.depth >= stopped.depth && again.nodes >= stopped.nodes && again.ms >= stopped.ms, JSON.stringify([stopped, again]));
  ask({type: "analyse", id: 7, fen: "W:Wa1,c1:Bh8", moves: [], lines: 1});
  const said = [];
  const last = await until("the next answer", m => { said.push(m.id); return m.done; });
  assert.deepEqual([last.id, last.done, said.lastIndexOf(6) < said.indexOf(7)], [7, "solved", true]);

  // One possible move is no reason to end at depth 1.
  ask({type: "analyse", id: 8, fen: "W:Wc3,a1,e1,g1:Bb4,d6,f8,h8", moves: [], lines: 3});
  const single = await until("depth 12 of a single move", isInfo(8, m => m.depth >= 12));
  assert.deepEqual([single.all.length, single.at[1], single.lines.length], [1, 1, 1]);
  assert.ok(single.lines[0].depth >= 12 && single.lines[0].pv.length > 5, JSON.stringify(single));
  // A position that somebody comes back to goes on, whatever came between, and tells its past again.
  ask({type: "analyse", id: 9, ...BOYKO, lines: 5, also: "a3-b4"});
  const back = await until("the past", isInfo(9));
  assert.ok(back.depth >= stopped.depth && back.nodes >= again.nodes && back.ms >= stopped.ms, JSON.stringify([again, back]));
  assert.deepEqual(back.past.map(p => p.depth), Array.from({length: back.depth}, (_, i) => i + 1));
  let depth = back.depth; const past = [...back.past];
  const also = await until("a line for a3-b4", isInfo(9, m => { past.push(...m.past); return m.lines.some(l => l.move === "a3-b4" && l.depth >= depth); }));
  assert.ok(also.lines.length >= 5);
  await until("depth 17", isInfo(9, m => { past.push(...m.past); return m.depth >= 17; }));
  // Every depth is heard of once, every move has a value at each, and at depth 8 or less all are exact.
  assert.deepEqual(past.map(p => p.depth), past.map((_, i) => i + 1));
  for (const {depth, all} of past) {
    assert.equal(all.length, back.at[1]);
    for (const {move, depth: seen, kind, most} of all) assert.ok(kind === "win" || seen >= Math.min(depth, Math.max(8, depth - 4)) && (!most || seen === depth), `${move} ${seen} at ${depth}`);
  }
  // So the signs know that c1-b2 looked worse at first.
  const {wrong, found: since} = Signs.looked(Signs.history(past, "c1-b2"));
  assert.ok(wrong >= 8 && since > wrong && since <= 16, `${wrong} ${since}`);
  ask({type: "stop"}); await until("a stop", isInfo(9, m => m.done));
}
console.log("Passed the analysis: wins to the end, the largest depth, the winning move of a problem, more lines, a stop and going on, suspended and in slices.");

// A game: every position, round after round, and whoever looks at one of them does not wait for it.
const GAME = {fen: BOYKO.fen, moves: ["g1-f2", "d2-e1", "f4-g5", "h6:f4:d2", "c1:e3", "e1-c3", "a3-b4", "c3-f6", "e3-d4", "f6:b2", "a1:c3"]};
for (const query of ["?table=16", "?table=16&slices"]) {
  const {ask, until} = worker(query), isGame = (id, more = () => true) => m => { if (m.type === "error") throw new Error(m.error); return m.type === "game" && m.id === id && more(m); };
  ask({type: "game", id: 1, ...GAME});
  const plies = [], places = new Map(), keep = m => { if (m.place) { places.set(m.ply, m); } return m; };
  await until("the first round", isGame(1, m => { keep(m); if (m.place && m.round === 1) plies.push(m.ply); return m.round === 1 && m.count === m.of; }));
  assert.deepEqual(plies, Array.from({length: 12}, (_, i) => 11 - i), "from the last position to the first");
  for (const [ply, {place, depth}] of places) {
    assert.ok(place.done || place.depth >= depth && depth === 8, JSON.stringify(place));
    if (GAME.moves[ply] && place.done !== "over") assert.ok(place.lines.some(l => l.move === GAME.moves[ply]) && place.lines.length === Math.min(place.all.length, 2), JSON.stringify(place));
    assert.deepEqual(place.past.map(p => p.depth), Array.from({length: place.depth}, (_, i) => i + 1));
  }
  // Somebody looks at a position in the middle of the second round. The answer comes at once, begins with what the game has found, and
  // the game waits.
  const began = performance.now();
  ask({type: "analyse", id: 2, fen: GAME.fen, moves: GAME.moves.slice(0, 2), lines: 3});
  const first = await until("the position", isInfo(2)), took = performance.now() - began;
  assert.ok(took < 400 && first.depth >= 8 && first.past.length === first.depth, `${took} ms, depth ${first.depth}`);
  await until("three lines", isInfo(2, m => m.lines.length === 3 && m.depth >= 12)).then(m => assert.equal(m.all.length, first.at[1]));
  ask({type: "stop"});
  let between = 0;
  await until("a stop", m => { if (m.type === "game") between++; return isInfo(2, m => m.done)(m); });
  assert.equal(between, 0);
  const second = await until("the second round", isGame(1, m => { keep(m); return m.round === 2 && m.count === m.of; }));
  assert.equal(second.depth, 13);
  assert.ok([...places.values()].every(({place}) => place.done || place.depth >= 13));
  // The same game with a move more begins with what is known.
  ask({type: "game", id: 3, fen: GAME.fen, moves: [...GAME.moves, "g7-f6"]});
  const more = await until("the longer game", isGame(3, m => m.ply === 5 && m.place));
  assert.deepEqual([more.of, more.place.depth >= 13, more.place.past.length], [13, true, more.place.depth]);
  ask({type: "stop-game"});
  assert.equal((await until("the end", isGame(3, m => m.done))).done, "stopped");
  // One that is won to its end needs no more rounds.
  ask({type: "game", id: 4, fen: "W:Wa1:Bc3", moves: ["a1-b2", "c3:a1"]});
  assert.equal((await until("all of it", isGame(4, m => m.done))).done, "solved");
  ask({type: "game", id: 5, fen: "W:Wa1:Bc3", moves: ["a1-b4"]});
  assert.equal((await until("an error", m => m.type === "error")).id, 5);
}
console.log("Passed a game: rounds from the last position to the first, a reader between them, and one move more.");

// The numbers are those of the page for playing: it shows score / 100, and so does the analysis.
// Each position has a worker of its own: a search goes on until the next question is heard, and what it leaves in the table would change
// the next numbers, by as much as the computer is busy.
{
  const {game} = await import(new URL("target/site/api/game.mjs", import.meta.url));
  for (const [id, fen, moves] of [[1, "W:Wa1,c1,e1,g1,b2,d2,f2,h2,a3,c3,e3,g3:Bb6,d6,f6,h6,a7,c7,e7,g7,b8,d8,f8,h8", ["c3-d4", "b6-a5"]], [2, "B:Wa3,c3,d2,e3,f2,g3,h4,e1,g1:Ba5,b6,c5,d6,f6,h6,e7,g7,f8", []], [3, BOYKO.fen, GAME.moves.slice(0, 9)]]) {
    const {ask, until} = worker("?table=16"), played = game("go", {fen, moves, nodes: 500000});
    ask({type: "analyse", id, fen, moves, lines: 3});
    let same;
    await until("the same depth", isInfo(id, m => same ??= m.past.find(p => p.depth === played.depth)));
    ask({type: "stop"});
    const line = same.all.find(v => v.move === played.move);
    console.log(`  ${id}: the page ${played.move} ${played.kind} ${played.score} at depth ${played.depth}, the analysis ${line.kind} ${line.score} at depth ${line.depth}`);
    assert.equal(line.kind, played.kind);
    assert.ok(Math.abs(line.score - played.score) <= 40, JSON.stringify([played, line]));
  }
}

// Files that are missing are said, and asked for again with the next question.
{
  let there = false;
  const {ask, until} = worker("?table=1", url => { if (!there && url.includes("champion-endings")) throw 0; return file(url); });
  ask({type: "analyse", id: 1, fen: "W:Wa1,c1:Bh8", moves: [], lines: 1});
  assert.equal((await until("an error", m => m.type === "error")).error, "The analysis is not built, see play/README.md.");
  there = true;
  ask({type: "analyse", id: 2, fen: "W:Wa1,c1:Bh8", moves: [], lines: 1});
  assert.equal((await until("solved", isInfo(2, m => m.done))).done, "solved");
}

// The files are never more than all of them, also when the server packs one, whose length is then too small or missing.
{
  const {ask, until} = worker("?table=1", file, url => url.includes("wasm") ? 0 : url.includes("endings") ? 1000 : file(url).length), seen = [];
  ask({type: "analyse", id: 1, fen: "W:Wa1,c1:Bh8", moves: [], lines: 1});
  await until("ready", m => { if (m.type === "loading") seen.push(m); return m.type === "ready"; });
  assert.ok(seen.length && seen.every(({loaded, total}) => loaded <= total), JSON.stringify(seen));
}
// A browser that cannot unpack the networks is told so, and not to try again.
for (const [on, name] of [[globalThis, "DecompressionStream"], [Array.prototype, "toSorted"]]) {
  const kept = Object.getOwnPropertyDescriptor(on, name);
  delete on[name];
  try {
    const {ask, until} = worker("?table=1");
    ask({type: "analyse", id: 1, fen: "W:Wa1,c1:Bh8", moves: [], lines: 1});
    assert.equal((await until("an error", m => m.type === "error")).error, "This browser is too old for the analysis.");
  } finally { Object.defineProperty(on, name, kept); }
}
console.log("Passed the way of the files, and browsers that are too old.");

// Both modules find the same with the same positions, and a search that is stopped every 50,000 goes on.
const {gunzipSync} = await import("node:zlib"), networks = ["champion.bin.gz", "champion-endings.bin.gz"].map(name => gunzipSync(file("/" + name)));
const found = ["explorer.wasm", "explorer-plain.wasm"].map(name => {
  const code = file("/" + name);
  assert.ok(!code.includes(process.env.HOME ?? "/home/"), name + " names a folder of this machine");
  let ticks = 0, most = 0;
  const e = new WebAssembly.Instance(new WebAssembly.Module(code), {page: {now: () => ticks += 100, rest: (place, length, nodes) => +(nodes >= most)}}).exports;
  const put = bytes => { const place = e.input(bytes.length); new Uint8Array(e.memory.buffer, place).set(bytes); };
  for (const [i, network] of networks.entries()) { put(network); assert.ok(e.network(i)); }
  assert.ok(e.open(4096, 0));
  const answers = [];
  for (const [fen, ...moves] of [[BOYKO.fen, ...BOYKO.moves], ["B:WKa1,c3,g3:BKb8,f6"], ["W:Wa1,c1,e1,g1,b2,d2,f2,h2,a3,c3,e3,g3:Bb6,d6,f6,h6,a7,c7,e7,g7,b8,d8,f8,h8"]]) {
    put(new TextEncoder().encode([fen, ...moves].join("\n")));
    assert.equal(e.position(), 1);
    for (most of [200_000, 50_000, 50_000]) {
      e.analyse(3, 127, 1);
      answers.push(new TextDecoder().decode(new Uint8Array(e.memory.buffer, e.output(), e.length())));
    }
    const nodes = answers.slice(-3).map(a => JSON.parse(a).nodes);
    assert.ok(nodes[0] >= 200_000 && nodes[1] >= nodes[0] + 50_000 && nodes[2] >= nodes[1] + 50_000 && nodes[2] < 310_000, nodes.join());
  }
  return answers;
});
assert.deepEqual(found[0], found[1]);
console.log("Passed both modules: the same answers, and none names a folder of this machine.");
process.exit();  // the workers are still there
