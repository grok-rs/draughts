// Run after build.py. Tests online play with the memory store, with the Redis store against a stand-in that speaks the
// REST format of Upstash, and, if there is a redis-server or the docker image redis:7-alpine on this machine, against a real
// Redis behind the same stand-in; with --redis it is an error if there is none. Nothing is downloaded and nothing leaves
// the machine. Time belongs to the tests.
import assert from "node:assert/strict";
import {createServer} from "node:http";
import {connect, createServer as listen} from "node:net";
import {execFileSync, spawn} from "node:child_process";
import {site} from "./serve.mjs";
process.chdir(new URL("./target/site/", import.meta.url).pathname);
const {memoryStore, redisStore, storeFrom, SWAP} = await import("./target/site/private/store.mjs");
const {online, idOf, Refusal} = await import("./target/site/private/rooms.mjs");
const {handler, engine, hours, whole} = await import("./target/site/api/online.mjs");
const {game, default: gameHandler} = await import("./target/site/api/game.mjs");
const {remove} = await import("./remove.mjs");

const SECOND = 1000, MINUTE = 60 * SECOND, HOUR = 60 * MINUTE, DAY = 24 * HOUR, BIRTH = Date.UTC(2027, 0, 5, 12);
const START = "W:Wa1,c1,e1,g1,b2,d2,f2,h2,a3,c3,e3,g3:Bb6,d6,f6,h6,a7,c7,e7,g7,b8,d8,f8,h8";

// A Redis as Upstash shows it: a command as JSON, {result} or {error} back, and the count of what they would bill.
const KEY = "a-secret-of-the-database";
async function upstash(redis) {
  const bill = {commands: 0, requests: 0, most: 0, down: false}, text = new Map(), hashes = new Map();
  const run = (name, ...args) => {
    const hash = key => { if (!hashes.has(key)) hashes.set(key, new Map()); return hashes.get(key); };
    switch (name) {
      case "MGET": return args.map(key => text.get(key) ?? null);
      case "INCRBY": { const sum = +(text.get(args[0]) ?? 0) + +args[1]; text.set(args[0], String(sum)); return sum; }
      case "EXPIRE": return 1;
      case "HSET": for (let i = 1; i < args.length; i += 2) hash(args[0]).set(args[i], args[i + 1]); return (args.length - 1) / 2;
      case "HGETALL": return [...hash(args[0])].flat();
      case "HDEL": for (const field of args.slice(1)) hash(args[0]).delete(field); return args.length - 1;
      case "EVAL": {
        assert.equal(args[0], SWAP);  // what the script does, once more in JavaScript
        const keys = args.slice(2, 2 + +args[1]), rest = args.slice(2 + +args[1]);
        if (keys.some((key, i) => (text.has(key) ? "=" + text.get(key) : "-") !== rest[3 * i])) return 0;
        keys.forEach((key, i) => { const to = rest[3 * i + 1]; if (to === "-") text.delete(key); else if (to) text.set(key, to.slice(1)); });
        return 1;
      }
      default: throw new Error(`ERR Command is not available: '${name}'`);
    }
  };
  const server = createServer(async (req, res) => {
    const say = (status, body) => { res.writeHead(status, {"Content-Type": "application/json"}); res.end(JSON.stringify(body)); };
    if (bill.down) return req.socket.destroy();
    if (req.headers.authorization !== "Bearer " + KEY) return say(401, {error: "WRONGPASS invalid or missing auth token"});
    const parts = [];
    for await (const part of req) parts.push(part);
    try {
      const command = JSON.parse(Buffer.concat(parts)).map(String), result = await (redis ?? {run}).run(...command);
      bill.requests++; bill.commands++;
      if (command[0] === "EVAL") {
        const keys = +command[2], writes = command.slice(3 + keys).filter((x, i) => i % 3 === 1 && x).length;
        bill.commands += 1 + (result ? writes : 0);  // the script is one, and every call in it another
      }
      bill.most = Math.max(bill.most, Buffer.concat(parts).length);
      say(200, {result});
    } catch (error) { say(400, {error: error.message}); }
  });
  await new Promise(done => server.listen(0, "127.0.0.1", done));
  const all = async () => redis ? JSON.stringify(await redis.everything()) : JSON.stringify([[...text], [...hashes].map(([key, map]) => [key, [...map]])]);
  return {url: `http://127.0.0.1:${server.address().port}`, bill, all, clear: async () => { text.clear(); hashes.clear(); await redis?.run("FLUSHALL"); }, close: () => { server.closeAllConnections(); server.close(); }};
}

// A real Redis by its own protocol, if this machine has one already.
async function realRedis() {
  const port = await new Promise(done => { const s = listen(); s.listen(0, "127.0.0.1", () => { const {port} = s.address(); s.close(() => done(port)); }); });
  const has = (...command) => { try { return execFileSync(command[0], command.slice(1), {stdio: ["ignore", "pipe", "ignore"]}).toString().trim(); } catch { return ""; } };
  let stop, name;
  if (has("redis-server", "--version")) {
    const child = spawn("redis-server", ["--port", port, "--bind", "127.0.0.1", "--save", "", "--appendonly", "no"], {stdio: "ignore"});
    name = has("redis-server", "--version"); stop = () => child.kill();
  } else if (has("docker", "image", "inspect", "-f", "{{.Id}}", "redis:7-alpine")) {
    // A network of its own would be a new device on this machine. Chrome then gives up what it is loading, with ERR_NETWORK_CHANGED, and in
    // CI check-pages.mjs runs beside this. Docker on a Mac or on Windows cannot share the network, but is not used there in CI.
    const [network, listens] = process.platform === "linux" ? [["--network", "host"], ["--port", port, "--bind", "127.0.0.1"]] : [["-p", `127.0.0.1:${port}:6379`], []];
    const id = has("docker", "run", "-d", "--rm", "--pull", "never", "--cpus", "1", "--memory", "128m", ...network, "redis:7-alpine", "redis-server", "--save", "", "--appendonly", "no", ...listens);
    if (!id) return null;
    name = "docker image redis:7-alpine"; stop = () => has("docker", "stop", "-t", "1", id);
  } else return null;
  let socket, waiting = [], got = Buffer.alloc(0);
  const read = at => {  // one answer in RESP2: [value, where it ends], or null while it is not complete
    const end = got.indexOf("\r\n", at);
    if (end < 0) return null;
    const line = got.toString("utf8", at + 1, end), kind = String.fromCharCode(got[at]), next = end + 2;
    if (kind === "+") return [line, next];
    if (kind === "-") return [new Error(line), next];
    if (kind === ":") return [+line, next];
    if (kind === "$") return +line < 0 ? [null, next] : got.length >= next + +line + 2 ? [got.toString("utf8", next, next + +line), next + +line + 2] : null;
    const list = [];
    for (let i = 0, where = next; ; i++) {
      if (i >= +line) return [+line < 0 ? null : list, where];
      const one = read(where);
      if (!one) return null;
      list.push(one[0]); where = one[1];
    }
  };
  const open = () => new Promise((done, fail) => {
    socket = connect(port, "127.0.0.1", done); socket.once("error", fail);
    socket.on("data", data => {
      got = Buffer.concat([got, data]);
      for (let one; got.length && (one = read(0));) { got = got.subarray(one[1]); const [ok, no] = waiting.shift(); one[0] instanceof Error ? no(one[0]) : ok(one[0]); }
    });
  });
  const run = (...command) => new Promise((ok, no) => {
    waiting.push([ok, no]);
    socket.write(`*${command.length}\r\n` + command.map(x => `$${Buffer.byteLength(String(x))}\r\n${x}\r\n`).join(""));
  });
  for (let tries = 0; ; tries++) {
    try { await open(); if (await Promise.race([run("PING"), new Promise(done => setTimeout(done, 500))]) === "PONG") break; } catch {}
    socket?.destroy(); waiting = []; got = Buffer.alloc(0);
    if (tries > 40) { stop(); throw new Error("The real Redis did not start"); }
    await new Promise(done => setTimeout(done, 250));
  }
  return {name, run, stop: () => { socket.destroy(); stop(); }, async everything() {
    const all = [];
    for (const key of await run("KEYS", "*")) all.push([key, await run(await run("TYPE", key) === "hash" ? "HGETALL" : "GET", key)]);
    return all;
  }};
}

// A world of its own for every test: people by name, a clock, and two copies of the program that share only the store,
// as two functions on Vercel would. Every answer and every refusal is looked through for tokens.
const token = name => Buffer.from(name.padEnd(16, "·")).toString("hex").slice(0, 32).padEnd(32, "0");
const bots = {...engine.bots, think: async (id, fen, moves, time) => ({move: game("state", {fen, moves}).moves[0], ms: time ? 1000 * time : 40})};
function world(makeStore, more = {}) {
  const w = {time: BIRTH, tokens: new Set(), timed: makeStore === memoryStore}, now = () => w.time, store = makeStore(now);
  const service = (other = {}) => online({store, ...engine, bots, now, ...more, ...other}), services = [service(), service()];
  const clean = answer => { const text = JSON.stringify(answer); for (const t of w.tokens) assert.ok(!text.includes(t), "a token in an answer"); return answer; };
  const no = error => { clean([error.message, error.more ?? {}]); throw error; };
  let turn = 0;
  Object.assign(w, {store, service, services, here: () => store.here("people:" + new Date(w.time).toISOString().slice(0, 10)), id: name => idOf(token(name)), wait: ms => { w.time += ms; },
    act: (name, act, body = {}, from = "address of " + name) => { w.tokens.add(token(name)); return services[turn++ % 2].act({token: token(name), act, ...body}, from).then(clean, no); },
    room: code => services[turn++ % 2].room(code).then(clean, no), lobby: () => services[turn++ % 2].lobby().then(clean, no),
    player: name => services[turn++ % 2].player(idOf(token(name))).then(clean, no)});
  return w;
}
const refused = (promise, status, words) => assert.rejects(promise, error => {
  assert.ok(error instanceof Refusal, error.stack); assert.equal(error.status, status, error.message); if (words) assert.match(error.message, words); return true;
});
// Two people at a board, White first.
async function pair(w, white, black, more = {}) {
  await w.act(white, "hello", {name: white, where: "lobby"}); await w.act(black, "hello", {name: black, where: "lobby"});
  const {code} = await w.act(white, "create", {side: "W", clock: "5+3", ...more});
  return w.act(black, "join", {code});
}
// `count` moves, each after two seconds; the first possible one, or the one `choose` takes.
async function moves(w, room, names, count, choose = list => list[0]) {
  for (let i = 0; i < count && room.state === "playing"; i++) {
    w.wait(2 * SECOND);
    room = await w.act(names[room.fen[0]], "move", {code: room.code, ply: room.moves.length, move: choose(room.legal, room)});
  }
  return room;
}
const luck = seed => () => (seed = seed * 48271 % 2147483647) / 2147483647;

