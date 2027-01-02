// Run after build.py. Nothing here needs a deployment or a network connection.
import assert from 'node:assert/strict';
import {createHash} from 'node:crypto';
import {readFileSync, readdirSync} from 'node:fs';
import {fileURLToPath} from 'node:url';
import {runInNewContext} from 'node:vm';
process.chdir(fileURLToPath(new URL('./target/site/', import.meta.url)));
const {game} = await import('./target/site/api/game.mjs');
assert.deepEqual(readdirSync('public').sort(),['analysis.css','analysis.html','analysis.js','board.js','champion-endings.bin.gz','champion.bin.gz','composer.js','composer.wasm','explorer-plain.wasm','explorer.js','explorer.wasm','gif.js','growth.html','growth.js','i18n.js','index.html','known.js','library','library.js','online.css','online.html','online.js','online.png','openings.json','picture.js','puzzles.css','puzzles.html','puzzles.js',
  'rules.js','rvb.js','story.js','style.css','symbols.js','types.js','women.json','words.js']);
assert.match(readFileSync('public/index.html','utf8'),/id="proving" hidden/);
// A build with stand-ins can be checked like any other, but Vercel has to refuse it.
const standIns = readFileSync('public/index.html','utf8').includes('(stand-ins)');
assert.equal(/exit 1$/.test(JSON.parse(readFileSync('vercel.json','utf8')).buildCommand),standIns);
if (standIns) console.log('This build has stand-ins for the files that are not public. It is only for tests.');
const library = JSON.parse(readFileSync('public/openings.json','utf8'));
assert.equal(library.length,780);
const book = JSON.parse(readFileSync('private/book.json','utf8'));
assert.ok(library.every(([, , fen]) => fen in book));
for (const [fen, known] of Object.entries(book)) {
  const options = {fen, moves:[], vary:true, nodes:25000};
  const state = game('state',options);
  assert.equal(state.fen,fen);
  assert.equal(state.result,'*');
  assert.ok(known.length && known.every(move => state.moves.includes(move)),fen);  // the site leaves out what is impossible, and says nothing
  const reply = game('go',options);
  assert.equal(reply.source,'Opening book');
  assert.ok(state.moves.includes(reply.move));
}
const women = JSON.parse(readFileSync('public/women.json','utf8'));
assert.equal(women.length,149);
for (const [, , fen] of women) assert.equal(game('state',{fen,moves:[]}).result,'*');
const root = {fen:'W:Wa1:Bc3', moves:[],nodes:25000};
assert.equal(game('go',root).move,'a1-b2');
assert.equal(game('go',{...root,moves:['a1-b2']}).move,'c3:a1');
assert.equal(game('state',{...root,moves:['a1-b2','c3:a1']}).result,'Black wins');
assert.throws(()=>game('go',{...root,nodes:999999}));
assert.throws(()=>game('state',{...root,moves:['a1-d4']}));
const repeated = ['a1-b2','h6-g5','b2-a1','g5-h6'];
assert.equal(game('state',{fen:'W:WKa1:BKh6',moves:[...repeated,...repeated]}).result,'threefold repetition');
// A win counts plies, as the engine's protocol does, and the answer to a move is the score of the other side.
const plies = (fen,move) => { const {kind,score} = game('go',{fen,moves:[move],nodes:25000}); assert.equal(kind,'win'); return score; };
assert.deepEqual(['c1-d2','a1-b2'].map(move => plies('W:Wa1,c1:Bh8',move)),[-6,-10]);
assert.deepEqual(['b2-a3','b2-c3'].map(move => plies('W:Wb2:Ba5,e5',move)),[3,5]);
// One reply is searched as deep as several: f4-e5 gives up men and wins, which depth 1 does not see.
const sacrifice = game('go',{fen:'W:We1,d2,a3,c3,b4,f4:Bb6,d6,h6,a7,b8,h8',moves:['f4-e5'],nodes:25000});
assert.ok(sacrifice.depth>1&&(sacrifice.kind==='win'||sacrifice.score<-100),JSON.stringify(sacrifice));
// Three men weigh as much as a king, and the network for endings is asked all the same: each of these is won by one move.
for (const [fen,move] of [['W:Wc1,h4,e5:BKf8','e5-f6'],['W:Wd4,c5,h6:BKh4','h6-g7'],['W:WKc1:Bd6,c7,h8','c1-b2']]) {
  const reply = game('go',{fen,moves:[],nodes:25000});
  assert.equal(reply.move,move,fen); assert.notEqual(reply.kind,'cp',fen);
}
console.log('Passed 780 openings, book legality, forced win, wins in plies, a single reply, three men against a king, checks on input and repetition.');

