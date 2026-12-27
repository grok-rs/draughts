// The pages of the built site in a real browser: run after build.py, with Chrome or Chromium on this machine (CHROME names
// another one). Every page opens in every language without an error, and what matters most works by real clicks: a game
// against the computer, a GIF, a puzzle, the composer, the chart, a game against a bot. No packages: Chrome is spoken to
// by its DevTools protocol. Nothing leaves the machine; the numbers of /growth, which come from GitHub, are given here.
import assert from "node:assert/strict";
import {execFileSync, spawn} from "node:child_process";
import {mkdtempSync, readFileSync, rmSync} from "node:fs";
import {tmpdir} from "node:os";
import {join} from "node:path";
import {site} from "./serve.mjs";
process.chdir(new URL("./target/site/", import.meta.url).pathname);
const {handler, engine} = await import("./target/site/api/online.mjs"), {memoryStore} = await import("./target/site/private/store.mjs");
const {online} = await import("./target/site/private/rooms.mjs");

const LONGEST = 30_000, wait = ms => new Promise(done => setTimeout(done, ms));
const {server} = await site({handler: handler(online({store: memoryStore(), ...engine}), "this machine")});
await new Promise(done => server.listen(0, "127.0.0.1", done));
const base = `http://127.0.0.1:${server.address().port}`;

const there = name => { try { execFileSync(name, ["--version"], {stdio: "ignore"}); return true; } catch { return false; } };
const chrome = process.env.CHROME ?? ["google-chrome", "chromium", "chromium-browser"].find(there);
assert.ok(chrome, "There is no Chrome on this machine");
const profile = mkdtempSync(join(tmpdir(), "pages-"));
const browser = spawn(chrome, ["--headless=new", "--remote-debugging-port=0", "--user-data-dir=" + profile, "--no-first-run", "--disable-background-networking",
  "--disable-component-update", "--disable-dev-shm-usage", "--lang=en-US", "--window-size=1280,900", ...(process.getuid?.() === 0 ? ["--no-sandbox"] : []), "about:blank"], {stdio: ["ignore", "ignore", "pipe"]});
const address = await new Promise((done, fail) => {
  let said = "";
  browser.stderr.on("data", text => { const found = /listening on (ws:\S+)/.exec(said += text); if (found) done(found[1]); });
  browser.once("exit", () => fail(new Error("Chrome ended: " + said)));
  setTimeout(() => fail(new Error("Chrome does not start: " + said)), LONGEST).unref();
});
const socket = new WebSocket(address), open = new Map();
let calls = 0, hear = () => {};
await new Promise((done, fail) => { socket.onopen = done; socket.onerror = fail; });
socket.onmessage = ({data}) => {
  const {id, result, error, method, params} = JSON.parse(data);
  if (!id) return hear(method, params);
  const {done, fail} = open.get(id); open.delete(id);
  error ? fail(new Error(error.message)) : done(result);
};
const tell = (method, params = {}, sessionId) => new Promise((done, fail) => { open.set(++calls, {done, fail}); socket.send(JSON.stringify({id: calls, method, params, sessionId})); });

// What GitHub would say to /growth, in the form of collect/: three days of collecting, and one machine that is at it.
const DAY = 86400, t = Math.floor(Date.now() / 1000), job = {name: "1", state: "running", start: t - 3600, hours: 9};
const growth = {total: 3e9, updated: t, running: 1, points: [[t - 2 * DAY, 1e9], [t - DAY, 2e9], [t, 3e9]]};
const status = {updated: t, note: "", problems: [], jobs: [job], machines: [job]};