const tests = {
  async "a whole game to its end"(w) {
    const names = {W: "Ann", B: "Bob"}, chance = luck(7);
    let room = await pair(w, "Ann", "Bob");
    assert.equal(room.state, "playing"); assert.equal(room.fen, START); assert.equal(room.white.name, "Ann"); assert.ok(room.rated);
    const played = [];
    while (room.state === "playing") {
      const before = room;
      room = await moves(w, room, names, 1, list => { played.push(list[Math.floor(chance() * list.length)]); return played.at(-1); });
      assert.ok(room.v > before.v);
      const truth = game("state", {fen: START, moves: played});
      assert.equal(room.fen, truth.fen); assert.deepEqual(room.legal, truth.result === "*" ? truth.moves : []);
      if (truth.result !== "*") assert.equal(room.result, truth.result.endsWith("wins") ? truth.result : "Draw");
    }
    assert.deepEqual(room.moves, played);
    const [ann, bob, hall] = [await w.player("Ann"), await w.player("Bob"), await w.lobby()];
    const points = {"White wins": [1, 0, 0], "Black wins": [0, 0, 1], Draw: [0, 1, 0]}[room.result];
    assert.deepEqual([ann.won, ann.drawn, ann.lost], points); assert.deepEqual([bob.lost, bob.drawn, bob.won], points);
    assert.equal(ann.rating - 1500, 20 * (points[0] - points[2])); assert.equal(ann.rating + bob.rating, 3000);
    assert.deepEqual(room.gain, {W: ann.rating - 1500, B: bob.rating - 1500});
    assert.deepEqual(hall.totals, {games: 1, people: 2, today: 1}); assert.equal(hall.live.length, 0);
    assert.equal(hall.recent[0].code, room.code); assert.equal(hall.recent[0].count, played.length); assert.deepEqual([hall.recent[0].fen, hall.recent[0].last], [room.fen, played.at(-1)]); assert.equal(ann.recent[0].why, room.why);
    // The last move sent once more, and one after the end.
    assert.equal((await w.act(names[(played.length - 1) % 2 ? "B" : "W"], "move", {code: room.code, ply: played.length - 1, move: played.at(-1)})).v, room.v);
    await refused(w.act("Ann", "move", {code: room.code, ply: played.length, move: "a1-b2"}), 409, /over/);
  },
  async "two moves at the same moment"(w) {
    let room = await pair(w, "Ann", "Bob");
    for (let round = 0; round < 6; round++) {
      const name = room.fen[0] === "W" ? "Ann" : "Bob", ply = room.moves.length, [a, b] = room.legal;
      const done = await Promise.allSettled([a, b ?? a].map(move => w.act(name, "move", {code: room.code, ply, move})));
      room = await w.room(room.code);
      assert.equal(room.moves.length, ply + 1);
      if (b) { assert.deepEqual(done.map(d => d.status).sort(), ["fulfilled", "rejected"]); assert.equal(done.find(d => d.reason).reason.status, 409); }
    }
    // The same move twice at once is one move, and both are told so.
    const name = room.fen[0] === "W" ? "Ann" : "Bob", ply = room.moves.length, same = await Promise.all([1, 2].map(() => w.act(name, "move", {code: room.code, ply, move: room.legal[0]})));
    assert.deepEqual(same.map(r => r.moves.length), [ply + 1, ply + 1]); assert.equal(same[0].v, same[1].v);
  },
  async "moves that are not allowed"(w) {
    const {code, legal} = await pair(w, "Ann", "Bob"), go = (name, body) => w.act(name, "move", {code, ply: 0, move: legal[0], ...body});
    await refused(go("Bob"), 409, /turn/); await refused(go("Eve"), 403, /not playing/);
    for (const move of ["a1-b2", "c3-c4", "", null, 7, ["c3-d4"], "c3-d4\n", "__proto__"]) await refused(go("Ann", {move}), 400, /not possible/);
    for (const ply of [1, -1, 0.5, "0", null]) await refused(go("Ann", {ply}), 409, /turn/);
    await refused(go("Ann", {code: "ZZZZZZ"}), 404); await refused(go("Ann", {code: {}}), 404);
    assert.equal((await go("Ann", {code: code.toLowerCase()})).moves.length, 1);
    await refused(go("Ann", {ply: 1, move: legal[1]}), 409, /turn/);
    await refused(w.act("Ann", "nonsense"), 400); await refused(w.act("Ann", "constructor"), 400);
    await refused(w.services[0].act({token: "short", act: "hello"}), 400, /key/); await refused(w.services[0].act(null), 400); await refused(w.services[0].act([]), 400);
  },
  async "clocks"(w) {
    let room = await pair(w, "Ann", "Bob", {clock: "3+2"});
    const names = {W: "Ann", B: "Bob"};
    assert.deepEqual(room.clock, {base: 180, inc: 2});
    w.wait(50 * SECOND); room = await moves(w, room, names, 1); w.wait(50 * SECOND); room = await moves(w, room, names, 1);
    assert.deepEqual(room.left, {W: 180000, B: 180000});  // the first moves are free
    assert.equal(room.turnAt, w.time + SECOND); assert.equal(room.due, room.turnAt + 180000);
    w.wait(8 * SECOND); room = await moves(w, room, names, 1);  // 10 seconds after the move, one of which is a present
    assert.deepEqual(room.left, {W: 173000, B: 180000});
    room = await moves(w, room, names, 1); assert.deepEqual(room.left, {W: 173000, B: 181000});
    // A flag that is too early changes nothing, whoever sends it.
    w.wait(100 * SECOND); const early = await w.act("Eve", "flag", {code: room.code}); assert.equal(early.state, "playing"); assert.equal(early.v, room.v);
    w.wait(room.due - w.time - 1); assert.equal((await w.act("Bob", "flag", {code: room.code})).state, "playing");
    w.wait(1); room = await w.act("Eve", "flag", {code: room.code});
    assert.deepEqual([room.state, room.result, room.why, room.rated], ["finished", "Black wins", "White ran out of time", true]);
    assert.deepEqual(room.left, {W: 0, B: 181000});
    assert.equal((await w.player("Ann")).games, 1); assert.equal((await w.lobby()).totals.games, 1);
    // A move that comes too late loses, and so does one that nobody flagged, as soon as anybody looks.
    room = await moves(w, await pair(w, "Cid", "Dan"), {W: "Cid", B: "Dan"}, 12); w.wait(10 * MINUTE);
    room = await w.act("Cid", "move", {code: room.code, ply: 12, move: room.legal[0]});
    assert.deepEqual([room.moves.length, room.result, room.rated], [12, "Black wins", true]);
    // Who resigns stops the clock there.
    const stopped = await moves(w, await pair(w, "Eva", "Fin"), {W: "Eva", B: "Fin"}, 4); w.wait(31 * SECOND); assert.deepEqual((await w.act("Fin", "resign", {code: stopped.code})).left, {W: stopped.left.W - 30000, B: stopped.left.B});
    room = await moves(w, await pair(w, "Cid", "Dan"), {W: "Cid", B: "Dan"}, 3); w.wait(10 * MINUTE);
    assert.equal((await w.lobby()).live.length, 0); assert.equal((await w.room(room.code)).result, "White wins");
  },
  async "a first move that does not come"(w) {
    let room = await pair(w, "Ann", "Bob");
    assert.equal(room.due, w.time + MINUTE);
    w.wait(59 * SECOND); assert.equal((await w.act("Bob", "flag", {code: room.code})).state, "playing");
    w.wait(SECOND); room = await w.act("Bob", "flag", {code: room.code});
    assert.deepEqual([room.state, room.result, room.why], ["finished", null, "White did not begin in time"]);
    room = await moves(w, await pair(w, "Ann", "Bob"), {W: "Ann", B: "Bob"}, 1); w.wait(61 * SECOND);
    assert.equal((await w.room(room.code)).why, "Black did not begin in time");
    const hall = await w.lobby();
    assert.deepEqual([hall.totals.games, hall.recent.length, hall.live.length], [0, 0, 0]); assert.equal((await w.player("Ann")).rating, 1500);
    room = await pair(w, "Ann", "Bob", {private: true}); assert.equal(room.due, w.time + 3 * MINUTE);
  },
  async "draw offers"(w) {
    const names = {W: "Ann", B: "Bob"};
    let room = await pair(w, "Ann", "Bob"); const {code} = room;
    await refused(w.act("Ann", "draw", {code}), 400, /move first/);
    room = await moves(w, room, names, 10);
    assert.equal((await w.act("Ann", "draw", {code})).offer, "W"); assert.equal((await w.act("Ann", "draw", {code})).offer, "W");
    await refused(w.act("Eve", "draw", {code}), 403);
    assert.equal((await w.act("Bob", "nodraw", {code})).offer, null);
    await refused(w.act("Ann", "draw", {code}), 400, /just offered/);
    assert.equal((await w.act("Bob", "draw", {code})).offer, "B");
    room = await moves(w, room, names, 1); assert.equal(room.offer, null);  // a move is an answer, too
    room = await moves(w, room, names, 11); await w.act("Ann", "draw", {code});
    room = await moves(w, room, names, 0);
    const both = await Promise.all(["Bob", "Bob"].map(name => w.act(name, "draw", {code})));
    assert.deepEqual(both.map(r => [r.result, r.why]), [["Draw", "agreed"], ["Draw", "agreed"]]);
    const ann = await w.player("Ann"); assert.deepEqual([ann.games, ann.drawn, ann.rating], [1, 1, 1500]);
    // Both offer at the same moment: agreed.
    room = await moves(w, await pair(w, "Ann", "Bob"), names, 12);
    await Promise.all(["Ann", "Bob"].map(name => w.act(name, "draw", {code: room.code})));
    assert.equal((await w.room(room.code)).why, "agreed");
  },
  async "resigning, and results booked once"(w) {
    const names = {W: "Ann", B: "Bob"};
    let room = await moves(w, await pair(w, "Ann", "Bob"), names, 10);
    await refused(w.act("Eve", "resign", {code: room.code}), 403);
    w.wait(room.due - w.time);  // time is over and both resign, all at once
    const all = await Promise.all([w.act("Ann", "resign", {code: room.code}), w.act("Bob", "resign", {code: room.code}), w.act("Eve", "flag", {code: room.code}), w.act("Bob", "flag", {code: room.code}), w.room(room.code)]);
    assert.equal(new Set(all.map(r => r.result + r.why)).size, 1);
    const [ann, bob, {totals}] = [await w.player("Ann"), await w.player("Bob"), await w.lobby()];
    assert.deepEqual([ann.games, bob.games, totals.games, totals.people, ann.rating, bob.rating], [1, 1, 1, 2, 1480, 1520]);
    room = await moves(w, await pair(w, "Ann", "Bob"), names, 11); room = await w.act("Ann", "resign", {code: room.code});
    assert.deepEqual([room.result, room.why], ["Black wins", "White resigned"]);
    assert.equal((await w.player("Bob")).streak, 2); assert.equal((await w.player("Ann")).streak, 0);
    room = await pair(w, "Ann", "Bob"); assert.equal((await w.act("Bob", "resign", {code: room.code})).result, null);
    // Many games that end at the same moment.
    const rooms = await Promise.all(Array.from({length: 6}, async (_, i) => moves(w, await pair(w, "W" + i, "B" + i), {W: "W" + i, B: "B" + i}, 10)));
    await Promise.all(rooms.map((room, i) => w.act("W" + i, "resign", {code: room.code})));
    const hall = await w.lobby(); assert.deepEqual([hall.totals.games, hall.totals.people, hall.recent.length, hall.live.length], [8, 14, 8, 0]);
  },
  async "ratings and the list of the best"(w) {
    const names = {W: "Ann", B: "Bob"};
    let expected = {Ann: 1500, Bob: 1500};
    for (let n = 0; n < 22; n++) {
      const room = await moves(w, await pair(w, "Ann", "Bob", {clock: null}), names, 10), k = n < 20 ? 40 : 20;
      const gain = Math.round(k * (1 - 1 / (1 + 10 ** ((expected.Bob - expected.Ann) / 400))));
      assert.deepEqual((await w.act("Bob", "resign", {code: room.code})).gain, {W: gain, B: -gain});
      expected = {Ann: expected.Ann + gain, Bob: expected.Bob - gain};
      assert.equal((await w.player("Ann")).rating, expected.Ann);
      const {top} = await w.lobby(); assert.equal(top.length, n < 4 ? 0 : 2);
      w.wait(n % 5 === 4 ? DAY : 2 * MINUTE);  // five a day count
    }
    const {top, recent} = await w.lobby();
    assert.deepEqual(top.map(p => [p.name, p.rating, p.games, p.won, p.drawn, p.lost]), [["Ann", expected.Ann, 22, 22, 0, 0], ["Bob", expected.Bob, 22, 0, 0, 22]]);
    assert.equal(recent.length, 20); assert.equal((await w.player("Ann")).recent.length, 20);
    await w.act("Ann", "hello", {name: "Anna", where: "lobby"}); assert.equal((await w.lobby()).top[0].name, "Anna"); assert.equal((await w.player("Ann")).name, "Anna");
    w.wait(DAY); assert.equal((await w.lobby()).totals.today, 0); assert.equal((await w.lobby()).totals.games, 22);
  },
  async "a win when the other has gone"(w) {
    const names = {W: "Ann", B: "Bob"};
    let room = await moves(w, await pair(w, "Ann", "Bob", {clock: null}), names, 11); const {code} = room, claim = name => w.act(name, "claim", {code});
    assert.equal(room.due, null);
    await w.act("Bob", "hello", {name: "Bob", where: "playing", code}); w.wait(2 * MINUTE + 50 * SECOND);
    assert.ok(w.time - (await w.room(code)).seen.B >= 90 * SECOND);
    await refused(claim("Ann"), 400, /moment ago/); await refused(claim("Bob"), 400, /your turn/); await refused(claim("Eve"), 403);
    await w.act("Bob", "hello", {name: "Bob", where: "lobby"}); w.wait(10 * SECOND);  // elsewhere on the site is not in this room
    room = await claim("Ann"); assert.deepEqual([room.result, room.why, room.rated], ["White wins", "Black left", true]);
    room = await pair(w, "Ann", "Bob", {clock: null}); w.wait(4 * MINUTE); room = await w.act("Bob", "claim", {code: room.code}); assert.deepEqual([room.state, room.result], ["finished", null]);
    room = await moves(w, await pair(w, "Ann", "Bob"), names, 3); w.wait(3 * MINUTE); await refused(w.act("Ann", "claim", {code: room.code}), 400, /clock/);
  },
  async "a game without a clock that the loser sits out"(w) {
    // His page stays open and says so every half a minute, but he does not move.
    const games = [], sit = async (time, each = 10 * MINUTE) => { for (; time > 0; time -= each) { w.wait(each); for (const [i, {code}] of games.entries()) await w.act("Bob" + i, "hello", {name: "Bob" + i, where: "playing", code}); } };
    for (let i = 0; i < 3; i++) games.push(await moves(w, await pair(w, "Ann", "Bob" + i, {clock: null}), {W: "Ann", B: "Bob" + i}, 21));
    await sit(50 * MINUTE); await refused(w.act("Ann", "claim", {code: games[0].code}), 400, /moment ago/); await refused(w.act("Ann", "quick", {}), 409, /three games/);
    await sit(10 * MINUTE); let room = await w.act("Ann", "claim", {code: games[0].code});
    assert.deepEqual([room.result, room.why, room.rated, room.gain], ["White wins", "Black did not move for an hour", true, {W: 20, B: -20}]); assert.equal((await w.act("Ann", "quick", {})).state, "open");
    // If nobody claims it, it is lost after a day: an offer or an answer to one is no move.
    await w.act("Bob1", "draw", {code: games[1].code}); await sit(20 * HOUR, HOUR); await w.act("Ann", "nodraw", {code: games[1].code}); await sit(3 * HOUR, HOUR);
    room = await w.room(games[1].code); assert.deepEqual([room.result, room.why, room.rated], ["White wins", "Black did not move for a day", true]);
    w.wait(w.timed ? 5 * DAY : MINUTE);  // both have gone; the one who comes back still finds what became of it
    assert.deepEqual((await w.act("Ann", "hello", {name: "Ann", where: "lobby"})).rooms, []); assert.equal((await w.room(games[2].code)).result, "White wins"); const ann = await w.player("Ann"); assert.deepEqual([ann.games, ann.won], [3, 3]);
  },
  async "a day's share of the database"(w) {
    // 8,000 commands a month: with 27 days to go a day may use 1,000 of them.
    let used = 0; const count = Object.fromEntries(Object.entries(w.store).map(([name, work]) => [name, async (...what) => { used++; return work(...what); }]));
    const [a, b] = [1, 2].map(() => w.service({store: count, commands: 8000})), act = (s, name, act, more) => s.act({token: token(name), act, ...more}, "home of " + name + w.time);
    // One address gets at most half of that, so one script alone cannot close the day for everybody.
    let own; for (let i = 0; !own && i < 900; i++) { if (i % 300 === 0) w.time += MINUTE; await a.lobby("", "a script").catch(error => { own = error; }); } assert.deepEqual([own?.status, own?.more], [503, {rests: true}]); assert.match(own.message, /half of today/); assert.ok(used < 560, used);
    await a.lobby("", "a home");
    let {code, legal} = await act(a, "Ann", "create", {side: "W", clock: "15+10"}); await act(a, "Bob", "join", {code}); let looks = 0, stop;
    for (; !stop; looks++) { await a.room(code); if (looks % 10 === 0) await act(a, "Cid", "quick", {clock: "3+2"}).catch(error => { stop = error; }); w.time += 100; }
    assert.equal(stop.status, 409); assert.match(stop.message, /no new game can begin before midnight/); assert.ok(looks > 50 && looks < 400, looks);
    await refused(act(b, "Dan", "bot", {bot: "beginner"}), 409, /midnight/);  // another process knows it as well
    assert.equal((await act(a, "Ann", "move", {code, ply: 0, move: legal[0]})).moves.length, 1);  // a game that runs goes on
    stop = null; for (let i = 0; !stop && i < 2000; i++) { await a.room(code).catch(error => { stop = error; }); w.time += 10; }
    assert.deepEqual([stop.status, stop.more], [503, {rests: true}]); const before = used;
    for (const work of [() => a.lobby(), () => a.room(code), () => act(a, "Ann", "hello", {where: "lobby"}), () => a.player(w.id("Ann"))]) await refused(work(), 503, /rests until midnight/);
    assert.equal(used, before); assert.ok(used < 1000, used);
    w.time = Date.UTC(2027, 0, 6); assert.equal((await act(a, "Cid", "create", {})).state, "open"); await b.lobby();
    const free = w.service({store: count, commands: 0}); for (let i = 0; i < 1200; i++) await free.room(code);  // whoever pays needs no share
  },
  async "one address"(w) {
    const busy = w.service(), say = (name, act, more, from = "a script") => busy.act({token: token(name), act, ...more}, from);
    // Refused ones do not set the count free: a new player every time.
    let passed = 0; for (let i = 0; i < 12000; i++) await busy.act({token: String(i).padStart(32, "0"), act: "nothing"}, "a script").catch(error => { if (error.status !== 429) passed++; });
    assert.equal(passed, 300); w.wait(MINUTE);
    // Commands in an hour, whatever they are used for: 24,000. Everybody else goes on.
    if (w.timed) {
      const from = "a second script"; let n = 0, stop;
      for (; !stop && n < 30000; n++) { if (n % 500 === 0) w.wait(MINUTE); await busy.room("ABCDEF", from).catch(error => { if (error.status !== 404) stop = error; }); }
      assert.equal(stop?.status, 429); assert.match(stop.message, /hour/); assert.ok(n > 23000 && n < 24100, n); await refused(busy.lobby("", from), 429); await busy.lobby("", "a home"); w.wait(HOUR); await busy.lobby("", from);
    }
    // It fills only so much of the list of who is here, and the list is of one day.
    for (let i = 0; i < 280; i++) await say("New" + i, "hello", {name: "New" + i, where: "watching", code: "ABCDEF"}, "a third script");
    assert.equal(Object.keys(await w.here()).filter(field => field.startsWith("ABCDEF:")).length, 100); assert.equal((await say("Else", "hello", {where: "lobby"}, "a home")).ok, true);
    w.wait(DAY); assert.deepEqual(await w.here(), {}); assert.equal((await w.lobby()).online.count, 0);
  },
  async "a list of who is here that cannot be read"(w) {
    const names = {W: "Ann", B: "Bob"}, loud = console.error, said = []; console.error = what => said.push(what);
    try {
      const s = w.service({store: {...w.store, here: async () => { throw new Error("too long"); }}}), act = (name, act, more) => s.act({token: token(name), act, ...more}, name);
      const {code} = await act("Ann", "create", {side: "W", clock: null}); w.wait(5 * MINUTE);
      assert.deepEqual((await s.lobby()).open.map(r => r.code), [code]); let room = await act("Bob", "quick", {}); assert.equal(room.code, code);
      for (let i = 0; i < 3; i++) room = await act(names[room.fen[0]], "move", {code, ply: i, move: room.legal[0]});
      w.wait(10 * MINUTE); await refused(act("Ann", "claim", {code}), 400); assert.equal((await s.room(code)).state, "playing"); assert.ok(said.length > 0 && said.every(what => what === "online/people: too long"));
    } finally { console.error = loud; }
  },
  async "what does not count for the rating"(w) {
    const names = {W: "Ann", B: "Bob"};
    // The same two people: five games a day.
    for (let i = 0; i < 6; i++) { let room = await pair(w, "Ann", "Bob"); assert.deepEqual([room.rated, room.unrated], i < 5 ? [true, null] : [false, "often"]); await moves(w, room, names, 2); room = await w.act("Bob", "resign", {code: room.code}); assert.equal(!!room.gain, i < 5); w.wait(2 * MINUTE); }
    let ann = await w.player("Ann"); assert.deepEqual([ann.games, ann.won, ann.friends], [5, 5, {won: 1, drawn: 0, lost: 0}]); assert.equal(ann.recent[0].rated, false); assert.equal(ann.recent[1].rated, true);
    w.wait(DAY); assert.equal((await pair(w, "Ann", "Bob")).rated, true);
    // Two at one address, and their next game as well.
    const {code} = await w.act("Cid", "create", {side: "W"}, "home"); let room = await w.act("Dan", "join", {code}, "home"); assert.deepEqual([room.rated, room.unrated], [false, "near"]); assert.ok(!JSON.stringify([room, await w.lobby()]).includes("home"));
    room = await moves(w, room, {W: "Cid", B: "Dan"}, 10); await w.act("Dan", "resign", {code}); for (const name of ["Cid", "Dan"]) room = await w.act(name, "rematch", {code}); assert.equal((await w.room(room.rematch.code)).unrated, "near");
    assert.ok(!(await w.store.read(["room:" + code]))[0].includes('"home"')); const cid = await w.player("Cid"); assert.deepEqual([cid.games, cid.rating, cid.friends.won], [0, 1500, 1]); assert.equal((await w.lobby()).top.length, 2);
    // Whoever resigns after both have moved loses, however early.
    room = await moves(w, await pair(w, "Eva", "Fin"), {W: "Eva", B: "Fin"}, 2); assert.equal((await w.act("Fin", "resign", {code: room.code})).gain.B, -20);
    room = await pair(w, "Eva", "Fin"); assert.deepEqual([room.white.fresh, room.white.rating], [true, 1520]);
    assert.equal((await pair(w, "Ann", "Gus")).white.fresh, undefined);
  },
  async "a rematch asked for by both at once"(w) {
    const names = {W: "Ann", B: "Bob"};
    let room = await moves(w, await pair(w, "Ann", "Bob", {start: "random"}), names, 4);
    await refused(w.act("Ann", "rematch", {code: room.code}), 400, /not over/);
    room = await w.act(names[room.fen[0]], "resign", {code: room.code});
    await refused(w.act("Eve", "rematch", {code: room.code}), 403);
    const both = await Promise.all(["Ann", "Bob", "Ann", "Bob"].map(name => w.act(name, "rematch", {code: room.code}))), old = await w.room(room.code);
    assert.deepEqual([old.rematch.W, old.rematch.B], [true, true]); assert.ok(both.every(r => !r.rematch.code || r.rematch.code === old.rematch.code));
    const next = await w.room(old.rematch.code), {live} = await w.lobby();
    assert.deepEqual(live.map(r => r.code), [next.code]);
    assert.deepEqual([next.state, next.white.name, next.black.name, next.start, next.startName], ["playing", "Bob", "Ann", room.start, room.startName]);
    await w.act("Ann", "resign", {code: next.code}); w.wait(16 * MINUTE); await refused(w.act("Ann", "rematch", {code: next.code}), 400, /too late/);
    // A game again is a new room, too: ten in ten minutes.
    let code = (await w.act("Sue", "bot", {bot: "beginner"})).code, n = 1;
    await assert.rejects(async () => { for (; n < 20; n++) { await w.act("Sue", "resign", {code}); code = (await w.act("Sue", "rematch", {code})).rematch.code; } }, error => error.status === 429); assert.equal(n, 10);
    w.wait(10 * MINUTE); assert.ok((await w.act("Sue", "rematch", {code})).rematch.code);
  },
  async "everybody presses Play now"(w) {
    const names = Array.from({length: 12}, (_, i) => "P" + i), rooms = await Promise.all(names.map(name => w.act(name, "quick", {clock: "5+3"}))), {open, live} = await w.lobby();
    assert.equal(open.length, 0); assert.equal(live.length, 6);
    assert.equal(new Set(live.flatMap(r => [r.white.id, r.black.id])).size, 12); assert.equal(new Set(rooms.map(r => r.code)).size, 6);
    // Another clock is another room, and pressing again gives the same one.
    const mine = await w.act("Ann", "quick", {clock: "3+2"}), again = await w.act("Ann", "quick", {clock: "3+2"}); assert.equal(mine.code, again.code);
    const other = await w.act("Ann", "quick", {clock: null}); assert.notEqual(other.code, mine.code); assert.equal((await w.room(mine.code)).state, "finished");
    assert.equal((await w.act("Bob", "quick", {clock: null})).code, other.code);
    // Two people for one chair.
    const chair = await w.act("Cid", "create", {}), two = await Promise.allSettled(["Dan", "Eve"].map(name => w.act(name, "join", {code: chair.code})));
    assert.deepEqual(two.map(d => d.status).sort(), ["fulfilled", "rejected"]); assert.equal(two.find(d => d.reason).reason.more.code, chair.code);
    assert.equal((await w.act("Cid", "join", {code: chair.code})).state, "playing");
  },
  async "Play now and those who only pretend to play"(w) {
    const wait = async (name, from) => { const {code} = await w.act(name, "create", {side: "W", clock: "10+5"}, from); w.wait(100); return code; }, bad = []; for (let i = 0; i < 5; i++) bad.push(await wait("Bad" + i, "a script"));
    const good = await wait("Gus", "home of Gus"), there = async () => { for (const [i, code] of bad.entries()) await w.act("Bad" + i, "hello", {where: "lobby", code}, "a script"); await w.act("Gus", "hello", {where: "lobby", code: good}); };
    const met = []; for (let i = 0; i < 3; i++) { await there(); const room = await w.act("Kim", "quick", {clock: "10+5"}); met.push(room.code); w.wait(MINUTE); await w.act("Kim", "flag", {code: room.code}); }
    assert.deepEqual(met, [bad[0], bad[1], good]); assert.equal((await w.lobby()).open.length, 3);  // the others can still be joined by hand
    w.wait(MINUTE); await there(); assert.equal((await w.act("Leo", "quick", {clock: "10+5"})).state, "open"); w.wait(10 * MINUTE);
    // Many rooms that somebody has left: they are passed by without being read.
    for (let i = 0; i < 90; i++) await w.act("Gone" + i, "create", {clock: "5+3"}, "house " + (i / 30 | 0)); w.wait(3 * MINUTE);
    let used = 0; const s = w.service({store: Object.fromEntries(Object.entries(w.store).map(([name, work]) => [name, async (...what) => { used++; return work(...what); }]))}); await s.lobby(); used = 0;
    assert.equal((await s.act({token: token("Max"), act: "quick", clock: "5+3"}, "Max")).state, "open"); assert.ok(used < 12, used);
  },
  async "limits"(w) {
    for (const wrong of [{side: "X"}, {clock: "1+0"}, {clock: "constructor"}, {clock: 5}, {start: 780}, {start: -1}, {start: "0"}, {start: 1.5}]) await refused(w.act("Ann", "create", wrong), 400);
    // Ten rooms in ten minutes for a player, thirty for an address.
    for (let i = 0; i < 10; i++) await w.act("Ann", "create", {start: i});
    assert.equal((await w.lobby()).open.length, 1);
    await refused(w.act("Ann", "create", {start: 11}), 429, /wait/);
    w.wait(11 * MINUTE); await w.act("Ann", "create", {start: 12});
    for (let i = 0; i < 30; i++) await w.act("Guest" + i, "create", {private: true}, "one house");
    await refused(w.act("Guest31", "create", {}, "one house"), 429); await w.act("Guest31", "create", {}, "another house");
    // Three running games. A new one with a bot takes the place of the oldest with a bot.
    w.wait(11 * MINUTE);
    const games = []; for (const rival of ["B1", "B2", "B3"]) games.push(await pair(w, "Max", rival, {clock: null}));
    const more = await w.act("B4", "create", {clock: null});
    for (const [act, body] of [["join", {code: more.code}], ["create", {}], ["quick", {}]]) await refused(w.act("Max", act, body), 409, /three games/);
    assert.equal((await w.room(more.code)).state, "open"); await refused(w.act("Max", "bot", {bot: "beginner"}), 409, /three games/);
    const played = []; for (let i = 0; i < 4; i++) played.push((await w.act("Sue", "bot", {bot: "beginner", side: "W"})).code);
    assert.deepEqual((await w.act("Sue", "hello", {name: "", where: "lobby"})).rooms.map(r => r.code), played.slice(1));
    assert.equal((await w.act("Sue", "join", {code: more.code})).state, "playing"); assert.equal((await w.room(played[1])).state, "finished");
    // A hundred and fifty changes a minute, three hundred for an address.
    w.wait(2 * MINUTE); const busy = w.services[0], ask = () => busy.act({token: token("Tim"), act: "hello", where: "lobby"}, "Tim's");
    for (let i = 0; i < 150; i++) await ask();
    await refused(ask(), 429); w.wait(MINUTE); await ask();
    for (let i = 0; i < 300; i++) await busy.act({token: token("T" + i), act: "hello", where: "watching"}, "a crowd");
    await refused(busy.act({token: token("T"), act: "hello", where: "watching"}, "a crowd"), 429);
  },
  async "rooms that end"(w) {
    let room = await w.act("Ann", "create", {clock: "5+3"});
    assert.equal(room.state, "open"); assert.deepEqual((await w.lobby()).open.map(r => r.code), [room.code]);
    for (let i = 0; i < 4; i++) { w.wait(MINUTE); await w.act("Ann", "hello", {where: "lobby", code: room.code}); }
    assert.equal((await w.lobby()).open.length, 1);
    w.wait(2 * MINUTE + 1); assert.equal((await w.lobby()).open.length, 0);
    assert.deepEqual([(await w.room(room.code)).state, (await w.room(room.code)).why], ["finished", "the player who opened the room left"]);
    await refused(w.act("Bob", "join", {code: room.code}), 409, /closed/);
    // Thirty minutes are the end for everybody.
    room = await w.act("Ann", "create", {}); for (let i = 0; i < 29; i++) { w.wait(MINUTE); await w.act("Ann", "hello", {where: "lobby", code: room.code}); }
    assert.equal((await w.room(room.code)).state, "open"); w.wait(MINUTE); assert.equal((await w.room(room.code)).why, "nobody came");
    // One closes a room oneself, but not that of somebody else, and not a game.
    room = await w.act("Ann", "create", {}); await refused(w.act("Bob", "cancel", {code: room.code}), 403); assert.equal((await w.act("Ann", "cancel", {code: room.code})).why, "closed");
    assert.equal((await w.act("Ann", "cancel", {code: room.code})).why, "closed");
    room = await pair(w, "Ann", "Bob", {clock: null}); await refused(w.act("Ann", "cancel", {code: room.code}), 409);
    w.wait(DAY); assert.equal((await w.room(room.code)).why, "nobody moved for a day");
    assert.deepEqual((await w.act("Ann", "hello", {where: "lobby"})).rooms, []);
  },
  async "private rooms"(w) {
    const names = {W: "Ann", B: "Bob"}, {code} = await w.act("Ann", "create", {side: "W", private: true, clock: null});
    w.wait(20 * MINUTE);  // she is in a chat, sending the link
    assert.equal((await w.room(code)).state, "open"); assert.equal((await w.lobby()).open.length, 0);
    assert.deepEqual((await w.act("Ann", "hello", {where: "lobby"})).rooms.map(r => r.code), [code]);
    assert.notEqual((await w.act("Bob", "quick", {clock: null})).code, code);
    let room = await w.act("Bob", "join", {code}); await w.act("Bob", "hello", {where: "playing", code});
    assert.equal(room.rated, false); assert.ok(!JSON.stringify(await w.lobby()).includes(code));
    room = await moves(w, room, names, 12); await w.act("Ann", "resign", {code});
    assert.ok(!JSON.stringify([await w.lobby(), await w.player("Ann"), await w.player("Bob")]).includes(code));
    const ann = await w.player("Ann"); assert.deepEqual([ann.games, ann.rating, ann.friends], [0, 1500, {won: 0, drawn: 0, lost: 1}]); assert.equal((await w.lobby()).totals.games, 1); assert.equal(room.unrated, "private");
  },
  async "the lobby reads the hall and its rooms at once"(w) {
    // A process of its own, and which rooms it reads with each command for an answer. All that happens, happens in the other two.
    let reads, away = false;
    const s = w.service({store: {...w.store, read: async keys => {
      if (keys.includes("hall") || keys[0].startsWith("room:")) reads.push(keys.filter(key => key.startsWith("room:")).map(key => key.slice(5)));
      if (away) throw new Error("no store"); return w.store.read(keys);
    }}}), look = async (open, live, by = s) => {
      w.wait(5 * SECOND); reads = []; const hall = await by.lobby();
      assert.deepEqual([hall.open.map(r => r.code), hall.live.map(r => r.code)], [open, live]); return hall;
    };
    await look([], []); assert.deepEqual(reads, [[]]);
    const {code: game} = await pair(w, "Ann", "Bob", {clock: null}), {code: open} = await w.act("Cid", "create", {clock: null}), {code: hidden} = await w.act("Dan", "create", {private: true, clock: null});
    await look([open], [game]); assert.deepEqual(reads, [[], [open, game]]); await look([open], [game]); assert.deepEqual(reads, [[open, game]]);
    // One command, and what has happened in these rooms is in the answer all the same.
    await w.act("Ann", "move", {code: game, ply: 0, move: "c3-d4"}); const {live: [{last}]} = await look([open], [game]); assert.equal(last, "c3-d4"); assert.equal(reads.length, 1);
    await w.act("Eve", "join", {code: open}); await look([], [open, game]); assert.equal(reads.length, 1);
    await w.act("Ann", "resign", {code: game}); await look([], [open]); assert.equal(reads.length, 1); await look([], [open]); assert.deepEqual(reads, [[open]]);
    // A private game is not even read.
    await w.act("Fay", "join", {code: hidden}); await look([], [open]); assert.deepEqual(reads, [[open]]);
    // Only the new room is read again, also when the store was away in between.
    const {code: next} = await w.act("Gus", "create", {clock: null}); away = true; await assert.rejects(look([], []), /no store/); away = false;
    await look([next], [open]); assert.deepEqual(reads, [[open], [next]]);
    // Gus goes away, which ends his room. A process that has not been asked for long says the same as a new one.
    const old = w.service(); await look([next], [open], old); w.wait(3 * MINUTE); await look([], [open]); await look([], [open]); assert.equal(reads.length, 1);
    w.wait(HOUR); const {code: rare} = await w.act("Ann", "create", {clock: null}); for (const by of [old, w.service(), s]) await look([rare], [], by);
    // A room that has lost its record leaves the hall as well.
    const [text] = await w.store.read(["room:" + rare]); await w.store.swap({["room:" + rare]: text}, {["room:" + rare]: null});
    await look([], []); assert.ok(!(await w.store.read(["hall"]))[0].includes(rare));
  },
  async "an invitation that waits"(w) {
    // Ann sends a link, plays a bot, looks for others, and hears from everywhere on the site when her friend has come.
    const {code} = await w.act("Ann", "create", {side: "W", private: true, clock: "5+3"}), told = async () => (await w.act("Ann", "hello", {name: "Ann", where: "bot", rooms: true})).rooms.find(r => r.code === code);
    const bot = await w.act("Ann", "bot", {bot: "beginner"}); await w.act("Ann", "quick", {clock: "3+2"}); await w.act("Ann", "quick", {clock: "5+3"}); assert.equal((await w.room(code)).state, "open");
    assert.equal((await told()).state, "open"); assert.equal((await w.act("Ann", "hello", {name: "Ann", where: "bot", code: bot.code})).rooms, undefined);  // it costs, so only who asks gets it
    let room = await w.act("Bob", "join", {code}); assert.equal(room.due, w.time + 3 * MINUTE); const news = await told(); assert.deepEqual([news.state, news.black.id, news.fen[0]], ["playing", w.id("Bob"), "W"]);
    assert.deepEqual((await w.lobby()).online.players.filter(p => p.status === "private").map(p => p.id), [w.id("Bob")]);
    // The friend comes hours later and Ann is not there: she gets half an hour for her first move.
    const late = await w.act("Cid", "create", {side: "W", private: true, clock: "10+5"}); w.wait(10 * HOUR); assert.equal((await w.room(late.code)).due, w.time + 14 * HOUR);
    room = await w.act("Dan", "join", {code: late.code}); assert.equal(room.due, w.time + 30 * MINUTE); w.wait(29 * MINUTE); room = await w.act("Cid", "move", {code: late.code, ply: 0, move: room.legal[0]}); assert.equal(room.due, room.turnAt + 30 * MINUTE);
    // After a day it has run out. Three can wait at the same time.
    const links = []; for (const clock of ["3+2", "5+3", "10+5", "15+10"]) links.push((await w.act("Eve", "create", {private: true, clock})).code);
    assert.deepEqual(await Promise.all(links.map(async code => (await w.room(code)).state)), ["finished", "open", "open", "open"]);
    w.wait(DAY); await refused(w.act("Fin", "join", {code: links[3]}), 409, /closed/); assert.deepEqual([(await w.room(links[3])).why, (await w.room(links[2])).why], ["nobody came", "nobody came"]);
  },
  async "who is here"(w) {
    const {code} = await pair(w, "Ann", "Bob"); w.wait(20 * SECOND);
    for (const [name, where, at] of [["Ann", "playing", code], ["Bob", "playing", code], ["Eve", "watching", code], ["Tim", "watching", code], ["Joe", "lobby"], ["Sue", "bot"]]) await w.act(name, "hello", {name, where, code: at});
    const {online} = await w.lobby(); assert.equal(online.count, 6);
    assert.deepEqual(online.players.map(p => [p.name, p.status, p.code]), [["Ann", "playing", code], ["Bob", "playing", code], ["Eve", "watching", code], ["Joe", "lobby", undefined], ["Sue", "bot", undefined], ["Tim", "watching", code]]);
    w.wait(16 * SECOND); let room = await w.room(code); assert.equal(room.watchers, 2); assert.deepEqual(room.seen, {W: w.time - 16 * SECOND, B: w.time - 16 * SECOND});
    assert.equal((await w.lobby()).live[0].watchers, 2);
    w.wait(75 * SECOND); room = await w.room(code); assert.equal(room.watchers, 0); assert.equal((await w.lobby()).online.count, 0);
    w.wait(11 * MINUTE); await w.lobby(); assert.deepEqual(await w.here(), {});
    // At midnight a new list begins, and nobody seems to have gone.
    w.time = Date.UTC(2027, 0, 6) - 10 * SECOND; const {code: night} = await w.act("Joe", "create", {clock: null}); w.wait(20 * SECOND); assert.equal((await w.service().lobby()).online.count, 1); w.wait(MINUTE + 30 * SECOND); assert.equal((await w.service().room(night)).state, "open");
    await refused(w.act("Ann", "hello", {where: "nowhere"}), 400);
  },
  async "names"(w) {
    const hello = async name => (await w.act("Ann", "hello", {name, where: "watching"})).name, someone = "Guest " + (parseInt(w.id("Ann").slice(0, 4), 16) % 9000 + 1000);
    for (const [given, kept] of [["Ann", "Ann"], ["  Ann   Lee ", "Ann Lee"], ["<b>Ann</b>", "bAnnb"], ["<img src=x onerror=alert(1)>", "img srcx onerroraler"], ["Ann 👋🏽", "Ann"], ["👨‍👩‍👧", someone],
      ["\u202Egnp.exe", "gnp exe"], ["buy at bad.site", "buy at bad site"], ["www.x.com", "www.x com"], ["A.Smith", "A.Smith"], ["А.Иванов", "А.Иванов"], ["x.com", "x com"], ["J.R. Smith", "J.R. Smith"], ["чемпіон 6", someone], ["Champion 6.1", someone], ["чемпион 6.1", someone], ["Вільне місце", someone], ["Удалённый игрок", someone], ["Гість 1234", someone], ["champion 5", someone], ["Learner", someone], ["Admin.", someone], ["Free place", someone], ["Champion of all", "Champion of all"], ["A\u200Bn\u200Dn\uFEFF", "Ann"], ["\u200B\u200B", someone], ["\u3164\u3164", someone], ["\u2066Ann\u2069", "Ann"], ["Борис-2", "Борис-2"], ["ダミアン", "ダミアン"], ["שלום", "שלום"], ["अमित", "अमित"],
      ["Ａｎｎ", "Ann"], ["Z\u0300\u0301\u0302\u0303\u0304\u0305a", "Z\u0300\u0301\u0302a"], ["1\uFE0F\u20E3", "1"], ["a\nb\u0000c", "a bc"], ["...", someone], ["", someone], [null, someone], [{}, someone], ["Deleted player", someone], ["x".repeat(99), "x".repeat(20)], ["\"'&;`\\", someone], ["\uD800Ann", "Ann"]]) {
      assert.equal(await hello(given), kept.normalize("NFKC"), JSON.stringify(given)); w.wait(2 * SECOND);
    }
    await w.act("Ann", "hello", {name: "Боря 2", where: "lobby"}); const room = await w.act("Ann", "create", {side: "B"}); assert.equal(room.black.name, "Боря 2"); assert.equal((await w.lobby()).open[0].black.name, "Боря 2");
  },
  async "bots"(w) {
    await refused(w.act("Ann", "bot", {bot: "nobody"}), 400); await refused(w.act("Ann", "bot", {bot: "champion1", side: "Q"}), 400);
    let room = await w.act("Ann", "bot", {bot: "champion1", side: "B", clock: "3+2"}); const {code} = room;
    assert.deepEqual([room.white, room.rated, room.due], [{id: "champion1", name: "Champion 1", bot: true}, false, null]);
    const asked = await Promise.all(["Ann", "Eve", "Tim"].map(name => w.act(name, "think", {code}))); room = await w.room(code);
    assert.equal(room.moves.length, 1); assert.ok(asked.every(r => r.moves.length <= 1)); assert.equal(+await w.store.add("ms:2027-01", 0), 40);  // searched once
    while (room.moves.length < 12) {
      w.wait(20 * SECOND);  // nobody asked the bot for a while: that is not its fault
      room = room.fen[0] === "W" ? await w.act("Eve", "think", {code}) : await w.act("Ann", "move", {code, ply: room.moves.length, move: room.legal[0]});
    }
    assert.equal(room.left.W, 180000 + 5 * (2000 - 40)); assert.equal(room.left.B, 180000 - 5 * 17000); assert.equal(room.seen.W, null);
    await refused(w.act("Ann", "draw", {code}), 400, /bot/); await refused(w.act("Ann", "claim", {code}), 400);
    await w.act("Ann", "resign", {code}); const ann = await w.player("Ann"); assert.deepEqual([ann.bots, ann.games, ann.rating], [{won: 0, drawn: 0, lost: 1}, 0, 1500]);
    const again = await w.act("Ann", "rematch", {code}), next = await w.room(again.rematch.code); assert.deepEqual([next.state, next.black.id, next.white.id], ["playing", "champion1", w.id("Ann")]);
    await w.act("Ann", "move", {code: next.code, ply: 0, move: next.legal[0]});
    let hall = await w.lobby(); assert.deepEqual(hall.bots.find(b => b.id === "champion1").won, 1); assert.equal(hall.botsResting, false); assert.equal(hall.live.length, 1);
    // One exhibition at a time; it moves at most every two seconds and makes place when nobody watches.
    const show = await w.act("Eve", "exhibition", {white: "beginner", black: "champion5"}); assert.ok(show.show); assert.equal(show.clock, null);
    await assert.rejects(w.act("Tim", "exhibition", {white: "learner", black: "learner"}), error => error.status === 409 && error.more.code === show.code);
    w.wait(2 * SECOND); assert.equal((await w.act("Tim", "think", {code: show.code})).moves.length, 1); w.wait(1900); assert.equal((await w.act("Tim", "think", {code: show.code})).moves.length, 1);
    w.wait(100); assert.equal((await w.act("Tim", "think", {code: show.code})).moves.length, 2);
    w.wait(MINUTE); const second = await w.act("Tim", "exhibition", {white: "learner", black: "learner"}); assert.equal((await w.room(show.code)).why, "nobody watched");
    let end = second; while (end.state === "playing") { w.wait(3 * SECOND); end = await w.act("Tim" + Math.floor(end.moves.length / 30), "think", {code: second.code}); }
    hall = await w.lobby(); assert.equal(hall.recent[0].code, second.code); assert.deepEqual([hall.totals.games, hall.totals.people], [1, 1]); assert.ok(hall.bots.every(b => b.won + b.drawn + b.lost === (b.id === "champion1" ? 1 : 0)));
    // A bot that breaks down during its search is asked again ten seconds later.
    const broken = online({store: w.store, ...engine, bots: {...bots, think: () => { throw new Error("broken"); }}, now: () => w.time}), ask = {token: token("Ann"), act: "think", code: next.code}; w.wait(MINUTE);
    await assert.rejects(broken.act(ask), /broken/); assert.equal((await w.act("Ann", "think", {code: next.code})).moves.length, 1);
    w.wait(10 * SECOND); const mended = await w.act("Ann", "think", {code: next.code}); assert.equal(mended.moves.length, 2);
    await w.act("Ann", "move", {code: next.code, ply: 2, move: mended.legal[0]});
    // Two and a half hours of work are enough for a month.
    const left = 2.5 * 60 * MINUTE - await w.store.add("ms:2027-01", 0); await w.store.add("ms:2027-01", left - 1); assert.equal((await w.lobby()).botsResting, false);
    await w.store.add("ms:2027-01", 1); assert.equal((await w.lobby()).botsResting, true); await refused(w.act("Tim", "bot", {bot: "beginner"}), 409, /month/); await refused(w.act("Tim", "exhibition", {white: "beginner", black: "beginner"}), 409, /month/);
    assert.deepEqual([(await w.act("Ann", "think", {code: next.code})).state, (await w.room(next.code)).result], ["finished", null]);
    w.time = Date.UTC(2027, 1, 1); assert.equal((await w.lobby()).botsResting, false); assert.equal((await w.act("Tim", "bot", {bot: "beginner"})).state, "playing");
  },
  async "bots that think longer"(w) {
    const ms = () => w.store.add("ms:2027-01", 0), bot = (name, more) => w.act(name, "bot", {bot: "champion6", side: "B", ...more});
    for (const think of [3, 0, "1", true, [1]]) await refused(bot("Ann", {think}), 400, /thinking time/);
    let room = await bot("Ann", {think: 2, clock: "3+2"}); assert.equal(room.think, 2);
    const {code} = room; room = await w.act("Ann", "think", {code}); assert.equal(+await ms(), 2000); assert.equal((await w.room(code)).think, 2);
    room = await w.act("Ann", "move", {code, ply: 1, move: room.legal[0]}); room = await w.act("Ann", "think", {code}); assert.equal(+await ms(), 4000); assert.equal(room.left.W, 180000 - 2000 + 2000);
    // The usual time is what it was, the two weakest never take longer, and of two bots the other one does.
    assert.equal((await bot("Eve", {})).think, null); assert.equal((await w.act("Eve", "bot", {bot: "beginner", think: 2})).think, null);
    assert.equal((await w.act("Tim", "exhibition", {white: "beginner", black: "learner", think: 1})).think, null); w.wait(2 * MINUTE);
    assert.equal((await w.act("Tim", "exhibition", {white: "beginner", black: "champion6", think: 1})).think, 1);
    // A rematch keeps the time.
    await w.act("Ann", "resign", {code}); let next = await w.room((await w.act("Ann", "rematch", {code})).rematch.code); assert.equal(next.think, 2); assert.equal((await w.lobby()).botsHurried, false);
    // After half of the month's work new games go on at the usual time, a rematch too. A game that has begun keeps what it was promised.
    await w.store.add("ms:2027-01", 1.25 * 60 * MINUTE - +await ms()); assert.deepEqual([(await w.lobby()).botsHurried, (await w.lobby()).botsResting], [true, false]);
    await refused(bot("Bob", {think: 1}), 409, /usual time/); assert.equal((await bot("Bob", {})).think, null); assert.equal((await w.act("Bob", "bot", {bot: "learner", think: 1})).think, null);
    await w.act("Ann", "move", {code: next.code, ply: 0, move: next.legal[0]}); await w.act("Ann", "think", {code: next.code}); assert.equal(+await ms(), 1.25 * 60 * MINUTE + 2000);
    await w.act("Ann", "resign", {code: next.code}); next = await w.room((await w.act("Ann", "rematch", {code: next.code})).rematch.code); assert.equal(next.think, null);
  },
  async "delete my data"(w) {
    const names = {W: "Ann", B: "Bob"};
    for (let i = 0; i < 6; i++) { const room = await moves(w, await pair(w, "Ann", "Bob"), names, 10); await w.act("Ann", "resign", {code: room.code}); w.wait(i === 2 ? DAY : 2 * MINUTE); }
    const hidden = await moves(w, await pair(w, "Ann", "Bob", {private: true}), names, 5); await w.act("Ann", "resign", {code: hidden.code});
    const running = await moves(w, await pair(w, "Ann", "Bob"), names, 10), waiting = await w.act("Ann", "create", {private: true}); await w.act("Ann", "bot", {bot: "beginner"});
    assert.equal((await w.lobby()).top.length, 2); const id = w.id("Ann");
    assert.deepEqual(await w.act("Ann", "forget"), {ok: true});
    w.wait(15 * SECOND);  // so long another function may remember who was here
    const all = [await w.lobby(), await w.player("Bob"), await w.room(running.code), await w.room(waiting.code), await w.room(hidden.code)], text = JSON.stringify(all) + JSON.stringify(await w.here());
    assert.ok(!text.includes(id) && !text.includes('"Ann"')); assert.deepEqual(all[2].white, {id: null, name: "Deleted player"}); assert.equal(all[2].result, "Black wins"); assert.equal(all[0].top.length, 1);
    assert.deepEqual([all[1].recent.length, all[1].won], [7, 7]); assert.equal(all[1].recent[0].white.name, "Deleted player");
    const {name, games, rating, recent, bots} = await w.player("Ann"); assert.deepEqual([name.slice(0, 6), games, rating, recent, bots], ["Guest ", 0, 1500, [], {won: 0, drawn: 0, lost: 0}]);
    assert.deepEqual(await w.store.read(["player:" + id]), [null]); await refused(w.act("Bob", "rematch", {code: running.code}), 400);
    assert.deepEqual(await w.act("Ann", "forget"), {ok: true}); assert.deepEqual(await w.act("New", "forget"), {ok: true});
    // The owner of the site can do the same to somebody else.
    const lines = [], say = line => lines.push(line), now = Date.now; Date.now = () => w.time;
    try { await remove(w.store, "", say); assert.ok(lines.includes(w.id("Bob") + "  Bob")); await assert.rejects(remove(w.store, "Bob", say), /24 signs/); await remove(w.store, w.id("Bob"), say); } finally { Date.now = now; }
    w.wait(15 * SECOND); assert.equal(lines.at(-1), "Removed."); assert.ok(!JSON.stringify(await w.lobby()).includes('"Bob"')); assert.equal((await w.player("Bob")).games, 0);
  },
  async "what goes away by itself"(w) {
    if (!w.timed) return;  // the other stores live by the clock of the machine
    const names = {W: "Ann", B: "Bob"}, done = await moves(w, await pair(w, "Ann", "Bob"), names, 10); await w.act("Ann", "resign", {code: done.code});
    const {code} = await w.act("Ann", "bot", {bot: "beginner", side: "B"});
    w.wait(6 * DAY); assert.equal((await w.lobby()).live.length, 0); await refused(w.room(code), 404); assert.equal((await w.room(done.code)).result, "Black wins");
    assert.deepEqual(JSON.parse((await w.store.read(["hall"]))[0]).live, []);
    assert.equal((await w.act("Ann", "bot", {bot: "beginner"})).state, "playing");
    w.wait(2 * DAY); await refused(w.room(done.code), 404, /week/); const ann = await w.player("Ann"); assert.deepEqual([ann.games, ann.recent], [1, []]);
  },
  async "the store"(w) {
    const {store} = w, odd = '{"a":"Боря ✌️ \\" \n = - \u2028"}';
    assert.deepEqual(await store.read(["x", "y"]), [null, null]);
    assert.equal(await store.swap({x: null, y: null}, {x: [odd, 60]}), true); assert.deepEqual(await store.read(["y", "x"]), [null, odd]);
    assert.equal(await store.swap({x: null}, {x: ["2", 60]}), false); assert.equal(await store.swap({x: odd, y: "1"}, {x: ["2", 60]}), false); assert.equal(await store.swap({x: odd + " "}, {x: null}), false);
    assert.equal(await store.swap({x: odd, y: null}, {x: ["", 60], y: ["1", 60]}), true); assert.deepEqual(await store.read(["x", "y"]), ["", "1"]);
    assert.equal(await store.swap({x: null}, {x: ["3", 60]}), false);  // an empty text is not nothing
    assert.equal(await store.swap({x: "", y: "1"}, {x: null}), true); assert.deepEqual(await store.read(["x", "y"]), [null, "1"]);
    await assert.rejects(store.swap({x: null}, {z: ["1", 60]}), /without being read/);
    const won = await Promise.all(Array.from({length: 20}, (_, i) => store.swap({x: null}, {x: [String(i), 60]}))); assert.equal(won.filter(Boolean).length, 1);
    assert.equal(await store.add("n", 2.6, 60), 3); assert.equal(await store.add("n", 4, 60), 7); assert.deepEqual(await store.read(["n"]), ["7"]);
    await store.greet("p", {a: "1", b: "2"}, 60); await store.greet("p", {b: "3"}, 60); assert.deepEqual(await store.here("p"), {a: "1", b: "3"}); await store.gone("p", ["a", "c"]); await store.gone("p", []); assert.deepEqual(await store.here("p"), {b: "3"}); assert.deepEqual(await store.here("q"), {});
  },
};