// Explore: every move with the position after it and what it is worth there, also with a move that ends the game, a capture with many ways
// and a draw by repetition. The same question gets the same answer, whatever was asked before, and nobody can ask for a longer search.
const explored = (fen,moves,more) => JSON.parse(JSON.stringify(game('moves',{fen,moves,...more})));
const asked = [];
for (const [fen,...moves] of [[library[0][2]],['W:Wc3:Bd6,h8','c3-b4'],['W:WKa1:BKh6',...repeated,...repeated.slice(0,3)],['W:Wa1,c5:Bb6'],['W:WKd4,Kf4,Ke1:BKh4'],
  ['W:WKe1,Kh6,Kh8,Kg1,Kh2,Ka7:BKf4,Ke7,Kd4,Kc7,Kb4,Kb2,Kf2,Kd2,Kg7']]) {
  const all = explored(fen,moves);
  assert.deepEqual(all.map(a => a.move),game('state',{fen,moves}).moves,fen);
  for (const {move,state,score,kind} of all) {
    assert.deepEqual(state,JSON.parse(JSON.stringify(game('state',{fen,moves:[...moves,move]}))),fen);
    if (state.result === '*') assert.ok(Number.isInteger(score) && ['cp','method','win'].includes(kind),`${fen} ${move}`);
    else assert.deepEqual([score,kind],[undefined,undefined],`${fen} ${move}`);
  }
  asked.push([fen,moves,all]);
}
for (const [fen,moves,all] of asked.reverse()) assert.deepEqual(explored(fen,moves,{nodes:500000,vary:true}),all,fen);
assert.throws(() => game('moves',{fen:'W:Wa1:Bc3',moves:['a1-d4']}));
assert.deepEqual(game('moves',{fen:'W:Wa1:Bc3',moves:['a1-b2','c3:a1']}),[]);
// A win counts the same plies for the best move, which the search of the position itself has found, as for the others, which have their own.
const counted = fen => explored(fen,[]).filter(({kind}) => kind === 'win').map(({move,score}) => [move,score]);
assert.deepEqual(counted('W:Wa1,c1:Bh8'),[['c1-d2',-6],['a1-b2',-10]]);
assert.deepEqual(counted('W:Wb2:Ba5,e5'),[['b2-a3',3],['b2-c3',5]]);
// By Sergey Boyko, https://64-100.com/kudesnik-kombinatsiy: 2.c1-b2 gives four men and wins, which short searches of the moves took for -2.85.
{
  const worth = new Map(explored('W:Wa1,c1,g1,h2,a3,e3,g3,f4,a5:Bd2,h6,a7,c7,e7,g7,b8,h8',['g1-f2','d2-e1']).map(({move,kind,score}) => [move,kind === 'cp' ? -score : NaN]));
  assert.ok(worth.get('c1-b2') >= 300 && Math.max(...worth.values()) === worth.get('c1-b2'),JSON.stringify([...worth]));
}
console.log('Passed all moves of a position in one answer, and a sacrifice that wins.');