// A page of its own, with its own storage, for each test. Everything the browser complains about is an error.
async function page(path, test) {
  const {browserContextId} = await tell("Target.createBrowserContext"), {targetId} = await tell("Target.createTarget", {url: "about:blank", browserContextId});
  const {sessionId} = await tell("Target.attachToTarget", {targetId, flatten: true}), ask = (method, params) => tell(method, params, sessionId), wrong = [];
  hear = (method, params) => {
    if (method === "Runtime.exceptionThrown") wrong.push(params.exceptionDetails.exception?.description ?? params.exceptionDetails.text);
    if (method === "Runtime.consoleAPICalled" && ["error", "warning", "assert"].includes(params.type)) wrong.push(params.args.map(a => a.value ?? a.description).join(" "));
    if (method === "Log.entryAdded" && params.entry.level === "error" && params.entry.url !== base + "/favicon.ico") wrong.push(params.entry.text + " " + (params.entry.url ?? ""));
    if (method !== "Fetch.requestPaused") return;
    const {requestId, request: {url}} = params, ours = url.startsWith(base) || url.startsWith("blob:") || url.startsWith("data:");
    if (!ours && !url.endsWith("/growth.json") && !url.endsWith("/status.json")) wrong.push("The page asks for " + url);
    (ours ? ask("Fetch.continueRequest", {requestId}) : ask("Fetch.fulfillRequest", {requestId, responseCode: 200, responseHeaders: [{name: "Access-Control-Allow-Origin", value: "*"}],
      body: Buffer.from(JSON.stringify(url.endsWith("/growth.json") ? growth : status)).toString("base64")})).catch(() => {});  // a page that is left drops its requests
  };
  for (const part of ["Runtime", "Log", "Page"]) await ask(part + ".enable");
  await ask("Fetch.enable", {patterns: [{urlPattern: "*"}]});
  const run = async expression => {
    const {result, exceptionDetails} = await ask("Runtime.evaluate", {expression, awaitPromise: true, returnByValue: true});
    if (exceptionDetails) throw new Error(exceptionDetails.exception?.description ?? exceptionDetails.text);
    return result.value;
  };
  const until = async (what, expression) => {  // what the page shows at last
    for (const end = Date.now() + LONGEST; ; await wait(50)) {
      const value = await run(expression).catch(() => null);  // the page may still be loading
      if (value) return value;
      if (Date.now() > end) throw new Error(`Never: ${what}. The page says "${await run('document.querySelector("#status")?.innerText').catch(() => "")}"`);
    }
  };
  const press = async selector => {  // the mouse, in the middle of the element, if it can be reached there
    const one = JSON.stringify(selector), [x, y] = await until(selector + " can be pressed", `(() => { const e = document.querySelector(${one}); if (!e || e.disabled) return null;
      e.scrollIntoView({block: "center"}); const r = e.getBoundingClientRect(), x = r.x + r.width / 2, y = r.y + r.height / 2; return e.contains(document.elementFromPoint(x, y)) && [x, y]; })()`);
    for (const type of ["mousePressed", "mouseReleased"]) await ask("Input.dispatchMouseEvent", {type, x, y, button: "left", clickCount: 1});
  };
  const choose = (selector, value) => run(`{ const e = document.querySelector(${JSON.stringify(selector)}); e.value = ${JSON.stringify(value)}; e.dispatchEvent(new Event("change", {bubbles: true})); }`);
  const move = async text => { for (const square of text.split(/[-:]/)) await press(`#board [data-sq=${square}]`); };
  const text = (selector, some = ".") => until(`${selector} says ${some}`, `(text => ${new RegExp(some)}.test(text) && text)(document.querySelector(${JSON.stringify(selector)})?.textContent ?? "")`);
  try {
    await ask("Page.navigate", {url: base + path});
    await test({run, until, press, choose, move, text});
    assert.deepEqual(wrong, [], "the browser complains");
  } catch (error) { error.message = `${path}: ${error.message}${wrong.length ? "\n" + wrong.join("\n") : ""}`; throw error; }
  await tell("Target.disposeBrowserContext", {browserContextId});
}

try {
  const began = Date.now(), shown = new Map([["/", "#board .p"], ["/online", "#best"], ["/puzzles", "#board .p"], ["/growth", "#plot svg"]]);
  for (const [path, sign] of shown) for (const lang of ["en", "uk", "ru"]) await page(`${path}?lang=${lang}`, async ({until}) => {
    await until("the page is drawn", `document.readyState === "complete" && document.querySelector(${JSON.stringify(sign)}) && true`);
    assert.equal(await until("a language", "document.documentElement.lang"), lang);
  });
  console.log(`Passed ${shown.size} pages in three languages.`);

  await page("/", async ({press, choose, move, text, until}) => {
    await text("#status", "Standard starting position"); await choose("#ms", "25000"); await press("#start"); await text("#status", "Your move");
    await move("c3-b4"); await until("the answer of the computer", 'document.querySelectorAll("#list .mv").length > 1'); await text("#status", "Your move"); await text("#score", "Opening book|Depth");
    await press("#film summary"); await press("#shoot"); await until("a GIF", 'document.querySelector("#gif").naturalWidth > 0');
  });
  const puzzles = JSON.parse(readFileSync("public/puzzles.json", "utf8"));
  await page("/puzzles", async ({press, move, text}) => {
    await text("#status", "Find the first one"); await move(puzzles[0].moves[0]); await text("#status", "Right|Solved");
    await press("#compose"); await text("#making", "[1-9][\\d,]* positions tried"); await press("#compose");
  });
  await page("/online", async ({press, choose, move, text, until}) => {
    await press("#bot summary"); await until("a list of bots", 'document.querySelectorAll("#bot [name=bot] option").length > 8');
    await choose("#bot [name=bot]", "beginner"); await choose("#bot [name=side]", "W"); await press("#bot .first");
    await until("a room", 'location.pathname.startsWith("/r/")'); await text("#status", "Your move");
    await wait(500);  // the page takes no clicks for 400 ms after it has turned, see `turned` in online.js
    await move("c3-b4"); await until("the answer of the bot", 'document.querySelectorAll("#list button").length > 1');
  });
  console.log(`Passed a game against the computer with a GIF, a puzzle, the composer and a game against a bot, in ${((Date.now() - began) / 1000).toFixed(0)} s.`);
} finally {
  browser.removeAllListeners("exit");
  const gone = new Promise(done => browser.once("exit", done)); tell("Browser.close").catch(() => {}); setTimeout(() => browser.kill("SIGKILL"), 5000).unref(); await gone;
  rmSync(profile, {recursive: true, force: true, maxRetries: 5});
  server.closeAllConnections(); server.close();
}
