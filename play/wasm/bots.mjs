// The bots to play against. How much each may search is fixed in src/lib.rs, so no request can ask for more.
import {readFileSync} from "node:fs";
import {join} from "node:path";

// The weakest first, in the order of BOTS in src/lib.rs. An id stays when a bot gets a better network: the games are counted by it.
export const bots = [
  {id: "beginner", name: "Beginner", about: "Looks only a little ahead and sometimes plays the first move that comes to mind. Good for a first game."},
  {id: "learner", name: "Learner", about: "Looks a few moves ahead and takes what you leave open."},
  {id: "handmade", name: "Handmade", about: "Counts men and kings by rules that a person wrote. Has learned nothing, but looks far ahead."},
  {id: "champion1", name: "Champion 1", about: "Our first bot that learned the game by playing against itself."},
  {id: "champion2", name: "Champion 2", about: "A bigger brain than Champion 1, and three times as many positions to learn from."},
  {id: "champion3", name: "Champion 3", about: "The same size as Champion 2, after 150 million positions."},
  {id: "champion4", name: "Champion 4", about: "Learned from the moves it only thought about, too, not just from those it played."},
  {id: "champion5", name: "Champion 5+", about: "Thinks longer than the others and took extra lessons in endings."},
  {id: "champion6", name: "Champion 6.1", about: "The best we have. Takes more time over difficult moves and is hard to beat even in a lost ending."},
];

const file = name => readFileSync(join(process.cwd(), "private", name));
const book = JSON.parse(file("book.json"));
let wasm;  // made for the first move, so that requests without a bot do not pay for it, and kept as in game.mjs

const pick = list => list[Math.floor(Math.random() * list.length)];

// The move of a bot after `moves` from `fen`, and the processor time it took. The same question gets the same answer,
// except for the choice in the opening book and the whims of the Beginner. Throws if there is nothing to answer.
export function think(botId, fen, moves) {
  const bot = bots.findIndex(b => b.id === botId);
  if (bot < 0) throw new Error("There is no such bot");
  if (typeof fen !== "string" || fen.length > 160 || !/^[WB]:W[Ka-h1-8,]*:B[Ka-h1-8,]*$/.test(fen) || !Array.isArray(moves) || moves.length > 512
      || !moves.every(m => typeof m === "string" && m.length <= 40 && /^[a-h][1-8]([-:][a-h][1-8])+$/.test(m))) {
    throw new Error("Invalid position or move list");
  }
  const before = process.cpuUsage();
  wasm ??= new WebAssembly.Instance(new WebAssembly.Module(file("champion.wasm"))).exports;
  const bytes = Buffer.from([fen, ...moves].join("\n"));
  new Uint8Array(wasm.memory.buffer, wasm.input(), bytes.length).set(bytes);
  const call = (name, number) => {
    let length;
    try { length = wasm[name](bytes.length, number); } catch (error) { wasm = undefined; throw error; }
    if (!length) throw new Error("Invalid position, move or finished game");
    return Buffer.from(wasm.memory.buffer, wasm.output(), length).toString().split("\n");
  };
  const [position, result, legal] = call("run", 0);
  if (result !== "*") throw new Error("Game finished");
  const list = legal.split(" "), known = moves.length < 8 ? book[position]?.filter(m => list.includes(m)) : [];
  let move, depth = 0;
  if (list.length === 1) move = list[0];
  else if (known?.length) move = pick(known);
  else if (botId === "beginner" && !list[0].includes(":") && Math.random() < 1 / 6) move = pick(list);
  else [move, depth] = call("think", bot);
  const {user, system} = process.cpuUsage(before);
  return {move, depth: Number(depth), ms: (user + system) / 1000};
}
