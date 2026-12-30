// Answers /gif/<code>.gif with the GIF of some moves, so that a link in a chat shows it. The code holds everything, see
// `writeCode` in gif.js. build.py makes draw.mjs from board.js, gif.js and the languages.
import {line, share, SHARE} from "./game.mjs";
import {film, readCode, speak, WIDTH, HEIGHT, ZOOM} from "../private/draw.mjs";
import {Pen} from "../private/pen.mjs";
import {plain} from "../private/plain.mjs";

export async function make(code) {
  const {fen, below, moves, words} = readCode(code), {states} = line({fen, moves});
  if (states.length <= moves.length) throw new Error("Impossible move");
  speak(words);  // `film` writes all its words before it waits for the first time, so two GIFs do not mix
  return film(states, below, () => {}, new Pen(WIDTH * ZOOM, HEIGHT * ZOOM));
}

// A GIF takes seconds of the processor. The CDN keeps it, but only for the address that was asked for, so there is one for each.
export default async function handler(req, res) {
  const own = share(req), before = process.cpuUsage(), name = String(req.query.code), path = req.url.split("?")[0];
  if (own.ms > SHARE) {
    res.setHeader("Cache-Control", "no-store");
    return res.status(429).json({error: "There were too many requests from your network. Please try again in an hour."});
  }
  try {
    if (!name.endsWith(".gif") || !plain(req.url, "code=" + name) || !["/gif/" + name, "/api/gif"].includes(path)) throw new Error("Another address");
    const bytes = await make(name.slice(0, -4));
    res.setHeader("Content-Type", "image/gif");
    res.setHeader("Cache-Control", "public, max-age=31536000, s-maxage=31536000, immutable");
    res.setHeader("Access-Control-Allow-Origin", "*");
    return res.status(200).send(Buffer.from(bytes));
  } catch {
    res.setHeader("Cache-Control", "no-store");
    return res.status(404).json({error: "There is no such GIF."});
  } finally {
    const {user, system} = process.cpuUsage(before);
    own.ms += (user + system) / 1000;
  }
}
