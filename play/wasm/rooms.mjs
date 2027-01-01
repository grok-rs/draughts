// The core of online play: rooms, clocks, results, statistics and who is here. It knows nothing of HTTP or of the
// database, and time comes from `now`, so tests own the clock. ONLINE.md says what the answers contain.
import {AsyncLocalStorage} from "node:async_hooks";
import {createHash, randomInt} from "node:crypto";
import {WORDS} from "./words.mjs";

const SECOND = 1000, MINUTE = 60 * SECOND, HOUR = 60 * MINUTE, DAY = 24 * HOUR;
const CLOCKS = {"3+2": {base: 180, inc: 2}, "5+3": {base: 300, inc: 3}, "10+5": {base: 600, inc: 5}, "15+10": {base: 900, inc: 10}};
const LAG = SECOND;                 // a page asks once a second for the opponent's move; that second costs nobody time
const BEGIN = MINUTE, BEGIN_PRIVATE = 3 * MINUTE, BEGIN_ALONE = 30 * MINUTE;  // for the first move of each side; the last if a friend came while the host was away
const WAIT = 30 * MINUTE, LINK = DAY, LEFT = 2 * MINUTE;  // how long an open room waits, one with a link, and how long the creator of a public one may be away
const SLOW = HOUR;                  // without a clock: after so long without a move the other side may claim the win, wherever the opponent is
const PAIR = 5;                     // games of the same two people that count for the rating in a day
const AWAY = 90 * SECOND, CLAIM = 3 * MINUTE, AGAIN = 15 * MINUTE, SHOW = 2 * SECOND, SEARCH = 10 * SECOND;
const LONGEST = 500;                // moves in a game; the engine takes 512
const LETTERS = "ABCDEFGHJKMNPQRSTUVWXYZ23456789";
const START = "W:Wa1,c1,e1,g1,b2,d2,f2,h2,a3,c3,e3,g3:Bb6,d6,f6,h6,a7,c7,e7,g7,b8,d8,f8,h8";
const DELETED = {id: null, name: "Deleted player"};

// Something that cannot be done, in words for people. `more` goes into the answer, such as the room to go to instead.
export class Refusal extends Error {
  constructor(text, status = 400, more = {}) { super(text); this.status = status; this.more = more; }
}
const no = (...why) => { throw new Refusal(...why); };
const TOO_MUCH = "That was too much at once. Please wait a minute.";

// Letters and digits of any script, marks on them (not a tower), space and _-. ; nothing that is invisible or turns text around.
export function cleanName(text) {
  if (typeof text !== "string") return "";
  const kept = text.slice(0, 200).normalize("NFKC").replace(/\p{DI}/gu, "").replace(/\s+/gu, " ").replace(/[^\p{L}\p{Mn}\p{Mc}\p{N} _.-]/gu, "")
    .replace(/(\p{M}{3})\p{M}+/gu, "$1").replace(/(?<!(?:^|[^\p{L}\p{N}])\p{Lu})\.(?=\p{L}{2})/gu, " ")  // no addresses of websites, but A.Smith
    .replace(/ +/g, " ").replace(/^[\p{M} ]+/u, "");
  const name = [...kept].slice(0, 20).join("").trim();
  return /[\p{L}\p{N}]/u.test(name) && !/^deleted player$/i.test(name) ? name : "";
}
// Everybody sees the ids, and whoever finds another token with the same one is that player: so they are long.
export const idOf = token => createHash("sha256").update(token).digest("hex").slice(0, 24);
const guest = id => "Guest " + (parseInt(id.slice(0, 4), 16) % 9000 + 1000);

const other = side => side === "W" ? "B" : "W", word = side => side === "W" ? "White" : "Black";
const seat = side => side === "W" ? "white" : "black", turn = room => room.fen[0];
const sideOf = (room, id) => ["W", "B"].find(side => room[seat(side)]?.id === id && !room[seat(side)].bot);
const people = room => ["W", "B"].filter(side => room[seat(side)]?.id && !room[seat(side)].bot).map(side => [side, room[seat(side)]]);
const versusBot = room => !!(room.white?.bot || room.black?.bot);
const parse = text => text === null ? null : JSON.parse(text);
const codeOf = text => { const code = String(text ?? "").toUpperCase(); return /^[A-HJ-KM-NP-Z2-9]{6}$/.test(code) ? code : null; };
const month = at => "ms:" + new Date(at).toISOString().slice(0, 7), day = at => new Date(at).toISOString().slice(0, 10);

const newHall = () => ({open: [], late: [], live: [], recent: [], top: [], totals: {games: 0, people: 0, today: 0, day: ""}, bots: {}, show: null});
const newPlayer = id => ({name: guest(id), rating: 1500, games: 0, won: 0, drawn: 0, lost: 0, streak: 0,
  bots: {won: 0, drawn: 0, lost: 0}, friends: {won: 0, drawn: 0, lost: 0}, rooms: [], codes: [], made: [], met: {day: "", ids: {}}, played: false});

// One change: what was read, and what is to be written if all that was read is still the same.
class Step {
  constructor(store) { this.store = store; this.old = {}; this.now = {}; this.keep = {}; }
  async get(...keys) {
    const fresh = [...new Set(keys)].filter(key => !(key in this.old));
    (fresh.length ? await this.store.read(fresh) : []).forEach((text, i) => { this.old[fresh[i]] = text; this.now[fresh[i]] = parse(text); });
    return keys.map(key => this.now[key]);
  }
  put(key, value, seconds) { this.now[key] = value; this.keep[key] = seconds; }
  commit() {
    const writes = Object.entries(this.keep).map(([key, seconds]) => [key, this.now[key] === null ? null : [JSON.stringify(this.now[key]), Math.ceil(seconds)]]);
    return !writes.length || this.store.swap(this.old, Object.fromEntries(writes));
  }
}