const only = process.argv[2] && !process.argv[2].startsWith("--") ? process.argv[2] : "";
async function suite(title, makeStore, before = () => {}, all = async () => "") {
  for (const [name, test] of Object.entries(tests)) {
    if (only && !name.includes(only)) continue;
    await before();
    const w = world(makeStore);
    const began = Date.now();
    try { await test(w); } catch (error) { error.message = `${title}, ${name}: ${error.message}`; throw error; }
    if (process.argv.includes("--slow")) console.log(`  ${name}: ${Date.now() - began} ms`);
    const kept = await all();
    for (const t of w.tokens) assert.ok(!kept.includes(t), "a token in the database");
  }
  console.log(`Passed ${only || Object.keys(tests).length + " tests"} with ${title}.`);
}
await suite("the memory store", memoryStore);
const standIn = await upstash();
await suite("the Redis store and a stand-in", () => redisStore(standIn.url, KEY), standIn.clear, standIn.all);
const redis = process.argv.includes("--no-redis") ? null : await realRedis();
assert.ok(redis || !process.argv.includes("--redis"), "There is no real Redis on this machine");
if (redis) try {
  const real = await upstash(redis);
  await suite(`the Redis store and a real Redis (${redis.name})`, () => redisStore(real.url, KEY), real.clear, real.all);
  if (!only) {
    // Everything goes away by itself.
    await real.clear();
    const w = world(() => redisStore(real.url, KEY)); await pair(w, "Ann", "Bob"); await w.act("Cid", "create", {});
    for (const key of await redis.run("KEYS", "*")) { const life = await redis.run("TTL", key); assert.ok(life > 0 && life <= 400 * 86400, key + " " + life); }
    await assert.rejects(redis.run("NONSENSE"), /unknown command/);
  }
  real.close();
} finally { redis.stop(); } else console.log("Not tested with a real Redis" + (process.argv.includes("--no-redis") ? "." : ": there is none on this machine."));
if (only) { standIn.close(); process.exit(); }

