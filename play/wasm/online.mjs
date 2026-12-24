// HTTP for online play, see ONLINE.md: GET /online/lobby, /online/room?code=, /online/player?id= for everybody, and
// POST /online/act for what one player does. vercel.json turns these into /api/online?action=...
import {createHmac} from "node:crypto";
import {readFileSync} from "node:fs";
import {join} from "node:path";
import {storeFrom} from "../private/store.mjs";
import {online, Refusal} from "../private/rooms.mjs";
import * as bots from "../private/bots.mjs";

// The engine is loaded for the first move, so that the many answers without one do not pay for it.
let game, list;
export const engine = {
  rules: async (fen, moves) => (game ??= (await import("./game.mjs")).game)("state", {fen, moves}),
  openings: () => list ??= JSON.parse(readFileSync(join(process.cwd(), "private/openings.json"), "utf8")),
  bots,
};

const FRESH = {lobby: 3, room: 1, player: 10};  // seconds an answer may be used again for everybody
const FIELD = {room: ["code", /^[A-HJ-KM-NP-Z2-9]{6}$/, "There is no such room. Games are kept for a week."], player: ["id", /^[0-9a-f]{24}$/, "There is no such player."]};
const MOST = 4096;

// Every way to write an address has its own place in the cache of the CDN, so only one is answered: `?&`, `?action=1` or %6c
// would lead past it. Whether Vercel adds `action` to the address that the function sees is not documented; both are fine.
function plain(url, ...parts) {
  const [, path, query] = /^([^?]*)\??(.*)$/s.exec(url), given = query ? query.split("&") : [];
  return !/%|\/\/|.\/$/.test(path) && new Set(given).size === given.length && given.every(part => parts.includes(part));
}

// The address of the sender, only to count: hashed with a secret and forgotten after minutes. One home has one /64 in IPv6.
function sender(req, secret) {
  const address = String(req.headers["x-forwarded-for"] ?? req.headers["x-real-ip"] ?? "").split(",")[0].trim();
  return createHmac("sha256", secret).update(address.includes(":") ? address.split(":").slice(0, 4).join(":") : address).digest("hex").slice(0, 16);
}

export const handler = (service, secret = "", now = Date.now) => {
  let lobby = {until: 0};  // the last one, for whoever gets past the CDN all the same
  return async (req, res) => {
    const say = (status, body, cache = "no-store") => { res.setHeader("Cache-Control", cache); return res.status(status).json(body); };
    if (!service) return say(503, {error: "Online play is not switched on yet.", off: true});
    const {action, ...query} = req.query;
    try {
      const from = sender(req, secret);
      service.visit(from);
      if (action === "act") {
        if (req.method !== "POST" || !req.headers["content-type"]?.startsWith("application/json")) return say(405, {error: "Use a JSON POST."});
        if (+req.headers["content-length"] > MOST) return say(413, {error: "This request is too long."});
        let body, size;
        try { body = req.body; size = Buffer.byteLength(JSON.stringify(body)); } catch { return say(400, {error: "This request cannot be read."}); }
        if (size > MOST) return say(413, {error: "This request is too long."});
        return say(200, await service.act(body, from));
      }
      if (!Object.hasOwn(FRESH, action)) return say(404, {error: "There is nothing here."});
      if (req.method !== "GET") return say(405, {error: "Use GET."});
      const [field, form, none] = FIELD[action] ?? [], value = String(query[field] ?? "");
      if (field && !form.test(value)) return say(404, {error: none});
      // The CDN keeps no answer for a request with this header.
      if (req.headers.authorization || !plain(req.url, "action=" + action, ...(field ? [`${field}=${value}`] : []))) return say(400, {error: "Unknown request."});
      if (action === "lobby") {
        if (lobby.until <= now()) lobby = {until: now() + 2000, answer: await service.lobby("", from)};
        return say(200, lobby.answer, `public, max-age=0, s-maxage=${FRESH.lobby}`);
      }
      return say(200, await service[action](value, from), `public, max-age=0, s-maxage=${FRESH[action]}`);
    } catch (error) {
      if (error instanceof Refusal) return say(error.status, {error: error.message, ...error.more});
      console.error(`online/${Object.hasOwn(FRESH, action) ? action : "act"}: ${error.message}`);  // never the request: it holds a token
      return say(503, {error: "Online play cannot be reached right now. Please try again."});
    }
  };
};

// Settings are written by people: "2,5" and "450 000" are numbers, too. What is none counts as not set.
export const hours = text => { const n = parseFloat(String(text ?? "").replace(",", ".")); return n >= 0 ? n : undefined; };
export const whole = text => { const digits = String(text ?? "").replace(/\D/g, ""); return digits ? +digits : undefined; };

const store = storeFrom(process.env);
export default handler(store && online({store, ...engine, botHours: hours(process.env.BOT_HOURS), commands: whole(process.env.REDIS_COMMANDS)}),
  process.env.KV_REST_API_TOKEN || process.env.UPSTASH_REDIS_REST_TOKEN);
