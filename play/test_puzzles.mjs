// The page of puzzles without a browser: what library.py makes of a collection, and what library.js finds in it. Every search is
// compared with a plain count over the puzzles. And the clicks of a capture on the board.
import assert from "node:assert/strict";
import {execFileSync} from "node:child_process";
import {existsSync, mkdtempSync, readFileSync, rmSync, writeFileSync} from "node:fs";
import {tmpdir} from "node:os";
import {join} from "node:path";
import {runInNewContext} from "node:vm";
import {languages} from "./test_words.mjs";

const source = name => readFileSync(new URL(name, import.meta.url), "utf8"), same = (a, b, what) => assert.equal(JSON.stringify(a), JSON.stringify(b), what);
const folder = mkdtempSync(join(tmpdir(), "puzzles-"));
const files = from => JSON.parse(execFileSync("python3", ["-c", "import json, sys, library; from pathlib import Path; print(json.dumps(library.files(library.sources(*map(Path, sys.argv[1:])))))", ...from ? [from] : []],
  {cwd: new URL(".", import.meta.url), maxBuffer: 1e9, stdio: ["ignore", "pipe", "pipe"], env: {...process.env, PYTHONDONTWRITEBYTECODE: "1"}}));
// The scripts of the page in a world of their own, with what a browser remembers.
const page = (stored = {}) => runInNewContext(languages + ["words.js", "board.js", "types.js", "library.js"].map(source).join("\n") +
  "\n;({Board, Index, User, Wish, FACETS, KINDS, PLACES, PART, TYPES, WORDS, pieces, search, shelves, typesLike, speak: code => { lang = code; }})",
  {URLSearchParams, atob, document: {}, localStorage: {getItem: key => stored[key] ?? null, setItem: (key, value) => { stored[key] = value; }}});

// A collection with everything in it that the format allows, and gaps in the numbers.
let dice = 7;
const roll = n => (dice = dice * 48271 % 2147483647) % n, {PLACES, TYPES, FACETS} = page(), kinds = [...TYPES.keys()], ends = FACETS.end.options;
const puzzles = [], LIMITS = [1500, 1800, 2100, 2400];  // from which rating on the levels after the first begin
for (let number = 1; puzzles.length < 700; number += roll(9) ? 1 : 3) {
  const free = PLACES.filter(p => !/[18]$/.test(p)), take = n => Array.from({length: n}, () => (roll(6) ? "" : "K") + free.splice(roll(free.length), 1)[0]), moves = Array(2 * roll(8) + 3).fill("");
  const white = take(2 + roll(7)), black = take(2 + roll(7)), start = white[0].slice(-2), end = String.fromCharCode(start.charCodeAt(0) + (start[0] === "h" ? -1 : 1)) + (+start[1] + 1);
  if ([...white, ...black].some(p => p.endsWith(end))) continue;
  // Only the first move is a real one: the index does not play the others.
  puzzles.push({id: String(number), fen: `W:W${white}:B${black}`, moves: [`${start}-${end}`], length: moves.length + 1 >> 1, end: ends[roll(3)], types: kinds.filter(() => !roll(9)), ...roll(5) && {rating: roll(9) ? 1200 + roll(1500) : LIMITS[roll(4)] - roll(2)}, score: roll(900) / 10, ...!roll(6) && {best: true}, ...!roll(8) && {by: "octo-cat"}});
}
const file = join(folder, "collection.jsonl");
writeFileSync(file, puzzles.toReversed().map(p => JSON.stringify(p) + "\n").join(""));
const made = files(folder), byNumber = new Map(puzzles.map(p => [p.id, p]));

// The same in parts, of which the tenth comes after the second: it makes no difference how the collection is cut, but no number
// may be there twice, and a part whose name has no number is not passed over.
const cut = mkdtempSync(join(tmpdir(), "puzzles-")), part = (name, list) => writeFileSync(join(cut, name), list.map(p => JSON.stringify(p) + "\n").join(""));
part("collection.jsonl", puzzles.slice(0, 300)); part("collection-2.jsonl", puzzles.slice(300, 500)); part("collection-10.jsonl", puzzles.slice(500));
same(files(cut), made, "a collection in parts");
same(JSON.parse(execFileSync("python3", ["-c", "import json, sys, library; from pathlib import Path; print(json.dumps([f.name for f in library.sources(Path(sys.argv[1]))]))", cut], {cwd: new URL(".", import.meta.url), env: {...process.env, PYTHONDONTWRITEBYTECODE: "1"}})),
  ["collection.jsonl", "collection-2.jsonl", "collection-10.jsonl"]);