// The built site over HTTP. Whatever the server writes to its log is looked through as well.
const said = [];
console.error = (...what) => said.push(what.join(" "));
async function served(handler, now = Date.now) {
  const {server, count} = await site({handler, now});
  await new Promise(done => server.listen(0, "127.0.0.1", done));
  const base = `http://127.0.0.1:${server.address().port}`;
  const get = async (path, how) => { const r = await fetch(base + path, how), text = await r.text(); return {status: r.status, cache: r.headers.get("cache-control"), hit: r.headers.get("x-vercel-cache") === "HIT", text, body: text[0] === "{" ? JSON.parse(text) : null}; };
  const post = (path, body, type = "application/json", more = {}) => get(path, {method: "POST", headers: {"Content-Type": type, ...more}, body: typeof body === "string" ? body : JSON.stringify(body)});
  return {count, get, post, act: (name, act, more) => post("/online/act", {token: token(name), act, ...more}, "application/json", {"x-forwarded-for": "address of " + name}), close: () => { server.closeAllConnections(); server.close(); }};
}
{
  let time = BIRTH; const now = () => time;
  await standIn.clear();
  const s = await served(handler(online({store: redisStore(standIn.url, KEY), ...engine, now}), "secret", now), now), ann = token("Ann");
  assert.equal((await s.get("/online/lobby")).status, 200); assert.equal((await s.get("/online/lobby")).hit, true); time += 3000; assert.equal((await s.get("/online/lobby")).hit, false);
  const made = await s.act("Ann", "create", {name: "x"}); assert.deepEqual([made.status, made.cache, made.body.state], [200, "no-store", "open"]);
  assert.equal((await s.get("/online/room?code=" + made.body.code)).body.v, 1); assert.equal((await s.get("/online/player?id=" + idOf(ann))).body.games, 0);
  for (const [path, status] of [["/online/room?code=ZZZZZZ", 404], ["/online/room", 404], ["/online/room?code=<b>", 404], ["/online/player?id=x", 404], ["/online/lobby?x=1", 400], ["/online/lobby?&", 400], ["/online/lobby?&&&", 400], ["/online/lobby?action=1", 400], ["/%6fnline/lobby", 400], [`/online/room?code=${made.body.code}&`, 400], [`/online/room?&code=${made.body.code}`, 400],
    [`/online/room?code=${made.body.code}&code=${made.body.code}`, 400], [`/online/room?code=${made.body.code.toLowerCase()}`, 404], [`/online/room?code=%${made.body.code.charCodeAt(0).toString(16)}${made.body.code.slice(1)}`, 400], ["/online/act", 405], ["/api/online?action=constructor", 404], ["/api/online", 404]]) {
    const answer = await s.get(path); assert.deepEqual([answer.status, typeof answer.body.error, answer.cache], [status, "string", "no-store"], path);
  }
  for (const [body, type, status] of [[{token: ann, act: "hello"}, "text/plain", 405], ["{" + ann, "application/json", 400], ["", "application/json", 400], ["[]", "application/json", 400], [{token: ann, act: "hello", where: "lobby", name: "я".repeat(2100)}, "application/json", 413], [{token: ann.toUpperCase() + "!", act: "hello"}, "application/json", 400]]) {
    const answer = await s.post("/online/act", body, type); assert.equal(answer.status, status, JSON.stringify(answer)); assert.ok(answer.body.error && !answer.text.includes(ann));
  }
  assert.equal((await s.post("/online/lobby", {})).status, 405);
  // As Vercel may show the address after the rewrite, and what its cache does not keep. Past the CDN the lobby is asked once in two seconds.
  for (const path of ["/api/online?action=lobby", `/api/online?action=room&code=${made.body.code}`, `/api/online?code=${made.body.code}&action=room`]) assert.equal((await s.get(path)).status, 200, path);
  time += 5000; const before = standIn.bill.commands; for (const path of ["/online/lobby", "/online/lobby?", "/api/online?action=lobby"]) assert.equal((await s.get(path)).status, 200); assert.ok(standIn.bill.commands - before < 8);
  time += 5000; assert.equal((await s.get("/online/lobby", {headers: {Authorization: "x"}})).status, 400);
  // A long body is refused by its length, and whoever sends many is counted.
  let refusals = 0; for (let i = 0; i < 901; i++) { const {status} = await s.post("/online/act", i % 300 ? "x" : "x".repeat(5000), "application/json", {"x-forwarded-for": "198.51.100.1"}); if (status === 429) refusals++; else assert.equal(status, i % 300 ? 400 : 413); } assert.equal(refusals, 1);
  await s.post("/online/act", {token: ann, act: "create", start: 3}, "application/json", {"x-forwarded-for": "203.0.113.7, 10.0.0.1"}); assert.ok(!(await standIn.all()).includes("203.0.113"));
  // Every real bot answers with a possible move.
  for (const {id} of engine.bots.bots) {
    const {body: room} = await s.act("Sue", "bot", {bot: id, side: "B", start: 5}), first = room.fen[0] === "W" ? room : (await s.act("Sue", "move", {code: room.code, ply: 0, move: room.legal[0]})).body;
    const {status, body} = await s.act("Sue", "think", {code: room.code}); assert.equal(status, 200); assert.equal(body.moves.length, first.moves.length + 1); assert.ok(first.legal.includes(body.last)); time += 1000;
  }
  // Storage that does not answer, and one that refuses the key.
  standIn.bill.down = true; time += 5000;
  for (const answer of [await s.get("/online/lobby"), await s.act("Ann", "hello", {where: "lobby"})]) { assert.equal(answer.status, 503); assert.match(answer.body.error, /try again/); assert.ok(!answer.body.off); assert.equal(answer.cache, "no-store"); }
  assert.equal((await s.get("/")).status, 200); standIn.bill.down = false; assert.equal((await s.get("/online/lobby")).status, 200); s.close();
  const wrong = await served(handler(online({store: redisStore(standIn.url, "another-key"), ...engine}), "secret")); assert.equal((await wrong.get("/online/lobby")).status, 503); wrong.close();
  await assert.rejects(redisStore(standIn.url, KEY).swap({x: null}, {x: ["1", 60], y: null}), /without being read/);
  assert.deepEqual([...new Set(said.map(line => line.split(":")[0]))].sort(), ["online/act", "online/lobby", "online/people"].filter(what => said.some(line => line.startsWith(what)))); for (const word of [ann, KEY, "another-key", "secret"]) assert.ok(!said.join().includes(word)); assert.match(said.at(-1), /WRONGPASS/);
  // Settings as people write them.
  assert.deepEqual(["2.5", "2,5", "2.5h", "0", "", undefined, "many"].map(hours), [2.5, 2.5, 2.5, 0, undefined, undefined, undefined]); assert.deepEqual(["450000", "450,000", "450 000", "0", "", undefined].map(whole), [450000, 450000, 450000, 0, undefined, undefined]);
  // One address has ten minutes of the processor in an hour for the game on the front page.
  const usage = process.cpuUsage, go = address => { const said = {}; gameHandler({method: "POST", headers: {"content-type": "application/json", "x-forwarded-for": address}, query: {action: "state"}, body: {fen: START, moves: []}}, {setHeader() {}, status(n) { said.status = n; return this; }, json() {}}); return said.status; };
  process.cpuUsage = before => before ? {user: 301e6, system: 0} : {user: 0, system: 0}; try { assert.deepEqual([go("a"), go("a"), go("a"), go("b"), go("2001:db8:1:2:3::4"), go("2001:db8:1:2:5::6"), go("2001:db8:1:2:7::8")], [200, 200, 429, 200, 200, 200, 429]); for (let i = 0; i < 3; i++) assert.equal(go(undefined), 200); } finally { process.cpuUsage = usage; }
}
{
  // Without settings: a clear answer, and the rest of the site works.
  assert.equal(storeFrom({}), null); assert.equal(storeFrom({KV_REST_API_URL: "x"}), null); assert.ok(storeFrom({KV_REST_API_URL: "x", KV_REST_API_TOKEN: "y"})); assert.ok(storeFrom({UPSTASH_REDIS_REST_URL: "x", UPSTASH_REDIS_REST_TOKEN: "y"}));
  const s = await served(handler(null));
  for (const answer of [await s.get("/online/lobby"), await s.get("/online/room?code=ABCDEF"), await s.act("Ann", "hello")]) assert.deepEqual([answer.status, answer.body, answer.cache], [503, {error: "Online play is not switched on yet.", off: true}, "no-store"]);
  for (const path of ["/", "/online", "/r/ABCDEF", "/puzzles", "/openings.json", "/online.js"]) assert.equal((await s.get(path)).status, 200, path);
  for (const path of ["/private/openings.json", "/private/rooms.mjs", "/../private/book.json", "/%2e%2e/private/book.json", "/r/A/B"]) assert.equal((await s.get(path)).status, 404, path);
  for (const path of ["/", "/puzzles"]) assert.match((await s.get(path)).text, /<a href="\/online">Online<\/a>/);
  assert.equal((await s.post("/state", {fen: START, moves: []})).body.moves.length, 7);
  s.close();
}
said.length = 0;
console.log("Passed requests over HTTP, all bots, a store that fails, and a site without a store.");

