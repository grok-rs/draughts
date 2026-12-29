// Games between people: the lobby at /online and a room at /r/CODE. ONLINE.md says how the page and the server talk.
// Names come from strangers, so they only ever become text, never HTML.
const $ = id => document.getElementById(id), SECOND = 1000, MINUTE = 60 * SECOND, HOUR = 60 * MINUTE, AWAY = 90 * SECOND;
const other = {W: "B", B: "W"}, color = {W: "White", B: "Black"}, seat = {W: "white", B: "black"};
const main = document.querySelector("main"), wait = ms => new Promise(done => setTimeout(done, ms));
const pace = clock => clock ? clock.base / 60 + "+" + clock.inc : T("No clock");
const paceInWords = clock => clock ? T("{n} minutes + {s} s a move", {n: clock.base / 60, s: clock.inc}) : T("no clock");
const minutes = ms => { const s = Math.max(0, Math.ceil(ms / SECOND)); return Math.floor(s / 60) + ":" + String(s % 60).padStart(2, "0"); };

// An element with text or other elements in it.
function make(tag, about, ...inside) {
  const element = Object.assign(document.createElement(tag), about);
  element.append(...inside.filter(x => x || x === 0));
  return element;
}
// Writes only what is new, so that a screen reader does not say everything again.
const put = (element, text) => { if (element && element.textContent !== text) element.textContent = text; };

// What this browser keeps. Where it may keep nothing, everything works until the page is closed.
const kept = {};
const recall = key => { try { return localStorage.getItem("online." + key) ?? kept[key] ?? null; } catch { return kept[key] ?? null; } };
const keep = (key, value) => { kept[key] = value; try { localStorage.setItem("online." + key, value); } catch {} };

// The token is read again every time: another tab may have made it at the same moment.
function token() {
  if (!/^[0-9a-f]{32}$/.test(recall("token")))
    keep("token", Array.from(crypto.getRandomValues(new Uint8Array(16)), b => b.toString(16).padStart(2, "0")).join(""));
  return recall("token");
}
const me = {id: "", name: "", rooms: []};
async function whoAmI() {
  const all = await crypto.subtle?.digest("SHA-256", new TextEncoder().encode(token()));
  if (all) me.id = Array.from(new Uint8Array(all).slice(0, 12), b => b.toString(16).padStart(2, "0")).join("");
}

// Talking to the server. An error that the server explains has `told`; the others are a lost connection.
async function send(path, body) {
  const how = body && {method: "POST", headers: {"Content-Type": "application/json"}, body: JSON.stringify(body)};
  const answer = await fetch(path, {...how, signal: within(15 * SECOND)});
  const said = await answer.json().catch(() => null);
  if (answer.ok && said) return said;
  const busy = answer.status === 429, text = T(said?.error || (busy ? "That was too much at once. Please wait a minute." : "The server does not answer."));
  throw Object.assign(new Error(text), {status: answer.status, off: said?.off, rests: said?.rests, code: said?.code, told: busy || !!said?.error && (answer.status < 500 || !!said.rests)});
}
const act = (what, more) => send("/online/act", {token: token(), act: what, ...more});

// How far the clock of the server is ahead of this one. An answer may have waited in a cache, so of the last ones the
// largest difference is the right one.
const ahead = [];
const hear = now => { if (now) { ahead.push(now - Date.now()); if (ahead.length > 20) ahead.shift(); } };
const serverNow = () => Date.now() + (ahead.length ? Math.max(...ahead) : 0);

// Messages at the lower edge, where they move nothing.
let telling;
function tell(text) {
  $("told").textContent = text; clearTimeout(telling);
  telling = setTimeout(() => { $("told").textContent = ""; }, 3000 + 60 * text.length);
}
const problem = err => tell(err.told || err.off ? err.message : T("No connection. Please try again."));

// One thing at a time: a second press of the same button, or of another one, does nothing until there is an answer.
let working = false;
async function doing(task) {
  if (working) return;
  const at = visit;
  working = true; main.classList.add("working");
  try { await task(); } catch (err) { if (at === visit) problem(err); }
  working = false; main.classList.remove("working");
}

async function copy(text, done) {
  try { await navigator.clipboard.writeText(text); }
  catch {
    const field = make("textarea", {value: text}), now = document.activeElement;
    document.body.append(field); field.select();
    const copied = document.execCommand("copy");
    field.remove(); now?.focus();
    if (!copied) return tell(T("The browser did not allow copying."));
  }
  tell(done);
}


// The page and its rhythm.

let visit = 0;        // goes up with every change of the page; what was asked before is then dropped
let where = "";       // "lobby", "room" or "notice"
let hall = null;      // the last answer about the lobby
let room = null;      // the last answer about the room
let code = "";        // of the room
let timer, beats = 0, failed = 0, trouble = "", greeted = 0, touched = Date.now();

// The title of the page. A game of one's own elsewhere that waits comes first: the tab may be behind others.
let title = "", calls = "";
function entitle(text = title) { title = text; const now = calls || title; if (document.title !== now) document.title = now; }

function arrive(first) {
  visit++; clearTimeout(timer); failed = 0; put($("net"), "");
  code = /^\/r\/([^/]+)/.exec(location.pathname)?.[1].toUpperCase() || "";
  lay(code ? "room" : "lobby");
  if ($("card").open) $("card").close();
  if (code) openRoom(first); else { openLobby(); greet(); }  // in a room it is said with the first answer, see `take`
  beat();
}
function lay(what) {
  where = what; room = null;
  main.replaceChildren($("t-" + what).content.cloneNode(true)); main.className = what;
  entitle(T("Play online: Russian draughts"));
  back();
}
function go(path, first) {
  history.pushState(null, "", path); arrive(first);
  const goal = where === "lobby" && /^#(bot|create)$/.test(location.hash) && $(location.hash.slice(1));
  if (goal) { goal.scrollIntoView({block: "nearest"}); goal.querySelector("summary").focus({preventScroll: true}); } else { scrollTo(0, 0); main.focus({preventScroll: true}); }
  turned = Date.now();
}
// The second half of a double click must not press what the new page has in that place.
let turned = 0;
main.addEventListener("click", e => { if (e.detail && Date.now() - turned < 400) { e.preventDefault(); e.stopPropagation(); } }, true);
const enter = r => go("/r/" + r.code, r.v && r);
function notice(title, text, ...ways) {
  visit++; clearTimeout(timer); lay("notice");
  $("title").textContent = title; $("text").textContent = text;
  $("ways").append(...ways.map(([name, href]) => make("a", {className: "button", href}, name)));
}

