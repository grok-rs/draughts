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
  let trouble = null;  // [part of an address, "fail" or how many ms its answer comes late]
  hear = (method, params) => {
    if (method === "Runtime.exceptionThrown") wrong.push(params.exceptionDetails.exception?.description ?? params.exceptionDetails.text);
    if (method === "Runtime.consoleAPICalled" && ["error", "warning", "assert"].includes(params.type)) wrong.push(params.args.map(a => a.value ?? a.description).join(" "));
    if (method === "Log.entryAdded" && params.entry.level === "error" && params.entry.url !== base + "/favicon.ico" && !(trouble && params.entry.url?.includes(trouble[0]))) wrong.push(params.entry.text + " " + (params.entry.url ?? ""));
    if (method !== "Fetch.requestPaused") return;
    const {requestId, request: {url}} = params, ours = url.startsWith(base) || url.startsWith("blob:") || url.startsWith("data:");
    if (!ours && !url.endsWith("/growth.json") && !url.endsWith("/status.json")) wrong.push("The page asks for " + url);
    const [, how] = trouble && url.includes(trouble[0]) ? trouble : [];
    if (how === "fail") return ask("Fetch.failRequest", {requestId, errorReason: "ConnectionFailed"}).catch(() => {});
    if (how) return setTimeout(() => ask("Fetch.continueRequest", {requestId}).catch(() => {}), how);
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
    const phone = (width, height) => ask("Emulation.setDeviceMetricsOverride", {width, height, deviceScaleFactor: 2, mobile: true});
    await test({run, until, press, choose, move, text, phone, disturb: (...what) => { trouble = what.length ? what : null; }});
    assert.deepEqual(wrong, [], "the browser complains");
  } catch (error) { error.message = `${path}: ${error.message}${wrong.length ? "\n" + wrong.join("\n") : ""}`; throw error; }
  await tell("Target.disposeBrowserContext", {browserContextId});
}

try {
  const began = Date.now(), shown = new Map([["/", "#board .p"], ["/online", "#best"], ["/puzzles", "#strip a"], ["/puzzles#library", ".shelf li"], ["/growth", "#plot svg"]]);
  for (const [path, sign] of shown) for (const lang of ["en", "uk", "ru"]) await page(path.replace(/(?=#|$)/, `?lang=${lang}`), async ({until}) => {
    await until("the page is drawn", `document.readyState === "complete" && document.querySelector(${JSON.stringify(sign)}) && true`);
    assert.equal(await until("a language", "document.documentElement.lang"), lang);
  });
  console.log(`Passed ${shown.size} views in three languages.`);

  // Whoever changes nothing gets the first answer from the opening book. The computer begins here, so no capture can follow at once.
  await page("/", async ({press, choose, text}) => {
    await text("#status", "Standard starting position"); await choose("#side", "B"); await press("#start"); await text("#status", "Your move"); await text("#score", "Opening book");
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
    await run('Storage.prototype.setItem = () => { throw new Error("full"); }'); await again(); await setup();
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
  await page("/puzzles", async tools => {
    const {press, move, text, until, run} = tools;
    await text("#status", "Find the first one"); assert.equal(await run("location.hash"), "#" + id);
    const wrong = await until("a wrong move", `board.now.legal.find(m => m.slice(0, 2) + m.slice(-2) !== ${JSON.stringify(first.moves[0].slice(0, 2) + first.moves[0].slice(-2))})`);
    await move(wrong); await text("#status", "does not win: Black answers"); await until("the turn of White again", 'moves.length === 0 && document.querySelector("#board .can") && true');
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
  await page("/puzzles#N1?mine=own", async tools => {
    const {run, text, press, until} = tools, own = {id: "N1", fen: first.fen, moves: first.moves, types: ["big gift"], end: first.end, length: first.moves.length + 1 >> 1};
    await run(`localStorage.setItem("made", ${JSON.stringify(JSON.stringify([own]))}); location.hash = "#N1?mine=own"; location.reload()`); await text("#title", "Puzzle N1"); await text("#where", "1 of 1");
    await press("#solution"); await until("the end of the solution", "given && true"); await text("#line", first.moves.at(-1)); assert.ok(await run('document.querySelector("#next").disabled'), "nothing is behind the only puzzle");
    await press("#solution"); await text("#solution", "Stop"); await press("#solution"); await text("#status", "Your move from here"); await solve(tools, await run("moves.length")); await text("#status", "Solved!");
    assert.ok(await run('document.querySelector("#next").disabled'));
    // A type that no puzzle of the collection has: its name and meaning, and no board.
    await run('delete Index.examples["big gift"]; delete number["big gift"]'); await run('[...document.querySelectorAll("#ideas button")].find(b => b.textContent === "Big gift").click()');
    await text("#lesson-says", "three pieces"); await until("no board", 'document.querySelector("#lesson-board").hidden && document.querySelector("#lesson-all").hidden'); await press("#lesson [data-close]");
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
  await page("/online", async ({press, choose, move, text, until, run}) => {
    await press("#bot summary"); await until("a list of bots", 'document.querySelectorAll("#bot [name=bot] option").length > 8');
    await choose("#bot [name=bot]", "beginner"); await choose("#bot [name=side]", "W"); await press("#bot .first");
    await until("a room", 'location.pathname.startsWith("/r/")'); await text("#status", "Your move");
    await run(twoWays.replace("board", "table")); await run('table.click("b6"); table.click("a5")'); await text("#told", "Several captures end on a5"); await run("location.reload()"); await text("#status", "Your move");
    await wait(500);  // the page takes no clicks for 400 ms after it has turned, see `turned` in online.js
    await move("c3-b4"); await until("the answer of the bot", 'document.querySelectorAll("#list button").length > 1');
  });
  console.log(`Passed a game against the computer with a GIF, puzzles, their library, the composer and a game against a bot, in ${((Date.now() - began) / 1000).toFixed(0)} s.`);
} finally {
  browser.removeAllListeners("exit");
  const gone = new Promise(done => browser.once("exit", done)); tell("Browser.close").catch(() => {}); setTimeout(() => browser.kill("SIGKILL"), 5000).unref(); await gone;
  rmSync(profile, {recursive: true, force: true, maxRetries: 5});
  server.closeAllConnections(); server.close();
}
