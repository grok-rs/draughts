// Answers /gif/<code>.gif with the GIF of some moves, so that a link in a chat shows it. The code holds everything, see
// `writeCode` in gif.js. build.py makes draw.mjs from board.js, gif.js and the languages.
import {line} from "./game.mjs";
import {film, readCode, speak, WIDTH, HEIGHT, ZOOM} from "../private/draw.mjs";
import {Pen} from "../private/pen.mjs";

export async function make(code) {
  const {fen, below, moves, words} = readCode(code), {states} = line({fen, moves});
  if (states.length <= moves.length) throw new Error("Impossible move");
  speak(words);  // `film` writes all its words before it waits for the first time, so two GIFs do not mix
  return film(states, below, () => {}, new Pen(WIDTH * ZOOM, HEIGHT * ZOOM));
}

export default async function handler(req, res) {
  try {
    const bytes = await make(String(req.query.code).replace(/\.gif$/, ""));
    res.setHeader("Content-Type", "image/gif");
    res.setHeader("Cache-Control", "public, max-age=31536000, s-maxage=31536000, immutable");
    res.setHeader("Access-Control-Allow-Origin", "*");
    return res.status(200).send(Buffer.from(bytes));
  } catch {
    res.setHeader("Cache-Control", "no-store");
    return res.status(404).json({error: "There is no such GIF."});
  }
}