// Asks for news, and again after a while. Only the last call goes on, so it can be called at any time.
async function beat() {
  clearTimeout(timer);
  const mine = ++beats, at = visit;
  try {
    if (where === "lobby") {
      const answer = await send("/online/lobby");
      if (at !== visit) return;
      hear(answer.now); hall = answer; drawLobby();
    } else {
      const answer = await send("/online/room?code=" + encodeURIComponent(code));
      if (at !== visit) return;
      take(answer);
    }
    failed = 0;
  } catch (err) {
    if (at !== visit) return;
    if (err.rests) return notice(T("Online play rests until tomorrow"), err.message, [T("Play the computer"), "/"], [T("Solve puzzles"), "/puzzles"]);
    if (err.off) return notice(T("Online play is not switched on yet"), T("Everything else is ready for you."), [T("Play the computer"), "/"], [T("Solve puzzles"), "/puzzles"]);
    if (err.status === 404 && where === "room") return notice(T("There is no such room"), T("It ended some time ago, the invitation has run out, or a letter is missing in the link."), [T("Play somebody else"), "/online"], [T("Play the computer"), "/"]);
    failed++; trouble = err.told ? err.message : "";
  }
  if (mine === beats && at === visit) later();
}
function later() {
  clearTimeout(timer);
  put($("net"), failed ? trouble || T("Connection lost, trying again") : "");
  const next = rest(), most = failed ? Math.max(next, Math.min(15 * SECOND, next * 2 ** failed)) : next;
  if (most < Infinity) timer = setTimeout(beat, most);
}
// How long until the next question. Requests cost, so nobody asks for what nobody looks at.
function rest() {
  const hidden = document.hidden, idle = Date.now() - touched;
  if (where === "lobby") return hidden ? Infinity : idle > 30 * MINUTE ? MINUTE : idle > 5 * MINUTE ? 15 * SECOND : 5 * SECOND;
  if (!room) return 2 * SECOND;
  const mine = side(), quiet = serverNow() - (room.turnAt || room.created);
  if (room.state === "finished") {
    const gone = Date.now() - over;
    return hidden || gone > 15 * MINUTE ? Infinity : gone > 2 * MINUTE ? 15 * SECOND : 2 * SECOND;
  }
  if (hidden) return !mine ? Infinity : quiet > 30 * MINUTE ? MINUTE : 15 * SECOND;
  if (room.state === "open") return 3 * SECOND;
  if (!mine) return quiet > 10 * MINUTE ? 15 * SECOND : 2 * SECOND;
  if (room[seat[other[mine]]].bot) return 15 * SECOND;  // its moves come as answers to "think", see `nudge`
  if (room.fen[0] === mine) return quiet > 30 * MINUTE ? 15 * SECOND : 5 * SECOND;
  return quiet < MINUTE ? SECOND : quiet < 5 * MINUTE ? 2 * SECOND : 4 * SECOND;
}

// Tells the server that somebody is here, and hears which games of one's own go on.
async function greet() {
  const at = visit, name = recall("name") || "", mine = where === "room" && side(), playing = room?.state === "playing";
  greeted = Date.now();
  const place = !playing ? "lobby" : !mine ? "watching" : room[seat[other[mine]]].bot ? "bot" : room.private ? "private" : "playing";
  try {
    const answer = await act("hello", {name, where: place, ...(where === "room" && {code}), ...(elsewhere().length && {rooms: true})});
    const stranger = me.id !== answer.id;
    me.id = answer.id; me.name = answer.name;
    if (answer.rooms) {
      const old = me.rooms;
      me.rooms = answer.rooms;
      // A friend has come, or it is one's turn there.
      if (elsewhere().some(r => calling(r) && old.some(o => o.code === r.code && !myMove(o)))) knock();
    }
    if (at !== visit) return;
    if (stranger && room) draw();
    if ($("name")) $("name").placeholder = called(answer);
    back();
  } catch {}  // the questions for news say when the connection is lost
}
// Rooms of one's own that go on on another page: whoever waits for a friend may play a bot meanwhile, and hears of him there.
const elsewhere = () => me.rooms.filter(r => r.code !== code), myMove = r => r.state === "playing" && r[seat[r.fen[0]]]?.id === me.id;
const withBot = r => !!(r.white?.bot || r.black?.bot), calling = r => myMove(r) && !withBot(r);
setInterval(() => {
  const soon = !document.hidden && elsewhere().some(r => !withBot(r) && (r.state === "playing" || serverNow() - r.created < 10 * MINUTE));
  if (where === "notice" || Date.now() - greeted < (soon ? 10 : 30) * SECOND) return;
  const own = where === "room" && side() && room.state !== "finished", gone = where === "room" && room?.state === "finished" && Date.now() - over > 15 * MINUTE;
  if (own || !gone && !document.hidden && Date.now() - touched < 5 * MINUTE) greet();
}, SECOND);

const wake = () => { if (where !== "notice") { beat(); if (Date.now() - greeted > 15 * SECOND) greet(); } };
document.addEventListener("visibilitychange", () => {
  if (!document.hidden) { touched = Date.now(); awake(); wake(); } else if (rest() === Infinity) clearTimeout(timer);
});
addEventListener("online", wake);
addEventListener("pageshow", e => { if (e.persisted) wake(); });
for (const what of ["pointermove", "pointerdown", "keydown", "scroll"]) addEventListener(what, () => {
  const slept = Date.now() - touched > 5 * MINUTE;
  touched = Date.now();
  if (slept && where === "lobby") wake();
}, {passive: true});
addEventListener("popstate", () => arrive());
document.addEventListener("click", e => {
  const a = e.target.closest("a");
  if (!a || e.button || e.ctrlKey || e.metaKey || e.shiftKey || e.altKey || a.origin !== location.origin || !/^\/(online$|r\/)/.test(a.pathname)) return;
  e.preventDefault(); $("card").close(); go(a.pathname);
});

// The way back to a game of one's own that goes on elsewhere.
function back() {
  // In the lobby its own lists may know more than the last greeting; elsewhere they are old.
  const {open = [], live = [], recent = []} = where === "lobby" && hall || {}, news = new Map([...open, ...live].map(r => [r.code, r])), ended = new Set(recent.map(r => r.code));
  const newest = r => { const n = news.get(r.code); return n && ((n.state === "playing") - (r.state === "playing") || n.count - r.count) >= 0 ? n : r; };
  const mine = where === "notice" ? [] : elsewhere().map(newest).filter(r => !ended.has(r.code));
  // People come first: a bot can wait.
  const r = mine.find(calling) || mine.find(r => r.state === "playing" && !withBot(r)) || mine.find(r => r.state === "open") || mine.find(myMove) || mine[0], foe = r && (r.white?.id === me.id ? r.black : r.white);
  calls = r && calling(r) ? T("● {name} waits for your move", {name: named(foe)}) : ""; entitle();
  $("mygame").hidden = !r;
  if (!r) return;
  const [text, link] = $("mygame").children;
  put(text, r.state === "open" ? T(r.private ? "Your room waits for your friend." : "Your room is open.")
    : T(!myMove(r) ? "Your game with {name} goes on." : r.count < 2 ? "{name} has come and waits for your move." : "{name} waits for your move.", {name: named(foe)}));
  link.href = "/r/" + r.code; put(link, T(r.state === "open" ? "Open it" : "Go back"));
}

