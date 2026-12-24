// The built site on this machine, with the memory of this process instead of a database: node serve.mjs PORT
// --random lets the bots play any move, for a page without an engine built for them. --off is a site without a database.
// Like the CDN of Vercel it keeps public answers for as long as they say, and does not tell the browser about it.
import {createServer} from "node:http";
import {readFileSync, existsSync, statSync} from "node:fs";
import {fileURLToPath} from "node:url";
import {extname, join, normalize} from "node:path";

const SITE = fileURLToPath(new URL("./target/site/", import.meta.url));
const TYPES = {".html": "text/html; charset=utf-8", ".js": "text/javascript; charset=utf-8", ".css": "text/css; charset=utf-8", ".json": "application/json",
  ".wasm": "application/wasm", ".gif": "image/gif", ".png": "image/png"};

// `handler` answers for /api/online. `calls` counts what reaches the functions, and `requests` all that reaches the CDN.
export async function site({handler, now = Date.now}) {
  process.chdir(SITE);
  const {rewrites} = JSON.parse(readFileSync("vercel.json", "utf8"));
  const rules = rewrites.map(({source, destination}) => ({names: [...source.matchAll(/:(\w+)/g)].map(m => m[1]),
    form: new RegExp("^" + source.replace(/[.]/g, "\\.").replace(/:\w+/g, "([^/]+)") + "$"), destination}));
  const functions = {"/api/online": handler}, kept = new Map(), count = {requests: 0, calls: 0};
  for (const name of ["game", "gif"]) functions["/api/" + name] = (await import(`./target/site/api/${name}.mjs`)).default;

  const server = createServer(async (req, res) => {
    count.requests++;
    try {
      const url = new URL(req.url, "http://site");
      const file = path => { const full = normalize(join(SITE, "public", path)); return full.startsWith(join(SITE, "public")) && existsSync(full) && statSync(full).isFile() && full; };
      let path = decodeURIComponent(url.pathname), found = file(path === "/" ? "/index.html" : path);
      if (!found) for (const {form, names, destination} of rules) {
        const fits = form.exec(path);
        if (!fits) continue;
        const to = new URL(names.reduce((text, name, i) => text.replace(":" + name, encodeURIComponent(fits[i + 1])), destination), "http://site");
        for (const [name, value] of to.searchParams) url.searchParams.set(name, value);
        path = to.pathname; found = file(path);
        break;
      }
      if (found) { res.writeHead(200, {"Content-Type": TYPES[extname(found)] ?? "application/octet-stream", "Cache-Control": "no-cache"}); return res.end(readFileSync(found)); }
      const work = functions[path];
      if (!work) { res.writeHead(404, {"Content-Type": "text/plain"}); return res.end("Not found"); }

      const old = req.method === "GET" && kept.get(req.url);
      if (old && old.until > now()) { res.writeHead(old.status, {...old.headers, "x-vercel-cache": "HIT"}); return res.end(old.body); }
      const parts = [];
      for await (const part of req) parts.push(part);
      const text = Buffer.concat(parts).toString();
      Object.defineProperty(req, "body", {get: () => text ? JSON.parse(text) : undefined});  // Vercel, too, throws only when it is read
      req.query = Object.fromEntries(url.searchParams);
      req.headers["x-forwarded-for"] ??= req.socket.remoteAddress;
      res.status = status => { res.statusCode = status; return res; };
      const send = body => {
        const rule = String(res.getHeader("Cache-Control") ?? ""), seconds = +(/s-maxage=(\d+)/.exec(rule)?.[1] ?? 0);
        res.setHeader("Cache-Control", rule.replace(/,? *s-maxage=\d+/, "") || "public");
        if (req.method === "GET" && seconds) {
          if (kept.size > 1000) kept.clear();
          kept.set(req.url, {until: now() + seconds * 1000, status: res.statusCode, headers: res.getHeaders(), body});
        }
        res.end(body);
      };
      res.send = send;
      res.json = body => { res.setHeader("Content-Type", "application/json; charset=utf-8"); send(JSON.stringify(body)); };
      count.calls++;
      await work(req, res);
    } catch (error) { console.error(error); if (!res.headersSent) res.writeHead(500); res.end(); }
  });
  return {server, count};
}

if (process.argv[1] === fileURLToPath(import.meta.url)) {
  process.chdir(SITE);
  const {handler, engine} = await import("./target/site/api/online.mjs"), {memoryStore} = await import("./target/site/private/store.mjs");
  const {online} = await import("./target/site/private/rooms.mjs"), {game} = await import("./target/site/api/game.mjs");
  const port = +process.argv[2] || 8080, any = {bots: engine.bots.bots, think: async (id, fen, moves) => {
    const {moves: legal} = game("state", {fen, moves});
    return {move: legal[Math.floor(Math.random() * legal.length)], ms: 1};
  }};
  const service = process.argv.includes("--off") ? null : online({store: memoryStore(), ...engine, ...(process.argv.includes("--random") && {bots: any})});
  const {server} = await site({handler: handler(service, "this machine")});
  server.listen(port, "127.0.0.1", () => console.log(`http://127.0.0.1:${port}/online`));
}
