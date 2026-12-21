// Run after build.py. Nothing here needs a deployment or a network connection.
import assert from 'node:assert/strict';
import {readFileSync, readdirSync} from 'node:fs';
import {fileURLToPath} from 'node:url';
process.chdir(fileURLToPath(new URL('./target/site/', import.meta.url)));
const {game} = await import('./target/site/api/game.mjs');
assert.deepEqual(readdirSync('public').sort(),['board.js','index.html','openings.json','style.css']);
const library = JSON.parse(readFileSync('public/openings.json','utf8'));
assert.equal(library.length,780);
for (const [, , fen] of library) {
  const options = {fen, moves:[], vary:true, nodes:25000};
  const state = game('state',options);
  assert.equal(state.fen,fen);
  assert.equal(state.result,'*');
  const reply = game('go',options);
  assert.equal(reply.source,'Opening book');
  assert.ok(state.moves.includes(reply.move));
}
const root = {fen:'W:Wa1:Bc3', moves:[],nodes:25000};
assert.equal(game('go',root).move,'a1-b2');
assert.equal(game('go',{...root,moves:['a1-b2']}).move,'c3:a1');
assert.equal(game('state',{...root,moves:['a1-b2','c3:a1']}).result,'Black wins');
assert.throws(()=>game('go',{...root,nodes:999999}));
assert.throws(()=>game('state',{...root,moves:['a1-d4']}));
const repeated = ['a1-b2','h6-g5','b2-a1','g5-h6'];
assert.equal(game('state',{fen:'W:WKa1:BKh6',moves:[...repeated,...repeated]}).result,'threefold repetition');
console.log('Passed 780 openings, book legality, forced win, checks on input and repetition.');

const initial = 'W:Wa1,c1,e1,g1,b2,d2,f2,h2,a3,c3,e3,g3:Bb6,d6,f6,h6,a7,c7,e7,g7,b8,d8,f8,h8';
const [,white,black] = initial.split(':').map(f => f.slice(1).split(','));
for (const square of [...white,...black]) {
  const fen = 'W:W'+white.filter(x=>x!==square).join(',')+':B'+black.filter(x=>x!==square).join(',');
  const request = {fen,moves:[],nodes:25000,vary:false};
  if (black.includes(square)) request.moves.push(game('state',request).moves[0]);
  const state = game('state',request);
  const reply = game('go',request);
  assert.ok(state.moves.includes(reply.move));
  assert.ok(reply.depth>0);
}
for (const nodes of [25000,100000,500000]) {
  const request = {fen:initial,moves:[],nodes,vary:false};
  const search = game('go',request);
  assert.ok(game('state',request).moves.includes(search.move));
  assert.ok(Number.isFinite(search.score) && search.depth>0);
  assert.deepEqual(game('go',request),search);
}
console.log('Passed 24 handicap setups and deterministic search at all three node limits.');