// Tells the server the name in the field, if it is a new one. The server leaves out signs that a name cannot have.
async function introduce() {
  const typed = $("name").value.trim().replace(/\s+/g, " "), own = me.name || recall("name") || "", name = typed === called({name: own}) ? own : typed;
  if (me.id && me.name && (name ? name === me.name : !recall("name"))) return;
  const answer = await act("hello", {name, where: "lobby", ...(code && {code})});
  keep("name", name && answer.name); me.id = answer.id; me.name = answer.name;
  if (!name || name === answer.name) return;
  if ($("name")) $("name").value = called(answer);
  tell(T("You play as “{name}”.", {name: called(answer)}));
}
function nameField() {
  $("name").value = called({name: recall("name") || ""}); $("name").placeholder = called(me) || T("Guest");
  $("name").onchange = () => introduce().catch(() => {});
}
const tag = p => "#" + p.id.slice(0, 4);
// A name as the page shows it. The server gives some in English: those of the bots, of guests and of whoever has gone.
const called = p => p.bot || p.id === null ? T(p.name) : p.name.replace(/^Guest (\d{4})$/, (all, number) => T("Guest {number}", {number}));
// A name inside a sentence. The two signs around it keep one that is written from right to left in its place.
const named = p => p ? `\u2068${called(p)}\u2069` : "…";
// A name that opens a card about the player. `twins` are others nearby: with the same name both get a tag.
function person(p, twins = []) {
  if (!p) return make("span", {className: "who none"}, T("Free place"));
  const same = !p.bot && p.id && twins.some(t => t && t.id !== p.id && t.name === p.name);
  const inside = [make("bdi", {}, called(p)), p.bot && make("small", {}, T("bot")), same && make("small", {}, tag(p))];
  return p.bot || !p.id ? make("span", {className: "who"}, ...inside) : make("button", {type: "button", className: "who", onclick: () => card(p)}, ...inside);
}
const twoBots = r => r.white?.bot && r.black?.bot && T("Two bots");
// Two names in one line. Where there is no room for both, the longer one is cut. Of two bots the line below tells.
function pair(a, b, between = "–") {
  const names = [person(a, [b]), person(b, [a])];
  if (a?.bot && b?.bot) for (const el of names) el.querySelector("small").remove();
  for (const el of names) if (el.textContent.length > 9) { el.style.flexShrink = el.textContent.length ** 2; el.style.minWidth = "4em"; } else el.style.flexShrink = 0;
  return make("span", {className: "pair"}, names[0], make("span", {}, between), names[1]);
}
const tally = (p, short) => T(short ? "{won} won, {drawn} drawn, {lost} lost##short" : "{won} won, {drawn} drawn, {lost} lost", {won: String(p.won || 0), drawn: String(p.drawn || 0), lost: String(p.lost || 0)});
const sum = p => p ? p.won + p.drawn + p.lost : 0;

function record(p) {
  return [p.games ? T("Rating {rating}. {n} rated {n|game|games}: {results}.", {rating: String(Math.round(p.rating)), n: p.games, results: tally(p)}) : T("No rated games yet."), p.streak > 1 && T("{n} wins in a row.", {n: p.streak}),
    sum(p.friends) && T("Without rating: {results}.", {results: tally(p.friends)}), sum(p.bots) && T("Against bots: {results}.", {results: tally(p.bots)})].filter(Boolean).join(" ");
}
async function card(p) {
  $("cardname").replaceChildren(make("bdi", {}, called(p)), make("small", {}, tag(p)));
  $("cardabout").textContent = T("One moment…"); $("cardgames").replaceChildren();
  if (!$("card").open) $("card").showModal();
  try {
    const about = await send("/online/player?id=" + encodeURIComponent(p.id));
    if (!$("cardname").textContent.endsWith(tag(p))) return;
    $("cardabout").textContent = record(about);
    const now = (hall?.live || []).filter(r => where === "lobby" && [r.white?.id, r.black?.id].includes(p.id));
    fill($("cardgames"), [...now, ...about.recent], r => r.state ? playing(r) : finished(r), T("No finished public games yet."));
  } catch (err) { $("cardabout").textContent = T(err.status === 404 ? "Nothing is known about this player." : "No connection. Please try again."); }
}
$("shut").onclick = () => $("card").close();
$("card").onclick = e => { if (e.target === $("card")) $("card").close(); };  // beside the card


// The lobby.

// Puts rows into a list and leaves alone those that say the same, so that no press and no focus is lost.
function fill(box, items, row, empty) {
  const old = new Map([...box.children].map(el => [el.dataset.key, el]));
  const rows = items.map(item => {
    const said = JSON.stringify(item), key = item.id ?? item.code, was = old.get(key);
    if (was?.said === said) return was;
    const el = row(item);
    el.dataset.key = key; el.said = said;
    if (was?.contains(document.activeElement)) {
      const nth = [...was.querySelectorAll("a,button")].indexOf(document.activeElement);
      queueMicrotask(() => [...el.querySelectorAll("a,button")].at(nth)?.focus({preventScroll: true}));
    }
    return el;
  });
  if (!rows.length) rows.push(box.firstChild?.textContent === empty ? box.firstChild : make("li", {className: "empty"}, empty));
  for (const el of [...box.children]) if (!rows.includes(el)) el.remove();
  rows.forEach((el, i) => { if (box.children[i] !== el) box.insertBefore(el, box.children[i] || null); });
}
const small = (...texts) => make("small", {}, texts.filter(Boolean).join(" · "));
const ago = time => {
  const m = Math.max(0, Math.floor((serverNow() - time) / MINUTE));
  return m < 1 ? T("just now") : m < 60 ? T("{n} min ago", {n: m}) : m < 1440 ? T("{n} h ago", {n: Math.floor(m / 60)}) : T("{n} {n|day|days} ago", {n: Math.floor(m / 1440)});
};
const link = (r, text) => make("a", {className: "go", href: "/r/" + r.code}, text);
const moved = r => r.count ? T("move {n}", {n: Math.floor(r.count / 2) + 1}) : T("just begun");
const upper = text => text ? text[0].toUpperCase() + text.slice(1) : "";
// Results and reasons come in English and are only turned where they are shown. So is the name of a start, "Opening I-1: ab4".
const reason = r => r.why ? T(r.why) : "";
const ending = r => r.result ? T(r.result) + ": " + reason(r) : upper(reason(r)) || T("Called off");
const begun = r => { const [, name, moves] = /^Opening (.*?): (.*)$/.exec(r.startName) || []; return name ? T("Opening {name}: {moves}", {name, moves}) : T(r.startName); };

