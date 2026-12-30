// The analysis that runs in the browser, after build.py: explorer.js as the built site has it, with its files, and here a page that
// listens. Node can suspend a module, as Chrome does; check-pages.mjs asks once in a real browser.
import assert from "node:assert/strict";
import {readFileSync} from "node:fs";
import {fileURLToPath} from "node:url";
process.chdir(fileURLToPath(new URL("./target/site/", import.meta.url)));

const source = readFileSync("public/explorer.js", "utf8"), LONGEST = 60_000;
assert.ok(!source.includes("{{"), "a name was left out");
const file = url => readFileSync("public" + url.split("?")[0]);

// A worker with this query, and what it says. `ask` sends a message, `until` waits for one that fits, from those that nobody has waited for.
function worker(query, files = file) {
  const said = [], self = {}; let look = () => {};
  new Function("self", "location", "navigator", "fetch", "postMessage", source)(self, {search: query}, {userAgent: "check", deviceMemory: 1},
    async url => { try { return new Response(files(url)); } catch { return new Response("", {status: 404}); } }, message => { said.push(message); look(); });
  const until = (what, fits) => new Promise((done, fail) => {
    const late = setTimeout(() => fail(new Error(`${query}: never ${what}. Last: ${JSON.stringify(said.at(-1))}`)), LONGEST);
    look = () => { for (let m; (m = said.shift());) if (fits(m)) { clearTimeout(late); look = () => {}; return done(m); } };
    look();
  });
  return {ask: message => self.onmessage({data: message}), until};
}
const isInfo = (id, more = () => true) => m => { if (m.type === "error") throw new Error(m.error); return m.type === "info" && m.id === id && more(m); };
const values = info => Object.fromEntries(info.lines.map(l => [l.move, [l.kind, l.score, l.pv.length]]));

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
  ask({type: "stop"});
}
console.log("Passed the analysis: wins to the end, the largest depth, the winning move of a problem, more lines, a stop and going on, suspended and in slices.");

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
      e.analyse(3);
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