// Whole games: captures by start and end alone, and moves by their number in a list.
const read = (fen,moves) => { const {states,doubt} = game('line',{fen,moves}); return [states.slice(1).map(s=>s.move).join(' '),doubt]; };
assert.deepEqual(read('W:Wa1:Bc3',['ab2','c3a1']),['a1-b2 c3:a1',null]);
assert.deepEqual(read('W:Wa1:Bc3',['a1b2','c3e5']),['a1-b2',null]);
assert.deepEqual(read('W:Wa1,g1:Bc3',['#1']),['g1-f2',null]);
assert.deepEqual(read('W:Wa1,g1:Bc3',['#9']),['',null]);
// From b6 to a5 there are two ways, and only the answer tells which.
const both = 'W:Wb6:Bc7,e7,f4,g3,b4';
assert.deepEqual(read(both,['b6a5','f4e3']),['b6:d8:h4:e1:a5 f4-e3',null]);
assert.deepEqual(read(both,['b6a5','g3f2']),['b6:d8:g5:d2:a5 g3-f2',null]);
assert.equal(read(both,['b6a5'])[1],1);
// A game with many king moves, as an .rvb file has it.
const numbers = '1,1,1,4,4,8,9,1,2,6,3,2,1,3,7,8,4,5,1,1,5,1,1,5,2,2,1,7,7,6,5,1,1,5,4,1,5,5,1,1,3,1,1,5,1,4,1,1,1,6,1,2,5,1,1,1,4,1,3,4,3,4,9,4,2,6,1,9,1,3,3,4,4,2,10,4,8,2,2,4,5,3,6,2,8,2,9,4,9,11,2,1,2,1,3';
const long = game('line',{fen:'B:Wh4,a3,c3,e3,g3,b2,d2,h2,a1,c1,e1,g1:Bb8,d8,f8,h8,a7,c7,e7,g7,b6,f6,h6,c5',moves:numbers.split(',').map(n=>'#'+n)});
assert.equal(long.states.slice(-6).map(s=>s.move).join(' '),'c5-a7 g3-f2 g1:e3 h2-g1 e3-d4 h8:a1');
assert.equal(long.states.length,96);
for (const moves of [['a1b9'],['#0'],['a1:c3'],'a1b2',[1],Array(513).fill('a1b2')]) assert.throws(()=>game('line',{fen:'W:Wa1:Bc3',moves}));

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