const playing = r => make("li", {}, make("div", {}, pair(r.white, r.black), small(twoBots(r) || pace(r.clock), moved(r), r.watchers ? T("{n} watching", {n: r.watchers}) : "")), link(r, T(r.mine ? "Go back" : "Watch")));
const SCORE = {"White wins": "2-0", "Black wins": "0-2", Draw: "1-1"};
// "2-0" says little to a newcomer, so the winner comes first and a word says the rest. Where a word would need the
// gender and the case of the names, it is "2:0" after all, but always with the winner first, as in the news about sports.
const finished = r => {
  const people = r.result === "Black wins" ? [r.black, r.white] : [r.white, r.black];
  return make("li", {}, make("div", {}, pair(...people, T(r.result === "Draw" ? "drew with" : "beat")),
    small(twoBots(r), upper(reason(r)), r.rated === false && !r.white?.bot && !r.black?.bot && T("not rated"), r.when || r.ended && ago(r.ended))), link(r, T("Look")));
};
const waiting = r => {
  const host = r.white || r.black;
  return make("li", {}, make("div", {}, person(host), small(pace(r.clock), T(r.white ? "you get Black" : "you get White"), r.startName !== "Classical" && begun(r))),
    r.mine ? link(r, T("Yours")) : make("button", {type: "button", className: "go", onclick: () => doing(async () => { await introduce(); enter(await act("join", {code: r.code})); })}, T("Join")));
};
const says = {lobby: "In the lobby", playing: "Playing", private: "In a private game", watching: "Watching a game", bot: "Playing a bot"};
const present = p => make("li", {}, make("div", {}, person(p, p.twins), small(T(p.id === me.id ? "This is you" : says[p.status] || ""))), p.code && p.id !== me.id && link(p, T("Watch")));

let table = null;     // the board of this page
let stage = "";       // the game on the board of the lobby
let bots = "";        // what stands in the lists of bots