part("collection-11.jsonl", puzzles.slice(7, 8)); assert.throws(() => files(cut), new RegExp("two puzzles have the number " + puzzles[7].id));
rmSync(join(cut, "collection-11.jsonl")); part("collection-new.jsonl", []); assert.throws(() => files(cut), /ValueError/);
rmSync(cut, {recursive: true});

// Every type and every end that the crate can write has a name and a meaning here; test_words.mjs sees to the three languages.
// CRATE names another folder of the crate. Before there were types it had ideas, which library.py calls by the names of today.
const crate = process.env.CRATE ? new URL(`file://${process.env.CRATE}/src/`) : new URL("../puzzles/src/", import.meta.url), typed = existsSync(new URL("types.rs", crate));
const written = [...readFileSync(new URL(typed ? "types.rs" : "ideas.rs", crate), "utf8").matchAll(typed ? /^ {4}\w+ = "([^"]+)",$/gm : /^ {4}\(Idea::\w+, "([^"]+)"\),$/gm)].map(([, name]) => ({pull: "lure", "quiet wait": "quiet move", "big final strike": "big strike"})[name] ?? name);
assert.ok(written.length > (typed ? 70 : 10), "the names of the types are not found in the crate");
same(written.filter(t => !TYPES.has(t)), [], "types of the crate without a name on the page");
if (typed) {
  same(kinds.filter(t => !written.includes(t)), [], "types of the page that the crate does not know");
  const [, list] = /const ENDS: [^=]+= \[(.*?)\];/s.exec(readFileSync(new URL("collection.rs", crate), "utf8"));
  same([...list.matchAll(/"([^"]+)"/g)].map(([, name]) => name), ends, "ends");
}

// Solved, solved with help, and made here: the last two as the page of 2026 kept them, before there were types.
const [alone, helped, ...rest] = puzzles.map(p => p.fen), turned = alone.replace(/W:W(.*):B/, (_, w) => `W:W${w.split(",").reverse()}:B`);
const old = {id: "N1", fen: "W:Wa1,c3:Bh8,Kg7", moves: ["c3-d4"], ideas: ["pull", "quiet wait", "lock"], length: 4, locked: 1, score: 12.5};
const stored = {solved: JSON.stringify([turned, helped, old.fen]), helped: JSON.stringify([helped, rest[0]]), made: JSON.stringify([old])}, {Index, User, Wish, search, shelves, typesLike, speak, WORDS, KINDS, PART} = page(stored);
Index.load(made.index);
const all = [...puzzles, {...old, end: "locked", types: ["lure", "quiet move", "lock"], own: true}];
same(Index.ids, all.map(p => p.id), "numbers");
all.forEach((p, i) => {
  same(Index.typesOf(i).toSorted(), p.types.filter(t => Index.types.includes(t)).toSorted(), "types of " + p.id);
  same([Index.length[i], ends[Index.end[i]], Index.rating[i], Index.find(p.fen)], [p.length, p.end, p.rating ?? 0, i], p.id);
});
assert.deepEqual([0, 1, 2, 3].map(i => [Index.state[i], Index.helped[i]]), [[2, 0], [1, 1], [0, 1], [0, 0]]);
for (const name in made) if (/^\d+$/.test(name)) for (const [id, p] of Object.entries(made[name])) {
  assert.equal(Math.floor(id / PART), +name); same(p.moves, byNumber.get(id).moves); byNumber.delete(id);
}
assert.equal(byNumber.size, 0, "every puzzle is in a part");
same([Object.keys(made.first)[0]], [Index.ids[Index.order("easy")[0]]], "the first puzzle is the first of the easy ones");

// What a puzzle has to be like, said once more in the plainest way.
const total = p => p.fen.split(/[,:]/).length - 1, kings = (p, side) => p.fen.split(":")[side].includes("K"), i = p => Index.place.get(p.id);
const has = {
  type: (p, t) => p.types.includes(t), best: p => !!p.best, level: (p, o) => !!p.rating && 1 + LIMITS.filter(limit => p.rating >= limit).length === +o, moves: (p, o) => o === "3" ? p.length <= 3 : o === "8" ? p.length >= 8 : p.length === +o,
  pieces: (p, o) => { const [from, to] = {7: [0, 7], 14: [14, 32]}[o] ?? o.split("-"); return total(p) >= from && total(p) <= to; },
  kings: (p, o) => o === ({"false,false": "none", "true,false": "white", "false,true": "black", "true,true": "both"})[[kings(p, 1), kings(p, 2)]], end: (p, o) => p.end === o,
  mine: (p, m) => ({new: !Index.state[i(p)], solved: Index.state[i(p)] > 0, again: [helped, rest[0]].includes(p.fen), liked: false, own: !!p.own})[m],
  on: (p, [square, kind]) => kind === "-" ? !new RegExp(square).test(p.fen) : new RegExp(`:${kind.at(-1)}([^:]*,)?${kind.length > 1 ? "K" : ""}${square}`).test(p.fen),
};
const fits = (p, wish) => ["type", "mine"].every(name => wish[name].every(o => has[name](p, o))) && Object.keys(FACETS).every(name => !wish[name].length || wish[name].some(o => has[name](p, o))) && Object.entries(wish.on).every(on => has.on(p, on));
const plainly = wish => all.filter(p => fits(p, wish)).length;
const some = (list, n) => list.filter(() => roll(list.length) < n);
let found = 0;
for (let k = 0; k < 400; k++) {
  const wish = Wish.empty();
  if (!roll(2)) wish.type = some(kinds, 1);
  for (const name in FACETS) if (!roll(4)) wish[name] = some(FACETS[name].options, 2);
  if (!roll(4)) wish.mine = some(["new", "solved", "again", "own"], 1);
  if (!roll(4)) { const [square, {color, king}] = Object.entries(page().pieces(all[roll(all.length)].fen))[0]; wish.on[square] = roll(4) ? (king ? "K" : "") + color : "-"; }
  wish.order = ["easy", "hard", "short", "long", "best", "number"][roll(6)];
  same(Wish.read(Wish.write(wish)), wish, "an address says the same as the wish: " + Wish.write(wish));
  const result = search(wish), note = Wish.write(wish);
  same(result.list.map(i => all[i].id).toSorted(), all.filter(p => fits(p, wish)).map(p => p.id).toSorted(), note); found += result.list.length;
  assert.equal(result.solved, result.list.filter(i => Index.state[i]).length);
  for (const name in FACETS) FACETS[name].options.forEach((o, at) => { assert.equal(result.counts[name][at], plainly({...wish, [name]: [o]}), `${note}: ${name} ${o}`); });
  for (const t of kinds.slice(0, 5)) assert.equal(result.types[t], plainly({...wish, type: [...wish.type, t]}), `${note}: ${t}`);
  for (const part of Wish.parts(wish)) if (!["type", "mine"].includes(part.key.split(":")[0])) continue; else assert.equal(result.list.length + (result.without[part.key] ?? 0), plainly(part.rest), `${note} without ${part.label}`);
}
assert.ok(found > 5000);
const ordered = (name, value) => { const list = [...Index.order(name)].map(i => value(all[i])); same(list, list.toSorted((a, b) => a - b), name); };
ordered("easy", p => p.rating ?? 9999); ordered("hard", p => -(p.rating ?? 0)); ordered("short", p => p.length); ordered("long", p => -p.length); ordered("best", p => -Math.round(10 * p.score)); ordered("number", p => i(p));
for (const [type, {n, solved, next}] of Object.entries(shelves())) {
  const its = all.filter(p => p.types.includes(type));
  same([n, solved, next < 0], [its.length, its.filter(p => Index.state[i(p)]).length, its.every(p => Index.state[i(p)])], type);
}
// Addresses from elsewhere: what is not known is left out.
same(Wish.read("type=lock,nonsense&level=9,2&on=Wc3,Qa1,Wa2&order=up&mine=constructor"), {...Wish.empty(), type: ["lock"], level: ["2"], on: {c3: "W"}});
assert.equal(Wish.write(Wish.read("type=fork+(lyubki)&on=KBe1,-c3&order=hard")), "type=fork+(lyubki)&on=KBe1,-c3&order=hard");
// Types are found in every language, whichever the page has.
for (const code of ["en", "uk", "ru"]) { speak(code); assert.equal(typesLike("lock")[0], "lock"); assert.equal(typesLike("Замик")[0], "lock"); assert.ok(typesLike("жертва").includes("big gift")); assert.equal(typesLike("  ").length, 0); }
assert.ok(Object.values(KINDS).every(name => Object.hasOwn(WORDS, name)));

// What the browser remembers: a king stays a king, another tab loses nothing, and new puzzles get new numbers.
User.finish(alone, true, false); assert.equal(User.state(alone), 2);
User.finish(helped, true, true); assert.equal(User.state(helped), 2);
User.finish(rest[1], false, false); assert.deepEqual([User.state(rest[1]), User.helped.has(rest[1])], [0, true]);
User.finish(rest[1], true, false); assert.equal(User.state(rest[1]), 1);
const tab = page(stored).User; tab.finish(rest[2], true, true); User.finish(rest[3], true, true);
assert.deepEqual([2, 3].map(k => page(stored).User.state(rest[k])), [2, 2]);
const second = tab.keep({fen: "W:Wa1:Bh8", moves: ["a1-b2"], ideas: [], length: 1, locked: 0, score: 1}), third = User.keep({fen: "W:Wc1:Bh8", moves: ["c1-b2"], types: ["loop"], end: "taken", length: 1, score: 1});
assert.deepEqual([second.id, second.end, third.id, third.types[0]], ["N2", "taken", "N3", "loop"]); assert.equal(page(stored).User.made.length, 3);
Index.add([third]); assert.equal(Index.typesOf(Index.place.get("N3"))[0], "loop");

// Damaged storage: the page opens, and new progress is kept.
const damaged = {solved: "{broken", helped: "7", made: '{"a": 1}'}, after = page(damaged).User;
assert.equal(after.made.length, 0); after.finish(alone, true, true); assert.equal(page(damaged).User.state(alone), 2);

// Single entries can be damaged, too: they are left out and the others stay.
const odd = {solved: JSON.stringify([null, 5, "x", "W:Wz9:B", helped]), favourites: "[{}]", made: JSON.stringify([null, 7, {id: "N1"}, {id: "N2", fen: 3, moves: ["a1-b2"]}, {id: "N3", fen: old.fen, moves: []}, {...old, id: "N4", ideas: 5}, {...old, id: "N5"}])}, rescued = page(odd);
assert.deepEqual([rescued.User.solved.all.size, rescued.User.liked.all.size, rescued.User.made.map(p => p.id).join()], [1, 0, "N5"]);
rescued.Index.load(made.index); assert.equal(rescued.User.keep({...old}).id, "N6"); assert.equal(rescued.search(rescued.Wish.read("mine=solved")).list.length, 1);

// Solved alone in one tab, a puzzle stays a king when another tab, which has not heard of it, shows the solution.
const shared = {}, [one, two] = [page(shared).User, page(shared).User];
one.finish(alone, true, true); two.finish(alone, false, false);
assert.deepEqual([page(shared).User.state(alone), two.state(alone)], [2, 2]);
one.finish(helped, true, true); assert.ok(two.heard("solved")); assert.equal(two.state(helped), 2); assert.ok(!two.heard("bookmark"));

// The puzzles of the repository can all be read, and every example shows a legal position.
const real = files(), other = page(); other.Index.load(real.index);
assert.ok(other.Index.types.every(t => TYPES.has(t)), "a type has no name: " + other.Index.types.filter(t => !TYPES.has(t)));
for (const {id, fen, at, move} of Object.values(real.index.examples)) { assert.ok(other.Index.place.has(id)); assert.ok(at === undefined || !move || real[Math.floor(id / PART)][id].moves[at] === move); assert.match(fen, /^W:W[Ka-h1-8,]*:B[Ka-h1-8,]*$/); }

// 20,000 puzzles: a search is over before anybody notices.
const many = Array.from({length: 20000}, (_, k) => ({...puzzles[k % puzzles.length], id: String(k + 1)}));
writeFileSync(file, many.map(p => JSON.stringify(p) + "\n").join(""));
const big = page(), index = files(folder).index; big.Index.load(index);
const begin = performance.now(); for (let k = 0; k < 10; k++) big.search(big.Wish.read("level=2,3&type=lure"));
const each = (performance.now() - begin) / 10;
assert.ok(each < 100, `a search takes ${each} ms`);
rmSync(folder, {recursive: true});

// A capture by its end, or square by square. When two end on the same square, the board asks and takes neither.
const {Board} = page();
function clicks(legal, ...names) {
  const board = new Board(null, () => {}); let made = null, asked = 0;
  Object.assign(board, {now: {legal}, draw() {}, make(text) { made = text; }, unsure() { asked++; }});
  for (const name of names) if (!made) board.click(name);
  return [made, asked];
}
const both = ["b6:d8:h4:e1:a5", "b6:d8:g5:d2:a5"];
same(clicks(both, "b6", "a5"), [null, 1]); same(clicks(both, "b6", "a5", "a5"), [null, 2]);
for (const way of both) { same(clicks(both, "b6", "a5", ...way.split(":").slice(1)), [way, 1]); same(clicks(both, ...way.split(":")), [way, 0]); }
same(clicks(["c3:e5:g7", "c3:e5:c7"], "c3", "g7"), ["c3:e5:g7", 0]); same(clicks(["c3:e5:g7", "c3:e5:c7"], "c3", "e5", "c7"), ["c3:e5:c7", 0]);
same(clicks(["c3-d4", "c3-b4", "e3-f4"], "c3", "e3", "f4"), ["e3-f4", 0]); same(clicks(["c3:e5", "c3:a5:c7:e5"], "c3", "e5", "e5"), ["c3:e5", 1]); same(clicks(["c3:e5", "c3:a5:c7:e5"], "c3", "e5", "a5"), ["c3:a5:c7:e5", 1]);
// The legs of an arrow go from middle to middle, with the board both ways up, and only the last one has the tip.
function arrow(move, below) {
  let html = "";
  const children = Array.from({length: 64}, (_, i) => "abcdefgh"[below === "W" ? i & 7 : 7 - (i & 7)] + (below === "W" ? 8 - (i >> 3) : 1 + (i >> 3)));
  new Board({children, querySelector: what => children.find(name => what === `[data-sq=${name}]`), insertAdjacentHTML(_, text) { html = text; }}).point(move);
  return [...html.matchAll(/<line x1="(.*?)%" y1="(.*?)%" x2="(.*?)%" y2="(.*?)%"(.*?)\/>/g)].map(([, ...leg]) => [...leg.slice(0, 4).map(n => n / 12.5), leg[4].includes("#tip")]);
}
same(arrow("c3-d4", "W"), [[2.5, 5.5, 3.5, 4.5, true]], "the arrow of c3-d4"); same(arrow("c3-d4", "B"), [[5.5, 2.5, 4.5, 3.5, true]], "the arrow of c3-d4, Black below");
same(arrow("c3:e5:c7:a5:c3", "W"), [[2.5, 5.5, 4.5, 3.5, false], [4.5, 3.5, 2.5, 1.5, false], [2.5, 1.5, .5, 3.5, false], [.5, 3.5, 2.5, 5.5, true]], "the arrow of c3:e5:c7:a5:c3");
// Three rules of the style have to agree: the piece, the ring around it, and where the arrow begins.
const style = source("style.css"), sizes = rule => rule.exec(style).slice(1).map(Number);
const [inset] = sizes(/^\.p \{[^}]*inset:(\d+)%/m), [ring, gap] = sizes(/^\.sq\.can \.p \{ outline:(\d+)px [^}]*outline-offset:(\d+)px/m);
same(sizes(/^\.way line:first-of-type \{ stroke-linecap:butt; stroke-dasharray:0 calc\(([.\d]+)% \+ ([.\d]+)px\)/m), [(50 - inset) / 8, gap + ring / 2], "the arrow begins in the middle of the ring");
console.log(`Passed 400 searches in ${all.length} puzzles, addresses, orders, what a browser remembers, the way of a capture, and the arrow of a move. A search in 20,000 takes ${each.toFixed(0)} ms, their index has ${(JSON.stringify(index).length / 1e6).toFixed(1)} MB.`);