// Links to GIFs: a code gives back the position and the moves, and only possible moves make a GIF. The last column is the hash of
// the file: a chat keeps the old one, so when another look is wanted, `writeCode` needs another number.
const {make} = await import('./target/site/api/gif.mjs'), {writeCode,readCode} = await import('./target/site/private/draw.mjs');
for (const [below,fen,moves,hash] of [['W','W:Wf4,e5,g5,f6,h6:Bb2,d2,f2,h2,g3,c5,f8','f6-e7 f8:d6 e5:c7 g3:e5 g5-f6 e5:g7 h6:f8:a3:c1:e3:g1','ec36f500d1951b04'],
  ['B','B:WKa1,h2:BKh8,b6,Kd8','b6-a5','65c52daf131329ee'], ['W',initial,'c3-b4','8ba962887333bd78']]) {
  const list = moves.split(' '), code = writeCode([{fen},...list.map(move => ({move}))],below), read = readCode(code);
  const sort = f => f.split(':').map(s => s.slice(1).split(',').sort().join());
  assert.deepEqual([read.below,sort(read.fen),read.moves],[below,sort(fen),list.map(m => m.replace(/[-:]/g,''))]);
  const gif = Buffer.from(await make(code));
  assert.equal(gif.toString('latin1',0,6),'GIF89a'); assert.equal(gif.at(-1),0x3b);
  assert.equal(createHash('sha256').update(gif).digest('hex').slice(0,16),hash,'GIFs look different than before');
  assert.deepEqual([gif.readUInt16LE(6),gif.readUInt16LE(8)],[720,786]);
  await assert.rejects(make(code.replace(/-.*/,'-aa')));
  assert.ok(gif.equals(Buffer.from(await make(code.slice(1)))));  // a link from before the number
}
for (const bad of ['','ww1','ww1-ab','ww'+'z'.repeat(15)+'-ab','../x','ww1'+'-ab'.repeat(61)]) await assert.rejects(make(bad),undefined,bad);
// Only the part that changes is drawn, and that leaves the same picture as drawing everything.
const {scenes,painter,WIDTH,HEIGHT,ZOOM} = await import('./target/site/private/draw.mjs'), {Pen} = await import('./target/site/private/pen.mjs');
for (const [below,fen] of [['W',initial],['W','W:Wb6:Bc7,e7,f4,g3,b4'],['B','B:WKa1,h2,c3,d6:BKh8,b6,Kd8,f4']]) {
  const states = [{fen}], moves = [];
  for (let now; moves.length<8 && (now = game('state',{fen,moves})).result==='*';) {
    moves.push(now.moves[7*moves.length%now.moves.length]); states.push({move:moves.at(-1),...game('state',{fen,moves})});
  }
  const [part,full] = [1,2].map(() => { const pen = new Pen(WIDTH*ZOOM,HEIGHT*ZOOM); return {pen,...painter(below,ZOOM,pen)}; });
  let last = null;
  for (const scene of scenes(states)) {
    const boxes = last ? part.differ(last,scene) : [part.whole];
    for (const box of boxes) part.draw(scene,box);
    if (last) assert.ok(boxes.every(([,top,,down]) => top>=WIDTH*ZOOM || top+down<=WIDTH*ZOOM));  // not all that is between a piece and the words
    full.draw(scene); last = scene;
    assert.ok(Buffer.from(part.pen.data.buffer).equals(Buffer.from(full.pen.data.buffer)));
  }
}
// The words under the board are in the language of the link, also when GIFs in several languages are asked for at once.
{
  const line = [{fen:initial},{move:'c3-b4'}], codes = ['2','2u','2r'].map(sign => writeCode(line,'W').replace(/^2/,sign));
  const alone = []; for (const code of codes) alone.push(Buffer.from(await make(code)));
  assert.deepEqual(codes.map(code => readCode(code).words),['en','uk','ru']);
  assert.ok(alone.every((gif,i) => alone.every((other,k) => i===k || !gif.equals(other))));
  (await Promise.all(codes.map(make))).forEach((gif,i) => assert.ok(alone[i].equals(Buffer.from(gif))));
}
// Only the one address of a GIF is answered, and whoever has had many waits. Others do not.
{
  const {default:answer} = await import('./target/site/api/gif.mjs'), {SHARE} = await import('./target/site/api/game.mjs');
  const name = writeCode([{fen:initial},{move:'c3-b4'}],'W') + '.gif', ask = async (url,code=name,from='192.0.2.1') => {
    const res = {headers:{},setHeader(k,v) { this.headers[k] = v; },status(s) { this.code = s; return this; },json() { return this; },send() { return this; }};
    await answer({url,query:{code},headers:{'x-forwarded-for':from}},res); return [res.code,/s-maxage/.test(res.headers['Cache-Control'])];
  };
  for (const url of [`/gif/${name}`,`/gif/${name}?code=${name}`,`/api/gif?code=${name}`]) assert.deepEqual(await ask(url),[200,true],url);
  for (const url of [`/gif/${name}?1`,`/gif/${name}?code=${name}&1`,`/gif/${name}?`+`code=${name}&`.repeat(2),`/gif/x.gif?code=${name}`,`/gif/%32${name.slice(1)}`]) assert.deepEqual(await ask(url),[404,false],url);
  assert.deepEqual(await ask(`/gif/${name.slice(0,-4)}`,name.slice(0,-4)),[404,false]);
  const usage = process.cpuUsage;
  process.cpuUsage = before => before ? {user:SHARE*1000 + 1000,system:0} : {user:0,system:0};
  try { assert.deepEqual(await ask(`/gif/${name}`,name,'192.0.2.2'),[200,true]); } finally { process.cpuUsage = usage; }
  assert.deepEqual(await ask(`/gif/${name}`,name,'192.0.2.2'),[429,false]);
  assert.deepEqual(await ask(`/gif/${name}`,name,'192.0.2.3'),[200,true]);
}
console.log('Passed GIFs from links.');

