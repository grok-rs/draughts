import {readFileSync} from "node:fs";
import {join} from "node:path";

const module = new WebAssembly.Module(readFileSync(join(process.cwd(), "private/champion.wasm")));
const book = JSON.parse(readFileSync(join(process.cwd(), "private/book.json"), "utf8"));

// One instance answers all requests. A new one has 13 MB of networks to copy and one to read: with it a request of 25,000
// nodes takes 60% longer. The answers are the same, see `Net` in src/lib.rs. One that fails is never asked again.
let wasm;
function run(input, nodes, name = "run") {
  const bytes = Buffer.from(input);
  if (bytes.length > 32768) throw new Error("Game too long");
  wasm ??= new WebAssembly.Instance(module, {host: {now: () => performance.now()}}).exports;  // the clock is for bots, see `late` there
  new Uint8Array(wasm.memory.buffer, wasm.input(), bytes.length).set(bytes);
  let len;
  try { len = wasm[name](bytes.length, nodes); } catch (error) { wasm = undefined; throw error; }
  if (!len) throw new Error("Invalid position, move or finished game");
  return Buffer.from(wasm.memory.buffer, wasm.output(), len).toString().split("\n");
}

const field = f => typeof f === "string" && f.length <= 160 && /^[WB]:W[Ka-h1-8,]*:B[Ka-h1-8,]*$/.test(f);

// Legal moves in the order of the program that writes .rvb files. It numbers the squares so that a step is 7 or 1, and
// goes through the directions one after the other. play.py has the same.
export function listed(fen, legal) {
  const kings = new Set(fen.match(/K[a-h][1-8]/g)?.map(k => k.slice(1))), white = fen[0] === "W";
  const at = sq => [sq.charCodeAt(0) - 97, sq[1] - 1];
  const bit = sq => { const [x, y] = at(sq); return (7 * (x + y) / 2 + (y - x) / 2 + 32) % 32; };
  // 0 up left, 1 up right, 2 down left, 3 down right
  const way = (a, b) => { const [x, y] = at(a), [u, v] = at(b); return (v > y ? 0 : 2) + (u > x ? 1 : 0); };
  const far = (a, b) => Math.abs(at(a)[0] - at(b)[0]);
  const key = m => {
    const path = m.split(/[-:]/), [from, to] = path, d = way(from, to), king = kings.has(from);
    if (m.includes(":")) {
      const turns = path.slice(1).map((sq, i) => [[0, 2, 3, 1][way(path[i], sq)], king ? far(path[i], sq) : 0]).flat();
      return king ? [1, bit(from), ...turns] : [0, turns[0], bit(to), ...turns];
    }
    if (king) return [1, bit(from), [3, 0, 1, 2][d], d === 3 ? -far(from, to) : far(from, to)];
    return white ? [0, d % 2, bit(to)] : [0, 1 - d % 2, bit(from)];
  };
  const keys = new Map(legal.map(m => [m, key(m)]));
  return [...legal].sort((a, b) => {
    const [k, l] = [keys.get(a), keys.get(b)], i = k.findIndex((v, j) => v !== l[j]);
    return i < 0 ? 0 : k[i] - (l[i] ?? -1);
  });
}