// Counts for some time, in the memory of this process: that costs no command, and a function that is asked a lot stays the
// same process. When a table is full the oldest go, never all of them, or a flood would set itself free.
function meter(now, most, window) {
  const counts = new Map(), of = key => {
    const at = now();
    let count = counts.get(key);
    if (!count || at >= count.until) {
      counts.delete(key);
      if (counts.size >= 5000) for (const [old, {until}] of counts) if (until <= at || counts.size >= 5000) counts.delete(old);
      counts.set(key, count = {until: at + window, n: 0, names: new Set()});
    }
    return count;
  };
  return {
    add: (key, n = 1) => (of(key).n += n) > most, full: (key, limit = most) => of(key).n >= limit,
    knows: (key, name) => { const {names} = of(key); if (names.size < most) names.add(name); return names.has(name); },
  };
}

// `rules(fen, moves)` gives {fen, moves, result} after these moves; `openings()` the rows [name, moves, fen]; `bots` is
// bots.mjs or something like it. `commands` is how much of the database may be used in a month, 0 for no limit.
export function online({store: raw, rules, openings, bots, now = Date.now, botHours = 2.5, commands = 450000}) {
  // Every command is counted twice: for the address that caused it, and for the day.
  const asker = new AsyncLocalStorage(), purse = {day: "", most: Infinity, sum: 0, mine: 0, said: 0, opening: null};
  const visits = meter(now, 900, MINUTE), changes = meter(now, 300, MINUTE), each = meter(now, 150, MINUTE), costs = meter(now, 24000, HOUR), days = meter(now, Infinity, DAY), crowd = meter(now, 200, 10 * MINUTE);
  const store = Object.fromEntries(Object.entries(raw).map(([name, work]) => [name, async (...what) => {
    let answer;
    try { return answer = await work(...what); } finally {
      const n = name === "swap" ? 2 + (answer ? Object.keys(what[1]).length : 0) : 1, from = asker.getStore();  // as Upstash bills them
      purse.mine += n; if (from) { costs.add(from, n); days.add(day(now()) + from, n); }
    }
  }]));
  // How the day stands: 0 as usual, 1 no new games, 2 nothing any more. A day may use an eighth of what the month has left, and
  // more only near its end. So one bad evening costs a day and not the month. What this process used it notes from time to time.
  const spentOn = date => "spent:" + date;
  async function allowance() {
    if (!commands) return 0;
    const at = now(), today = day(at);
    if (purse.day !== today) {
      const date = +today.slice(8), left = new Date(Date.UTC(+today.slice(0, 4), +today.slice(5, 7), 0)).getUTCDate() - date + 1;
      purse.opening ??= store.read(Array.from({length: date}, (_, i) => spentOn(today.slice(0, 8) + String(i + 1).padStart(2, "0")))).then(texts => {
        const sums = texts.map(Number), sum = sums.pop();
        Object.assign(purse, {day: today, sum, said: at, most: Math.max(0, commands - sums.reduce((a, b) => a + b, 0)) / Math.min(8, left)});
      }).finally(() => { purse.opening = null; });
      await purse.opening;
    } else if (purse.mine >= 50 || purse.mine && at - purse.said > 5 * MINUTE) {
      const n = purse.mine;
      purse.mine = 0; purse.said = at;
      purse.sum = Math.max(purse.sum, await store.add(spentOn(today), n, 40 * DAY / 1000));
    }
    const used = purse.sum + purse.mine;
    return used >= purse.most ? 2 : used >= .8 * purse.most ? 1 : 0;
  }
  // All that comes from outside passes here.
  const gate = work => (what, from = "") => asker.run(from, async () => {
    if (from && costs.full(from)) no("There were too many requests from your network. Please try again in an hour.", 429);
    const level = await allowance();
    if (level > 1) no("So much was played today that online play rests until midnight (UTC).", 503, {rests: true});
    if (from && days.full(day(now()) + from, purse.most / 2)) no("Your network has used its half of today's online play. It goes on after midnight (UTC).", 503, {rests: true});
    return work(what, from, level);
  });

  async function change(work) {
    for (let tries = 0; tries < 12; tries++) {
      const t = new Step(store), answer = await work(t);
      if (await t.commit()) return answer;
      await new Promise(done => setTimeout(done, randomInt(5 + 10 * tries)));
    }
    no("Too many people at once. Please try again.", 503);
  }

  // Who is here. In the hash a player's id holds {name, where, code, at}, and CODE:id the time he was last seen in that room.
  // Every day (UTC) has its own, so whatever a flood leaves behind is gone the next day.
  let known = {at: -Infinity};
  const hashOf = at => "people:" + day(at), hashes = () => [...new Set([hashOf(now() - 5 * MINUTE), hashOf(now())])];
  async function folks(age = 0) {
    const at = now();
    if (at - known.at < (known.blind ? MINUTE : age)) return known;
    const found = {at, people: new Map(), rooms: new Map()};
    try {
      for (const key of hashes()) {
        const old = [];
        for (const [field, text] of Object.entries(await store.here(key))) {
          const value = JSON.parse(text), [code, id] = field.split(":");
          if (at - (id ? value : value.at) > 10 * MINUTE) old.push(field);
          else note(found, id ?? code, id && code, value);
        }
        if (old.length) await store.gone(key, old.slice(0, 5000));
      }
    } catch (error) {
      // Without this list everything else still works. `blind`: nobody is taken for gone.
      console.error("online/people: " + error.message);
      return known = {at, people: new Map(), rooms: new Map(), blind: true};
    }
    return known = found;
  }
  function note(found, id, code, value) {
    if (!code) return found.people.set(id, value);
    if (!found.rooms.has(code)) found.rooms.set(code, new Map());
    found.rooms.get(code).set(id, value);
  }
  async function greet(me, name, where, code) {
    const at = now(), entry = {name, where, ...(code && {code}), at};
    // One address brings only so many people and places into the list.
    const fields = Object.entries({[me.id]: JSON.stringify(entry), ...(code && {[`${code}:${me.id}`]: String(at)})}).filter(([field]) => !me.from || crowd.knows(me.from, field));
    if (!fields.length) return;
    await store.greet(hashOf(at), Object.fromEntries(fields), 2 * DAY / 1000);
    if (known.people) { note(known, me.id, null, entry); if (code) note(known, me.id, code, at); }
  }
  const seen = (room, side, here) => room[seat(side)] && !room[seat(side)].bot
    ? Math.max(room.acted[side] ?? 0, here?.rooms.get(room.code)?.get(room[seat(side)].id) ?? 0) || null : null;
  const watchers = (room, here) => [...here.rooms.get(room.code) ?? []].filter(([id, at]) => now() - at < AWAY && !sideOf(room, id)).length;

  // Reading and writing the four kinds of records.
  const roomKey = code => "room:" + code, playerKey = id => "player:" + id;
  async function need(t, code) {
    const [room] = codeOf(code) ? await t.get(roomKey(codeOf(code))) : [];
    return room ?? no("There is no such room. Games are kept for a week.", 404);
  }
  async function hallOf(t) { const [hall] = await t.get("hall"); return hall ?? (t.now.hall = newHall()); }
  async function playerOf(t, id) { const [player] = await t.get(playerKey(id)); return player ?? (t.now[playerKey(id)] = newPlayer(id)); }
  const saveHall = (t, hall) => t.put("hall", hall, 400 * DAY / 1000);
  const savePlayer = (t, id, player) => t.put(playerKey(id), player, (player.played ? 400 : 30) * DAY / 1000);
  function saveRoom(t, room, quiet = false) {
    if (!quiet) { room.v++; room.changed = now(); }
    // A game of two people stays long enough for the one who comes back to find how it ended.
    const life = room.state === "open" ? (room.private ? LINK : WAIT) + HOUR : room.state === "playing" ? people(room).length === 2 ? 7 * DAY : DAY + HOUR : room.result ? 7 * DAY : DAY;
    t.put(roomKey(room.code), room, life / 1000);
  }
  const person = (id, player) => ({id, name: player.name, rating: player.rating, ...(player.games < 5 && {fresh: true})});

  // The time at which the side to move has lost, or the game is called off. A bot has no such time.
  function due(room) {
    if (room.state === "open") return room.created + (room.private ? LINK : WAIT);
    if (room.state !== "playing" || !room.clock || room[seat(turn(room))].bot) return null;
    return room.turnAt + (room.moves.length < 2 ? (room.alone ? BEGIN_ALONE : room.private ? BEGIN_PRIVATE : BEGIN) : room.left[turn(room)]);
  }
  // What time has done to a room: [result, why], or nothing.
  function over(room, here) {
    const at = now(), side = turn(room), end = due(room);
    if (room.state === "open") {
      const [[creator]] = people(room);
      if (at >= end) return [null, "nobody came"];
      if (here && !here.blind && !room.private && at - Math.max(seen(room, creator, here) ?? 0, room.created) >= LEFT) return [null, "the player who opened the room left"];
    }
    if (room.state !== "playing") return null;
    if (end && at >= end) return room.moves.length < 2 ? [null, word(side) + " did not begin in time"] : [word(other(side)) + " wins", word(side) + " ran out of time"];
    if (at < room.turnAt + DAY) return null;
    return versusBot(room) || room.moves.length < 2 ? [null, "nobody moved for a day"] : [word(other(side)) + " wins", word(side) + " did not move for a day"];
  }
  const settle = (code, here) => change(async t => {
    const room = await need(t, code), end = over(room, here);
    if (end) await finish(t, room, ...end);
    return room;
  });

  // Ends a game and books its result, in one step with everything else: so it happens once.
  async function finish(t, room, result, why) {
    const sides = people(room);
    await t.get("hall", ...sides.map(([, {id}]) => playerKey(id)));
    const hall = await hallOf(t), players = {};
    for (const [side, {id}] of sides) players[side] = await playerOf(t, id);
    const last = turn(room);  // whose clock stops here
    if (room.state === "playing" && room.clock && room.moves.length >= 2 && !room[seat(last)].bot) room.left[last] = Math.max(0, room.left[last] - Math.max(0, now() - room.turnAt));
    // Whoever does not begin keeps others from playing: Play now passes him by for a while.
    if (/did not begin/.test(why) && !room.private) hall.late = [{by: room[seat(last)].id, from: room.from[last], at: now()}, ...late(hall)].slice(0, 50);
    Object.assign(room, {state: "finished", result, why, ended: now(), offer: null, legal: [], busy: 0, from: {}});
    room.rated = !!result && room.rated;
    hall.open = hall.open.filter(o => o.code !== room.code);
    hall.live = hall.live.filter(code => code !== room.code);
    if (hall.show === room.code) hall.show = null;
    const points = {W: result === "White wins" ? 1 : result === "Draw" ? 0.5 : 0};
    points.B = 1 - points.W;
    const field = side => points[side] === 1 ? "won" : points[side] ? "drawn" : "lost";
    if (result && !room.private) hall.recent = [ended(room), ...hall.recent].slice(0, 20);
    if (result && sides.length) {  // two bots are nobody's game
      if (hall.totals.day !== day(now())) Object.assign(hall.totals, {day: day(now()), today: 0});
      hall.totals.games++; hall.totals.today++;
    }
    if (room.rated) {
      const before = {W: players.W.rating, B: players.B.rating};
      room.gain = {};
      for (const side of ["W", "B"]) {
        const p = players[side], expected = 1 / (1 + 10 ** ((before[other(side)] - before[side]) / 400));
        p.rating = Math.max(100, before[side] + Math.round((p.games < 20 ? 40 : 20) * (points[side] - expected)));
        room.gain[side] = p.rating - before[side];
        p.games++; p[field(side)]++;
        p.streak = points[side] === 1 ? p.streak + 1 : 0;
        const rival = room[seat(other(side))].id, today = day(now());
        if (p.met.day !== today) p.met = {day: today, ids: {}};
        p.met.ids[rival] = (p.met.ids[rival] ?? 0) + 1;
      }
    }
    for (const [side, {id}] of sides) {
      const p = players[side], bot = room[seat(other(side))]?.bot && room[seat(other(side))].id;
      if (result && !p.played) { p.played = true; hall.totals.people++; }
      if (result && bot) {
        p.bots[field(side)]++;
        (hall.bots[bot] ??= {won: 0, drawn: 0, lost: 0})[field(other(side))]++;
      } else if (result && !room.rated) p.friends[field(side)]++;
      p.rooms = p.rooms.filter(code => code !== room.code);
      p.codes = [room.code, ...p.codes].slice(0, 500);
      if (room.rated && p.games >= 5) {
        const {name, rating, games, won, drawn, lost} = p;
        // More than are shown, so that somebody moves up when another falls.
        hall.top = [...hall.top.filter(row => row.id !== id), {id, name, rating, games, won, drawn, lost}].sort((a, b) => b.rating - a.rating).slice(0, 40);
      }
      savePlayer(t, id, p);
    }
    saveHall(t, hall);
    saveRoom(t, room);
  }
  const ended = room => ({code: room.code, white: room.white, black: room.black, result: room.result, why: room.why, rated: room.rated, count: room.moves.length, ended: room.ended, fen: room.fen, last: room.last});
  const late = hall => hall.late.filter(({at}) => now() - at < 10 * MINUTE);

  // Making rooms.
  function wishes({side = "random", clock = null, start = "classic", private: hidden = false}) {
    if (!["W", "B", "random"].includes(side)) no("Choose White, Black or a random side.");
    if (clock !== null && !Object.hasOwn(CLOCKS, clock)) no("This clock is not on offer.");
    if (start !== "classic" && start !== "random" && !(Number.isInteger(start) && openings()[start])) no("This starting position is not on the list.");
    return {side, clock, start, private: hidden === true};
  }
  function position(start) {
    if (start === "classic") return {start: START, startName: "Classical"};
    const list = openings(), [name, moves, fen] = list[start === "random" ? randomInt(list.length) : start];
    return {start: fen, startName: `Opening ${name}: ${moves}`};
  }
  // `sides` are {white, black}, one of them null while the room is open.
  async function open(t, sides, want, more = {}) {
    let code;
    do code = Array.from({length: 6}, () => LETTERS[randomInt(LETTERS.length)]).join(""); while ((await t.get(roomKey(code)))[0]);
    const place = more.start ? {} : position(want.start), clock = CLOCKS[want.clock] ?? null, left = clock ? clock.base * 1000 : 0;
    const room = {code, v: 0, state: "open", ...sides, ...place, moves: [], last: null, clock, left: {W: left, B: left}, turnAt: now(), result: null, why: null,
      offer: null, offered: {}, acted: {}, from: {}, rematch: {W: false, B: false, code: null}, private: want.private, rated: !want.private, created: now(), want, pair: 1, busy: 0, ...more};
    const {fen, moves} = await rules(room.start, []);
    Object.assign(room, {fen, legal: moves});
    if (sides.white && sides.black) await begin(t, room);
    else {
      const [[, creator]] = people(room), hall = await hallOf(t), player = await playerOf(t, creator.id);
      if (!want.private) { hall.open.push({code, clock: want.clock, by: creator.id, from: Object.values(room.from)[0], at: now()}); saveHall(t, hall); }
      player.rooms.push(code); savePlayer(t, creator.id, player);
      saveRoom(t, room);
    }
    return room;
  }
  async function begin(t, room) {
    const hall = await hallOf(t), {white, black, from} = room, met = people(room).length === 2 && (await playerOf(t, white.id)).met;
    // Why a game does not count for the rating. Those who play with themselves mostly do so at one address.
    const unrated = !met ? "bot" : room.private ? "private" : room.near || from.W && from.W === from.B ? "near" : met.day === day(now()) && met.ids[black.id] >= PAIR ? "often" : null;
    Object.assign(room, {state: "playing", turnAt: now(), acted: {W: now(), B: now()}, unrated, near: unrated === "near", rated: !unrated});
    hall.open = hall.open.filter(o => o.code !== room.code);
    if (!room.private) hall.live = [...hall.live, room.code].slice(-200);
    if (room.show) hall.show = room.code;
    saveHall(t, hall);
    for (const [, {id}] of people(room)) {
      const player = await playerOf(t, id);
      if (!player.rooms.includes(room.code)) player.rooms.push(room.code);
      savePlayer(t, id, player);
    }
    saveRoom(t, room);
  }
  // The rooms of a player that have not ended, the oldest first.
  async function own(t, id) {
    const player = await playerOf(t, id), rooms = (await t.get(...player.rooms.map(roomKey))).filter(Boolean);
    player.rooms = rooms.map(room => room.code);
    for (const room of rooms) { const end = over(room); if (end) await finish(t, room, ...end); }
    return rooms.filter(room => room.state !== "finished");
  }
  // Nobody plays more than three games. Games with bots are often just left behind, so the oldest of them makes place.
  async function three(t, rooms, id, me) {
    const running = rooms.filter(room => room.state === "playing"), old = running.find(versusBot);
    if (running.length < 3) return;
    if (old) await finish(t, old, null, "another game was begun");
    else if (id === me.id) no("You already have three games running. Finish one of them first.", 409, {code: running[0].code});
    else no("Your opponent is busy with other games.", 409);
  }
  // Before a player begins a game: he does not wait for somebody else any more, unless he sent a link.
  async function free(t, id, me) {
    const rooms = await own(t, id);
    for (const room of rooms) if (room.state === "open" && !room.private) await finish(t, room, null, "another game was begun");
    await three(t, rooms, id, me);
  }
  async function limit(t, me) {
    const key = "from:" + me.from, player = await playerOf(t, me.id), recent = list => list.filter(at => now() - at < 10 * MINUTE);
    const mine = recent(player.made), here = recent((await t.get(key))[0] ?? []);
    if (mine.length >= 10 || here.length >= 30) no("That is a lot of new rooms. Please wait a few minutes.", 429);
    player.made = [...mine, now()]; savePlayer(t, me.id, player);
    t.put(key, [...here, now()], 600);
  }
  // An open room of his own: the one he has already, if it is what he wants.
  async function waiting(t, me, want) {
    const rooms = await own(t, me.id), waits = rooms.filter(room => room.state === "open"), same = waits.find(room => JSON.stringify(room.want) === JSON.stringify(want));
    if (same) return same;
    await limit(t, me);
    await three(t, rooms, me.id, me);
    // A link that was sent stays good while its owner looks for another game. Of those the last three are kept.
    const links = waits.filter(room => room.private);
    for (const room of [...waits.filter(room => !room.private), ...(want.private ? links.slice(0, -2) : [])]) await finish(t, room, null, "closed");
    const side = want.side === "random" ? "WB"[randomInt(2)] : want.side, player = person(me.id, await playerOf(t, me.id));
    return open(t, {white: null, black: null, [seat(side)]: player}, want, {from: {[side]: me.from}});
  }
  async function sit(t, room, me, here) {
    await free(t, me.id, me);
    const [[host]] = people(room);
    room.alone = room.private && !here.blind && now() - (seen(room, host, here) ?? room.created) > AWAY;
    room[seat(other(host))] = person(me.id, await playerOf(t, me.id)); room.from[other(host)] = me.from;
    await begin(t, room);
  }
  const at = async (me, room) => {
    const where = room.state === "open" ? "lobby" : versusBot(room) ? "bot" : room.private ? "private" : "playing";
    if (room.state !== "finished") await greet(me, room[seat(sideOf(room, me.id))].name, where, room.code);
    return room;
  };
  const bot = id => { const found = bots.bots.find(b => b.id === id) ?? no("There is no such bot."); return {id: found.id, name: found.name, bot: true}; };
  const resting = used => (used ?? 0) >= botHours * 60 * MINUTE;
  const worked = async () => parse((await store.read([month(now())]))[0]);
  async function awake() {
    const used = await worked();
    if (resting(used)) no("The bots have worked enough this month. They are back on the first of the next.", 409);
    return used;
  }
  // A game in which a bot thinks for two seconds takes as much of the month as ten others and more. So after half of the month's hours
  // every new game goes on at the usual time, and nobody can take the bots away from all others with a few long games.
  const hurried = used => (used ?? 0) >= botHours * 30 * MINUTE;
  // The seconds that these bots are asked to think for a move, null for their usual time.
  function patience(time, used, ...ids) {
    if (time !== null && !bots.times.includes(time)) no("This thinking time is not on offer.");
    if (time === null || ids.every(id => bots.bots.find(b => b.id === id).quick)) return null;
    if (hurried(used)) no("The bots have thought a lot this month. Until the first of the next they take their usual time.", 409);
    return time;
  }

  // Makes a move that is known to be possible. A bot pays with the time it searched, not with the time until somebody asked it.
  async function play(t, room, move, searched) {
    const side = turn(room), {fen, moves, result} = await rules(room.start, [...room.moves, move]);
    if (room.clock && room.moves.length >= 2) {
      const spent = searched ?? Math.max(0, now() - room.turnAt);
      room.left[side] = Math.max(searched === undefined ? 0 : SECOND, Math.round(room.left[side] - spent)) + room.clock.inc * 1000;
    }
    room.moves.push(move);
    Object.assign(room, {fen, legal: moves, last: move, turnAt: now() + LAG, busy: 0});
    room.acted[side] = now();
    if (room.offer === other(side)) room.offer = null;
    if (result.endsWith("wins")) await finish(t, room, result, "no moves left");
    else if (result !== "*") await finish(t, room, "Draw", result);
    else if (room.moves.length >= LONGEST) await finish(t, room, "Draw", "the game is too long");
    else saveRoom(t, room);
  }
  // A room and the side of `me` in it, for what only its players may do. A game that time has ended is ended here.
  const playing = (code, me, work) => change(async t => {
    const room = await need(t, code), side = sideOf(room, me.id) ?? no("You are not playing in this game.", 403);
    if (room.state === "open") no("The game has not begun yet.");
    const end = over(room);
    if (end) await finish(t, room, ...end); else await work(t, room, side);
    return room;
  });
  const running = room => room.state === "playing" || no("The game is over.", 409);

  // Nobody is called like a bot, or as one was in games that are kept, like the site itself, or like what the page writes in the place of a name.
  const plain = name => name.toLowerCase().replace(/[^\p{L}\p{N}]/gu, ""), reserved = [...bots.bots.map(b => b.name), "Champion 6", DELETED.name, "Admin", "Administrator", "Moderator", "Bot", "Free place"];
  // The pages show these names in other languages, so nobody may have them there either.
  const taken = new Set(reserved.flatMap(name => [name, ...(WORDS[name] ?? [])]).map(plain)), GUEST = /^(гість|гость) ?\d{4}$/i;
  const nameOf = (name, id) => { const clean = cleanName(name); return clean && !taken.has(plain(clean)) && !GUEST.test(clean) ? clean : guest(id); };
  const synced = new Map();  // the names that are known to be in the records, so that most greetings need no read
  const acts = {
    async hello({name, where, code, rooms: asks}, me) {
      if (!["lobby", "playing", "private", "watching", "bot"].includes(where)) no("Unknown place.");
      const called = nameOf(name, me.id), all = where === "lobby" || asks === true;  // whoever has another room waiting asks from everywhere
      let player = null, rooms = [];
      if (all || synced.get(me.id) !== called) {
        player = parse((await store.read([playerKey(me.id)]))[0]);
        if (called !== (player?.name ?? guest(me.id))) await change(async t => {
          const [found] = await t.get(playerKey(me.id)), p = found ?? newPlayer(me.id);
          p.name = called; savePlayer(t, me.id, p);
          if (p.games < 5) return;
          const hall = await hallOf(t), row = hall.top.find(row => row.id === me.id);
          if (row) { row.name = called; saveHall(t, hall); }
        });
        if (synced.size > 5000) synced.clear();
        synced.set(me.id, called);
      }
      await greet(me, called, where, codeOf(code));
      if (all && player?.rooms.length) {
        const here = await folks(30 * SECOND);
        for (let room of (await store.read(player.rooms.map(roomKey))).map(parse)) {
          if (room && over(room)) room = await settle(room.code);
          if (room && room.state !== "finished") rooms.push(summary(room, here));
        }
      }
      return {ok: true, id: me.id, name: called, ...(all && {rooms})};
    },
    async create(body, me) {
      const want = wishes(body);
      return at(me, await change(async t => {
        await t.get("hall", playerKey(me.id), "from:" + me.from);
        return waiting(t, me, want);
      }));
    },
    async quick({clock = null}, me) {
      const want = wishes({clock}), here = await folks();
      return at(me, await change(async t => {
        await t.get("hall", playerKey(me.id), "from:" + me.from);
        const hall = await hallOf(t), slow = late(hall), twice = from => slow.filter(l => l.from && l.from === from).length > 1;
        // Who waits there is known without reading the rooms. The lobby closes those that somebody has left.
        const waits = ({code, by, from, at}) => by !== me.id && !slow.some(l => l.by === by) && !twice(from) && (here.blind || now() - Math.max(at, here.rooms.get(code)?.get(by) ?? 0) < LEFT);
        for (const {code} of hall.open.filter(o => o.clock === clock && waits(o)).slice(0, 10)) {
          const [room] = await t.get(roomKey(code));
          if (room?.state !== "open" || over(room, here)) continue;
          await sit(t, room, me, here);
          return room;
        }
        return waiting(t, me, want);
      }));
    },
    async join({code}, me) {
      const here = await folks(), room = await change(async t => {
        const room = await need(t, code), end = over(room, here);
        if (end) await finish(t, room, ...end);
        else if (room.state === "open" && !sideOf(room, me.id)) await sit(t, room, me, here);
        return room;
      });
      if (!sideOf(room, me.id)) no(room.state === "finished" ? "This room is closed." : "Somebody was faster. You can watch the game.", 409, {code: room.code});
      return at(me, room);
    },
    cancel: ({code}, me) => change(async t => {
      const room = await need(t, code);
      if (!sideOf(room, me.id)) no("This is not your room.", 403);
      if (room.state === "playing") no("The game has begun already.", 409);
      if (room.state === "open") await finish(t, room, null, "closed");
      return room;
    }),
    async bot({bot: id, think = null, ...rest}, me) {
      const want = wishes({...rest, private: false}), opponent = bot(id);
      want.think = patience(think, await awake(), id);
      const room = await change(async t => {
        await t.get("hall", playerKey(me.id), "from:" + me.from);
        await limit(t, me);
        await free(t, me.id, me);
        const side = want.side === "random" ? "WB"[randomInt(2)] : want.side;
        return open(t, {[seat(side)]: person(me.id, await playerOf(t, me.id)), [seat(other(side))]: opponent}, want, {from: {[side]: me.from}});
      });
      return at(me, room);
    },
    async exhibition({white, black, start = "random", think = null}, me) {
      const want = wishes({start}), sides = {white: bot(white), black: bot(black)};
      want.think = patience(think, await awake(), white, black);
      return change(async t => {
        const hall = await hallOf(t), [old] = hall.show ? await t.get(roomKey(hall.show)) : [];
        if (old?.state === "playing" && now() - old.changed < MINUTE) no("Two bots are playing already. You can watch them.", 409, {code: old.code});
        await limit(t, me);
        if (old?.state === "playing") await finish(t, old, null, "nobody watched");
        return open(t, sides, want, {show: true});
      });
    },
    move: ({code, ply, move}, me) => change(async t => {
      const room = await need(t, code), side = sideOf(room, me.id) ?? no("You are not playing in this game.", 403);
      if (room.state === "open") no("The game has not begun yet.");
      const mine = (room.start[0] === side) === (ply % 2 === 0);
      if (mine && Number.isInteger(ply) && ply >= 0 && room.moves[ply] === move && ply < room.moves.length) return room;  // sent twice
      running(room);
      const end = over(room);
      if (end) { await finish(t, room, ...end); return room; }
      if (turn(room) !== side || ply !== room.moves.length) no("It is not your turn.", 409);
      if (!room.legal.includes(move)) no("This move is not possible.");
      await play(t, room, move);
      return room;
    }),
    resign: ({code}, me) => playing(code, me, async (t, room, side) => {
      if (room.state !== "playing") return;
      if (room.moves.length < 2) await finish(t, room, null, word(side) + " left before the first moves");
      else await finish(t, room, word(other(side)) + " wins", word(side) + " resigned");
    }),
    draw: ({code}, me) => playing(code, me, async (t, room, side) => {
      if (room.offer === side || room.result === "Draw" && room.why === "agreed") return;
      running(room);
      if (room.offer) return finish(t, room, "Draw", "agreed");
      if (versusBot(room)) no("A bot plays on until the rules end the game.");
      if (room.moves.length < 2) no("Both players should make a move first.");
      if (room.moves.length < (room.offered[side] ?? -10) + 10) no("You have just offered a draw. Play a few moves first.");
      room.offer = side; room.offered[side] = room.moves.length; room.acted[side] = now();
      saveRoom(t, room);
    }),
    nodraw: ({code}, me) => playing(code, me, async (t, room) => {
      if (!room.offer) return;
      room.offer = null; saveRoom(t, room);
    }),
    flag: ({code}) => settle(code),
    async claim({code}, me) {
      const here = await folks();
      return playing(code, me, async (t, room, side) => {
        if (room.state === "finished") return;
        if (room.clock) no("The clock decides this game.");
        if (room[seat(other(side))].bot) no("A bot never leaves.");
        if (turn(room) === side) no("It is your turn. Make your move first.");
        // An open page is not a player: after an hour without a move it does not matter whether he is here.
        const slow = now() - room.turnAt >= SLOW;
        if (!slow && (here.blind || now() - seen(room, other(side), here) < CLAIM)) no("Your opponent was here a moment ago. Please wait a little longer.");
        await finish(t, room, room.moves.length < 2 ? null : word(side) + " wins", word(other(side)) + (slow ? " did not move for an hour" : " left"));
      });
    },
    async think({code}) {
      let work;
      const used = await worked();
      const room = await change(async t => {
        const room = await need(t, code), who = room.state === "playing" && room[seat(turn(room))];
        work = null;
        if (!who?.bot || room.busy > now() || room.show && now() < room.turnAt - LAG + SHOW) return room;
        if (resting(used)) await finish(t, room, null, "the bots have worked enough this month");
        else {
          work = {bot: who.id, count: room.moves.length, think: room.want.think ?? null};
          room.busy = now() + SEARCH;
          saveRoom(t, room, true);
        }
        return room;
      });
      if (!work) return room;
      const {move, ms} = await bots.think(work.bot, room.start, room.moves, work.think);
      await store.add(month(now()), Math.max(1, ms), 40 * DAY / 1000);
      return change(async t => {
        const room = await need(t, code);
        if (room.state === "playing" && room.moves.length === work.count) await play(t, room, move, ms);
        return room;
      });
    },
    rematch: ({code}, me) => change(async t => {
      const room = await need(t, code), side = sideOf(room, me.id) ?? no("You are not playing in this game.", 403), rival = room[seat(other(side))];
      if (room.rematch.code) return room;
      if (room.state !== "finished") no("The game is not over yet.");
      if (!rival?.id || now() - room.ended > AGAIN) no("It is too late for a rematch. Open a new room instead.");
      if (!rival.bot && room.rematch[side]) return room;
      room.rematch[side] = true;
      if (rival.bot || room.rematch[other(side)]) {
        await limit(t, me);
        for (const [, {id}] of people(room)) await free(t, id, me);
        const again = {white: room.black, black: room.white};
        for (const [side, {id}] of people(room)) again[seat(other(side))] = person(id, await playerOf(t, id));
        // The same opening with the sides changed, and after that pair another one.
        const same = room.want.start !== "random" || room.pair === 1;
        const want = room.want.think && hurried(await worked()) ? {...room.want, think: null} : room.want;
        const next = await open(t, again, want, {near: room.near, from: {[other(side)]: me.from}, ...(same && {start: room.start, startName: room.startName, pair: room.pair + 1})});
        room.rematch.code = next.code;
      }
      saveRoom(t, room);
      return room;
    }),
    forget: (body, me) => erase(me),
  };

  // Takes a player out of everything, for himself and for the owner of the site.
  async function erase(me) {
    const mine = async () => parse((await store.read([playerKey(me.id)]))[0]) ?? newPlayer(me.id);
    for (const code of (await mine()).rooms) await change(async t => {
      const [room] = await t.get(roomKey(code)), side = room && sideOf(room, me.id);
      if (!side || room.state === "finished") return;
      const won = room.state === "playing" && room.moves.length >= 2 && word(other(side)) + " wins";
      await finish(t, room, won || null, word(side) + " left");
    });
    const {codes} = await mine(), away = p => p?.id === me.id ? DELETED : p;
    for (let i = 0; i < codes.length; i += 40) await change(async t => {
      for (const room of await t.get(...codes.slice(i, i + 40).map(roomKey))) {
        if (room && sideOf(room, me.id)) { Object.assign(room, {white: away(room.white), black: away(room.black)}); saveRoom(t, room); }
      }
    });
    await change(async t => {
      await t.get("hall", playerKey(me.id));
      const hall = await hallOf(t);
      hall.top = hall.top.filter(row => row.id !== me.id);
      hall.recent = hall.recent.map(row => ({...row, white: away(row.white), black: away(row.black)}));
      saveHall(t, hall);
      t.put(playerKey(me.id), null);
    });
    for (const key of [hashOf(now() - DAY), hashOf(now())]) await store.gone(key, [me.id, ...codes.map(code => `${code}:${me.id}`)]);
    known = {at: -Infinity}; synced.delete(me.id);
    return {ok: true};
  }

  let shown = [];  // the codes of the rooms that this process read for its last answer about the lobby
  const summary = (room, here) => {
    const {code, state, white, black, clock, startName, private: hidden, rated, created, fen, last, show} = room;
    return {code, state, white, black, clock, startName, private: hidden, rated, created, count: room.moves.length, watchers: watchers(room, here), fen, last, ...(show && {show})};
  };
  const view = (room, here) => {
    const {code, v, state, white, black, start, startName, moves, fen, legal, last, clock, left, turnAt, result, why, offer, rematch, private: hidden, rated, unrated, gain, created, ended, show, want} = room;
    return {code, v, state, white, black, start, startName, moves, fen, legal, last, clock, left, turnAt, due: due(room), now: now(), result, why, offer,
      seen: {W: seen(room, "W", here), B: seen(room, "B", here)}, watchers: watchers(room, here), rematch, private: hidden, rated, unrated, gain, created, ended, show, think: want.think ?? null};
  };

  return {
    // `from` stands for the address of the sender, hashed. It is counted before the player, who can be a new one every time.
    act: gate(async (body, from, level) => {
      if (from && changes.add(from)) no(TOO_MUCH, 429);
      if (!body || typeof body !== "object") no("Nothing was asked.");
      if (typeof body.token !== "string" || !/^[0-9a-f]{32}$/.test(body.token)) no("Your browser sent no valid key. Please reload the page.");
      const {token, act, ...rest} = body, me = {id: idOf(token), from};
      if (each.add(me.id)) no(TOO_MUCH, 429);  // a quick game against a bot is two changes a move
      if (level && ["create", "quick", "bot", "exhibition", "join", "rematch"].includes(act)) no("So much was played today that no new game can begin before midnight (UTC).", 409);
      const answer = await (Object.hasOwn(acts, act) ? acts[act] : () => no("Unknown request."))(rest, me);
      return answer.ok ? answer : view(answer, await folks(20 * SECOND));
    }),
    room: gate(async code => {
      let room = codeOf(code) && parse((await store.read([roomKey(codeOf(code))]))[0]);
      if (!room) no("There is no such room. Games are kept for a week.", 404);
      const here = await folks(15 * SECOND);
      if (over(room, here)) room = await settle(room.code, here);
      return view(room, here);
    }),
    player: gate(async id => {
      if (!/^[0-9a-f]{24}$/.test(id)) no("There is no such player.", 404);
      const {name, rating, games, won, drawn, lost, streak, bots, friends, codes} = parse((await store.read([playerKey(id)]))[0]) ?? newPlayer(id);
      const rooms = codes.length ? (await store.read(codes.slice(0, 40).map(roomKey))).map(parse) : [];
      return {id, name, rating, games, won, drawn, lost, streak, bots, friends,
        recent: rooms.filter(room => room?.result && !room.private).slice(0, 20).map(ended)};
    }),
    lobby: gate(async () => {
      // The rooms are nearly always those of the last answer, so these are read along with the hall: many keys are one command. A
      // second one is only for rooms that are new. The hall alone says which rooms are shown.
      const before = shown, [[hallText, used, ...old], here] = await Promise.all([store.read(["hall", month(now()), ...before.map(roomKey)]), folks(10 * SECOND)]);
      const hall = parse(hallText) ?? newHall(), codes = [...hall.open.map(o => o.code), ...hall.live.slice(-60)];
      const read = new Map(before.map((code, i) => [code, old[i]])), fresh = codes.filter(code => !read.has(code));
      if (fresh.length) (await store.read(fresh.map(roomKey))).forEach((text, i) => read.set(fresh[i], text));
      shown = codes;
      const texts = codes.map(code => read.get(code)), rooms = [], lost = codes.filter((code, i) => texts[i] === null);
      let late = 3;  // so that one answer never has to clean up after a whole evening
      for (const room of texts.map(parse)) {
        if (room && !over(room, here)) rooms.push(room);
        else if (room && late-- > 0) await settle(room.code, here);
      }
      if (lost.length) await change(async t => {
        const hall = await hallOf(t);
        hall.open = hall.open.filter(o => !lost.includes(o.code)); hall.live = hall.live.filter(code => !lost.includes(code));
        saveHall(t, hall);
      });
      const active = room => now() - room.changed < 10 * MINUTE || people(room).some(([side]) => now() - seen(room, side, here) < AWAY);
      const live = rooms.filter(room => room.state === "playing" && active(room)).reverse(), watchable = new Set(live.map(room => room.code));
      const players = [...here.people].filter(([, p]) => now() - p.at < AWAY).sort(([, a], [, b]) => a.name.localeCompare(b.name));
      const {games, people: persons, today, day: last} = hall.totals;
      return {
        now: now(), online: {count: players.length, players: players.slice(0, 50).map(([id, {name, where, code}]) => ({id, name, status: where, ...(watchable.has(code) && {code})}))},
        open: rooms.filter(room => room.state === "open").map(room => summary(room, here)), live: live.slice(0, 30).map(room => summary(room, here)), recent: hall.recent,
        top: hall.top.slice(0, 20), totals: {games, people: persons, today: last === day(now()) ? today : 0},
        bots: bots.bots.map(({id, name, about, quick}) => ({id, name, about, ...(quick && {quick}), won: 0, drawn: 0, lost: 0, ...hall.bots[id]})), botsResting: resting(parse(used)), botsHurried: hurried(parse(used)),
      };
    }),
    // Every request that reaches a function, before anything is read. Most looks are answered by the CDN.
    visit: from => { if (visits.add(from)) no(TOO_MUCH, 429); },
    remove: id => erase({id}),
  };
}
