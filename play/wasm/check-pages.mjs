// The pages of the built site in a real browser: run after build.py, with Chrome or Chromium on this machine (CHROME names
// another one). Every page opens in every language without an error, and what matters most works by real clicks: a game
// against the computer, a GIF, puzzles and their library, the composer, the chart, a game against a bot. No packages: Chrome is spoken to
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
let later = 0;  // how far the clock of online play is ahead, so that nobody has to wait for minutes
const now = () => Date.now() + later, service = online({store: memoryStore(now), ...engine, now}), {server} = await site({handler: handler(service, "this machine")});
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
  let trouble = null;  // [part of an address, "fail" or how many ms its answer comes late or a promise that it waits for]
  hear = (method, params) => {
    if (method === "Runtime.exceptionThrown") wrong.push(params.exceptionDetails.exception?.description ?? params.exceptionDetails.text);
    if (method === "Runtime.consoleAPICalled" && ["error", "warning", "assert"].includes(params.type)) wrong.push(params.args.map(a => a.value ?? a.description).join(" "));
    if (method === "Log.entryAdded" && params.entry.level === "error" && params.entry.url !== base + "/favicon.ico" && !(trouble && params.entry.url?.includes(trouble[0]))) wrong.push(params.entry.text + " " + (params.entry.url ?? ""));
    if (method !== "Fetch.requestPaused") return;
    const {requestId, request: {url}} = params, ours = url.startsWith(base) || url.startsWith("blob:") || url.startsWith("data:");
    if (!ours && !url.endsWith("/growth.json") && !url.endsWith("/status.json")) wrong.push("The page asks for " + url);
    const [, how] = trouble && url.includes(trouble[0]) ? trouble : [];
    if (how === "fail") return ask("Fetch.failRequest", {requestId, errorReason: "ConnectionFailed"}).catch(() => {});
    if (how) return (how.then ? how : wait(how)).then(() => ask("Fetch.continueRequest", {requestId})).catch(() => {});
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
  const key = async name => { for (const type of ["keyDown", "keyUp"]) await ask("Input.dispatchKeyEvent", {type, key: name, code: name, windowsVirtualKeyCode: {Tab: 9, Enter: 13, Escape: 27}[name], ...(type === "keyDown" && name === "Enter" && {text: "\r"})}); };
  // What Chrome tells a screen reader: the role and the name of everything, and "pressed" where there is such a thing.
  const tree = async () => (await ask("Accessibility.getFullAXTree")).nodes.filter(n => !n.ignored).map(n => [n.role.value, n.name?.value, n.properties?.find(p => p.name === "pressed")?.value.value].filter(Boolean).join(" | "));
  const choose = (selector, value) => run(`{ const e = document.querySelector(${JSON.stringify(selector)}); e.value = ${JSON.stringify(value)}; e.dispatchEvent(new Event("change", {bubbles: true})); }`);
  const move = async text => { for (const square of text.split(/[-:]/)) await press(`#board [data-sq=${square}]`); };
  const text = (selector, some = ".") => until(`${selector} says ${some}`, `(text => ${new RegExp(some)}.test(text) && text)(document.querySelector(${JSON.stringify(selector)})?.textContent ?? "")`);
  try {
    await ask("Page.navigate", {url: base + path});
    const phone = (width, height) => ask("Emulation.setDeviceMetricsOverride", {width, height, deviceScaleFactor: 2, mobile: true});
    await test({ask, run, until, press, key, tree, choose, move, text, phone, disturb: (...what) => { trouble = what.length ? what : null; }});
    assert.deepEqual(wrong, [], "the browser complains");
  } catch (error) { error.message = `${path}: ${error.message}${wrong.length ? "\n" + wrong.join("\n") : ""}`; throw error; }
  await tell("Target.disposeBrowserContext", {browserContextId});
}