// Replays a game as people and programs write it: "c3e5" for c3:e5 or c3:g7:e5, "ce5", or "#7", see `listed`. Where a
// move can be read in two ways, the one is taken with which the game goes on. Gives the first position and the one
// after each move, as far as they fit; `doubt` is the move that has two meanings to the end. play.py has the same.
export function line({fen, moves: written}) {
  if (!field(fen) || !Array.isArray(written) || written.length > 512
      || !written.every(m => typeof m === "string" && /^(#[1-9]\d{0,2}|[a-h][1-8]?([a-h][1-8]){1,12})$/.test(m))) throw new Error("Invalid position or move list");
  let left = 4 * written.length + 100, best = [], whole = null, doubt = null;
  const look = moves => {
    const [position, result, legal] = run([fen, ...moves].join("\n"), 0);
    return {fen: position, moves: legal ? legal.split(" ") : [], result};
  };
  const walk = states => {
    const here = states.at(-1), at = states.length - 1;
    if (states.length > best.length) best = states;
    if (at === written.length) {
      if (whole) doubt ??= states.findIndex((s, i) => s.move !== whole[i]?.move); else whole = states;
      return;
    }
    if (here.result !== "*") return;
    const text = written[at], plain = m => m.replace(/[-:]/g, ""), seen = new Set();
    let fits;
    if (text[0] === "#") fits = listed(here.fen, here.moves).slice(text.slice(1) - 1).slice(0, 1);
    else {
      const form = new RegExp("^" + text.match(/[a-h][1-8]|[a-h]/g).map(s => s[1] ? s : s + "[1-8]").join("(..)*") + "$");
      fits = here.moves.filter(m => plain(m) === text);
      if (!fits.length) fits = here.moves.filter(m => form.test(plain(m)));
    }
    for (const move of fits) {
      if (doubt !== null || left-- <= 0) return;
      const next = {move, ...look([...states.slice(1).map(s => s.move), move])};
      if (seen.has(next.fen)) continue;  // another way to the same position
      seen.add(next.fen);
      walk([...states, next]);
    }
  };
  walk([look([])]);
  return {states: whole || best, doubt};
}

export function game(action, {fen, moves, nodes, vary}) {
  if (action === "line") return line({fen, moves});
  // For Explore, in one request: where each possible move leads, and what it is worth to the side that answers it. How much is searched
  // for that is written in src/lib.rs, at `explore`.
  if (action === "moves") {
    const {moves: legal} = game("state", {fen, moves}), worth = legal.length ? run([fen, ...moves].join("\n"), 0, "explore") : [];
    return legal.map((move, i) => {
      const state = game("state", {fen, moves: [...moves, move]}), [score, kind] = worth[i].split(" ");
      return {...state.result === "*" && {score: Number(score), kind}, move, state};
    });
  }
  if (!field(fen) || !Array.isArray(moves) || moves.length > 512
      || !moves.every(m => typeof m === "string" && m.length <= 40 && /^[a-h][1-8]([-:][a-h][1-8])+$/.test(m))) {
    throw new Error("Invalid position or move list");
  }
  const input = [fen, ...moves].join("\n");
  if (action === "state" || (vary && moves.length < 8)) {
    const [position, result, legal] = run(input, 0);
    const available = legal ? legal.split(" ") : [];
    if (action === "state") return {fen: position, moves: available, result};
    if (result !== "*") throw new Error("Game finished");
    const options = book[position]?.filter(m => available.includes(m));
    if (options?.length) return {move: options[Math.floor(Math.random()*options.length)], source:"Opening book"};
  }
  if (action !== "go" || ![25000,100000,500000].includes(nodes)) throw new Error("Invalid search");
  const [move, depth, score, kind] = run(input, nodes);
  return {move, depth:Number(depth), score:Number(score), kind};
}

// The free plan has four hours of processor time a month for the whole site. One address gets ten minutes of them in an hour,
// as far as this process knows: enough for some long games of the computer against itself. gif.mjs counts its GIFs in the same way.
export const SHARE = 10 * 60 * 1000;
const HOUR = 60 * 60 * 1000, taken = new Map();
export function share(req) {
  const at = Date.now(), whole = String(req.headers["x-forwarded-for"] ?? "").split(",")[0].trim();
  if (!whole) return {ms: 0};
  const address = whole.includes(":") ? whole.split(":").slice(0, 4).join(":") : whole;  // one home has one /64 in IPv6
  let own = taken.get(address);
  if (!own || at >= own.until) {
    if (taken.size >= 5000) taken.delete(taken.keys().next().value);
    taken.delete(address); taken.set(address, own = {until: at + HOUR, ms: 0});
  }
  return own;
}

export default function handler(req, res) {
  res.setHeader("Cache-Control", "no-store");
  if (req.method !== "POST" || !req.headers["content-type"]?.startsWith("application/json")) {
    return res.status(405).json({error:"Use a JSON POST"});
  }
  const own = share(req);
  if (own.ms > SHARE) return res.status(429).json({error:"The computer has thought a lot for you. Please try again in an hour."});
  const before = process.cpuUsage();
  try {
    const action = req.query.action;
    if (!["state","go","line","moves"].includes(action)) throw new Error("Unknown endpoint");
    return res.status(200).json(game(action, req.body));
  } catch {
    return res.status(400).json({error:"Check the position and moves."});
  } finally {
    const {user, system} = process.cpuUsage(before);
    own.ms += (user + system) / 1000;
  }
}
