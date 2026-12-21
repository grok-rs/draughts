import {readFileSync} from "node:fs";
import {join} from "node:path";

const module = new WebAssembly.Module(readFileSync(join(process.cwd(), "private/champion.wasm")));
const book = JSON.parse(readFileSync(join(process.cwd(), "private/book.json"), "utf8"));

function run(input, nodes) {
  const wasm = new WebAssembly.Instance(module).exports;
  const bytes = Buffer.from(input);
  if (bytes.length > 32768) throw new Error("Game too long");
  new Uint8Array(wasm.memory.buffer, wasm.input(), bytes.length).set(bytes);
  const len = wasm.run(bytes.length, nodes);
  if (!len) throw new Error("Invalid position, move or finished game");
  return Buffer.from(wasm.memory.buffer, wasm.output(), len).toString().split("\n");
}

export function game(action, {fen, moves, nodes, vary}) {
  if (typeof fen !== "string" || fen.length > 160 || !/^[WB]:W[Ka-h1-8,]*:B[Ka-h1-8,]*$/.test(fen)
      || !Array.isArray(moves) || moves.length > 512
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

export default function handler(req, res) {
  res.setHeader("Cache-Control", "no-store");
  if (req.method !== "POST" || !req.headers["content-type"]?.startsWith("application/json")) {
    return res.status(405).json({error:"Use a JSON POST"});
  }
  try {
    const action = req.query.action;
    if (!["state","go"].includes(action)) throw new Error("Unknown endpoint");
    return res.status(200).json(game(action, req.body));
  } catch {
    return res.status(400).json({error:"Check the position and moves."});
  }
}