// Every puzzle of the collection, and one composed here, is won by its solution: Black has no move left, or loses with each. The
// page plays them without the server, so its positions have to be those of the engine. Nothing in the public files names a
// folder of the machine that built them.
const {after,looks} = runInNewContext(readFileSync('public/board.js','utf8') + ';({after,looks})');
const wins = ({fen,moves,answers}) => {
  const state = game('state',{fen,moves});
  assert.equal(looks(moves.reduce(after,fen)),looks(state.fen),fen);
  if (!answers) return assert.equal(state.result,'White wins',fen);
  assert.deepEqual(Object.keys(answers).sort(),state.moves.sort(),fen);
  for (const [move,reply] of Object.entries(answers)) assert.ok(game('state',{fen,moves:[...moves,move]}).moves.includes(reply),fen);
};
// The page of the analysis has the rules in JavaScript and asks nobody: the same moves and positions as the engine, in 60 games by chance.
const {Rules,START} = runInNewContext(readFileSync('public/board.js','utf8') + readFileSync('public/rules.js','utf8') + ';({Rules,START})');
let dice = 7;
const chance = n => (dice = dice * 1103515245 + 12345 & 0x7fffffff) % 65521 % n;
for (let g=0; g<60; g++) {
  const root = Rules.keyOf(g % 2 ? START : 'W:WKa1,c1,Ke1,g3,h2:BKh8,b8,Kd8,f6,c7'), moves = [];
  for (let fen=root; moves.length<70; fen=Rules.follow(fen,moves.at(-1))) {
    const theirs = game('state',{fen:root,moves}), ours = Rules.stateOf(fen);
    assert.equal(Rules.keyOf(theirs.fen),fen);
    if (!['*','White wins','Black wins'].includes(theirs.result)) break;  // a draw by what went before, which these rules leave to the page
    assert.deepEqual([...ours.moves].sort(),theirs.moves.sort(),fen); assert.equal(ours.result,theirs.result,fen);
    if (theirs.result !== '*') break;
    moves.push(theirs.moves[chance(theirs.moves.length)]);
  }
}
const parts = readdirSync('public/library').filter(name => /^\d+\.json$/.test(name)), collection = parts.flatMap(name => Object.values(JSON.parse(readFileSync('public/library/' + name,'utf8'))));
collection.forEach(wins);
const {runs} = JSON.parse(readFileSync('public/library/index.json','utf8'));
assert.equal(runs.reduce((sum,[from,to]) => sum + to - from + 1,0),collection.length);
const {start,search,prove,best,output,memory} = new WebAssembly.Instance(new WebAssembly.Module(readFileSync('public/composer.wasm'))).exports;
start(4,4);
let size = 0;
for (let i=0; i<100 && !size; i++) { search(5000); for (let k=0; k<10 && prove(); k++); size = best(); }
const made = JSON.parse(Buffer.from(memory.buffer,output(),size).toString());
wins(made);
assert.ok(made.length>=4);
const folder = fileURLToPath(new URL('../..', import.meta.url));
for (const name of readdirSync('public',{recursive:true}).filter(name => name !== 'library')) {
  const text = readFileSync('public/'+name,'latin1');
  assert.ok(!text.includes(folder) && !/\/home\/|\/Users\//.test(text),name);
}
console.log(`Passed ${collection.length} puzzles, and composed one: ${made.fen}`);
