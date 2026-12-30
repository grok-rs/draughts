// The bots: run after build.py, takes some seconds.
import assert from 'node:assert/strict';
import {readFileSync} from 'node:fs';
import {fileURLToPath} from 'node:url';
process.chdir(fileURLToPath(new URL('./target/site/', import.meta.url)));
const {game} = await import('./target/site/api/game.mjs'), {bots, think} = await import('./target/site/private/bots.mjs');
const module = new WebAssembly.Module(readFileSync('private/champion.wasm'));
const fresh = () => new WebAssembly.Instance(module).exports, kept = fresh();
// What the engine itself says: the move, the depth and the nodes it took.
function engine(fen, bot, wasm = fresh()) {
  const bytes = Buffer.from(fen);
  new Uint8Array(wasm.memory.buffer, wasm.input(), bytes.length).set(bytes);
  const length = wasm.think(bytes.length, bot);
  return length ? Buffer.from(wasm.memory.buffer, wasm.output(), length).toString().split('\n') : null;
}
// In the order of BOTS in src/lib.rs, where a test looks at the network of each. The last takes more nodes for a move in doubt.
const most = {beginner: 60, learner: 600, handmade: 25000, champion1: 25000, champion2: 25000, champion3: 25000, champion4: 25000, champion5: 100000, champion6: 220000};
assert.deepEqual(bots.map(b => b.id), Object.keys(most), 'A new bot needs its most nodes in the list `most` of check-bots.mjs');
for (const {id, name, about} of bots) assert.ok(/^[a-z]+\d?$/.test(id) && name.toLowerCase().replace(/\W/g, '') === id && about.length < 120, id);
for (const beyond of [bots.length, -1]) assert.equal(engine('W:Wa1:Bh8', beyond), null);

// Full boards, kings everywhere, and few pieces: always a legal move, never more nodes than the bot has.
let seed = 5;
const random = n => (seed = seed * 48271 % 2147483647) % n;
const squares = [...'abcdefgh'].flatMap((f, x) => [...'12345678'].flatMap((r, y) => (x + y) % 2 ? [] : [f + r]));
const used = {};
let asked = 0, slowest = 0;
for (let i = 0; i < 90; i++) {
  const all = [...squares], n = i % 3 ? 12 : 1 + random(12);
  const side = last => Array.from({length: n}, () => all.splice(random(all.length), 1)[0]).map(s => (i % 2 || s[1] === last || !random(3) ? 'K' : '') + s).join();
  const fen = `${'WB'[random(2)]}:W${side('8')}:B${side('1')}`, {moves, result} = game('state', {fen, moves: []});
  for (const [bot, {id}] of bots.entries()) {
    if (result !== '*') { assert.throws(() => think(id, fen, [])); continue; }
    const said = engine(fen, bot), [move, depth, nodes] = said, answer = think(id, fen, []);
    assert.deepEqual(engine(fen, bot, kept), said, `${id} ${fen}: other answers than of a new instance`);
    assert.ok(moves.includes(move) && moves.includes(answer.move) && answer.depth >= 0 && answer.ms > 0, `${id} ${fen}`);
    // The answer to a name is that of its bot, and not of another. A single move is played without a search, and so are the whims of the Beginner.
    if (moves.length > 1 && (bot || answer.depth)) assert.deepEqual([answer.move, answer.depth], [move, +depth], `${id} ${fen}: the answer of another bot`);
    assert.ok(+nodes <= most[id], `${id} ${fen} ${nodes}`);
    used[id] = Math.max(used[id] ?? 0, +nodes);
    asked++; slowest = Math.max(slowest, answer.ms);
  }
}
// Each has used what it may somewhere: a bot that thinks less than it should is weaker, and nobody would notice.
for (const {id} of bots) assert.ok(used[id] > .9 * most[id], `${id} looked at ${used[id]} positions at most`);

// No answer without a question: no moves, a game that is over, nonsense.
const initial = 'W:Wa1,c1,e1,g1,b2,d2,f2,h2,a3,c3,e3,g3:Bb6,d6,f6,h6,a7,c7,e7,g7,b8,d8,f8,h8';
for (const [fen, moves] of [['W:Wa3:Bb4,c5', []], ['W:Wa1:Bc3', ['a1-b2', 'c3:a1']], ['W:W:Bc3', []], [initial, ['a1-b2']], [initial + ':29', []], [null, []],
  ['W:Wa1:Ba1', []], [initial, 'c3-d4'], [initial, [null]], [initial, ['c3-d4\nd6-c5']], [initial, Array(513).fill('c3-d4')]]) {
  for (const {id} of bots) assert.throws(() => think(id, fen, moves), undefined, `${fen} ${moves}`);
}
for (const id of ['nobody', 'constructor', 0, null]) assert.throws(() => think(id, initial, []));

// The same question, the same answer, except for the book and the Beginner, who still takes what must be taken well.
const play = ['c3-d4', 'd6-c5', 'b2-c3', 'f6-g5', 'g3-h4', 'g7-f6', 'c3-b4', 'b6-a5'];
for (const {id} of bots.slice(1)) assert.deepEqual({...think(id, initial, play), ms: 0}, {...think(id, initial, play), ms: 0});
const answers = (id, fen) => new Set(Array.from({length: 80}, () => think(id, fen, []).move)).size;
assert.ok(answers('beginner', 'W:Wa1,c1,e1,g1,b2,d2,f2,h2,a3,c3:Bb8,d8,f8,h8,a7,c7,e7,g7,f6,h6') > 1);
assert.equal(answers('beginner', 'W:Wc3,g3,a1:Bd4,f6,h4,b8,h8'), 1);
assert.ok(answers('champion6', initial) > 1);
console.log(`Passed ${asked} moves of ${bots.length} bots, the slowest ${slowest.toFixed(0)} ms.`);
