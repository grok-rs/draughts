// The page of puzzles: one puzzle on the board, and the library where it stands. The address says what is seen:
//   #12                    puzzle 12, in the row of all puzzles        #library            the types on their shelves
//   #12?type=lure&level=2  puzzle 12, in the row that somebody chose   #boards?type=lure   small boards of what was chosen
// #N3 is the third puzzle made in this browser. The rules are on the server: it is asked only for the moves that White can choose
// from, once for each position, and for the answer to a wrong move.
const $ = id => document.getElementById(id), wait = ms => new Promise(done => setTimeout(done, ms)), calm = matchMedia("(prefers-reduced-motion: reduce)");
const make = (tag, more = {}, ...inside) => { const e = Object.assign(document.createElement(tag), more); e.append(...inside); return e; };
const plain = text => String(text).replace(/[&<>"]/g, c => `&#${c.charCodeAt(0)};`);

// Texts are given as functions and kept, so that they can be said again in another language.
const said = {};
const tell = (id, text) => { said[id] = text; $(id).textContent = text(); };
const say = (text, kind = "") => { tell("status", text); $("status").className = kind; $("retry").hidden = true; };
// The reason stands before a full stop, and some have their own. An answer may be too late. A lost connection is said without more.
const why = error => T(error.name === "AbortError" ? "The server does not answer." : error.message).replace(/\.$/, "");
const lost = error => /^The server cannot be reached/.test(error.message);
const failed = error => lost(error) ? T(error.message) : T("Problem: {why}", {why: why(error)});
let informing = 0;
function inform(text, ms = 4000) { $("told").textContent = text; clearTimeout(informing); informing = setTimeout(() => { $("told").textContent = ""; }, ms); }
// This failure stays to be read, with a button that does the same once more.
function stuck(error, again) {
  const before = said.status ?? (() => ""), kind = $("status").className;
  say(() => failed(error), "bad"); $("retry").hidden = false;
  $("retry").onclick = () => { $("title").focus({preventScroll: true}); say(before, kind); again(); };
}
// Who waits for more than a second is told so.
const LATE = 20000;
async function patiently(work) {
  let text = "";
  const sign = setTimeout(() => inform(text = T("Loading…"), LATE), 1000);
  try { return await work; } finally { clearTimeout(sign); if (text && $("told").textContent === text) inform(""); }
}

/* ---- What comes from the server ---- */
const files = new Map();
function file(name, cache = "default") {
  if (!files.has(name) || cache === "reload") {
    files.set(name, reached(fetch(`/library/${name}.json`, {cache, signal: within(LATE)})).then(r => {
      if (r.ok) return reached(r.json());
      if (r.status === 404 && name > 0) return {};  // no puzzle has such a number
      throw new Error("The server does not answer.");
    }));
    files.get(name).catch(() => files.delete(name));  // the next one who asks tries again
  }
  return files.get(name);
}
let ready = null;
const library = () => ready ??= file("index").then(all => { Index.load(all); number = shelves(); filters(); if (puzzle) { dress(); place(); } }).catch(error => { ready = null; throw error; });
// Without a number it is the easiest one. A browser may have kept a part from before a puzzle came, so it asks once more.
async function load(id) {
  const own = User.made.find(p => p.id === id);
  if (own) return own;
  if (id && !/^[1-9]\d{0,6}$/.test(id)) return null;
  const name = id ? String(Math.floor(id / PART)) : "first", find = all => { const key = id || Object.keys(all)[0]; return all[key] && {id: key, length: all[key].moves.length + 1 >> 1, ...all[key]}; };
  const all = await file(name);
  return find(all) ?? (Object.keys(all).length ? find(await file(name, "reload")) : null);
}
const legal = new Map();
function movesIn(fen) {
  if (!legal.has(fen)) {
    legal.set(fen, ask("/state", {fen, moves: []}, within(LATE)).then(state => state.moves));
    legal.get(fen).catch(() => legal.delete(fen));
  }
  return legal.get(fen);
}

/* ---- Small boards ---- */
$("squares").setAttribute("d", PLACES.map((_, s) => { const [x, y] = spot(s); return `M${x - 5} ${y - 5}h10v10h-10z`; }).join(""));
function spot(s) { const y = s >> 2; return [10 * (2 * (s & 3) + (y & 1)) + 5, 75 - 10 * y]; }
// Two paths for the men and two for the crowns: few elements, and sharp in every size.
function drawn([white, black, kings], extra = "") {
  const paths = {w: "", b: "", kw: "", kb: ""};
  for (let all = white | black; all; all &= all - 1) {
    const s = lowest(all), [x, y] = spot(s), side = white >>> s & 1 ? "w" : "b";
    paths[side] += `M${x - 4} ${y}a4 4 0 1 0 8 0a4 4 0 1 0-8 0`;
    if (kings >>> s & 1) paths["k" + side] += `M${x - 2.8} ${y + 2.1}l5.6 0 .6-4.4-1.9 2.1-1.5-3.4-1.5 3.4-1.9-2.1z`;
  }
  return `<svg viewBox="0 0 80 80" aria-hidden="true"><use href="#squares"/>${Object.entries(paths).map(([name, d]) => d && `<path class="${name}" d="${d}"/>`).join("")}${extra}</svg>`;
}
// The reward: a man for a puzzle solved with help, a king for one solved alone.
const medal = state => state ? `<span class="medal"><span class="p w${state === 2 ? " k" : ""}"></span></span>` : "";
const picture = i => `<span class="pic">${drawn([Index.white[i], Index.black[i], Index.kings[i]])}${medal(Index.state[i])}${Index.liked[i] ? '<svg class="rib"><use href="#ribbon"/></svg>' : ""}</span>`;
function sample(type) {
  const x = Index.examples[type];
  if (!x) return `<span class="blank">${plain(T("none yet"))}</span>`;
  const [a, b, ...rest] = x.move ? squares(x.move).map(square => spot(PLACE[square])) : [];
  // The arrow begins at the edge of the piece.
  const way = a ? `<circle class="from" cx="${a[0]}" cy="${a[1]}" r="4.7"/><polyline class="path" marker-end="url(#head)" points="${[[a[0] + Math.sign(b[0] - a[0]) * 3.4, a[1] + Math.sign(b[1] - a[1]) * 3.4], b, ...rest].join(" ")}"/>` : "";
  return `<span class="pic">${drawn(bits(x.fen), way)}</span>`;
}
const pips = level => `<span class="pips" aria-hidden="true">${[1, 2, 3, 4, 5].map(n => `<i${n <= level ? ' class="on"' : ""}></i>`).join("")}</span>`;
const reward = state => state === 2 ? T("solved without help") : T("solved with help");
const spoken = i => [T("Puzzle {id}", {id: Index.ids[i]}), Index.level[i] && levelName(Index.level[i]), T("{n} {n|move|moves}", {n: Index.length[i]}),
  T("{white} white and {black} black pieces", {white: count(Index.white[i]), black: count(Index.black[i])}), Index.state[i] && reward(Index.state[i]), Index.liked[i] && T("favourite"), Index.stars[i] && "★ " + T("{n} of 5", {n: Index.stars[i]})].filter(Boolean).join(", ");

/* ---- Addresses ---- */
const address = (id, query) => "#" + id + (query ? "?" + query : "");
const ofType = type => "type=" + encodeURIComponent(type).replace(/%20/g, "+");
function here() { const [, id, query] = /^#?([^?]*)\??(.*)$/s.exec(location.hash); return {id, query}; }
function setName(wish) {
  const parts = Wish.parts(wish).map(p => p.label);
  return !parts.length ? T("All puzzles") : parts.slice(0, 3).join(", ") + (parts.length > 3 ? " +" + (parts.length - 3) : "");
}
const titled = (...parts) => { document.title = [...parts, T("Russian draughts")].join(": "); };
let view = "", seen = null, wish = Wish.empty(), found = null, bookmark = Store.get("bookmark", null), going = 0;
if (typeof bookmark?.id !== "string" || typeof bookmark.query !== "string") bookmark = null;
const scrolled = {library: 0};
// Goes to an address: a new step for the button "back" of the browser, or in the place of this one.
async function go(hash, {replace = false, from = null} = {}) {
  leave(); if (leaving) await leaving;  // the step of a dialog that has just been closed
  const mine = ++going, act = async () => { history[replace || covered ? "replaceState" : "pushState"](null, "", hash); covered = false; await route(); };
  if (!from || !document.startViewTransition || calm.matches) return act();
  // The browser draws nothing while the views change places, so the puzzle has to be there before.
  let there = true;
  try { await patiently(load(/^#([^?]*)/.exec(hash)[1])); } catch { there = false; }
  if (mine !== going) return;
  if (!there) return act();
  // The small board grows into the big one, where the browser can do that.
  from.style.viewTransitionName = "board"; $("stage").style.viewTransitionName = "none";
  const turn = document.startViewTransition(async () => { from.style.viewTransitionName = $("stage").style.viewTransitionName = ""; await act(); });
  turn.ready.catch(() => {}); turn.finished.catch(() => {});
}
// A dialog is a step of its own, so that "back" closes it and the view stays. `covered` as long as that step is the last one.
let covered = false, leaving = null;
function cover(box) {
  if (box.open) return;
  box.showModal();
  if (!covered) stepOver();
}
function stepOver() { history.replaceState({under: true}, ""); history.pushState({over: true}, ""); covered = true; }
// Takes away the step of a dialog that is closed, however that happened, unless a new view has taken its place.
function leave() {
  if (!covered || leaving || document.querySelector("dialog[open]")) return;
  leaving = new Promise(done => addEventListener("popstate", done, {once: true})); history.back();
}
addEventListener("popstate", () => {
  const closes = covered && history.state?.under, closed = leaving;
  covered = false; leaving = null; going++;
  if (!closes) return route();
  // If this is the step of a dialog closed before, one that is open now came after it and stays.
  if (!closed) for (const box of document.querySelectorAll("dialog[open]")) box.close();
  history.replaceState(null, "", seen ?? location.hash);  // the filters may have changed the address
  if (document.querySelector("dialog[open]")) stepOver();
});
document.addEventListener("click", e => {
  const a = e.target.closest('a[href^="#"]');
  if (!a || e.metaKey || e.ctrlKey || e.shiftKey || e.button) return;
  e.preventDefault();
  go(a.getAttribute("href"), {replace: !!a.closest("#strip"), from: a.closest("#grid, #strip") ? a.querySelector(".pic") : null});
});

async function route() {
  for (const box of document.querySelectorAll("dialog[open]")) box.close();  // it belongs to the view before
  if (location.hash === seen) return;
  seen = location.hash;
  const {id, query} = here(), before = view, now = id === "library" || id === "boards" ? id : "solve";
  if (now !== "solve") {
    let error = null;
    try { await patiently(library()); } catch (e) { error = e; }
    if (location.hash !== seen) return;
    if (error) { seen = null; $("solve").classList.toggle("bare", !puzzle); return stuck(error, route); }
  }
  view = now;
  $("solve").hidden = now !== "solve"; $("catalogue").hidden = now === "solve"; $("catalogue").className = now;
  $("shelves").hidden = $("contents").hidden = now !== "library"; $("gallery").hidden = $("filters-here").hidden = $("skip").hidden = now !== "boards";
  for (const a of $("views").children) if (a.hash === "#" + now) a.setAttribute("aria-current", "true"); else a.removeAttribute("aria-current");
  if (now === "solve") {
    if (before !== "solve") scrollTo(0, 0);
    return openPuzzle(id || (bookmark?.id ?? ""), id ? query : bookmark?.query ?? "", {focus: !!before && before !== "solve"});
  }
  run++;  // a puzzle that is still being shown stops
  if (now === "library") return shelve(new URLSearchParams(query).get("part"), before !== now);
  wish = Wish.read(query); gallery();
  if (before === now) return;
  // Back from the board, the list stands where that puzzle is.
  const k = before === "solve" && puzzle ? found.list.indexOf(Index.place.get(puzzle.id)) : -1;
  if (k >= 0) return Boards.show(k);
  scrollTo(0, 0); if (before) $("shelf-title").focus({preventScroll: true});
}

/* ---- One puzzle ---- */
class PuzzleBoard extends Board {
  // One stop for the Tab key, and arrows from square to square.
  draw() {
    super.draw();
    const all = [...this.element.querySelectorAll("[data-sq]")];
    const stop = all.find(sq => sq === document.activeElement) ?? all.find(sq => sq.dataset.sq === this.spot) ?? all.find(sq => sq.matches(".can")) ?? all[0];
    for (const sq of all) { sq.tabIndex = sq === stop ? 0 : -1; sq.ariaLabel += sq.matches(".to") ? T(", move here") : this.picks && sq.matches(".sel") ? T(", chosen") : sq.matches(".can") ? T(", can move") : ""; }
    // The position in one piece, for who hears it.
    const at = Object.entries(pieces(this.now.fen)), list = kind => at.filter(([, {color, king}]) => (king ? "K" : "") + color === kind).map(([square]) => square).join(", ");
    $("pieces").textContent = ["W", "KW", "B", "KB"].filter(list).map(kind => T(KINDS[kind]) + ": " + list(kind)).join(". ");
  }
}
// Arrow keys on a board of dark squares that have their names in `data-…`.
function arrows(element, name, moved = () => {}) {
  element.addEventListener("keydown", e => {
    const step = {ArrowLeft: -1, ArrowRight: 1, ArrowUp: 4, ArrowDown: -4}[e.key], from = PLACE[e.target.dataset?.[name]];
    if (!step || from === undefined) return;
    e.preventDefault();
    const to = Math.abs(step) === 1 && from >> 2 !== from + step >> 2 ? undefined : PLACES[from + step];
    if (!to) return;
    const square = element.querySelector(`[data-${name}=${to}]`);
    moved(to); e.target.tabIndex = -1; square.tabIndex = 0; square.focus();
  });
}
const board = new PuzzleBoard($("board"), text => play(text));
board.unsure = square => say(() => T("Several captures end on {square}. Show the way square by square.", {square}));
arrows($("board"), "sq", square => { board.spot = square; });
$("board").addEventListener("keydown", e => { if (e.key === "Escape" && board.picks) { board.picks = null; board.draw(); } });

// `run` counts what is going on: whoever waited and finds another number has nothing to say any more. `alone` is without a hint, a
// wrong move or the solution; `over` when it is solved, `given` when the solution was shown. `set` is the row it stands in.
let puzzle = null, moves = [], run = 0, hints = 0, alone = true, over = false, given = false, running = false, tried = {}, set = null;
const position = (k = moves.length) => moves.slice(0, k).reduce(after, puzzle.fen);
const brief = move => { const way = squares(move); return way.length > 3 ? way[0] + ":" + way.at(-1) : move; };
const HOW = {taken: () => T("Every black piece is taken."), locked: () => T("Black has pieces left but no move."), zugzwang: () => T("Black must move, and every move loses.")};

async function openPuzzle(id, query, {focus = false, helped = false} = {}) {
  const mine = ++run;
  if (board.now) board.now.legal = [];  // the board before this one takes no more moves
  if (set?.query !== query) set = {query, wish: Wish.read(query), list: null, at: -1};
  // Nothing of the puzzle before can be pressed while this one is on its way.
  puzzle = null; $("line").replaceChildren(); $("ideas").replaceChildren(); $("tries").hidden = $("stars").hidden = true;
  let p, error = null;
  try { p = await patiently(load(id)); } catch (e) { error = e; }
  if (mine !== run) return;
  if (error) {
    seen = null; $("solve").classList.add("bare");
    tell("title", () => id ? T("Puzzle {id}", {id}) : T("Puzzle"));
    return stuck(error, route);
  }
  if (!p) {
    inform(T("There is no puzzle {id}. Here is another one.", {id}));
    bookmark = null; seen = null;
    return go("#", {replace: true});
  }
  if (!here().id) { seen = address(p.id, query); history.replaceState(null, "", seen); }
  puzzle = p; moves = []; hints = 0; alone = !helped; over = given = false; tried = {};
  bookmark = {id: p.id, query}; Store.set("bookmark", bookmark);
  board.spot = board.now = null; running = false;
  dress(); place();
  if (focus) $("title").focus({preventScroll: true});
  say(() => T("White wins in {n} {n|move|moves}. Find the first one.", {n: p.length}));
  tell("note", () => p.end === "taken" || p.end === "locked" ? T("Take or lock every black piece. There is only one way.") : T("At the end Black can still move, but every move loses. There is only one way."));
  resume(mine);
}
// White can move as soon as the server has said what is possible.
async function resume(mine) {
  try { await patiently(show(true, mine)); } catch (error) { if (mine === run) stuck(error, () => resume(++run)); }
}
// What stands around the board and does not change with a move.
function dress() {
  const {id, fen, rating} = puzzle, level = levelOf(rating), liked = User.liked.has(fen), state = User.state(fen), end = over || given;
  tell("title", () => T("Puzzle {id}", {id})); titled(T("Puzzle {id}", {id}));
  const grade = level ? pips(level) + `<span>${plain(levelName(level))}</span>` : "";
  if ($("grade").innerHTML !== grade) $("grade").innerHTML = grade;  // or it would be read out again
  $("solve").classList.remove("bare"); $("panel").classList.toggle("end", end);
  $("like").setAttribute("aria-pressed", liked); $("mark").toggleAttribute("hidden", !liked);
  $("place").firstElementChild.className = state ? "p w" + (state === 2 ? " k" : "") : "";
  $("next").classList.toggle("main", end); $("hint").disabled = end; $("solution").disabled = over;
  tell("solution", () => running ? T("Stop") : T("Solution"));
  $("copy").hidden = id[0] === "N";  // nobody else has it
  $("by").hidden = !puzzle.by; if (puzzle.by) tell("by", () => T("Offered by {name}", {name: puzzle.by}));
  tries(); knowledge(end); record();
}
// Where the puzzle stands in its row. The row stays as it was when it was entered, or solved ones would drop out of it.
function place() {
  if (!Index.n || !puzzle) return;
  const i = Index.place.get(puzzle.id), {query} = set;
  set.list ??= search(set.wish).list;
  if (!set.list.includes(i)) {  // a link may name a puzzle that is not in the row
    const rank = new Map(Array.from(Index.order(set.wish.order), (x, k) => [x, k])), k = set.list.findIndex(x => rank.get(x) > rank.get(i));
    set.list = k < 0 ? [...set.list, i] : [...set.list.slice(0, k), i, ...set.list.slice(k)];
  }
  set.at = set.list.indexOf(i);
  const {list, at} = set, n = list.length, solved = list.filter(i => Index.state[i]).length;
  $("from").textContent = setName(set.wish); $("from").href = address("boards", query);
  $("where").textContent = T("{k} of {n}", {k: at + 1, n}); $("part").style.setProperty("--part", 100 * solved / n + "%");
  $("count").hidden = !solved; $("count").innerHTML = medal(1) + `<b>${inNumbers(solved)}</b>`; $("count").ariaLabel = $("count").title = T("{solved} of {n} solved", {solved, n});
  $("before").disabled = !at; $("next").disabled = following() >= n;
  const from = Math.max(0, Math.min(at - 2, n - 5));
  $("strip").innerHTML = list.slice(from, from + 5).map(i => `<a href="${plain(address(Index.ids[i], query))}" aria-label="${plain(spoken(i))}"${Index.ids[i] === puzzle.id ? ' aria-current="true"' : ""}>${picture(i)}</a>`).join("");
}
// Where "Next" leads: when the puzzle is over to one that is not solved, if there is any, else to the one behind it.
function following() {
  const {list, at} = set, open = over || given ? list.map((_, k) => (at + 1 + k) % list.length).find(k => k !== at && !Index.state[list[k]]) : undefined;
  return open ?? at + 1;
}
// The place moves on at once, so that quick presses count. Who presses before the index is here waits for it.
async function step(by) {
  const from = puzzle;
  if (!Index.n) try { await patiently(library()); } catch (error) { return inform(failed(error)); }
  if (from !== puzzle || !set?.list) return;
  const to = by > 0 ? following() : set.at - 1;
  if (!(to in set.list)) return;
  set.at = to;
  return go(address(Index.ids[set.list[to]], set.query), {replace: true});
}

// The moves so far. When the puzzle is over, each one shows its position.
function record(at = moves.length) {
  const line = $("line"), end = over || given, rows = Math.max(puzzle.length + (puzzle.answers ? 1 : 0), Math.ceil(moves.length / 2));
  const cell = i => {
    if (!moves[i] || !end) return make("b", {textContent: moves[i] ?? ""});
    const button = make("button", {type: "button", textContent: moves[i], onclick: () => look(i + 1)});
    if (i + 1 === at) button.setAttribute("aria-current", "true");
    return button;
  };
  line.replaceChildren(...Array.from({length: rows}, (_, r) => make("div", {className: "turn"}, make("span", {textContent: r + 1 + "."}), cell(2 * r), cell(2 * r + 1))));
  const last = line.children[Math.max(0, Math.ceil(at / 2) - 1)];
  if (last.offsetTop + last.offsetHeight > line.scrollTop + line.clientHeight || last.offsetTop < line.scrollTop) line.scrollTop = last.offsetTop - line.clientHeight / 2;
}
// On a phone the lists stand below the board: what they show is brought into sight.
function bring() { const {top, height} = $("stage").getBoundingClientRect(); if (top < -height / 3) $("stage").scrollIntoView({block: "start", behavior: calm.matches ? "auto" : "smooth"}); }
function look(k) {
  run++; bring();
  if (k <= puzzle.moves.length) moves = [...puzzle.moves];  // an answer that was being tried is taken back
  if (puzzle.answers) say(k === puzzle.moves.length ? HOW[puzzle.end] : () => T("Position after {n} {n|move|moves}", {n: k}));
  board.show({fen: position(k), last: moves[k - 1], legal: k === puzzle.moves.length && moves.length === k ? Object.keys(puzzle.answers ?? {}) : []});
  record(k); $("line").querySelector("[aria-current]").focus({preventScroll: true});
}
// Shows the position after `moves`, and lets the visitor move if `open`: White, or at the end Black, whose answers are known.
async function show(open, mine) {
  const fen = position(), end = over || given;
  board.show({fen, last: moves.at(-1), legal: open && end ? Object.keys(puzzle.answers ?? {}) : []}); record();
  if (!open || end) return;
  const list = await movesIn(fen);
  if (mine === run) { board.now.legal = list; board.draw(); }
}

async function play(text) {
  if (over || given) return answer(text);
  const mine = ++run, k = moves.length, fen = position(), right = puzzle.moves[k];
  hints = 0; moves.push(text);
  try {
    // One capture can be written in two ways, so the positions are compared.
    if (looks(after(fen, text)) !== looks(after(fen, right))) return await wrong(text, k, mine);
    moves[k] = right; show(false, mine);
    if (moves.length === puzzle.moves.length) return finish();
    const reply = puzzle.moves[k + 1];
    movesIn(after(position(), reply)).catch(() => {});  // asked now, it is there when Black has moved
    await Promise.all([wait(550), board.still]);
    if (mine !== run) return;
    moves.push(reply); await show(true, mine);
    if (mine === run) say(() => T("Right. Black answers {move}. What next?", {move: brief(reply)}), "good");
  } catch (error) {
    if (mine !== run) return;
    moves.length = k; say(() => lost(error) ? failed(error) : T("Problem: {why}. Try again.", {why: why(error)}), "bad");
    show(true, mine).catch(() => {});
  }
}
async function wrong(text, k, mine) {
  alone = false; show(false, mine);
  say(() => T("Looking for Black's answer…"));
  // The local server goes by the time, the website by the nodes.
  const [{move}] = await Promise.all([ask("/go", {fen: position(), moves: [], ms: 400, nodes: 25000}, within(LATE)), wait(500), board.still]);
  if (mine !== run) return;
  moves.push(move); show(false, mine);
  say(() => T("{move} does not win: Black answers {answer}.", {move: brief(text), answer: brief(move)}), "bad");
  await wait(2200);
  if (mine !== run) return;
  moves.length = k; await show(true, mine);
}
// What the visitor has done goes into the storage and into the index.
function remember() { if (Index.n) { Index.remember([puzzle.fen]); number = shelves(); } dress(); place(); }

function finish() {
  const before = User.state(puzzle.fen), own = alone;
  over = true; User.finish(puzzle.fen, true, own); remember();
  $("place").firstElementChild.classList.toggle("new", User.state(puzzle.fen) > before);
  say(() => T("Solved!") + " " + HOW[puzzle.end](), "good");
  const n = set.list?.length ?? 0, solved = set.list?.filter(i => Index.state[i]).length ?? 0;
  tell("note", () => [own ? before === 2 ? "" : T("Without help: the man becomes a king.") : before === 2 ? "" : T("With help it stays a man. Solve it again alone, and it becomes a king."),
    n > 1 && solved === n ? T("That was the last one: all {n} in this set are solved.", {n}) : "", puzzle.answers ? T("Try it: play for Black.") : ""].filter(Boolean).join(" "));
  if (puzzle.answers) show(true, ++run);
}

// A puzzle that ends with Black to move: each of the moves can be tried, on the board or in the list.
async function answer(move) {
  const mine = ++run, reply = puzzle.answers[move];
  moves = [...puzzle.moves, move]; bring(); show(false, mine);
  await Promise.all([wait(650), board.still]);
  if (mine !== run) return;
  moves.push(reply); show(false, mine);
  tried[move] = true; tries();
  const left = Object.keys(puzzle.answers).filter(m => !tried[m]).length;
  say(() => T("After {move} White plays {answer}.", {move: brief(move), answer: brief(reply)}), "good");
  tell("note", () => left ? T("{n} {n|move is|moves are} left to try.", {n: left}) : T("Those were all moves of Black. None of them helps."));
  await Promise.all([wait(2000), board.still]);
  if (mine !== run) return;
  moves = [...puzzle.moves]; show(true, mine);
}
function tries() {
  const {answers} = puzzle, list = $("tries").lastElementChild, focused = [...list.children].indexOf(document.activeElement);
  $("tries").hidden = !answers || !(over || given);
  if ($("tries").hidden) return;
  list.replaceChildren(...Object.entries(answers).map(([move, reply]) =>
    make("button", {className: "btn", onclick: () => answer(move)}, brief(move), make("span", {textContent: tried[move] ? T("White: {move}", {move: brief(reply)}) : T("try it")}))));
  list.children[focused]?.focus();
}

async function solution() {
  const mine = ++run, line = puzzle.moves;
  if (running) {  // stopped in the middle, the visitor goes on from there
    running = false; dress();
    if (moves.length % 2) moves.pop();
    say(() => T("Your move from here."));
    return resume(mine);
  }
  // Shown once more, it is not over: it can be stopped and played on, too.
  alone = given = false; running = true; dress();
  if (!moves.every((m, i) => m === line[i]) || moves.length === line.length) moves = [];
  while (moves.length < line.length) {
    const move = line[moves.length];
    say(() => T("Solution: {move}", {move}));
    moves.push(move); show(false, mine);
    await Promise.all([wait(1300), board.still]);
    if (mine !== run) return;
  }
  running = false; given = true; User.finish(puzzle.fen, false, false); remember();
  say(HOW[puzzle.end]);
  tell("note", () => [T("Press a move in the list to see its position."), puzzle.answers ? T("Try it: play for Black.") : ""].filter(Boolean).join(" "));
  show(true, mine);
}

// Hints in steps: what kind of move, which piece, where to.
$("hint").onclick = () => {
  const k = moves.length, next = puzzle?.moves[k];
  if (!next || !board.now?.legal.length) return;
  const n = hints = Math.min(3, hints + 1), square = next.slice(0, 2), gives = puzzle.moves[k + 1]?.includes(":");
  alone = false;
  if (n > 1) { board.now.hint = square; board.draw(); }
  if (n > 2) board.point(next);
  say(() => T("Hint {n} of 3", {n}) + ": " + (n > 2 ? brief(next) + "." : n > 1 ? T("Move the piece on {square}.", {square}) :
    next.includes(":") ? T("White captures.") : gives ? T("White gives something away.") : T("A quiet move: White captures nothing and gives nothing.")));
};
// Help counts until the puzzle is over. Who begins anew then can earn the king.
$("again").onclick = () => { if (puzzle) openPuzzle(puzzle.id, set.query, {helped: !alone && !over && !given}); };
$("solution").onclick = e => { if (puzzle && e.detail < 2) solution(); };  // a double click does not start and stop it
$("before").onclick = () => step(-1);
$("next").onclick = () => step(1);
$("like").onclick = () => {
  if (!puzzle) return;
  const on = !User.liked.has(puzzle.fen);
  User.liked.put(puzzle.fen, on);
  if (Index.n) Index.remember([puzzle.fen]);
  $("like").setAttribute("aria-pressed", on); $("mark").toggleAttribute("hidden", !on); place();
  inform(on ? T("Kept in your favourites.") : T("Taken out of your favourites."));
};

// The types, rare ones first: nearly every puzzle has a lure, and few have a fork.
let wide = false;
function knowledge(open) {
  $("name-types").hidden = $("name-types").nextElementSibling.hidden = open;
  if (!open) wide = false;
  const i = Index.place?.get(puzzle.id), all = open ? (puzzle.types ?? (Index.n ? Index.typesOf(i) : [])).filter(t => TYPES.has(t)).sort((a, b) => (number[a]?.n ?? 0) - (number[b]?.n ?? 0)) : [];
  const some = wide || all.length < 8 ? all : all.slice(0, 6);
  $("ideas").replaceChildren(...some.map(t => make("button", {textContent: nameOf(t), onclick: () => Lesson.open(t)})), ...some.length < all.length ?
    [make("button", {className: "link", textContent: T("{n} more", {n: all.length - some.length}), onclick: () => { wide = true; knowledge(true); $("ideas").children[6].focus(); }})] : []);
  $("stars").hidden = !(over || given) || !Index.ratings || i === undefined || !!Index.own[i];
  if (!$("stars").hidden) [...$("stars").querySelectorAll("button")].forEach((b, k) => { b.ariaLabel = T("{n} of 5", {n: k + 1}); b.classList.toggle("on", k < Index.stars[i]); b.setAttribute("aria-pressed", k + 1 === Index.stars[i]); });
}
$("name-types").onclick = async () => {
  try { await patiently(library()); } catch (error) { return inform(failed(error)); }
  if (puzzle) knowledge(true);
  $("ideas").firstElementChild?.focus();
};
for (let n = 1; n <= 5; n++) $("stars").append(make("button", {textContent: "★", onclick: async () => {
  try { Index.rate(await ask("/rate", {fen: puzzle.fen, stars: n})); knowledge(true); } catch (error) { inform(failed(error)); }
}}));

/* ---- The library: shelves ---- */
let number = {};  // for each type: how many, how many solved, the next one
function shelve(part, fresh) {
  titled(T("Puzzle library"));
  const of = Object.fromEntries(Object.keys(mine).map(m => [m, 0]));
  for (let i = 0; i < Index.n; i++) for (const m in mine) if (mine[m](i)) of[m]++;
  $("contents").lastElementChild.innerHTML = GROUPS.map(([key, name, list]) => `<a href="#library?part=${key}"><span>${plain(T(name))}</span><small>${list.length}</small></a>`).join("");
  const mark = bookmark ?? {id: Index.ids[Index.order("easy")[0]], query: ""}, at = Index.place.get(mark.id), to = plain(address(mark.id, mark.query));
  $("marked").innerHTML = (at === undefined ? "" : `<a href="${to}" tabindex="-1" aria-hidden="true">${picture(at)}</a>`)
    + `<div><h2>${plain(T("{n} puzzles, each with one solution", {n: Index.n}))}</h2><p>${plain(T("{n} types of combinations. You have solved {solved} {solved|puzzle|puzzles}.", {n: GROUPS.flatMap(([, , list]) => list).filter(([t]) => number[t]).length, solved: of.solved}))}</p>
      <div class="row"><a class="btn main" href="${to}">${plain(bookmark ? T("Back to puzzle {id}", {id: mark.id}) : T("Start with the first one"))}</a><button class="btn" data-any>${plain(T("Random one"))}</button></div></div>
    <ul class="own">${Object.keys(MINE).filter(m => of[m]).map(m => `<li><a href="#boards?mine=${m}"><span>${plain(T(MINE[m]))}</span><small>${inNumbers(of[m])}</small></a></li>`).join("")}</ul>`;
  const shelf = ([type]) => {
    const {n, solved, next} = number[type] ?? {n: 0, solved: 0, next: -1}, name = plain(nameOf(type)), query = plain(ofType(type));
    const on = next >= 0 ? `<a href="${plain(address(Index.ids[next], ofType(type)))}" aria-label="${plain(T("Solve the next one: {type}", {type: nameOf(type)}))}">${plain(T("Solve the next one"))}</a>` : n ? `<span>${plain(T("all solved"))}</span>` : "";
    return `<li style="--part:${n && 100 * solved / n}%">${sample(type)}<div class="text"><h3>${n ? `<a href="#boards?${query}">${name}</a>` : name}</h3><p>${plain(saysOf(type))}</p></div>
      <div class="plank"><i></i></div><div class="foot"><span>${plain(n ? T("{solved} of {n} solved", {solved, n}) : T("No puzzles yet"))}</span>${on}</div></li>`;
  };
  $("rows").innerHTML = GROUPS.map(([key, name, list]) => `<section class="group" id="part-${key}"><h2 tabindex="-1">${plain(T(name))}</h2><ul class="shelf">${list.map(shelf).join("")}</ul></section>`).join("");
  const group = GROUPS.some(([key]) => key === part) && $("part-" + part);
  if (group) { group.scrollIntoView(); group.firstElementChild.focus({preventScroll: true}); }
  else if (fresh) { const y = scrolled.library; if (puzzle) $("shelf-title").focus({preventScroll: true}); scrollTo(0, y); }
}
addEventListener("scroll", () => { if (view === "library") scrolled.library = scrollY; }, {passive: true});

/* ---- The library: boards ---- */
function gallery() {
  found = search(wish);
  const query = Wish.write(wish), n = found.list.length, one = wish.type.length === 1 && wish.type[0], name = one ? nameOf(one) : setName(wish), next = found.list.find(i => !Index.state[i]);
  titled(name, T("Puzzle library"));
  $("chapter").className = one ? "shown" : "";
  $("chapter").innerHTML = (one ? sample(one) : "") + `<div class="words"><h2>${plain(name)}</h2>${one ? `<p>${plain(saysOf(one))}</p>` : ""}</div>
    ${n ? `<div class="how"><div class="plank" style="--part:${100 * found.solved / n}%"><i></i></div><span>${plain(T("{solved} of {n} solved", {solved: found.solved, n}))}</span></div>` : ""}
    <div class="acts">${next === undefined ? "" : `<a class="btn main" href="${plain(address(Index.ids[next], query))}">${plain(found.solved ? T("Solve the next one") : T("Solve the first one"))}</a>`}${n ? `<button class="btn" data-any>${plain(T("Random one"))}</button>` : ""}
    <span>${one && Index.examples[one] ? `<button class="link" data-lesson="${plain(one)}">${plain(T("See how it works"))}</button>` : ""}<button class="link" data-make="${plain(one || "")}">${plain(T("Make a new one"))}</button><button class="link" data-copy>${plain(T("Copy the link"))}</button></span></div>`;
  $("total").textContent = T("{n} {n|puzzle|puzzles}", {n}); $("show").textContent = n ? T("Show {n} {n|puzzle|puzzles}", {n}) : T("Nothing found");
  const parts = Wish.parts(wish), without = (p, more) => make("button", {...more, onclick: () => { const k = parts.indexOf(p); change(p.rest); ($("chips").children[k] ?? $("chips").lastElementChild ?? $("total")).focus(); }});
  $("chips").replaceChildren(...parts.map(p => without(p, {textContent: p.label, ariaLabel: T("Take away: {what}", {what: p.label})})),
    ...parts.length > 1 ? [make("button", {className: "link", textContent: T("Clear all"), onclick: () => { clear(); $("total").focus(); }})] : []);
  tell("open-filters", () => parts.length ? T("Filters ({n})", {n: parts.length}) : T("Filters")); $("clear").disabled = !parts.length;
  $("order").value = wish.order;
  counts();
  $("none").hidden = n > 0; $("grid").hidden = !n;
  // Each condition that alone stands in the way; if there is none such, all of them.
  const guilty = parts.filter(p => found.without[p.key]);
  $("none").replaceChildren(make("p", {textContent: parts.length > 1 ? T("No puzzle has all of this. Take one thing away:") : T("There is nothing here yet.")}), ...(guilty.length ? guilty : parts).map(p =>
    without(p, {className: "btn", textContent: T("without “{what}”", {what: p.label}) + (guilty.length ? ": " + T("{n} {n|puzzle|puzzles}", {n: found.without[p.key]}) : "")})));
  Boards.fill(found.list, query);
}
// Another wish: the address follows, without a new step for "back".
function change(next) {
  wish = next; seen = address("boards", Wish.write(wish)); history.replaceState(null, "", seen);
  const stuck = $("bar").getBoundingClientRect().top <= 0;
  gallery();
  if (stuck) scrollTo(0, scrollY + $("grid").getBoundingClientRect().top - $("bar").offsetHeight);
}
const clear = () => { const field = $("filters").querySelector(".q"); field.value = ""; field.oninput({target: field}); change({...Wish.empty(), order: wish.order}); };

// Only the rows that are seen are drawn, and some above and below.
const Boards = {
  list: [], query: "", from: 0, to: 0,
  fill(list, query) { Object.assign(this, {list, query, from: 0, to: 0}); $("grid").replaceChildren(); this.measure(); this.draw(); },
  measure() {
    const ul = $("grid"), width = ul.clientWidth, narrow = width < 560, gap = narrow ? 16 : 26;
    this.columns = Math.max(2, Math.floor((width + gap) / ((narrow ? 138 : 158) + gap)));
    this.side = (width - gap * (this.columns - 1)) / this.columns; this.row = this.side + 44 + gap;  // 44 is the height of .cap
    ul.style.gap = gap + "px"; ul.style.gridTemplateColumns = `repeat(${this.columns},minmax(0,1fr))`;
  },
  draw() {
    const ul = $("grid"), rows = Math.ceil(this.list.length / this.columns), top = -ul.getBoundingClientRect().top - 18;
    const from = Math.max(0, Math.min(rows, Math.floor((top - innerHeight * .7) / this.row))) * this.columns, to = Math.min(this.list.length, Math.max(1, Math.ceil((top + innerHeight * 1.7) / this.row)) * this.columns);
    if (from === this.from && to === this.to) return;
    // Boards that stay are kept, or the focus on one of them would be lost.
    const put = (a, b) => { const box = make("template"); for (let k = a; k < b; k++) box.innerHTML += this.card(k); return box.content; };
    if (from >= this.to || to <= this.from) ul.replaceChildren(put(from, to));
    else {
      for (let k = this.from; k < from; k++) ul.firstElementChild.remove();
      for (let k = to; k < this.to; k++) ul.lastElementChild.remove();
      ul.prepend(put(from, this.from)); ul.append(put(this.to, to));
    }
    this.from = from; this.to = to;
    ul.style.paddingTop = 18 + from / this.columns * this.row + "px"; ul.style.paddingBottom = 40 + Math.max(0, rows - Math.ceil(to / this.columns)) * this.row + "px";
  },
  card(k) {
    const i = this.list[k], id = Index.ids[i];
    return `<li aria-posinset="${k + 1}" aria-setsize="${this.list.length}"><a href="${plain(address(id, this.query))}" aria-label="${plain(spoken(i))}"${id === bookmark?.id ? ' class="was"' : ""}>${picture(i)}<span class="cap"><b>${plain(id)}</b>${Index.level[i] ? pips(Index.level[i]) : "<span></span>"}<span>${plain(T("{n} {n|move|moves}", {n: Index.length[i]}))}</span>${Index.stars[i] ? `<span>★ ${Index.stars[i]}</span>` : ""}</span></a></li>`;
  },
  show(k) {
    scrollTo(0, $("grid").getBoundingClientRect().top + scrollY + 18 + Math.floor(k / this.columns) * this.row - Math.max(110, (innerHeight - this.row) / 2));
    this.draw(); $("grid").children[k - this.from]?.firstElementChild.focus({preventScroll: true});
  },
};
addEventListener("scroll", () => { if (view === "boards") Boards.draw(); }, {passive: true});
new ResizeObserver(() => {
  if (view !== "boards" || !$("grid").clientWidth) return;
  const {columns, side} = Boards;
  Boards.measure(); if (columns !== Boards.columns || side !== Boards.side) Boards.fill(Boards.list, Boards.query);
}).observe($("grid"));

function random() {
  const list = view === "boards" ? found.list : [...Index.order("easy")], open = list.filter(i => !Index.state[i]), from = open.length ? open : list;
  go(address(Index.ids[from[Math.floor(Math.random() * from.length)]], view === "boards" ? Wish.write(wish) : ""));
}
$("order").onchange = e => change({...wish, order: e.target.value});

/* ---- Filters ---- */
const LOOKS = {W: "p w", KW: "p w k", B: "p b", KB: "p b k", "-": ""};
let kind = "W";  // what a click on the board of the filters puts there
function filters() {
  const choice = (name, value, inside) => `<label class="choice"><input type="checkbox" name="${name}" value="${plain(value)}">${inside}<small></small></label>`;
  const field = (name, inside) => `<fieldset><legend>${plain(name)}</legend>${inside}</fieldset>`, choices = (inside, more = "") => `<div class="choices ${more}">${inside}</div>`, word = text => `<span>${plain(text)}</span>`;
  const facet = (name, more) => field(T(FACETS[name].name), choices(FACETS[name].options.map(o => choice(name, o, (name === "level" ? pips(+o) : "") + word(FACETS[name].label(o)))).join(""), more));
  $("filters").innerHTML = field(T("Yours##puzzles"), choices(Object.keys(MINE).map(m => choice("mine", m, word(T(MINE[m])))).join(""))) + facet("best") + facet("level", "rows")
    + field(T("Type"), `<input class="q" type="search" aria-label="${plain(T("Find a type"))}" placeholder="${plain(T("Find a type"))}" autocomplete="off"><div id="types">${GROUPS.map(([, name, list]) =>
      `<details name="group"><summary>${plain(T(name))}</summary>${choices(list.map(([t]) => choice("type", t, word(nameOf(t)))).join(""))}</details>`).join("")}</div>`)
    + facet("moves") + facet("pieces") + facet("kings") + facet("end", "rows")
    + field(T("Pieces on squares"), `<p>${plain(T("Choose a piece, then its squares."))}</p><div id="kinds" role="radiogroup" aria-label="${plain(T("Piece"))}">${Object.entries(LOOKS).map(([k, look]) =>
      `<label title="${plain(T(KINDS[k]))}"><input type="radio" name="kind" value="${k}" aria-label="${plain(T(KINDS[k]))}"${k === kind ? " checked" : ""}>${look ? `<span class="${look}"></span>` : "✕"}</label>`).join("")}</div>
      <div id="setter" role="group" aria-label="${plain(T("Board"))}">${Array.from({length: 64}, (_, i) => { const name = "abcdefgh"[i & 7] + (8 - (i >> 3)); return name in PLACE ? `<button type="button" data-on="${name}" tabindex="${name === "a1" ? 0 : -1}"></button>` : "<span></span>"; }).join("")}</div>`);
  arrows($("setter"), "on");
  // What no puzzle has at all is not asked, such as a level before there are estimates.
  if (Index.n) for (const name in FACETS) {
    const some = Array.from({length: Index.n}, (_, i) => i).some(i => FACETS[name].of(i) >= 0);
    $("filters").querySelector(`[name=${name}]`).closest("fieldset").hidden = !some;
  }
  $("filters").querySelector(".q").oninput = e => {
    const text = e.target.value.trim(), fits = new Set(typesLike(text));
    for (const box of $("types").children) {
      const labels = [...box.querySelectorAll(".choice")];
      for (const label of labels) label.hidden = !!text && !fits.has(label.firstElementChild.value);
      box.hidden = labels.every(label => label.hidden);
      box.name = text ? "" : "group";  // of a group only one can be open
      box.open = !!text && !box.hidden;
    }
  };
}
// The numbers behind the choices: how many there would be.
function counts() {
  for (const input of $("filters").querySelectorAll("input[type=checkbox]")) {
    const {name, value} = input, n = name === "mine" ? found.mine[value] : name === "type" ? found.types[value] ?? 0 : found.counts[name][FACETS[name].options.indexOf(value)];
    input.checked = wish[name].includes(value); input.disabled = !n && !input.checked && input !== document.activeElement;
    input.parentElement.lastElementChild.textContent = inNumbers(n);
    input.ariaLabel = labelOf(name, value) + ", " + T("{n} {n|puzzle|puzzles}", {n});
  }
  for (const box of $("types").children) if (box.querySelector(":checked") && !$("types").contains(document.activeElement)) box.open = true;
  for (const square of $("setter").querySelectorAll("button")) {
    const name = square.dataset.on, k = wish.on[name];
    square.innerHTML = (k && LOOKS[k] ? `<span class="${LOOKS[k]}"></span>` : "") + `<i>${name}</i>`;
    square.classList.toggle("bare", k === "-"); square.ariaLabel = name + (k ? ", " + T(KINDS[k]) : "");
  }
}
$("filters").addEventListener("change", e => {
  const {name, value, checked} = e.target;
  if (name === "kind") kind = value;
  else if (name) change({...wish, [name]: checked ? [...wish[name], value] : wish[name].filter(v => v !== value)});
});
$("filters").addEventListener("click", e => {
  const square = e.target.closest("[data-on]")?.dataset.on;
  if (!square) return;
  const {[square]: old, ...on} = wish.on;
  change({...wish, on: old === kind ? on : {...on, [square]: kind}});
});
// One panel for both places.
const broad = matchMedia("(min-width:1000px)");
function settle() { if (broad.matches) $("sheet").close(); $(broad.matches ? "filters-here" : "filters-there").append($("filters")); $("contents").open = broad.matches; }
broad.addEventListener("change", settle);
$("open-filters").onclick = () => cover($("sheet"));
$("clear").onclick = () => { clear(); $("show").focus(); };
for (const box of document.querySelectorAll("dialog")) box.addEventListener("click", e => { if (e.target === box || e.target.closest("[data-close]")) box.close(); });
for (const box of document.querySelectorAll("dialog")) box.addEventListener("close", leave);

/* ---- The search field ---- */
let offers = [], chosen = -1;
function offer() {
  const typed = $("find").value.trim(), text = /^\[\s*FEN\s+"([^"]*)"\s*\]$/i.exec(typed)?.[1].trim() ?? typed, out = [], puzzleOffer = (i, small) => ({label: T("Puzzle {id}", {id: Index.ids[i]}), small, act: () => go(address(Index.ids[i]))});
  const id = text.replace(/^(№|no\.?|#)\s*/i, ""), base = view === "boards" ? wish : Wish.empty();
  const freed = n => Wish.parts(base).length ? T("{n} without the filters", {n}) : inNumbers(n);
  if (/^[wb]\s*:/i.test(text)) {
    let fen = null; try { fen = readPosition(text); } catch {}
    const i = fen ? Index.find(fen) : -1, on = Object.fromEntries(Object.entries(pieces(fen ?? "")).map(([square, {color, king}]) => [square, (king ? "K" : "") + color])), n = i < 0 && Object.keys(on).length && search({...Wish.empty(), on}).list.length;
    out.push(!fen ? {note: T("This position cannot be read yet.")} : i >= 0 ? puzzleOffer(i, T("this position")) :
      n ? {label: T("Puzzles with these pieces"), small: freed(n), act: () => seek({...Wish.empty(), on})} : {note: T("No puzzle has this position.")});
  } else if (text) {
    // The number itself comes first, then longer ones that begin with it.
    if (/^n?\d+$/i.test(id)) for (const i of Index.ids.flatMap((x, i) => x.startsWith(id.toUpperCase()) ? [i] : []).sort((a, b) => Index.ids[a].length - Index.ids[b].length || a - b).slice(0, 4)) out.push(puzzleOffer(i, T("{n} {n|move|moves}", {n: Index.length[i]})));
    const like = typesLike(text), known = like.filter(t => number[t]?.n);
    for (const t of known.slice(0, 8)) {
      const other = !flat(nameOf(t)).includes(flat(text)) && namesOf(t).find(name => flat(name).includes(flat(text)));  // found by its name in another language
      // It is added to the filters. Where they leave none of it, it comes in their place.
      const n = view === "boards" ? found.types[t] : number[t].n;
      out.push({label: nameOf(t) + (other ? ` (${other})` : ""), small: n ? inNumbers(n) : freed(number[t].n), act: () => seek(n ? {...base, type: [...new Set([...base.type, t])]} : {...Wish.empty(), type: [t]})});
    }
    LEVELS.forEach((name, k) => { if (Index.level.includes(k + 1) && [name, ...WORDS[name] ?? []].some(name => flat(name).startsWith(flat(text)))) out.push({label: levelName(k + 1), small: T("level"), act: () => seek({...base, level: [String(k + 1)]})}); });
    if (!out.length) out.push({note: like.length ? `${nameOf(like[0])}: ${T("none yet")}` : T("Nothing found. Try a type like “lock”, a number, or a position.")});
  }
  offers = out.filter(o => o.act);
  const box = $("found"), {left, bottom} = $("find").getBoundingClientRect();
  box.hidden = !out.length; $("find").setAttribute("aria-expanded", !!offers.length); $("find").removeAttribute("aria-activedescendant");
  Object.assign(box.style, broad.matches ? {left: left + "px", top: bottom + "px"} : {left: "", top: ""});  // the side scrolls by itself and would cut it off
  box.replaceChildren(...out.map(o => o.note ? make("p", {textContent: o.note, role: "option", ariaDisabled: "true"}) :
    make("div", {id: "offer-" + offers.indexOf(o), role: "option", onclick: () => take(o), onmousedown: e => e.preventDefault()}, make("span", {textContent: o.label}), make("small", {textContent: o.small}))));
  if (offers.length) point(0);
}
const seek = wish => view === "boards" ? change(wish) : go(address("boards", Wish.write(wish)));
function point(k) {
  chosen = (k + offers.length) % offers.length;
  $("found").querySelectorAll("div").forEach((e, i) => { e.setAttribute("aria-selected", i === chosen); if (i === chosen) e.scrollIntoView({block: "nearest"}); });
  $("find").setAttribute("aria-activedescendant", "offer-" + chosen);
}
function take(o) { $("find").value = ""; shut(); o.act(); }
function shut() { $("found").hidden = true; $("find").setAttribute("aria-expanded", "false"); $("find").removeAttribute("aria-activedescendant"); offers = []; }
$("find").oninput = $("find").onfocus = offer; $("find").onblur = shut;
$("find").onkeydown = e => {
  if (e.key === "Escape") { if ($("found").hidden) $("find").value = ""; shut(); }
  if (!offers.length || !["ArrowDown", "ArrowUp", "Enter"].includes(e.key)) return;
  e.preventDefault();
  if (e.key === "Enter") take(offers[chosen]); else point(chosen + (e.key === "ArrowDown" ? 1 : -1));
};

/* ---- A type explained by one puzzle that plays itself ---- */
const Lesson = {
  board: new Board($("lesson-board"), () => {}), run: 0, line: null, at: 0, on: false,
  async open(type) {
    const mine = ++this.run;
    Object.assign(this, {type, line: null, at: 0, on: false});
    $("lesson-title").textContent = nameOf(type); $("lesson-says").textContent = saysOf(type);
    $("lesson-board").replaceChildren(); $("lesson-board").inert = true; $("lesson-move").textContent = "";
    for (const id of ["step-back", "run", "step-on"]) $(id).disabled = true;
    $("lesson-all").hidden = true;
    cover($("lesson"));
    try {
      await patiently(library());
      if (mine !== this.run) return;
      // A puzzle made here can have a type that no other one has: then there is nothing to show.
      const x = Index.examples[type], n = number[type]?.n;
      $("lesson-board").hidden = $("lesson-move").hidden = $("run").parentElement.hidden = !x;
      $("lesson-all").hidden = !n; $("lesson-all").href = "#boards?" + ofType(type); $("lesson-all").textContent = T("All puzzles of this type ({n})", {n});
      if (!x) return;
      const p = await patiently(load(x.id));
      if (mine !== this.run) return;
      this.line = p.moves; this.fens = p.moves.reduce((all, move) => [...all, after(all.at(-1), move)], [p.fen]); this.key = x.at; this.board.now = null;
      $("run").disabled = false; this.play();
    } catch (error) {
      if (mine !== this.run) return;
      $("lesson-move").textContent = failed(error); $("run").textContent = T("Try again"); $("run").disabled = false;
    }
  },
  show(k) {
    const {line, fens, key} = this;
    this.at = k; this.board.show({fen: fens[k], last: line[k - 1]});
    $("lesson-board").ariaLabel = T("Position after {n} {n|move|moves}", {n: k});
    const move = k ? `${k + 1 >> 1}${k % 2 ? "." : "…"} ${line[k - 1]}` : T("White moves first."), here = k > 0 && (k - 1 === key || key === line.length && k === key);
    $("lesson-move").textContent = here ? T("Here it is: {move}", {move}) : move;
    $("step-back").disabled = !k; $("step-on").disabled = k === line.length; $("run").textContent = this.on ? T("Stop") : k === line.length ? T("Once more") : T("Go on");
  },
  async play() {
    const mine = ++this.run;
    this.on = true; this.show(this.at === this.line.length ? 0 : this.at);
    while (this.at < this.line.length) {
      await Promise.all([wait(this.at - 1 === this.key ? 2400 : 1250), this.board.still]);
      if (mine !== this.run) return;
      this.on = this.at < this.line.length - 1; this.show(this.at + 1);
    }
  },
  stop(by = 0) { this.run++; this.on = false; if (this.line) this.show(Math.min(this.line.length, Math.max(0, this.at + by))); },
};
$("run").onclick = () => { if (Lesson.on) Lesson.stop(); else if (Lesson.line) Lesson.play(); else Lesson.open(Lesson.type); };
$("step-back").onclick = () => Lesson.stop(-1);
$("step-on").onclick = () => Lesson.stop(1);
$("lesson").addEventListener("close", () => Lesson.stop());

/* ---- A new puzzle ---- */
// Composed by workers in this browser, as many as it can do at the same time. After some seconds the best of all is taken.
const ENOUGH = 10000;
let workers = [];
function stop(text = () => "") {
  workers.forEach(w => { w.terminate(); }); workers = [];
  tell("compose", () => T("Make a new puzzle")); $("shortest").disabled = $("make-type").disabled = false; tell("making", text);
}
function compose() {
  const from = performance.now(), done = [], shortest = +$("shortest").value, type = $("make-type").value;
  let best = null;
  const hear = k => ({data: {error, tried, puzzle}}) => {
    if (error) return stop(() => T(error));
    done[k] = tried;
    if (puzzle && (!best || puzzle.score > best.score)) best = puzzle;
    const time = performance.now() - from, n = done.reduce((a, b) => a + b, 0), s = Math.round(time / 1000);
    if (best && time > ENOUGH) {
      const p = User.keep(best);
      if (Index.n) { Index.add([p]); number = shelves(); }
      stop(); $("maker").close(); set = null;
      inform(T("Made from {n} positions, and proved to have only one solution.", {n}));
      return go(address(p.id, "mine=own"));
    }
    tell("making", () => best ? T("Composing… {s} s, {n} positions tried, one found, looking for a better one.", {s, n}) : T("Composing… {s} s, {n} positions tried.", {s, n}));
  };
  tell("compose", () => T("Stop")); $("shortest").disabled = $("make-type").disabled = true; tell("making", () => T("Composing…"));
  for (let k = 0; k < Math.min(4, Math.max(1, (navigator.hardwareConcurrency || 2) - 1)); k++) {
    const w = new Worker("/composer.js");
    w.onmessage = hear(k); w.onerror = () => stop(() => T("This browser cannot compose puzzles."));
    w.postMessage({seed: crypto.getRandomValues(new Uint32Array(1))[0], shortest, type});
    workers.push(w);
  }
}
$("compose").onclick = () => { if (workers.length) stop(); else compose(); };
$("maker").addEventListener("close", () => { if (workers.length) stop(); });
// The composer says which types it can be asked for. As long as it knows none, there is no question.
let wanted = "", able = null;
function kinds() {
  $("kind").hidden = !able?.length;
  $("make-type").replaceChildren(new Option(T("any type"), ""), ...GROUPS.map(([, name, list]) => { const g = make("optgroup", {label: T(name)}); g.append(...list.filter(([t]) => able?.includes(t)).map(([t]) => new Option(nameOf(t), t))); return g; }).filter(g => g.children.length));
  $("make-type").value = able?.includes(wanted) ? wanted : "";
}
$("make-type").onchange = e => { wanted = e.target.value; };
function maker(type) {
  wanted = type; kinds(); cover($("maker"));
  if (able) return;
  const w = new Worker("/composer.js");
  w.onmessage = ({data: {types = []}}) => { able = types; w.terminate(); kinds(); };
  w.postMessage({});
}

document.addEventListener("click", async e => {
  const {make, lesson, any, copy} = e.target.closest("button")?.dataset ?? {};
  if (make !== undefined) maker(make);
  if (lesson !== undefined) Lesson.open(lesson);
  if (any !== undefined) random();
  if (copy !== undefined) try { await navigator.clipboard.writeText(location.href); inform(T("Link copied.")); } catch { inform(location.href); }
});

// The menu of languages calls this: everything stays as it is, only the words change.
function relabel() {
  for (const [id, text] of Object.entries(said)) $(id).textContent = text();
  orders(); filters(); kinds(); redraw();
  if (puzzle && board.now) board.draw();
}
function redraw() {
  if (puzzle) { dress(); place(); }
  if (view === "library") shelve();
  if (view === "boards") gallery();
}
// Another tab has solved something, or marked a favourite.
addEventListener("storage", e => { if (User.heard(e.key) && Index.n) { Index.remember(); number = shelves(); redraw(); } });
function orders() { $("order").replaceChildren(...Object.entries(ORDERS).map(([key, name]) => new Option(T(name), key, false, key === wish.order))); }

orders(); filters(); settle();
library().catch(error => inform(failed(error)));
$("skip").onclick = () => $("grid").querySelector("a")?.focus();
route();