// Goes to a new game. A room that was open to everybody is closed by it.
function start(r) {
  const closed = elsewhere().filter(o => o.state === "open" && !o.private && o.code !== r.code);
  me.rooms = me.rooms.filter(o => !closed.includes(o));
  enter(r);
  if (closed.length) tell(T("Your other open room is closed now."));
}
function openLobby() {
  table = new Board($("board"), () => {}); stage = bots = "";
  table.show({fen: START});
  nameField();
  const chosen = recall("pace"), radios = [...$("pace").querySelectorAll("input")];
  if (chosen !== null) radios.forEach(r => { r.checked = r.value === chosen; });
  $("pace").onchange = e => { keep("pace", e.target.value); hint(); };
  $("quick").onsubmit = e => { e.preventDefault(); doing(async () => { await introduce(); start(await act("quick", {clock: $("quick").elements.pace.value || null})); }); };
  const form = id => $(id).querySelector("form"), field = (id, name) => form(id).elements[name];
  const begin = (id, task) => {
    // What was chosen last time is chosen again.
    const all = [...form(id).elements].filter(el => el.name && el.name !== "opening"), old = JSON.parse(recall(id) || "{}");
    for (const el of all) if ([...el.options].some(o => o.value === old[el.name])) el.value = old[el.name];
    form(id).onsubmit = e => {
      e.preventDefault();
      const chosen = Object.fromEntries(all.map(el => [el.name, el.value]));
      keep(id, JSON.stringify(chosen));
      doing(async () => { await introduce(); start(await task({...chosen, clock: chosen.clock || null})); });
    };
  };
  begin("create", ({side, clock, start, private: hidden}) => {
    if (start === "pick" && !field("create", "opening").value) throw Object.assign(new Error(T("The openings are still loading.")), {told: true});
    return act("create", {side, clock, start: start === "pick" ? +field("create", "opening").value : start, private: !!hidden});
  });
  begin("bot", ({bot, side, clock, start}) => act("bot", {bot, side, clock, start}));
  begin("show", ({white, black}) => act("exhibition", {white, black}).catch(err => {
    if (!err.code) throw err;
    tell(err.message); return {code: err.code};  // two others play already
  }));
  const openings = field("create", "opening"), first = field("create", "start");
  first.onchange = async () => {
    openings.parentElement.hidden = first.value !== "pick";
    if (first.value !== "pick" || openings.length) return;
    try { openings.append(...(await send("/openings.json")).map(([id, line], i) => new Option(id + " · " + line, i))); }
    catch { tell(T("The openings could not be loaded.")); first.value = "classic"; openings.parentElement.hidden = true; }
  };
  first.onchange();
  field("bot", "bot").onchange = aboutBot;
  if (/^#(bot|create)$/.test(location.hash)) $(location.hash.slice(1)).open = true;
  for (const button of main.querySelectorAll(".jump")) button.onclick = () => {
    const goal = $(button.value).closest("section").querySelector("h2");
    goal.tabIndex = -1; goal.focus({preventScroll: true}); goal.scrollIntoView({behavior: matchMedia("(prefers-reduced-motion: reduce)").matches ? "auto" : "smooth"});
  };
  $("forget").onclick = () => doing(async () => {
    await act("forget");
    for (const key of ["token", "name", "past"]) { delete kept[key]; try { localStorage.removeItem("online." + key); } catch {} }
    me.name = ""; me.rooms = [];
    await whoAmI(); tell(T("Your data is deleted.")); arrive();
  });
  results();
  if (hall) drawLobby();
}
async function results() {
  const at = visit;
  let text = "";
  try { await ready; text = record(await send("/online/player?id=" + me.id)); }
  catch (err) { if (err.status === 404) text = record({}); }
  if (at !== visit) return;
  put($("mine"), text);
  const games = past().filter(r => serverNow() - r.ended < 7 * 24 * HOUR);  // the server keeps them for a week
  $("private").hidden = !games.length;
  fill($("past"), games, finished, "");
}
// Private games are on no list of the server, so this browser remembers the last ones of its own.
const past = () => { try { return JSON.parse(recall("past")) || []; } catch { return []; } };
function remember({code, white, black, result, why, ended}) {
  if (!past().some(r => r.code === code)) keep("past", JSON.stringify([{code, white, black, result, why, ended}, ...past()].slice(0, 10)));
}
// Who waits decides how fast a game begins.
function hint() {
  const open = (hall?.open || []).filter(r => ![r.white?.id, r.black?.id].includes(me.id)), want = $("quick").elements.pace.value;
  const same = open.filter(r => (r.clock ? pace(r.clock) : "") === want), host = r => { const p = r.white || r.black, signs = [...called(p)]; return named(signs.length > 12 ? {name: signs.slice(0, 11).join("") + "…"} : p); };
  const [text, rooms] = $("hint").children;
  put(text, !hall ? "" : same.length ? T("{name} is waiting. Your game begins at once.", {name: host(same.at(-1))})
    : !open.length ? T("Nobody is waiting right now. Open a room and send the link to a friend, or play a bot.")
    : (open[0].clock ? T("Nobody waits for this time. {name} waits for {clock}.", {name: host(open[0]), clock: pace(open[0].clock)}) : T("Nobody waits for this time. {name} waits for no clock.", {name: host(open[0])})) + " ");
  rooms.hidden = !open.length || !!same.length;
}
function aboutBot() {
  const b = hall?.bots.find(b => b.id === $("bot").querySelector("select").value);
  if (!b) return;
  const games = b.won + b.drawn + b.lost;
  put($("bot").querySelector(".about"), hall.botsResting ? T("The bots have played a lot and rest until next month.") : T(b.about) + (games ? " " + T("Against people: {results}.", {results: tally(b)}) : ""));
}
function drawLobby() {
  const {online, open, live, recent, top: best, totals} = hall, own = r => [r.white?.id, r.black?.id].includes(me.id);
  const [here, games] = $("now").querySelectorAll("button");
  $("now").hidden = false; put(here, T("{n} {n|person|people} online", {n: Math.max(1, online.count)})); put(games, T("{n} {n|game|games} now", {n: live.length}));
  hint(); back();
  fill($("live"), live.map(r => ({...r, fen: "", left: null, mine: own(r)})), playing, T("Nobody is playing right now. Be the first, or let two bots play."));
  fill($("open"), open.map(r => ({...r, mine: own(r)})), waiting, T("No open rooms. Press Play now, and yours stands here for everybody."));
  const names = online.players.filter((p, i, all) => all.some(q => q !== p && q.name === p.name));
  fill($("people"), online.players.map(p => ({...p, twins: names.filter(q => q.name === p.name)})), present, T("Nobody else is here yet."));
  fill($("recent"), recent.map(r => ({...r, when: r.ended && ago(r.ended)})), finished, T("No public game has ended yet."));
  fill($("best"), best.map(p => ({...p, twins: best.filter(q => q.name === p.name).map(({id, name}) => ({id, name}))})),
    p => make("li", {}, make("div", {}, person(p, p.twins), small(T("{n} {n|game|games}", {n: p.games}), tally(p, true))), make("b", {}, Math.round(p.rating))),
    T("Nobody is here yet. Play five rated games, and you are."));
  put($("totals"), (totals.games ? T("{n} {n|game|games} by {players} {players|player|players}, {today} today, private ones too.", {n: totals.games, players: totals.people, today: totals.today}) + " " : "")
    + T("A game counts for the rating as soon as both have moved, if the room was open to everybody. Five a day count with the same person, and none between two at the same internet address."));
  const list = JSON.stringify([hall.bots, hall.botsResting]);
  if (bots !== list) {
    const old = JSON.parse(recall("bot") || "{}"), pair = JSON.parse(recall("show") || "{}"), first = !bots;
    for (const [id, name, usual] of [["bot", "bot", old.bot || "learner"], ["show", "white", pair.white || hall.bots.at(-1)?.id], ["show", "black", pair.black || hall.bots.at(-2)?.id]]) {
      const select = $(id).querySelector(`[name=${name}]`), value = first ? usual : select.value;
      select.replaceChildren(...hall.bots.map(b => new Option(T(b.name), b.id)));
      select.value = value;
      if (select.selectedIndex < 0) select.selectedIndex = 0;
      $(id).querySelector("form > button").disabled = hall.botsResting;
    }
    bots = list;
  }
  aboutBot();
  // One game goes on on the board, always the same one until it is over.
  const r = live.find(r => r.code === stage) || live.find(r => !own(r) && !r.white.bot && !r.black.bot) || live.find(r => !own(r)) || live[0], last = recent.find(r => r.code === stage);
  $("watch").hidden = !r;
  if (!r) {
    if (last?.fen && table.now?.fen !== last.fen) table.show({fen: last.fen, last: last.last});  // how it ended
    return put($("shown"), last ? `${named(last.white)} – ${named(last.black)}. ${ending(last)}` : T("Nobody is playing right now."));
  }
  const same = r.code === stage;
  stage = r.code; $("watch").href = "/r/" + r.code; $("watch").textContent = T(own(r) ? "Go back" : "Watch");
  put($("shown"), `${named(r.white)} – ${named(r.black)}`);
  if (!same) table.now = null;  // no piece slides from one game into another
  if (table.now?.fen !== r.fen) table.show({fen: r.fen, last: r.last});
}


// The room.

let step = null;      // how many moves the position has that is looked at; null for the newest
let below = "";       // the side at the lower edge, or "" for the usual one
let pending = null;   // a move on its way to the server: {ply, move}
let asking = false;   // whether the place of the buttons asks "Resign?"
let patient = 0;      // until when nobody is asked again whether to claim the win
let shown = "";       // what stands on the board
let listed = "";      // and in the list of moves
let dealt = 0;        // when the two buttons last changed
let flagged = 0, nudged = "", over = 0, lock = null;
let heard = "", aloud = "";  // the last move of somebody else, and the line under the board, as a screen reader should say them

const side = () => room && me.id ? room.white?.id === me.id ? "W" : room.black?.id === me.id ? "B" : null : null;
const foe = () => room[seat[other[side()]]];
const away = c => { const p = room[seat[c]], seen = room.seen?.[c] || room.state === "open" && room.created; return p && !p.bot && seen && serverNow() - seen > AWAY ? serverNow() - seen : 0; };
const moves = () => pending ? [...room.moves, pending.move] : room.moves;

// The squares that somebody can choose, and only those, are stops of the Tab key.
class Table extends Board {
  constructor(element, played) {
    super(element, played);
    element.addEventListener("click", e => { this.keys = !e.detail; }, true);  // a click that a key made has no count
    element.addEventListener("keydown", e => {
      if (e.key !== "Escape" || !this.picks) return;
      const from = this.picks[0].path[0];
      this.picks = null; this.draw(); element.querySelector(`[data-sq=${from}]`).focus();
    });
  }
  draw() {
    super.draw();
    const chosen = this.picks?.[0].path[this.picks[0].at];
    for (const sq of this.element.querySelectorAll("button")) {
      sq.tabIndex = sq.matches(".can,.to,.sel") ? 0 : -1;
      if (sq.dataset.sq === chosen) sq.ariaPressed = "true";
      if (sq.matches(".to")) sq.ariaLabel += T(", move here");
    }
    // Whoever chose a piece with a key is taken to where it can go; Escape leads back.
    if (this.keys && chosen) this.element.querySelector(".to")?.focus();
  }
}

const sorted = fen => fen.split(":").slice(0, 3).map(part => part.slice(1).split(",").sort().join() + part[0]).join(":");
let line = {key: "", fens: []};  // the positions of the game, worked out here so that looking back asks nobody
function positions() {
  const all = moves(), key = room.start + all.join();
  if (line.key === key) return line.fens;
  const fens = [room.start];
  for (const move of all) fens.push(after(fens.at(-1), move));
  if (!pending && sorted(fens.at(-1)) !== sorted(room.fen)) fens[fens.length - 1] = room.fen;
  line = {key, fens};
  return fens;
}

function openRoom(first) {
  step = pending = null; asking = false; shown = listed = nudged = below = heard = aloud = ""; patient = flagged = over = dealt = 0;
  table = new Table($("board"), play);
  table.unsure = square => tell(T("Several captures end on {square}. Show the way square by square.", {square}));
  table.show({fen: ":W:B"});
  const button = (id, task) => { $(id).onclick = task; };
  const address = () => location.origin + "/r/" + code;
  $("link").value = address(); $("link").onfocus = () => $("link").select();
  button("copylink", () => copy(address(), T("Link copied."))); button("invitelink", () => copy(address(), T("Link copied.")));
  $("share").hidden = !navigator.share;
  button("share", () => navigator.share({title: T("Russian draughts"), text: T("Play a game of Russian draughts with me:"), url: address()}).catch(() => {}));
  button("cancel", () => doing(async () => { await act("cancel", {code}); go("/online"); }));
  button("instead", () => go("/online#bot"));  // the room stays: the link may have been sent already
  $("invite").onsubmit = e => { e.preventDefault(); doing(async () => {
    try { await introduce(); take(await act("join", {code})); } catch (err) { beat(); throw err; }
  }); };
  nameField();
  button("rotate", () => { below = other[lower()]; draw(); });
  button("begin", () => look(0)); button("back", () => look(at() - 1)); button("ahead", () => look(at() + 1)); button("end", () => look(Infinity));
  $("sound").checked = recall("sound") === "on";
  $("sound").onchange = () => { keep("sound", $("sound").checked ? "on" : "off"); knock(); };
  button("copy", () => copy(asText(), T("Game copied.")));
  if (first) take(first);
}

const at = () => step ?? moves().length;
const lower = () => below || side() || "W";
function look(n) {
  if (!room) return;
  const last = moves().length;
  step = n >= last ? null : Math.max(0, n); draw();
}
document.addEventListener("keydown", e => {
  if (where !== "room" || !room || $("card").open || e.altKey || e.ctrlKey || e.metaKey || e.target.matches("select,input,textarea,summary")) return;
  const to = {ArrowLeft: at() - 1, ArrowRight: at() + 1, Home: 0, End: Infinity}[e.key];
  if (to === undefined) return;
  e.preventDefault(); look(to);
});

// Takes in an answer about the room, unless a newer one was faster.
function take(r) {
  hear(r.now);
  if (r.code !== code) return enter(r);
  if (room && (r.v < room.v || r.v === room.v && r.now < room.now)) return;
  const old = room, turn = () => room?.state === "playing" && room.fen[0] === side(), before = turn();
  room = r;
  if (pending && (r.moves.length > pending.ply || r.state !== "playing")) pending = null;
  if (r.state !== "playing") asking = false;
  me.rooms = me.rooms.filter(o => o.code !== r.code);
  if (side() && r.state !== "finished") me.rooms.push(r);
  if (r.state === "finished" && !over) over = old || serverNow() - r.turnAt < 10 * MINUTE ? Date.now() : 1;
  if (old && r.moves.length > old.moves.length && side() && r.fen[0] === side()) step = null;  // the clock runs: back to the game
  if (old && r.moves.length > old.moves.length) { const by = other[r.fen[0]]; heard = by === side() ? "" : T(by === "W" ? "White played {move}." : "Black played {move}.", {move: r.last}); }
  if (old && side() && old.offer === side() && !r.offer && r.state === "playing") tell(T("{name} declined the draw.", {name: named(foe())}));
  if (side() && r.private && r.result) remember(r);
  draw();
  if (old && side() && (turn() && !before || old.state !== r.state && (old.state === "open" || r.state === "finished"))) knock();
  if (old?.state !== r.state) greet();
  // The next game, for those who asked for it. Not for somebody who opens an old one.
  if (old && !old.rematch?.code && r.rematch?.code && side() && r.rematch[side()]) return go("/r/" + r.rematch.code);
  nudge(); awake();
  failed = 0; later();  // an answer to a move is news, too
}

async function play(move) {
  if (pending) return;
  pending = {ply: room.moves.length, move}; step = null; asking = false; draw();
  const mine = pending, at = visit;
  // The same request may come twice, so it is sent until there is an answer.
  for (let tries = 0; at === visit && pending === mine; tries++) {
    try {
      const answer = await act("move", {code, ply: mine.ply, move});
      if (at === visit) { if (pending === mine) pending = null; take(answer); draw(); }
      return;
    } catch (err) {
      if (at !== visit || pending !== mine) return;
      if (err.status === 429) { tell(err.message); await wait(10 * SECOND); continue; }  // too fast: the move is kept and sent later
      if (err.told) { pending = null; draw(); problem(err); return beat(); }
      put($("net"), T("Connection lost, trying again"));
      await wait(Math.min(15 * SECOND, SECOND * 2 ** tries));
    }
  }
}

// A bot moves when somebody in the room asks for it: its opponent at once, those who watch if nobody else does.
function nudge() {
  const c = room.fen[0], key = room.v + ":" + room.moves.length, mine = side();
  if (room.state !== "playing" || !room[seat[c]]?.bot || nudged === key || !mine && document.hidden) return;
  const show = room[seat[other[c]]].bot, at = visit;
  nudged = key;
  setTimeout(async () => {
    await table.still;  // a long capture is seen to its end
    if (at !== visit || nudged !== key || room.v + ":" + room.moves.length !== key) return;
    let again = 3 * SECOND;
    try { const answer = await act("think", {code}); if (at === visit) take(answer); }
    catch (err) { if (err.status === 429 && at === visit) { again = 10 * SECOND; if (mine) tell(err.message); } }
    setTimeout(() => { if (at === visit && nudged === key) { nudged = ""; nudge(); } }, again);
  }, mine ? 400 : (show ? Math.max(0, room.turnAt + 1100 - serverNow()) : 5 * SECOND) + Math.random() * 200 * Math.min(10, room.watchers));
}

// How much time a side has left, now. A bot pays only for the time it searched, and `turnAt` can be a moment ahead.
function left(c) {
  const runs = room.state === "playing" && room.fen[0] === c && room.moves.length > 1 && !room[seat[c]].bot;
  return Math.max(0, room.left[c] - (runs ? Math.max(0, serverNow() - room.turnAt) : 0));
}
const begins = () => room.state === "playing" && room.due && room.moves.length < 2 ? Math.max(0, room.due - Math.max(room.turnAt, serverNow())) : null;

const signed = n => n > 0 ? "+" + n : n < 0 ? "−" + -n : "±0";
const same = () => room.white && room.black && room.white.name === room.black.name;
function drawSeat(element, c) {
  const p = room[seat[c]], said = JSON.stringify([c, p, same()]);
  if (element.said !== said) {
    element.said = said;
    element.replaceChildren(make("span", {className: "disc"}, make("span", {className: "p " + c.toLowerCase()})),
      make("div", {}, person(p, same() ? [room[seat[other[c]]]] : []), make("small")), make("span", {className: "clock"}));
  }
}
// When the button or square that has the focus goes away or is switched off, the focus goes to something near, not to the start
// of the page. Call it before a change, and what it returns after it.
function holding() {
  const held = main.contains(document.activeElement) && document.activeElement !== main ? document.activeElement : null, usable = el => el.isConnected && !el.disabled && el.getClientRects().length;
  return () => {
    const now = document.activeElement;
    if (!held || usable(held) || now !== held && now !== document.body) return;
    const near = {begin: "ahead", back: "ahead", ahead: "back", end: "back"}[held.id];
    (near && usable($(near)) ? $(near) : $("board").querySelector("button[tabindex='0']") || main).focus({preventScroll: true});
  };
}
// Everything that changes by itself while time passes.
function tick() {
  if (where !== "room" || !room) return;
  const refocus = holding();
  for (const [id, c] of [["above", other[lower()]], ["under", lower()]]) {
    const [, about, clock] = $(id).children, p = room[seat[c]], gone = away(c), turn = room.state === "playing" && room.fen[0] === c;
    put(about.lastChild, [p && T(color[c]), room.state === "playing" && gone && c !== side() && T("away for {n} min", {n: String(Math.max(1, Math.floor(gone / MINUTE)))}), p?.bot ? "" : p?.rating && room.rated && (room.gain ? `${p.rating + room.gain[c]} (${signed(room.gain[c])})` : p.fresh ? T("new") : p.rating), c === side() && T("you")].filter(Boolean).join(" · "));
    const time = room.clock && left(c), hurry = time !== null && time < 20 * SECOND && room.state === "playing";
    put(clock, room.clock ? hurry && time < 10 * SECOND ? (Math.floor(time / 100) / 10).toFixed(1) : minutes(time) : turn ? T("to move") : "");
    clock.classList.toggle("runs", turn); clock.classList.toggle("hurry", turn && hurry); clock.classList.toggle("quiet", !room.clock);
  }
  deal();
  put($("aloud"), [heard, $("status").textContent, aloud].filter(Boolean).join(" "));
  refocus();
  const late = room.state === "playing" && room.due && serverNow() >= room.due;
  if (late && Date.now() > flagged && !(document.hidden && !side())) {
    // Those who play say it first. Of those who watch one is enough, so each waits for a while.
    if (!side() && !flagged) { flagged = Date.now() + 2000 + 4000 * Math.random(); return; }
    flagged = Date.now() + 3 * SECOND;
    const here = visit;
    act("flag", {code}).then(answer => { if (here === visit) take(answer); }, () => {});
  }
  if (!late) flagged = 0;
}
setInterval(tick, 200);

// The line and the two buttons under it. They always have the same place, whatever they ask.
function deal() {
  const mine = side(), {state} = room;
  $("deal").hidden = state === "open";
  if (state === "open") return;
  let text = "", yes = null, no = null;
  aloud = null;  // where the line counts time, it is said without the numbers
  if (state === "playing" && mine) {
    const them = foe(), name = named(them), gone = away(other[mine]), first = begins(), mineToMove = room.fen[0] === mine, still = room.clock ? 0 : serverNow() - room.turnAt;
    const capture = mineToMove && room.legal[0]?.includes(":") ? T("You have to capture.") : "";
    if (asking) [text, yes, no] = [T(room.moves.length < 2 ? "Leave this game? It will count for nobody." : "Resign this game?"), [T(room.moves.length < 2 ? "Yes, leave" : "Yes, resign"), () => press("resign")], [T("Keep playing"), () => { asking = false; }]];
    else if (room.offer === other[mine]) [text, yes, no] = [T("{name} offers a draw.", {name}), [T("Accept draw"), () => press("draw")], [T("Decline"), () => press("nodraw")]];
    else if (!room.clock && !them.bot && !mineToMove && (gone > 3 * MINUTE || still > HOUR) && Date.now() > patient) {
      [text, yes, no] = [still > HOUR ? T("{name} has not moved for an hour.", {name}) : T("{name} has been away for {n} {n|minute|minutes}.", {name, n: Math.floor(gone / MINUTE)}), [T("Claim the win"), () => press("claim")], [T("Wait"), () => { patient = Date.now() + 3 * MINUTE; }]];
      aloud = T("{name} has been away for a while. You can claim the win.", {name});
    } else {
      text = step !== null ? T("Looking back. The game goes on: press » to return.") : first !== null && mineToMove ? T("Make your first move within {time}.", {time: minutes(first)})
        : first !== null ? T(gone ? "{name} is away and has {time} for the first move." : "{name} has {time} for the first move.", {name, time: minutes(first)})
        : mineToMove && !them.bot && still > 45 * MINUTE && room.moves.length > 1 ? T("Please move soon: after an hour your opponent may claim the win.") : capture;
      if (first !== null && step === null) aloud = mineToMove ? T("Make your first move.") : "";
      yes = them.bot ? null : room.offer === mine ? [T("Draw offered"), null] : [T("Offer draw"), room.moves.length > 1 && (() => press("draw"))];
      no = [T("Resign"), () => { asking = true; }];
    }
  } else if (state === "playing") {
    const n = room.watchers;
    text = step !== null ? T("Looking back. Press » to see the newest move.") : n > 1 ? T("You are watching with {n} {n|other|others}.", {n: n - 1}) : T("You are watching.");
    no = [T("Lobby"), () => go("/online")];
    if (step === null) aloud = "";
  } else if (!room.white || !room.black) {
    // A room that nobody came to. A friend who follows the link too late wants to know what to do.
    text = mine ? room.why === "nobody came" ? T("Nobody came in time.") : "" : T(room.why === "nobody came" ? "This invitation has run out." : "It was closed before anybody came.") + " " + T("Ask your friend for a new link, or open a room yourself.");
    yes = [T("Create a room##button"), () => go("/online#create")]; no = [T("Lobby"), () => go("/online")];
  } else {
    const next = room.rematch || {}, rival = mine && foe().id && foe(), late = serverNow() - room.ended > 15 * MINUTE;
    text = upper(reason(room)) + "." + (mine && room.gain ? " " + T("Your rating: {change}.", {change: signed(room.gain[mine])}) : !room.result ? " " + T("It counts for nobody.") : "");
    if (next.code) [text, yes] = [T(mine ? "You played again." : "They play again."), [T("See that game"), () => go("/r/" + next.code)]];
    else if (rival && !late) {
      const gone = !rival.bot && away(other[mine]);
      if (next[other[mine]]) text = T("{name} wants to play again.", {name: named(rival)});
      else if (gone) text += " " + T("{name} has left.", {name: named(rival)});
      yes = next[mine] ? gone ? null : [T("Waiting…"), null] : gone && !next[other[mine]] ? null : [T(next[other[mine]] ? "Play again" : "Rematch"), () => press("rematch")];
    } else if (rival && next[mine]) text += " " + T("The time for a rematch is over.");
    no = [T("Lobby"), () => go("/online")];
  }
  aloud ??= text;
  put($("note"), text);
  for (const [id, what] of [["yes", yes], ["no", no]]) {
    const button = $(id), name = what?.[0] || "";
    if (button.textContent !== name) { button.textContent = name; dealt = Date.now(); }
    button.hidden = !what; button.disabled = !!what && !what[1]; button.classList.toggle("first", id === "yes" && state === "finished");
    // A press that was meant for what stood here before does nothing.
    button.onclick = what?.[1] && (() => { if (Date.now() - dealt > 400) { what[1](); tick(); } });
  }
}
const press = what => doing(async () => {
  if (what === "rematch") over = Date.now();  // now there is something to wait for again
  const at = visit, answer = await act(what, {code});
  asking = false;
  if (at === visit) take(answer);
});

const UNRATED = {private: "private, not rated", near: "not rated, you play from the same internet address", often: "not rated, five games a day with the same person count"};
function draw() {
  if (!room) return;
  const refocus = holding();
  const mine = side(), {state} = room, fens = positions(), last = fens.length - 1;
  if (step !== null && step >= last) step = null;
  const n = step ?? last, turn = room.fen[0], my = state === "playing" && turn === mine && !pending;
  // While nothing has changed the board is left alone: somebody may be in the middle of a long capture.
  const now = {fen: fens[n], legal: my && step === null ? room.legal : [], last: n ? moves()[n - 1] : "", below: lower()}, key = JSON.stringify(now);
  if (shown !== key) { shown = key; table.show(now); }
  drawSeat($("above"), other[lower()]); drawSeat($("under"), lower());

  const names = [room.white, room.black].map(named).join(" – "), host = room.white || room.black, won = room.result?.[0];
  const say = state === "open" ? mine ? T("Waiting for an opponent…") : T("{name} invites you to a game.", {name: named(host)})
    : state === "playing" ? my ? T("Your move.") : mine && pending ? T("Sending your move…") : room[seat[turn]].bot && mine ? T("The bot is thinking…")
      : mine ? T(away(turn) ? "Your opponent is away…" : "Your opponent is thinking…") : turn === "W" ? T(away(turn) ? "White is away…" : "White is thinking…") : T(away(turn) ? "Black is away…" : "Black is thinking…")
    : !room.result ? T(room.white && room.black ? "The game was called off." : "This room is closed.") : mine && won !== "D" ? T(won === mine ? "You win!" : "You lose.") : T(room.result) + ".";
  // The word "sending" is only for a slow connection.
  if (pending) setTimeout(() => { if (pending && where === "room") put($("status"), say); }, 700); else put($("status"), say);
  $("status").className = state === "finished" && mine && room.result && room.result !== "Draw" ? won === mine ? "good" : "bad" : "";
  put($("title"), state === "open" ? T("Room {code}", {code}) : names);
  entitle(state === "open" ? mine ? T("Waiting… · Russian draughts") : T("{name} invites you · Russian draughts", {name: named(host)}) : my ? T("● Your move · {name}", {name: named(foe())}) : state === "finished" ? `${say} ${names}` : names);
  put($("about"), [state === "open" && !mine && T(room.white ? "You get Black" : "You get White"), paceInWords(room.clock), room.startName === "Classical" ? T("classical start") : begun(room),
    T((room.rated ? "rated" : room.private ? UNRATED.private : UNRATED[room.unrated]) || "")].filter(Boolean).join(" · "));
  main.classList.toggle("unbegun", state === "open"); $("sound").parentElement.hidden = !mine;
  const until = state === "open" && new Date(room.due).toLocaleString(LOCALES[lang], {...(lang === "en" ? {weekday: "short"} : {day: "numeric", month: "long"}), hour: "2-digit", minute: "2-digit"});
  put($("how"), room.private ? T("Send this link to a friend. It works until {until}. You can leave this page or play a bot meanwhile: when your friend comes, every page of Online tells you.", {until})
    : T("Anybody in the lobby can join now. You can also send this link to a friend. The room closes two minutes after you leave this page."));
  $("absent").hidden = !(state === "open" && !mine && away(room.white ? "W" : "B"));
  put($("absent"), T(room.clock ? "{name} is not here right now. You can join all the same: {name} then has half an hour for the first move." : "{name} is not here right now. You can join all the same: {name} then has time to come back.", {name: named(host)}));
  $("waiting").hidden = state !== "open" || !mine; $("invite").hidden = state !== "open" || !!mine;
  $("steps").hidden = $("list").hidden = state === "open";
  $("rotate").parentElement.hidden = state === "open";
  $("after").hidden = state !== "finished" || !room.moves.length;
  if (state === "finished") $("analyse").href = "/#game=" + encodeURIComponent(asText());
  $("begin").disabled = $("back").disabled = !n; $("ahead").disabled = $("end").disabled = n === last;
  $("end").classList.toggle("first", step !== null);
  list(n); refocus(); tick();
}

function list(n) {
  const all = moves(), late = room.start[0] === "B" ? 1 : 0, box = $("list"), key = all.join() + "|" + n;
  if (listed === key) return;
  listed = key;
  const held = box.contains(document.activeElement), cells = [];
  all.forEach((move, i) => {
    if ((i + late) % 2 === 0 || !i) cells.push(make("span", {}, ((i + late) >> 1) + 1 + "."));
    if (late && !i) cells.push(make("div", {}, "…"));
    const b = make("button", {type: "button", tabIndex: i + 1 === (n || 1) ? 0 : -1, onclick: () => look(i + 1)}, move);  // one stop of the Tab key; the arrows go on
    if (i + 1 === n) b.setAttribute("aria-current", "true");
    cells.push(b);
  });
  if (!cells.length) cells.push(make("p", {}, T("The moves will stand here.")));
  const top = box.scrollTop;
  box.replaceChildren(...cells); box.scrollTop = top;
  const here = box.querySelector("[aria-current]");
  if (!here) { box.scrollTop = 0; return; }
  if (held) here.focus({preventScroll: true});
  const frame = box.getBoundingClientRect(), row = here.getBoundingClientRect();
  if (row.bottom > frame.bottom - 8) box.scrollTop += row.bottom - frame.bottom + 8;
  else if (row.top < frame.top + 8) box.scrollTop += row.top - frame.top - 8;
}

function asText() {
  const first = {parent: null, children: []};
  room.moves.reduce((parent, move) => { const next = {move, parent, children: []}; parent.children.push(next); return next; }, first);
  const day = new Date(room.created).toISOString().slice(0, 10).replaceAll("-", ".");
  return writeGame(room.start, first, SCORE[room.result] || "*",
    {Event: "Online game", Site: location.origin + "/r/" + code, Date: day, White: room.white?.name || "?", Black: room.black?.name || "?",
      ...(room.clock && {TimeControl: room.clock.base + "+" + room.clock.inc})});
}

// A quiet knock on wood.
let sounds = null;
function knock() {
  if (recall("sound") !== "on" || !window.AudioContext) return;
  sounds ??= new AudioContext(); sounds.resume();
  const now = sounds.currentTime, tone = sounds.createOscillator(), loud = sounds.createGain();
  tone.type = "triangle"; tone.frequency.setValueAtTime(260, now); tone.frequency.exponentialRampToValueAtTime(110, now + .09);
  loud.gain.setValueAtTime(.18, now); loud.gain.exponentialRampToValueAtTime(.001, now + .16);
  tone.connect(loud).connect(sounds.destination); tone.start(now); tone.stop(now + .18);
}
// A browser plays nothing before the first touch of the page.
addEventListener("pointerdown", () => { if (recall("sound") === "on" && window.AudioContext) (sounds ??= new AudioContext()).resume(); });

// Keeps the screen of a phone on during a game with a clock.
async function awake() {
  const want = where === "room" && room?.state === "playing" && room.clock && !!side() && !document.hidden;
  try {
    if (want && (!lock || lock.released)) { lock = {}; lock = await navigator.wakeLock.request("screen"); }
    else if (!want && lock) { const old = lock; lock = null; await old.release?.(); }
  } catch { lock = null; }
}

// The language has changed. The page is laid anew, but the room, the side below and the place in the game stay, and a move on
// its way is waited for.
async function relabel() {
  for (const at = visit; pending;) { await wait(100); if (at !== visit) return; }
  const old = {room, step, below};
  if (where === "notice") return location.reload();
  arrive(old.room);
  if (old.room) { ({step, below} = old); draw(); }
}

const ready = whoAmI();
ready.then(() => arrive(), () => arrive());