// What online play costs, with the rhythm of online.js: `rest` and `greet` there. One function, one region of the CDN.
async function cost(title, minutes, build) {
  await standIn.clear();
  let time = BIRTH; const now = () => time, events = [], later = (ms, work) => { events.push({at: time + ms, work}); };
  const s = await served(handler(online({store: redisStore(standIn.url, KEY), ...engine, bots, now}), "secret", now), now);
  const start = await build({s, now, later}), before = {...standIn.bill, ...s.count};
  await start();
  for (const end = time + minutes * MINUTE; ;) {
    events.sort((a, b) => a.at - b.at);
    if (!events.length || events[0].at > end) break;
    const {at, work} = events.shift(); time = at; await work();
  }
  const spent = {commands: standIn.bill.commands - before.commands, calls: s.count.calls - before.calls, requests: s.count.requests - before.requests};
  time += MINUTE; const {recent} = (await s.get("/online/lobby")).body;
  assert.equal(said.length, 0, said.join());
  s.close(); if (recent[0] && !recent[0].white.bot) assert.deepEqual([recent[0].count, recent[0].why], [58, "White resigned"]);
  console.log(`${title}: ${spent.commands} Redis commands, ${spent.calls} function calls, ${spent.requests} requests to the CDN.`);
  return spent;
}
const every = (later, ms, work) => { const again = async () => { await work(); later(ms, again); }; return again(); };
function longGame() {
  for (let seed = 1; ; seed++) {
    const chance = luck(seed), played = [];
    for (let now; played.length < 60 && (now = game("state", {fen: START, moves: played})).result === "*";) played.push(now.moves[Math.floor(chance() * now.moves.length)]);
    if (played.length === 60 && game("state", {fen: START, moves: played}).result === "*") return played;
  }
}
const tenMinutes = (rival, watchers) => async ({s, now, later}) => {
  const played = longGame(), names = {W: "Ann", B: rival ? null : "Bob"};
  for (const name of ["Ann", "Bob"]) await s.act(name, "hello", {name, where: "lobby"});
  return async () => {
    const {code} = rival ? (await s.act("Ann", "bot", {bot: rival, side: "W"})).body : (await s.act("Ann", "create", {side: "W", clock: "10+5"})).body;
    if (!rival) await s.act("Bob", "join", {code});
    for (const [side, name] of [...Object.entries(names), ...Array.from({length: watchers}, (_, i) => ["", "Watcher" + i])]) {
      if (!name) continue;
      let room, asked = 0, busy = -1;
      // An answer to a move is news as well, so the next question comes after the usual while.
      const take = ({body}) => {
        room = body;
        const mine = ++asked, over = room.state === "finished", turn = room.fen[0] === side, quiet = now() - room.turnAt;
        if (side && turn && !over && busy < room.moves.length) { busy = room.moves.length; later(room.moves.length < 58 ? 9000 : 30000, move); }
        later(over ? now() - room.ended < 2 * MINUTE ? 2000 : 15000 : !side ? 2000 : rival ? 15000 : turn ? 5000 : quiet < MINUTE ? 1000 : 2000, () => mine === asked && beat());
      };
      const beat = async () => take(await s.get("/online/room?code=" + code));
      const move = async () => {
        if (room.moves.length >= 58) return take(await s.act(name, "resign", {code}));
        let answer = await s.act(name, "move", {code, ply: room.moves.length, move: played[room.moves.length]});
        if (rival) { answer = await s.act(name, "think", {code}); played.splice(room.moves.length + 1); played.push(answer.body.last, answer.body.legal[0]); }
        take(answer);
      };
      later(300 * asked + 137 * name.length, beat);
      later(5000 + 1000 * name.length, () => every(later, 30 * SECOND, () => s.act(name, "hello", {name, where: side ? "playing" : "watching", code})));
    }
  };
};
// Two bots, watched by some people: everybody asks for the next move, see `nudge` in online.js.
const show = watchers => async ({s, now, later}) => async () => {
  const {code} = (await s.act("Watcher0", "exhibition", {white: "learner", black: "beginner", start: "classic"})).body;
  for (let i = 0; i < watchers; i++) {
    const name = "Watcher" + i; let room, asked = 0, nudged = -1;
    const take = ({body}) => {
      room = body; const mine = ++asked;
      later(2000, () => mine === asked && beat());
      if (room.state === "playing" && nudged !== room.moves.length) { const n = nudged = room.moves.length; later(Math.max(0, room.turnAt + 1100 - now()) + 90 * i, async () => { if (room.moves.length === n) take(await s.act(name, "think", {code})); }); }
    };
    const beat = async () => take(await s.get("/online/room?code=" + code));
    later(300 * i, beat);
    later(5000 + 1000 * i, () => every(later, 30 * SECOND, () => s.act(name, "hello", {name, where: "watching", code})));
  }
};
const hour = (idle, games) => async ({s, later}) => {
  for (let i = 0; i < games; i++) { const {body} = await s.act("A" + i, "create", {clock: null}); await s.act("B" + i, "join", {code: body.code}); }
  await s.act("Ann", "hello", {name: "Ann", where: "lobby"});
  return async () => {
    const look = async () => { await s.get("/online/lobby"); };
    let minutes = 0;
    const round = async () => { await look(); const quiet = idle ? minutes : 0, rest = quiet > 30 ? MINUTE : quiet > 5 ? 15 * SECOND : 5 * SECOND; minutes += rest / MINUTE; later(rest, round); };
    await round();
    const greet = async () => { if (idle && minutes > 5) return; await s.act("Ann", "hello", {name: "Ann", where: "lobby"}); later(30 * SECOND, greet); };
    await greet();
  };
};
const costs = {
  game: await cost("A game of 10 minutes, 58 moves, two players and three watchers", 10.5, tenMinutes("", 3)), alone: await cost("The same without watchers", 10.5, tenMinutes("", 0)),
  bot: await cost("A game against a bot, 58 moves, and some minutes in the room after it", 10.5, tenMinutes("learner", 0)), show: await cost("Two bots, two people watch for five minutes", 5, show(2)),
  lobby: await cost("An hour in the lobby, active, one game running", 60, hour(false, 1)), empty: await cost("An hour in the lobby, active, no games", 60, hour(false, 0)), idle: await cost("An hour in the lobby, untouched, no games", 60, hour(true, 0)),
};
assert.ok(costs.lobby.commands <= 1400, "The lobby reads the rooms with a command of their own");
for (const [name, {commands, calls, requests}] of Object.entries(costs)) console.log(`  ${name}: ${Math.floor(500000 / commands)} a month by Redis, ${Math.floor(1e6 / calls)} by function calls, ${Math.floor(1e6 / requests)} by requests to the CDN`);
assert.equal(said.length, 0); standIn.close();