try {
  const began = Date.now(), shown = new Map([["/", "#board .p"], ["/online", "#best"], ["/puzzles", "#strip a"], ["/puzzles#library", ".shelf li"], ["/growth", "#plot svg"], ["/analysis", "#board .p"]]);
  for (const [path, sign] of shown) for (const lang of ["en", "uk", "ru"]) await page(path.replace(/(?=#|$)/, `?lang=${lang}`), async ({until}) => {
    await until("the page is drawn", `document.readyState === "complete" && document.querySelector(${JSON.stringify(sign)}) && true`);
    assert.equal(await until("a language", "document.documentElement.lang"), lang);
  });
  console.log(`Passed ${shown.size} views in three languages.`);

  // "Take back" leads to the player's own last decision, the editor keeps to 12 pieces of a side, and a copied game says who won.
  await page("/", async ({press, choose, move, text, until, run}) => {
    await text("#status", "Standard starting position"); await choose("#ms", "25000"); await press("#start"); await text("#status", "Your move");
    await move("c3-b4"); await until("the answer of the computer", 'document.querySelectorAll("#list .mv").length > 1'); await text("#status", "Your move");
    await press("#undo"); await until("the position before the player's move", "!node.parent"); await text("#status", "Your move");
    await press("#new"); await choose("#mode", "Position editor"); await press("#board [data-sq=a5]"); await text("#status", "Remove a piece first"); assert.equal(await run("root.split(/[:,]/).length"), 25);
    await run("navigator.clipboard.writeText = async text => { window.copied = text; }"); await press("#import summary");
    for (const [game, result] of [['[FEN "W:Wc3:Bd4"] 1. c3:e5', "2-0"], ['[FEN "B:Wc3:Bd4"] 1... d4:b2', "0-2"]]) {
      await run(`document.querySelector("#import").open = true; document.querySelector("#paste").value = ${JSON.stringify(game)}`); await press("#bring"); await text("#told", "Game imported"); await press("#copy"); await text("#told", "Game copied");
      assert.ok(await run(`copied.includes('[Result "${result}"]') && copied.endsWith(" ${result}")`), await run("copied"));
    }
  });
  // Whoever changes nothing gets the first answer from the opening book. The computer begins here, so no capture can follow at once.
  await page("/", async ({press, choose, text}) => {
    await text("#status", "Standard starting position"); await choose("#side", "B"); await press("#start"); await text("#status", "Your move"); await text("#score", "Opening book");
  });
  // The editor reads a position as Import does: here in numbers, Black first and with a long dash.
  await page("/", async ({press, choose, run, text, until}) => {
    await text("#status", "Standard starting position"); await choose("#mode", "Position editor"); await press("#clear"); await run('document.querySelector("#input").value = "b: b1–12: w 21–32"');
    await press("#load"); await until("the position", 'looks(root) === looks(START) && root[0] === "B"');
  });
  // A text can be pasted anywhere, but what somebody has made is replaced only by a second paste, and not by a key that is held down.
  await page("/", async ({choose, press, run, text, until}) => {
    const paste = (what, where = "body") => run(`{ const data = new DataTransfer(); data.setData("text", ${JSON.stringify(what)}); document.querySelector("${where}").dispatchEvent(new ClipboardEvent("paste", {clipboardData: data, bubbles: true, cancelable: true})); }`);
    const key = (type, repeat) => run(`document.dispatchEvent(new KeyboardEvent("${type}", {key: "v", ctrlKey: true, repeat: ${repeat}}))`);
    await text("#status", "Standard starting position"); await paste("1. c3-d4 d6-c5"); await text("#status", "Game imported.*Your move");
    await paste("W:Wa1:Bh8", "#note"); await run("scrollTo(0, document.body.scrollHeight)"); await paste("W:Wa1:Bh8"); await text("#status", "Paste again.*Your move");
    await until("the status on the screen", '(r => r.top > -1 && r.bottom < innerHeight + 1)(document.querySelector("#status").getBoundingClientRect())');
    await run("render()"); await text("#status", "Paste again");
    await key("keydown", true); await paste("W:Wa1:Bh8"); await key("keyup", false); await until("no import", "!busy"); assert.equal(await run("path(node).length"), 2);
    await paste("W:Wa1:Bh8"); await text("#status", "Board imported"); await until("the position", 'root === "W:Wa1:Bh8"');
    await paste("no game"); await text("#status", "is not a move"); assert.equal(await run("root"), "W:Wa1:Bh8");
    await paste("1. a1-b2 h8-a1 2. b2-h8"); await text("#status", "not possible"); await press("#new"); await choose("#mode", "Position editor");
    await press("#clear"); await paste("W:Wa1:Bh8"); await text("#status", "Paste again"); assert.equal(await run("editing"), true); await paste("W:Wa1:Bh8"); await text("#status", "Board imported");
  });
  // Two captures end on a5: the page says that it needs the way, and takes the one that is shown.
  const ways = ["b6:d8:h4:e1:a5", "b6:d8:g5:d2:a5"], twoWays = 'board.show({fen: "W:WKb6:Bc7,e7,f4,g3,b4", legal: ' + JSON.stringify(ways) + "})";
  await page("/", async ({press, choose, move, text, until, run}) => {
    await text("#status", "Standard starting position"); await choose("#ms", "25000");
    await press("#vary");  // without the opening book, which would answer in place of the engine
    await press("#start"); await text("#status", "Your move");
    await move("c3-b4"); await until("the answer of the computer", 'document.querySelectorAll("#list .mv").length > 1'); await text("#status", "Your move"); await text("#score", "Depth");
    await press("#film summary"); await press("#shoot"); await until("a GIF", 'document.querySelector("#gif").naturalWidth > 0');
    await run(twoWays); await move("b6:a5"); await text("#status", "Several captures end on a5");
  });
  // While a move is on its way, every way back leads to the position before it. After the answer "Take back" leads to the last decision.
  const played = '[...document.querySelectorAll("#list .mv")].map(b => b.textContent).join(" ")', here = '(document.querySelector("#list [aria-current]")?.textContent ?? "the start")';
  await page("/", async ({press, choose, move, text, until, run, disturb}) => {
    const send = async () => { const one = await run("board.now.legal.find(m => !node.children.some(c => c.move === m))"); await move(one); return one; };
    await text("#status", "Standard starting position"); await choose("#ms", "25000"); await press("#vary"); await press("#capture"); await press("#start"); await text("#status", "Your move");
    disturb("/state", 4000); await send(); await press("#undo"); await until("the start", "!board.now.last && board.now.fen === root"); assert.ok(await run('document.querySelector("#undo").disabled')); assert.equal(await run(played), "");
    disturb(); await move("c3-b4"); await until("the answer of the computer", `${played}.includes(" ")`); await text("#status", "Your move");
    const line = await run(played), answer = await run(here), back = () => until("the position before the move", `board.now.last === ${JSON.stringify(answer)} && ${here} === board.now.last && board.now.legal.length > 0`);
    disturb("/state", 4000);
    for (const way of ["#undo", "#back", "#cut", "ArrowLeft"]) {
      const sent = await send(); assert.equal(await run("board.now.last"), sent); if (way === "#undo") await text("#status", "^Sending your move…$");
      await (way[0] === "#" ? press(way) : run(`document.body.dispatchEvent(new KeyboardEvent("keydown", {key: "${way}", bubbles: true}))`)); await back(); assert.equal(await run(played), line, way);
    }
    disturb(); await send(); await until("the second answer", `${played}.split(" ").length === 4`); await text("#status", "Your move"); await press("#undo"); await back();
    disturb("/state", "fail"); await send(); await text("#status", "^The server cannot be reached"); await press("#undo"); await until("the start", `${here} === "the start"`);
  });
  // The game stays when the page is loaded again: the moves with a variation, the note, the place, the side below and the choices.
  await page("/", async ({press, choose, move, text, until, run, disturb}) => {
    const again = async () => { await run("window.stale = true; location.reload()"); await until("the page again", '!window.stale && document.readyState === "complete"'); };
    const setup = async () => { await text("#status", "^Standard starting position"); assert.ok(await run('document.querySelector("#game").hidden && document.querySelector("#board [data-sq]").dataset.sq === "b8"')); };
    const all = `JSON.stringify([${played}, ${here}, board.now, document.querySelector("#status").textContent, document.querySelector("#board [data-sq]").dataset.sq,
      [...document.querySelectorAll("#list .noted")].map(b => b.title), ...["note", "players", "side", "ms", "vary", "capture"].map(id => [$(id).value, $(id).checked])])`;
    await setup(); await choose("#players", "pp"); await choose("#ms", "25000"); await press("#vary"); await press("#start"); await text("#status", "White to move");
    await move("c3-b4"); await text("#status", "Black to move"); await run('$("note").value = "a note"; $("note").oninput()'); await move("f6-g5"); await text("#status", "White to move");
    await press("#back"); await text("#status", "Black to move"); await move("b6-a5"); await text("#status", "White to move"); await press("#back"); await text("#status", "Black to move"); await press("#rotate");
    const before = await run(all); assert.ok(/a note.*a note/.test(before)); await again(); assert.equal(await run(all), before);
    assert.equal(await run('performance.getEntriesByType("resource").filter(r => /state|go$/.test(r.name)).length'), 0, "the server is asked about a game that is known");
    await press("#ahead"); await until("the variation that was played last", `${here} === "b6-a5"`); await press("#back"); await text("#status", "Black to move");
    // The computer goes on where it was its turn.
    disturb("/go", 4000); await choose("#players", "pc"); await text("#status", "The computer is thinking"); disturb(); await again(); await text("#status", "Your move"); assert.notEqual(await run(here), "c3-b4");
    // A game in the address comes before the one that was kept. There may be no room, or something else in the place of the game.
    await run('location.hash = "#game=" + encodeURIComponent("1. a3-b4")'); await again(); await until("the other game", `${played} === "a3-b4"`); await again(); await until("the other game", `${played} === "a3-b4"`);
    await run('Storage.prototype.setItem = () => { throw new Error("full"); }; $("note").value = "more"; $("note").oninput()'); await again(); await setup();
    for (const other of ["{", "7", '{"top": {}}', '{"root": "W:Wa1:Bh8", "top": {"state": {}, "children": []}, "place": [], "choices": []}']) {
      await run(`addEventListener("pagehide", () => sessionStorage.setItem("game", ${JSON.stringify(other)}))`); await again(); await setup();
    }
    await press("#start"); await text("#status", "move"); await again(); assert.ok(await run('!document.querySelector("#game").hidden')); await press("#new"); await again(); await setup();
  });
  // The first visit shows an easy puzzle at once. It is solved with a wrong move and a hint, then alone, and found again in the library.
  const [[id, first]] = Object.entries(JSON.parse(readFileSync("public/library/first.json", "utf8"))), count = JSON.parse(readFileSync("public/library/index.json", "utf8")).runs.reduce((sum, [from, to]) => sum + to - from + 1, 0);
  const solve = async ({move, until}, from = 0) => {
    for (let k = from; k < first.moves.length; k += 2) {
      await until("a turn of White", `[...document.querySelectorAll("#line .turn > :not(span)")].filter(b => b.textContent).length === ${k} && document.querySelector("#board .can") && true`);
      await move(first.moves[k]);
    }
  };
  const astray = async ({move, text, until}) => {
    const wrong = await until("a wrong move", `board.now.legal.find(m => m.slice(0, 2) + m.slice(-2) !== ${JSON.stringify(first.moves[0].slice(0, 2) + first.moves[0].slice(-2))})`);
    await move(wrong); await text("#status", "does not win: Black answers"); await until("the turn of White again", 'moves.length === 0 && document.querySelector("#board .can") && true');
  };
  await page("/puzzles", async tools => {
    const {press, text, until, run} = tools;
    await text("#status", "Find the first one"); assert.equal(await run("location.hash"), "#" + id); await astray(tools);
    await press("#hint"); await text("#status", "Hint 1 of 3"); await solve(tools); await text("#status", "Solved!"); await text("#note", "Solve it again alone"); assert.ok(await run('!document.querySelector("#place .k") && !!document.querySelector("#place .p")'));
    // What the note promises comes true, with the button next to it.
    await press("#again"); await until("the beginning", "moves.length === 0 && !over"); await solve(tools); await text("#status", "Solved!"); await text("#note", "becomes a king"); await until("the king on the board", 'document.querySelector("#place .k") && true');
    const asked = await run('performance.getEntriesByType("resource").filter(r => r.name.endsWith("/state")).length');
    assert.equal(asked, first.moves.length + 1 >> 1, "the server is asked once for each move of White");
    await press("#from"); await text("#total", `^${count.toLocaleString("en")} puzzles`); await press("#filters [name=mine][value=solved]"); await text("#total", "^1 puzzle$"); await until("the king", 'document.querySelector("#grid .medal .k") && true');
    await press("#chips button"); await press("#find"); await run(`document.querySelector("#find").value = "lock"; document.querySelector("#find").oninput()`); await press("#found div"); await text("#chapter", "^Lock");
    const locks = await run("found.list.length"); assert.ok(locks > 0 && await run('location.hash') === "#boards?type=lock"); await press("[data-lesson]"); await text("#lesson-move", "1\\. "); await press("#lesson [data-close]");
    // A click right after a sheet was closed, before the browser has taken its step back.
    // Neither the next sheet nor the next puzzle is lost then.
    await run('document.querySelector("[data-lesson]").click()'); await until("the step of the sheet", "covered && !leaving");
    await run('leave(document.querySelector("#lesson").close()); document.querySelector("[data-lesson]").click()'); await until("the end of the step back", "!leaving"); assert.ok(await run('covered && document.querySelector("#lesson").open'));
    await run('document.querySelector("#lesson").close(); document.querySelector("#grid a").click()');
    await until("the puzzle", 'view === "solve"'); await text("#where", `1 of ${locks}`); await run("history.back()"); await until("the gallery", 'view === "boards"');
    await press("#grid a"); await until("the puzzle", 'view === "solve"'); await text("#where", `1 of ${locks}`); await run("history.back()"); await until("the gallery", 'view === "boards"');
    await press("#views a"); await until("the shelves", 'document.querySelectorAll(".shelf li").length > 70');
  });
  // What the page of before had: links to a number, progress, and puzzles made in this browser.
  await page("/puzzles#41", async ({run, text, press, until}) => {
    await text("#title", "Puzzle 41");
    await run(`localStorage.setItem("made", JSON.stringify([{id: "N1", fen: "W:Wa1,c3:Bh8", moves: ["c3-d4"], ideas: ["pull"], length: 1, locked: 0, score: 1}])); localStorage.setItem("solved", JSON.stringify([${JSON.stringify(first.fen)}])); location.hash = "#N1"; location.reload()`);
    await text("#title", "Puzzle N1"); await text("#status", "in 1 move"); await text("#count", "1");
    await press("[data-make]"); await press("#compose"); await text("#making", "[1-9][\\d,]* positions tried"); await press("#compose"); await press("#maker [data-close]");
    await until("the sheet has gone", "!covered"); await run('location.hash = "#N99"'); await until("another puzzle", `location.hash === "#${id}"`); await text("#told", "There is no puzzle N99");
  });
  // The solution, and once more: stopped, it can be played on. Then ways that lead nowhere.
  const state = `User.state(${JSON.stringify(first.fen)})`;  // 0 is not solved, 1 a man, 2 a king
  await page("/puzzles#N1?mine=own", async tools => {
    const {run, text, press, until} = tools, own = {id: "N1", fen: first.fen, moves: first.moves, types: ["big gift"], by: "octo-cat", end: first.end, length: first.moves.length + 1 >> 1};
    await run(`localStorage.setItem("made", ${JSON.stringify(JSON.stringify([own]))}); location.hash = "#N1?mine=own"; location.reload()`); await text("#title", "Puzzle N1"); await text("#where", "1 of 1"); await text("#by", "Offered by octo-cat");
    await press("#solution"); await until("the end of the solution", "given && true"); await text("#line", first.moves.at(-1)); assert.ok(await run('document.querySelector("#next").disabled'), "nothing is behind the only puzzle"); assert.equal(await run(state), 0, "a solution that was shown counts as solved");
    await press("#solution"); await text("#solution", "Stop"); await press("#solution"); await text("#status", "Your move from here"); await solve(tools, await run("moves.length")); await text("#status", "Solved!");
    assert.ok(await run('document.querySelector("#next").disabled'));
    // Once more by oneself, but with a wrong move: that is no king.
    await press("#again"); await until("the beginning", "moves.length === 0 && !over"); await astray(tools); await solve(tools); await text("#status", "Solved!"); assert.equal(await run(state), 1, "a king in spite of a wrong move");
    // A type that no puzzle of the collection has: its name and meaning, and no board.
    await run('delete Index.examples["big gift"]; delete number["big gift"]'); await run('[...document.querySelectorAll("#ideas button")].find(b => b.textContent === "Big gift").click()');
    await text("#lesson-says", "three pieces"); await until("no board", 'document.querySelector("#lesson-board").hidden && document.querySelector("#lesson-all").hidden'); await press("#lesson [data-close]");
  });
  // A game with keys alone. The board has a stop only where there is something to choose, and says what that is. The answer of the
  // computer stands in the text that a screen reader says, with the captures that nobody had to choose.
  await page("/", async ({key, tree, choose, text, run}) => {
    const at = () => run('document.activeElement.dataset.sq ?? document.activeElement.id'), stops = () => run('[...document.querySelectorAll("#board button")].filter(b => b.tabIndex === 0).length');
    const go = async goal => { for (let n = 0; ; n++) { if (await at() === goal) return n; assert.ok(n < 60, `The Tab key does not lead to ${goal}`); await key("Tab"); } };
    await text("#status", "Standard starting position"); assert.equal(await stops(), 0); await choose("#mode", "Position editor"); assert.equal(await stops(), 32); await choose("#mode", "Classical");
    await go("start"); await key("Enter"); await text("#status", "Your move"); assert.deepEqual([await at(), await stops()], ["board", 4]);
    assert.equal(await go("c3"), 2); await key("Enter"); assert.equal(await at(), "b4"); assert.equal(await go("d4"), 1);
    const told = (await tree()).filter(one => /^(group|button) /.test(one)); for (const one of ["group | Board", "button | c3, white man | true", "button | b4, move here", "button | d4, move here", "button | f4"]) assert.ok(told.includes(one), `${one} is not in ${told}`);
    await key("Escape"); assert.equal(await at(), "c3"); await key("Enter"); await go("d4"); await key("Enter"); await text("#aloud", "^Black played .* Your move"); assert.equal(await at(), "d4");
    // Black has one move here, and it leaves White one capture.
    await run('bring(async () => readText("W:Wa3,g1:Ba5"))'); await text("#told", "Board imported"); await go("g1"); await key("Enter"); await key("Enter"); await text("#aloud", "^Black played a5-b4\\. White played a3:c5\\. White wins$");
    assert.ok((await tree()).includes("status")); await choose("select.lang", "uk"); await text("#aloud", "^Хід чорних: a5-b4\\. Хід білих: a3:c5\\. ");
    // Black begins this one, so the first move is not White's.
    await run('bring(async () => readText("B:Wa1:Bh8"))'); await go("pause"); await key("Enter"); await text("#aloud", "^Хід чорних: h8-g7\\. Ваш хід");
  });
  // Lost and slow connections, an old browser, the button "back" over an open sheet, and another tab.
  await page("/puzzles", async tools => {
    const {run, text, press, until, disturb} = tools;
    await until("the index", "Index.n > 0"); await until("a turn", 'document.querySelector("#board .can") && true');
    await run("delete Array.prototype.toSpliced");
    await run(`history.pushState(null, "", "#${id}?mine=again"); route()`); await text("#where", "1 of 1");
    await run('go("#boards")'); disturb("/state", 2500); const grid = await until("a board", 'document.querySelector("#grid li:nth-child(2) a")?.hash');
    await press("#grid li:nth-child(2) a"); const began = Date.now(); await until("the puzzle", `document.querySelector("#title").textContent.endsWith(" ${grid.slice(1)}") && document.querySelector("#board .p") && new Promise(done => requestAnimationFrame(() => done(true)))`);
    assert.ok(Date.now() - began < 2000, "the page waits for the server before it shows the board"); await text("#told", "Loading"); await until("a turn", 'document.querySelector("#board .can") && true'); await until("no message", '!document.querySelector("#told").textContent');
    disturb("/state", "fail"); await press("#next"); await text("#status", "^The server cannot be reached. Please try again.$"); disturb(); await press("#retry"); await text("#status", "Find the first one"); await until("a turn", 'document.querySelector("#board .can") && true');
    const other = await run("puzzle.id"); await run("files.clear()"); disturb("/library/", "fail"); await run(`go("#${other}?mine=new")`); await text("#status", "^The server cannot be reached"); await text("#title", other); disturb(); await press("#retry"); await text("#status", "Find the first one");
    await run('go("#library")'); await until("the shelves", 'document.querySelector(".shelf li") && true'); await run('go("#boards?type=lock")'); await run('document.querySelector("#sheet").showModal(); history.back()');
    await until("the shelves without the sheet", 'location.hash === "#library" && !document.querySelector("dialog[open]")');
    const solved = await run("Index.state.filter(Boolean).length");
    await run(`{ const tab = document.createElement("iframe"); document.body.append(tab); tab.contentWindow.localStorage.setItem("solved", ${JSON.stringify(JSON.stringify([first.fen]))}); }`); await until("what the other tab solved", `Index.state.filter(Boolean).length === ${solved + 1}`);
  });
  await page("/puzzles", async ({run, text, press, until, disturb}) => {
    disturb("/library/index", "fail"); await run('location.hash = "#library"; location.reload()'); await text("#status", "^The server cannot be reached"); disturb(); await press("#retry"); await until("the shelves", 'document.querySelector(".shelf li") && true');
  });
  // Exploring asks once for each position, however many moves it has. If that fails every move says so, and coming back asks again.
  await page("/", async ({run, text, press, choose, until, disturb}) => {
    const asked = 'performance.getEntriesByType("resource").map(e => e.name.split("/").pop()).filter(name => /^(state|go|moves)$/.test(name)).join()';
    const list = async (n, form) => { const all = `[...document.querySelectorAll("#replies > button > span")].map(e => e.textContent)`; await until(`${n} moves with ${form}`, `${all}.length === ${n} && ${all}.every(text => ${form}.test(text))`); };
    await text("#status", "Standard starting position"); await choose("#players", "pp"); await press("#start"); await text("#status", "White to move");
    await press("#explore"); await list(7, /^[+-]?\d\.\d\d$/); assert.equal(await run(asked), "state,moves");
    await press("#replies .best"); await list(7, /^[+-]?\d\.\d\d$/); assert.equal(await run(asked), "state,moves,moves");
    disturb("/moves", "fail"); await press("#replies .best"); await list(await run("node.state.moves.length"), /^No answer$/); disturb();
    await press("#back"); await press("#ahead"); await list(await run("node.state.moves.length"), /^[+-]?\d\.\d\d$/);
  });
  // The lists of openings are fetched when somebody chooses a mode that has one. A list that does not come is said, and choosing again
  // brings it. While it is on its way "Random flying men" waits for it, and men that somebody places stay.
  await page("/", async ({run, text, press, choose, until, disturb}) => {
    const mode = i => run(`$("mode").selectedIndex = ${i}; $("mode").onchange()`), here = 'performance.getEntriesByType("resource").map(e => e.name.split("/").pop()).filter(name => /^(openings|women)/.test(name)).join()';
    await text("#status", "Standard starting position"); await press("#start"); await text("#status", "Your move"); await press("#new"); await mode(1); await mode(4); assert.equal(await run(here), "");
    disturb("/openings.json", "fail"); await mode(3); await text("#status", "^The list could not be loaded. Please try again.$"); assert.equal(await run('$("start").disabled'), true);
    await choose("select.lang", "uk"); await text("#status", "^Не вдалося завантажити список. Спробуйте ще раз.$"); await choose("select.lang", "ru"); await text("#status", "^Не удалось загрузить список. Попробуйте ещё раз.$");
    const late = Promise.withResolvers(); disturb("/women.json", late.promise); await mode(2); await text("#status", "^Список ещё загружается.$"); await press("#shuffle"); await choose("select.lang", "en"); await text("#status", "^The list is still loading.$"); late.resolve();
    await until("random flying men", '$("variant").selectedIndex > 0 && root === $("variant").value && root !== START'); await text("#status", "^Flying men .+ · "); disturb();
    await mode(3); assert.deepEqual(await run('[$("opening").length, root === $("opening").options[0].value, $("start").disabled]'), [780, true, false]);
    await choose("#table", "women"); assert.deepEqual(await run('[$("opening").length, root === $("opening").value]'), [149, true]);
  });
  await page("/", async ({text, move, until, run, disturb}) => {
    await text("#status", "Standard starting position"); const late = Promise.withResolvers(); disturb("/openings.json", late.promise); await run('$("mode").selectedIndex = 2; $("mode").onchange()'); await text("#status", "still loading"); await move("c3-c5"); late.resolve();
    await until("the list", '$("variant").length > 1'); assert.deepEqual(await run('[!!layout.c5, !!layout.c3, $("variant").value]'), [true, false, ""]);
  });
  // Exploring on a phone, with a finger: the board, all rows of the list and the buttons for going back and forward are in sight together.
  for (const lang of ["en", "uk", "ru"]) await page("/?lang=" + lang, async ({ask, run, text, press, choose, until, phone}) => {
    const explore = async n => { await press("#explore"); await until("the possible moves", `document.querySelectorAll("#replies > button").length === ${n}`); };
    const bring = async (fen, n) => { await run(`bring(async () => readText(${JSON.stringify(fen)}))`); await until("the position", "!busy && !exploring"); await explore(n); };
    // Whether a finger reaches each of them where it stands.
    const reached = selector => run(`[...document.querySelectorAll(${JSON.stringify(selector)})].map(e => { const r = e.getBoundingClientRect(); return r.top >= 0 && r.bottom <= innerHeight + .5 && e.contains(document.elementFromPoint(r.x + r.width / 2, r.y + r.height / 2)); }).join()`);
    const together = async (what, rows = 7) => {
      await run('scrollBy(0, document.querySelector("#replies").getBoundingClientRect().bottom - innerHeight)');
      for (const [name, selector, n] of [["the board", "#board button", 32], ["the buttons", "#steps button", 4], ["the moves", `#replies > button:nth-child(-n + ${rows + 1})`, rows]])
        assert.equal(await reached(selector), Array(n).fill(true).join(), `${name}, ${lang}, ${what}`);
    };
    const tap = async selector => {  // where it stands, without scrolling to it
      const [x, y] = await run(`(r => [r.x + r.width / 2, r.y + r.height / 2])(document.querySelector(${JSON.stringify(selector)}).getBoundingClientRect())`);
      for (const type of ["mousePressed", "mouseReleased"]) await ask("Input.dispatchMouseEvent", {type, x, y, button: "left", clickCount: 1});
    };
    // How the page is without the rule of style.css for this.
    const kept = () => run('[...["#board", "#steps"].map(s => getComputedStyle(document.querySelector(s)).position), getComputedStyle(document.documentElement).scrollPaddingTop].join(" ")'), USUAL = "relative static auto";
    const places = () => run('scrollTo(0, 0); [...document.querySelectorAll("#board, #game > *, #copy")].map(e => Math.round(e.getBoundingClientRect().top)).join()');
    await phone(390, 664); await ask("Emulation.setTouchEmulationEnabled", {enabled: true, maxTouchPoints: 1}); await until("a finger", 'typeof resume === "function" && document.readyState === "complete" && matchMedia("(pointer: coarse)").matches');
    await choose("#players", "pp"); await press("#start"); await until("the game", "node && !busy"); assert.equal(await kept(), USUAL);
    const before = await places(); await explore(7); assert.equal(await places(), before, "something moves when exploring begins");
    for (const [width, height] of [[390, 664], [360, 640], [412, 730]]) { await phone(width, height); for (const side of ["White", "Black"]) { await together(`${width} x ${height}, ${side} below`); await run('$("rotate").click()'); } }
    // A tap on a move, one on "back" and those on the board leave the page where it is.
    await phone(360, 640); await together("before a move"); const at = await run("scrollY");
    await tap("#replies > button:last-child"); await until("the move on the board", "node.parent && board.now.last === node.move && node.replies?.every(r => r.estimate)"); assert.equal(await run("scrollY"), at); await together("after a move");
    await tap("#back"); await until("the start", "!node.parent"); assert.equal(await run("scrollY"), at);
    for (const square of ["c3", "e3", "f4"]) { await tap(`#board [data-sq=${square}]`); assert.equal(await run("[document.activeElement.dataset.sq, scrollY].join()"), `${square},${at}`); }
    await until("the man on f4", "node.move === 'e3-f4' && node.replies?.every(r => r.estimate)"); await together("after a move on the board"); await tap("#back"); await until("the start again", "!node.parent");
    // A long message above the moves, and more moves than the list has rows. A row that comes into sight is not under the board.
    await bring("W:WKb6:Bc7,e7,f4,g3,b4", 2); await tap("#board [data-sq=b6]"); await tap("#board [data-sq=a5]"); await text("#status", "a5"); await together("a message", 2);
    await bring("W:WKd4,Kf4,Ke1:BKh4", 30); await together("many moves"); await press("#tall"); await until("a taller list", 'document.querySelector("#moves.tall") && true');
    for (const i of [30, 17, 16, 15, 1]) { const row = `#replies > :nth-child(${i + 1})`; await run(`document.querySelector("${row}").scrollIntoView({block: "nearest"})`); assert.equal(await reached(row), "true", `move ${i} of 30`); }
    // With letters larger by a quarter fewer moves fit, but the board and the buttons stay. Two fingers change nothing.
    await press("#tall"); await phone(288, 512); await together("zoomed", 0); await phone(360, 640); await together("before two fingers");
    await ask("Emulation.setPageScaleFactor", {pageScaleFactor: 2}); assert.deepEqual(await run('[visualViewport.scale, Math.round(document.querySelector("#board").getBoundingClientRect().top)]'), [2, 0]); await ask("Emulation.setPageScaleFactor", {pageScaleFactor: 1});
    // The board gives way while somebody types, and comes back.
    for (const field of ["#note", "#paste"]) { await run(`$("import").open = true; document.querySelector("${field}").focus()`); assert.equal(await reached(field), "true", field); assert.equal(await kept(), USUAL); await run("document.activeElement.blur()"); await together("after " + field); }
    // Sideways, in a window nearly as wide as high, and in a low one, everything is as without exploring. So it is in a wide one.
    for (const [width, height] of [[664, 390], [600, 800], [320, 480]]) { await phone(width, height); assert.equal(await kept(), USUAL, `${width} x ${height}`); }
    await phone(1280, 900); assert.equal(await kept(), "sticky static auto"); await phone(360, 640); await run('$("explore").click()'); assert.equal(await kept(), USUAL);
    // Who begins a new game while exploring sees the page as it is before a game.
    await run('$("explore").click()'); await until("the board in its place", 'getComputedStyle($("board")).position === "sticky"'); await run('$("new").click()'); assert.equal(await run('$("game").offsetHeight'), 0); assert.equal(await kept(), USUAL);
  });
  // A small phone: "Next" is seen without scrolling. "Back" closes the filters, or a type that is explained, and leaves the view as
  // it is, with what was chosen meanwhile. However they are closed, the next "back" leaves the view.
  const seen = async run => {
    const [scrolled, height, bottom, top, words] = await run('[scrollY, innerHeight, ...["bottom", "top"].map(side => document.querySelector("#next").getBoundingClientRect()[side]), document.querySelector("#status").getBoundingClientRect().bottom]');
    assert.ok(scrolled === 0 && bottom <= height && words <= top, `Next is not seen: it stands from ${top} to ${bottom}, the words end at ${words}, the screen at ${height}, scrolled by ${scrolled}`);
  };
  for (const lang of ["en", "ru"]) await page("/puzzles?lang=" + lang, async ({run, until, phone}) => {
    await phone(320, 568); await until("the index", "Index.n > 0"); await until("a turn", 'document.querySelector("#board .can") && true');
    await seen(run); await run('document.body.style.fontFamily = "DejaVu Sans"'); await seen(run);  // wide letters, where there are any
  });
  await page("/puzzles?lang=uk", async ({run, text, press, until, disturb, phone}) => {
    await phone(320, 568); await until("the index", "Index.n > 0"); await until("a turn", 'document.querySelector("#board .can") && true');
    await seen(run);
    const steps = await run("history.length"), shut = 'location.hash.startsWith("#boards") && !document.querySelector("dialog[open]") && !covered';
    await press("#from"); await press("#open-filters"); await press("#sheet [name=level]:enabled, #sheet [name=end]:enabled"); await until("a filter", "location.hash !== '#boards' && true");
    const chosen = await run("location.hash"); await run("history.back()"); await until("the filters are closed", shut); assert.equal(await run("location.hash"), chosen);
    await press("#open-filters"); await press("#show"); await until("the filters are closed", shut); assert.equal(await run("location.hash"), chosen);
    assert.equal(await run("history.length"), steps + 2, "steps are left behind");
    await run('Lesson.open("lock")'); await until("a type", 'document.querySelector("#lesson[open]") && covered'); await run("history.back()"); await until("the type is closed", shut); assert.equal(await run("location.hash"), chosen);
    await run('Lesson.open("lock")'); await until("the way to its puzzles", '!document.querySelector("#lesson-all").hidden'); await press("#lesson-all"); await until("its puzzles", 'location.hash === "#boards?type=lock" && !covered && !document.querySelector("dialog[open]")');
    await run("history.back()"); await until("the view before", `location.hash === ${JSON.stringify(chosen)}`); await run("history.back()"); await until("the puzzle", '!document.querySelector("#solve").hidden && document.querySelector("#board .can") && true');
    await run("files.clear()"); disturb("/library/", "fail"); await run('go("#53")'); await text("#status", "^Не вдається зв’язатися із сервером. Спробуйте ще раз.$"); await text("#retry", "Спробувати ще раз"); disturb(); await press("#retry"); await text("#title", "Задача 53");
  });
  await page("/online", async ({press, choose, move, text, until, run, disturb}) => {
    await press("#bot summary"); await until("a list of bots", 'document.querySelectorAll("#bot [name=bot] option").length > 8');
    // How long it thinks can be chosen, but not for the two weakest.
    const times = '!document.querySelector("#bot [name=think]").parentElement.hidden';
    await choose("#bot [name=bot]", "champion6"); assert.ok(await run(times), "no thinking time for champion 6.1"); await choose("#bot [name=think]", "1");
    await choose("#bot [name=bot]", "beginner"); assert.ok(!await run(times), "a thinking time for the Beginner"); await choose("#bot [name=side]", "W"); await press("#bot .first");
    await until("a room", 'location.pathname.startsWith("/r/")'); await text("#status", "Your move");
    await run(twoWays.replace("board", "table")); await run('table.click("b6"); table.click("a5")'); await text("#told", "Several captures end on a5"); await run("location.reload()"); await text("#status", "Your move");
    await wait(500);  // the page takes no clicks for 400 ms after it has turned, see `turned` in online.js
    // A move is sent until it arrives. An answer from before it, which was slower, changes nothing any more.
    const before = await run("JSON.stringify(room)"), both = 'document.querySelectorAll("#list button").length > 1';
    disturb("/online/act", "fail"); await move("c3-b4"); await text("#net", "trying again"); disturb(); await until("the answer of the bot", both); await run(`take(${before})`); assert.ok(await run(both), "an old answer takes back the moves");
  });
  // A friend begins, gets an answer and goes. After three minutes the page offers the win.
  const friend = {token: "f".repeat(32)}, {code} = await service.act({...friend, act: "create", side: "W", private: true}, "a friend");
  await page("/r/" + code, async ({press, move, text}) => {
    await press("#invite .first"); await text("#status", "^Your opponent"); await service.act({...friend, act: "move", code, ply: 0, move: "c3-b4"}, "a friend"); await text("#status", "^Your move"); await move("f6-g5"); await text("#status", "^Your opponent");
    later = 4 * 60_000; await text("#yes", "Claim the win"); await wait(500);  // a button that has just changed takes no press, see `dealt` in online.js
    await press("#yes"); await text("#status", "You win!");
  });
  // A game goes from Play to the analysis and back. There the engine runs in the browser: it finds the only winning move, which looked bad at
  // first, and says so; and nobody asks the server for a move.
  const boyko = '[FEN "W:Wa1,a3,a5,c1,e3,f4,g3,h2,g1:Ba7,b8,c7,e7,g7,h8,h6,d2"] 1. g1-f2 d2-e1 {a note} 2. f4-g5 (2. e3-d4) 2... h6:f4:d2 3. c1:e3 *';
  await page("/#game=" + encodeURIComponent(boyko), async ({press, text, until, run, key, phone}) => {
    const asked = () => run('performance.getEntriesByType("resource").filter(r => /\\/(state|go|moves|line)$/.test(r.name)).length');
    await until("the game", `${played}.includes("c1:e3")`); await press("#list .mv:nth-of-type(2)"); await until("the place", `${here}.startsWith("d2-e1")`);
    const before = await run('writeGame(root, first())'); await press("#analyse"); await until("the other page", 'location.pathname === "/analysis" && typeof node === "object" && node && path(node).length === 2');
    await text("#verdict", "c1-b2!!"); await text("#why", "The only move that wins.*men and takes"); await text("#news", "it looked worse"); await text("#lines", "f4-g5\\?\\?.*Gives away the win: c1-b2!! was winning");
    await press("#go"); await text("#go", "Go on"); const depth = await run("knowledge(node).nodes"); await press("#go"); await until("more", `knowledge(node).nodes > ${depth}`);
    // Along the line and back: the game waits. Then the line is kept as a variation.
    await press("#lines .line .mv"); await text("#where", "move 1 of"); await press("#ahead"); await text("#where", "move 2 of"); assert.equal(await run("path(node).length"), 2); await press("#keepline"); await key("Escape"); assert.ok(await run("!walk"));
    await phone(390, 844); await until("a page as wide as the phone", "document.documentElement.scrollWidth === 390");
    assert.equal(await asked(), 0, "the analysis asks the server");
    await press("nav a[href='/']"); await until("the game again", `location.pathname === "/" && ${played}.includes("c1:e3") && ${played}.includes("c1-b2")`); assert.ok(await run(`${here}.startsWith("d2-e1")`));
    const after = await run('writeGame(root, first())'); for (const part of ["a note", "e3-d4", "f4-g5"]) assert.ok(before.includes(part) && after.includes(part), part);
  });
  // Everything on the way to the end of a game: Black wins with Black to move, a position that is solved at once shows its answer, and Enter
  // plays the best move to the last one. Then all of the game is looked through, comes to an end, and the page says who has won.
  await page("/analysis#fen=B:Wa1:Bh8,f8", async ({text, until, run, key}) => {
    await text("#verdict", "^Black wins in \\d+ moves? 1…"); assert.equal(await run('$("value").style.getPropertyValue("--white")'), "0");
    for (let i = 0; !await run("ended(node)"); i++) { assert.ok(i < 30); await until("an answer", '!!document.querySelector("#verdict .chip")'); await key("Enter"); }
    await text("#verdict", "^Black wins$"); await run('$("go").click()'); await text("#go", "Finished"); await text("#speed", "The whole game is analysed"); assert.equal(await run("game.on"), false); assert.ok(!await run('document.querySelector("#graph .none").getAttribute("d")'));
    assert.ok(await run('getComputedStyle($("lines")).display === "none" && $("tale").open'));
  });
  await page("/analysis#fen=W:WKg1,Kh2:BKd4", async ({text, until, run, disturb, ask}) => {
    await text("#verdict", "^White wins"); await text("#go", "Solved"); assert.ok(await run('knowledge(node).depth < 6 && document.querySelectorAll("#lines .mv").length > 1'));
    // What was found is still there when the page is loaded again, also when no engine comes.
    await run('$("paste").value = "1. c3-d4", $("bring").click()'); await until("a depth", "knowledge(node).depth >= 14"); await run("analyse(false)"); const depth = await run("knowledge(node).depth");
    disturb("explorer", "fail"); await run("window.stale = true"); await ask("Page.reload"); await until("the page again", '!window.stale && document.readyState === "complete" && typeof node === "object" && path(node).length === 1'); assert.equal(await run("knowledge(node).depth"), depth);
    disturb();
    // While the tab is hidden the engine rests.
    const hide = on => run(`Object.defineProperty(document, "hidden", {value: ${on}, configurable: true}); document.dispatchEvent(new Event("visibilitychange"))`);
    await run("analyse(true)"); await until("the engine", "engine.busy"); await hide(true); assert.equal(await run("engine.busy"), false); await hide(false); assert.equal(await run("engine.busy"), true);
  });
  // A finished game from elsewhere is looked through at once.
  await page("/analysis", async ({text, run, until}) => {
    await until("the page", 'typeof bring === "function" && !!node'); await run('$("paste").value = \'[FEN "W:Wa1,c1:Ba3,h8"] 1. c1-b2 a3:c1 2. a1-b2 c1:a3 0-2\', $("bring").click()'); await text("#verdict", "^Black wins"); await text("#speed", "Round|whole game"); await text("#go", "Finished"); await text("#story", "turned|turning");
  });
  // The browser's own way back and forward: it shows a page as it was left, and that page takes what the other one has written meanwhile.
  await page("/#game=" + encodeURIComponent("1. c3-d4 d6-c5 2. b2-c3"), async ({press, until, run, ask}) => {
    const step = async by => { const {entries, currentIndex} = await ask("Page.getNavigationHistory"); await ask("Page.navigateToHistoryEntry", {entryId: entries[currentIndex + by].id}); };
    const on = path => until(path, `location.pathname === "${path}" && document.readyState === "complete" && typeof node === "object" && !!node`), note = text => run(`$("note").value = "${text}", $("note").dispatchEvent(new Event("input"))`), says = text => until(text, `node?.comment === "${text}"`);
    await until("the game", 'node?.move === "b2-c3"'); await press("#analyse"); await on("/analysis"); await note("one");
    await step(-1); await on("/"); await says("one"); await note("two");
    await step(1); await on("/analysis"); await says("two"); await note("three");
    await step(-1); await on("/"); await says("three"); await wait(400); await press("#analyse"); await on("/analysis"); await says("three");
    // A game that goes on in Play is not replaced without a question.
    await run('$("example").querySelector("button").onclick()'); await press("#playhere"); await until("a question", '!$("asks").hidden && location.pathname === "/analysis"'); await press("#stay"); await press("#playhere"); await press("#replace"); await on("/"); await until("the example", 'node.move === "d2-e1"');
  });
  // Without storage the game goes along in the address, there and back.
  await page("/analysis", async ({run, until, press, ask}) => {
    await ask("Page.addScriptToEvaluateOnNewDocument", {source: 'Storage.prototype.setItem = () => { throw new DOMException("full", "QuotaExceededError"); };'}); await run("window.stale = true"); await ask("Page.reload");
    await until("the page", '!window.stale && typeof bring === "function" && !!node'); await run('$("paste").value = "1. c3-d4 d6-c5 2. b2-c3 f6-g5", $("bring").click(), go(node.parent)');
    await press("#playhere"); await until("Play", 'location.pathname === "/" && typeof node === "object" && node?.move === "b2-c3"');
  });
  // No page is wider than its screen, in any language, and what is under the pointer stays there. A cut line opens to its end. On a phone the
  // chain that somebody follows stands in the panel, with the other moves of the position when he stops there.
  for (const lang of ["en", "uk", "ru"]) await page("/analysis?lang=" + lang, async ({run, until, press, phone, ask}) => {
    const fits = async what => { for (const width of [320, 360, 390]) { await phone(width, 740); await wait(100); assert.equal(await run("document.documentElement.scrollWidth"), width, `${what} in ${lang} at ${width}`); } };
    await until("the page", 'typeof bring === "function" && !!node'); await fits("the empty page"); await ask("Emulation.setDeviceMetricsOverride", {width: 1024, height: 768, deviceScaleFactor: 1, mobile: false}); await until("the example", '!$("sample").hidden'); await press("#sample");
    await until("a depth", "knowledge(node).depth >= 6"); await run('window.tops = new Set(), (function look() { tops.add(Math.round($("lines").getBoundingClientRect().top)); requestAnimationFrame(look); })()');
    await until("the sign", '$("verdict").textContent.includes("c1-b2!!")'); assert.equal(await run("tops.size"), 1, "the lines jump: " + await run('[...tops].join()'));
    const whole = 'document.querySelector("#lines .told .chain")'; assert.ok(await run(`${whole}.scrollHeight > ${whole}.clientHeight + 4`)); await press("#lines .told .unfold"); assert.ok(await run(`${whole}.scrollHeight <= ${whole}.clientHeight + 4 && ${whole}.querySelectorAll(".mv").length > 9`));
    await fits("the lines"); await run('document.querySelector("#lines .line .mv").click()'); await fits("the walk"); assert.ok(await run('$("trail").querySelectorAll(".mv").length > 9 && $("trail").getBoundingClientRect().bottom < innerHeight'));
    // The bar and the words are those of the line on the board.
    await run('stroll("f4-g5", 0)'); assert.match(await run('$("verdict").textContent'), /f4-g5\?\?/); assert.ok(Math.abs(await run('$("value").style.getPropertyValue("--white")') - .5) < .2);
    await until("other moves", '$("others").querySelector(".mv")'); await run("stride(4)"); await until("three of them", '$("others").querySelectorAll(".mv").length === 3'); const other = await run('$("others").querySelector(".mv:not([aria-current])").firstChild.textContent');
    await run('$("others").querySelector(".mv:not([aria-current])").click()'); assert.deepEqual(await run("[walk.k, walk.chain[5], path(node).length]"), [5, other, 2]);
    await run("leave()"); await until("the first position again", "engine.n === node && engine.busy");
  });
  // A link with a position begins by itself. When the engine cannot be fetched the page says so, and tries again.
  await page("/analysis", async ({text, until, run, press, disturb}) => {
    await until("the page", 'typeof node === "object" && node'); disturb("champion", "fail"); await run('location.hash = "#fen=W:Wa1,c1,g3:Bb8,h8,f6"');
    if (await until("an end", '$("answer").classList.contains("bad") ? "bad" : knowledge(node).depth > 8 && "good"') === "bad") { await text("#why", "The server cannot be reached"); disturb(); await press("#retry"); }
    await until("the analysis", "knowledge(node).depth > 8");
  });
  // The analysis works in a browser, too: check-explorer.mjs has more of it. The first question comes before the files are there.
  for (const query of ["?table=16", "?table=16&slices&plain"]) await page("/", async ({run, until}) => {
    await run(`globalThis.said = []; globalThis.explorer = new Worker("/explorer.js${query}"); explorer.onmessage = ({data}) => said.push(data);
      explorer.postMessage({type: "analyse", id: 1, fen: "W:Wa1,a3,a5,c1,e3,f4,g3,h2,g1:Ba7,b8,c7,e7,g7,h8,h6,d2", moves: ["g1-f2", "d2-e1"], lines: 3})`);
    await until("the winning move", 'said.some(m => m.type === "info" && m.lines.length === 3 && m.lines[0].move === "c1-b2" && m.lines[0].score > 100)');
    await run('explorer.postMessage({type: "stop"})'); await until("a stop", 'said.at(-1).done === "stopped"');
    assert.deepEqual(await run('said.filter(m => m.type === "error")'), []); await run("explorer.terminate()");
  });
  console.log(`Passed a game against the computer with a GIF, puzzles, their library, the composer, the analysis and a game against a bot, in ${((Date.now() - began) / 1000).toFixed(0)} s.`);
} finally {
  browser.removeAllListeners("exit");
  const gone = new Promise(done => browser.once("exit", done)); tell("Browser.close").catch(() => {}); setTimeout(() => browser.kill("SIGKILL"), 5000).unref(); await gone;
  rmSync(profile, {recursive: true, force: true, maxRetries: 5});
  server.closeAllConnections(); server.close();
}
