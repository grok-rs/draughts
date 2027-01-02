// The board and the clicks on it, for the game, online play and the puzzles.
const squares = text => text.split(/[-:]/);

function pieces(fen) {
  const found = {};
  for (const field of fen.split(":").slice(1)) {
    if (!"WB".includes(field[0])) continue;
    for (const item of field.slice(1).split(",").filter(Boolean))
      found[item.slice(-2)] = {color: field[0], king: item.length === 3};
  }
  return found;
}

// The same position gives the same text, in whatever order it was written, and whoever is to move.
const looks = fen => Object.entries(pieces(fen)).map(([sq, {color, king}]) => sq + color + king).sort().join();
// The squares between two on a diagonal.
function between(from, to) {
  const [x, y, u, v] = [from.charCodeAt(0), +from[1], to.charCodeAt(0), +to[1]];
  return Array.from({length: Math.max(0, Math.abs(u - x) - 1)}, (_, i) => String.fromCharCode(x + Math.sign(u - x) * (i + 1)) + (y + Math.sign(v - y) * (i + 1)));
}
// The position after a move that is known to be possible.
function after(fen, move) {
  const at = pieces(fen), path = squares(move), piece = at[path[0]], far = piece.color === "W" ? "8" : "1";
  delete at[path[0]];
  if (move.includes(":")) path.slice(1).forEach((to, i) => { for (const sq of between(path[i], to)) delete at[sq]; });
  if (path.slice(1).some(sq => sq[1] === far)) piece.king = true;  // also on the way
  at[path.at(-1)] = piece;
  const list = c => Object.keys(at).filter(sq => at[sq].color === c).map(sq => (at[sq].king ? "K" : "") + sq).join(",");
  return `${piece.color === "W" ? "B" : "W"}:W${list("W")}:B${list("B")}`;
}

class Board {
  // `played` gets the text of the move that the clicks choose.
  constructor(element, played) { this.element = element; this.played = played; this.picks = null; this.still = Promise.resolve(); }
  // Several captures end on this square. A page can say here that the board now asks for the way.
  unsure(square) {}

  // `legal` are the moves that can be clicked; `last` is the move to highlight; `hint` a square to show.
  show({fen, legal = [], last = "", below = "W", hint = ""}) {
    const before = this.now?.fen, same = before && looks(before) === looks(fen);
    if (!same) this.rest();
    this.now = {fen, legal, last, below, hint};
    this.picks = null;
    if (before !== fen) this.pointed = null;
    // Only a move that was just made is seen on its way. Not a step back, or to somewhere else in a game.
    if (!same && before && last && pieces(before)[last.slice(0, 2)] && looks(after(before, last)) === looks(fen)) this.slide(before, last);
    this.draw();
  }

  // Lets a piece travel to where it now stands, and each man it takes leaves the board when the piece has passed it. They
  // are copies on a layer above the squares, so the board can be drawn anew meanwhile; the piece itself is hidden so long.
  slide(before, move) {
    if (matchMedia("(prefers-reduced-motion: reduce)").matches) return;
    const at = pieces(before), path = squares(move), {below} = this.now, start = path[0], {color, king} = at[start];
    const layer = Object.assign(document.createElement("div"), {className: "motion"}), timers = [];
    const spot = sq => { const x = "abcdefgh".indexOf(sq[0]), y = sq[1] - 1; return below === "W" ? [x, 7 - y] : [7 - x, y]; };
    const put = (sq, {color, king}) => {
      const copy = document.createElement("span"), [x, y] = spot(sq);
      copy.style.left = 12.5 * x + "%"; copy.style.top = 12.5 * y + "%";
      copy.innerHTML = `<span class="p ${color.toLowerCase()}${king ? " k" : ""}"></span>`;
      layer.append(copy);
      return copy;
    };
    // A longer way takes longer, but nobody waits long for the longest capture.
    const legs = path.slice(1).map((to, i) => ({to, over: between(path[i], to)})), time = ({over}) => 170 + 50 * over.length;
    const whole = legs.reduce((sum, leg) => sum + time(leg), 0), pace = Math.min(1, 1600 / whole), [x, y] = spot(start), LEAVE = 200;
    const frames = [{transform: "none", offset: 0}];
    let now = 0;
    for (const leg of legs) {
      const long = time(leg) * pace, [u, v] = spot(leg.to);
      leg.over.forEach((sq, i) => {
        if (!at[sq] || sq === start) return;
        // The piece starts and stops softly, so it is over a square at this part of its time.
        const part = Math.acos(1 - 2 * (i + 1) / (leg.over.length + 1)) / Math.PI;
        put(sq, at[sq]).animate([{opacity: 1, transform: "none"}, {opacity: 0, transform: "scale(.55)"}], {delay: now + long * part, duration: LEAVE, easing: "ease-in", fill: "both"});
      });
      now += long;
      frames.push({transform: `translate(${100 * (u - x)}%, ${100 * (v - y)}%)`, offset: Math.min(1, now / (whole * pace))});
    }
    const piece = put(start, {color, king}), crowned = king ? -1 : legs.findIndex(({to}) => to[1] === (color === "W" ? "8" : "1"));
    piece.animate(frames.map(frame => ({...frame, easing: "cubic-bezier(.37,0,.63,1)"})), {duration: now, fill: "both"});
    if (crowned >= 0) timers.push(setTimeout(() => piece.firstChild.classList.add("k"), frames[crowned + 1].offset * now));
    timers.push(setTimeout(() => this.rest(), now + (move.includes(":") ? LEAVE / 2 : 0)));
    this.element.append(layer);
    this.still = new Promise(done => { this.motion = {layer, timers, done, below, end: path.at(-1)}; });
  }
  // Ends what is moving. `still` can be waited for: it is there when nothing moves any more.
  rest() {
    const {motion} = this;
    if (!motion) return;
    this.motion = null; motion.timers.forEach(clearTimeout); motion.layer.remove(); motion.done();
    const piece = this.element.querySelector(`[data-sq=${motion.end}] .p`);
    if (piece) piece.style.visibility = "";
  }

  // An arrow along a move, or none. Laid over the squares, so that nothing has to be drawn anew for it.
  // draw() takes it away with the squares and lays it again; show() forgets it, as a move of the position before.
  point(move) {
    this.pointed = move;
    this.element.querySelector(".way")?.remove();
    if (!move) return;
    const way = squares(move).map(name => {
      // From the order of the squares: their places in pixels are rounded, which puts the arrow off centre.
      const i = [...this.element.children].indexOf(this.element.querySelector(`[data-sq=${name}]`));
      return [(i & 7) + .5, (i >> 3) + .5];
    });
    // From the middle of the piece it would cross the crown of a king, and its own tip when a capture ends where it began.
    const [[x, y], [u, v]] = way, edge = .39 * Math.SQRT1_2;  // the radius of `.p` in style.css, along a diagonal
    way[0] = [x + edge * Math.sign(u - x), y + edge * Math.sign(v - y)];
    this.element.insertAdjacentHTML("beforeend", `<svg class="way" viewBox="0 0 8 8"><marker id="tip" viewBox="0 0 4 4" refX="2.5" refY="2" markerWidth="3.4" markerHeight="3.4" orient="auto"><path d="M0 0L4 2L0 4z"/></marker><polyline points="${way.join(" ")}" marker-end="url(#tip)"/></svg>`);
  }

  draw() {
    const {fen, legal, last, below, hint} = this.now, at = pieces(fen), picks = this.picks;
    const marked = last ? squares(last) : [], can = new Set(legal.map(m => m.slice(0, 2)));
    const to = new Set((picks || []).flatMap(p => [p.path[p.at + 1], picks.asked ? null : p.path.at(-1)]).filter(Boolean));
    const here = picks && picks[0].path[picks[0].at];
    const keep = document.activeElement?.dataset?.sq;
    if (this.motion && this.motion.below !== below) this.rest();
    // The layer of a move stays where it is: taken out and put back, its pieces could jump.
    for (const old of [...this.element.children]) if (old !== this.motion?.layer) old.remove();
    this.element.prepend(...Array.from({length: 64}, (_, i) => {
      let row = i >> 3, col = i & 7;
      if (below === "W") row = 7 - row; else col = 7 - col;
      const name = "abcdefgh"[col] + (row + 1), dark = (row + col) % 2 === 0;
      const sq = document.createElement(dark ? "button" : "div");
      sq.className = "sq" + (dark ? " d" : "");
      if (!dark) return sq;
      sq.dataset.sq = name;
      const p = at[name];
      sq.ariaLabel = name + (p ? ", " + (p.color === "W" ? p.king ? T("white king") : T("white man") : p.king ? T("black king") : T("black man")) : "");
      sq.innerHTML = `<i>${name}</i>` + (p ? `<span class="p ${p.color.toLowerCase()}${p.king ? " k" : ""}"></span>` : "");
      if (marked.includes(name)) sq.classList.add("last");
      if (can.has(name)) sq.classList.add("can");
      if (here === name || hint === name || (picks && picks[0].path[0] === name)) sq.classList.add("sel");
      if (to.has(name)) sq.classList.add("to");
      sq.onclick = () => this.click(name);
      return sq;
    }));
    const coming = this.motion && this.element.querySelector(`[data-sq=${this.motion.end}] .p`);
    if (coming) coming.style.visibility = "hidden";
    if (keep) this.element.querySelector(`[data-sq=${keep}]`)?.focus();
    this.point(this.pointed);
  }

  // A chosen move is seen at once. The page asks the server meanwhile, and shows the old position again if that fails.
  make(move) {
    const {fen, below} = this.now;
    this.show({fen: after(fen, move), last: move, below});
    this.played(move);
  }

  click(name) {
    if (this.setup) return this.setup(name);
    const {legal} = this.now;
    if (!legal.length) return;
    if (this.picks) {
      const done = this.picks.find(p => p.path[p.at] === name && p.at === p.path.length - 1);
      if (done) return this.make(done.text);
      // The end is enough for a capture, unless another one ends there, too, and takes other pieces. Then the way has to be
      // shown square by square: a guess could lose the game.
      const {asked} = this.picks, step = p => p.path[p.at + 1] === name, end = p => p.path.at(-1) === name, onWay = asked && this.picks.some(step);
      if (!onWay && this.picks.filter(end).length > 1) { this.picks.asked = true; this.draw(); return this.unsure(name); }
      const next = this.picks.flatMap(p => step(p) ? [{...p, at: p.at + 1}] : end(p) && !onWay ? [{...p, at: p.path.length - 1}] : []);
      if (next.length === 1) return this.make(next[0].text);
      if (next.length) { this.picks = Object.assign(next, {asked}); return this.draw(); }
    }
    const own = legal.filter(m => m.startsWith(name));
    this.picks = own.length ? own.map(text => ({text, path: squares(text), at: 0})) : null;
    this.draw();
  }
}

// The board of a game: the squares that somebody can choose, and only those, are stops of the Tab key.
class Table extends Board {
  constructor(element, played) {
    super(element, played);
    // A click that a key made has no count. Only while it lasts the focus may move, not when the board is drawn for another reason.
    element.addEventListener("click", e => { this.keys = !e.detail; }, true);
    element.addEventListener("click", () => { this.keys = false; });
    element.addEventListener("keydown", e => {
      if (e.key !== "Escape" || !this.picks) return;
      const from = this.picks[0].path[0];
      this.picks = null; this.draw(); element.querySelector(`[data-sq=${from}]`).focus();
    });
  }
  draw() {
    super.draw();
    if (this.setup) return;  // before a game any square may be chosen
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

// Not AbortSignal.timeout, which Safari before 16 lacks: the call failed there every time.
const within = ms => { const stop = new AbortController(); setTimeout(() => stop.abort(), ms); return stop.signal; };

// Every browser has its own words for a lost connection, but all of them throw a TypeError. What stands before the server says
// that it is late or down, and not in JSON.
const reached = answer => answer.catch(error => {
  throw error instanceof TypeError ? new Error("The server cannot be reached. Please try again.") : error instanceof SyntaxError ? new Error("The server does not answer.") : error;
});

async function ask(path, body, signal) {
  const r = await reached(fetch(path, {method: "POST", headers: {"Content-Type": "application/json"}, body: JSON.stringify(body), signal}));
  const answer = await reached(r.json());
  if (!r.ok) throw new Error(answer.error);
  return answer;
}

// An error for people to read. `text` says it again when the language of the page has changed.
const fault = text => Object.assign(new Error(text()), {text});

// Games as text, in PDN: headers, moves, (variations) and {comments}. A game is a tree of {move, comment, children};
// the first child continues the line and the others are variations. `sign` is what an author wrote behind a move: ! or ??.

const START = "W:Wa1,c1,e1,g1,b2,d2,f2,h2,a3,c3,e3,g3:Bb6,d6,f6,h6,a7,c7,e7,g7,b8,d8,f8,h8";
const TOKEN = /\{[^}]*\}|;[^\n]*|\[\s*\w+\s+"(?:[^"\\]|\\.)*"\s*\]|[()]|[^\s(){};]+/g;
const RESULT = /^(\*|[012]-[012]|1\/2-1\/2|½-½)$/;
const MARKS = ["", "!", "?", "!!", "??", "!?", "?!"];  // by their numbers in PDN: $1 is !
const isTag = token => /^\[\s*\w+\s+"/.test(token);
// What only looks like the sign of a move or a position becomes that sign: the long dashes of word processors, and Cyrillic letters.
// One sign takes the place of one, so nothing in a text moves.
const CYRILLIC = "асехкАВСЕНКХ", LATIN = "acexkABCEHKX";
const latin = text => text.replace(/[\u2010-\u2015\u2212]/g, "-").replace(/[асехкАВСЕНКХ]/g, c => LATIN[CYRILLIC.indexOf(c)]);
// The name of a square in numbers, where b8 is 1 and g1 is 32.
const field = n => { const rank = 8 - (n - 1 >> 2); return (rank % 2 ? "aceg" : "bdfh")[(n - 1) % 4] + rank; };

function writeGame(root, first, result = "*", tags = {}) {
  const late = root[0] === "B" ? 1 : 0;
  const note = n => n.comment?.trim() ? [`{${n.comment.trim().replaceAll("{", "(").replaceAll("}", ")")}}`] : [];
  const line = (start, ply) => {
    const out = [];
    for (let n = start, i = ply, number = true; n; n = n.children[0], i++) {
      const white = (i + late) % 2 === 0;
      if (white || number) out.push(((i + late) >> 1) + 1 + (white ? "." : "..."));
      out.push(n.move + (n.sign ?? ""), ...note(n));
      number = !!note(n).length;
      if (n !== start || start === first.children[0])
        for (const other of n.parent.children.slice(1)) { out.push(`(${line(other, i)})`); number = true; }
    }
    return out.join(" ");
  };
  const all = {...tags, GameType: "25", ...(root === START ? {} : {FEN: root}), Result: result};
  const head = Object.entries(all).map(([name, value]) => `[${name} "${value.replace(/[\\"]/g, "\\$&")}"]`);
  return head.join("\n") + "\n\n" + [...note(first), ...(first.children.length ? [line(first.children[0], 0)] : []), result].join(" ");
}

// A position in the form the engine reads, or null.
function readPosition(text) {
  const fen = latin(text).trim().replace(/\.$/, "").replace(/\s/g, "");
  if (!/^[WB]:[WB][^:]*:[WB][^:]*(:[HF]\d+)*$/i.test(fen)) return null;
  const sides = {W: [], B: []};
  for (const part of fen.split(":").slice(1, 3)) {
    // Other programs write neighbours as a range: 9-12, or K9-12.
    const items = part.slice(1).split(",").flatMap(item => { const [, king, from, to] = /^(K?)(\d{1,2})-(\d{1,2})$/i.exec(item) ?? []; return from ? Array.from({length: Math.max(0, to - from + 1)}, (_, i) => king + (+from + i)) : item || []; });
    for (const item of items) {
      const [, king, square] = /^(K?)([a-h][1-8]|[1-9]|[12]\d|3[0-2])$/i.exec(item) || [];
      if (!square) throw fault(() => T("“{item}” is not a square. Squares are written like c3, and kings like Kc3.", {item}));
      sides[part[0].toUpperCase()].push((king ? "K" : "") + (/^\d/.test(square) ? field(+square) : square.toLowerCase()));
    }
  }
  return `${fen[0].toUpperCase()}:W${sides.W}:B${sides.B}`;
}

// A position at the beginning of a text. Its squares have commas between them, so the number of a first move behind it is none of them.
const LEAD = (one => new RegExp(String.raw`^[WB]\s*:\s*[WB][^:]*:\s*[WB](${one}(\s*,${one})*|(\s*(K\s*)?[a-h][1-8]\s*(,|(?=[\s.:]|$)))*)(\s*:\s*[HF]\s*\d+)*\.?(?=\s|$)`, "i"))(String.raw`\s*(K\s*)?\d+(\s*-\s*\d+)?`);

// The texts of the games in a file. A game begins with headers, or after the result of the one before.
function splitGames(text) {
  // Headers and comments stay as they are written. A position in front loses its blanks: between two of them the range 1-2 would be a result.
  text = text.replace(/^\uFEFF/, "").replace(TOKEN, t => isTag(t) || "{;".includes(t[0]) ? t : latin(t)).trimStart().replace(LEAD, fen => fen.replace(/\s/g, ""));
  const starts = [];
  let state = "", depth = 0;
  for (const {0: token, index} of text.matchAll(TOKEN)) {
    const tag = isTag(token), said = token[0] === "{" || token[0] === ";";
    if (!state || (tag ? state !== "head" : state === "done" && !said)) { starts.push(index); state = "head"; depth = 0; }
    if (tag || said) continue;
    state = "moves";
    if (token === "(") depth++;
    else if (token === ")") depth--;
    else if (depth <= 0 && RESULT.test(token)) state = "done";
  }
  return starts.map((from, i) => text.slice(from, starts[i + 1]));
}

function readTags(text) {
  const tags = {};
  for (const [token] of text.matchAll(TOKEN))
    if (isTag(token)) { const [, name, value] = /^\[\s*(\w+)\s+"(.*)"\s*\]$/s.exec(token); tags[name] = value.replace(/\\(.)/gs, "$1"); }
  return tags;
}

// The tree in a text: PDN, moves alone, or a position with or without moves. Moves are as written, not yet checked.
// Of several games the first is read.
function readGame(text) {
  [text = ""] = splitGames(text);
  const {FEN, Result, GameType, SetUp, ...tags} = readTags(text);
  if (GameType && !/^25\b/.test(GameType)) throw fault(() => T("This is not a game of Russian draughts."));
  let rest = text.replace(TOKEN, t => isTag(t) ? " " : t).trim(), root = START, result = RESULT.test(Result) ? Result : "*";
  if (FEN) {
    root = readPosition(FEN);
    if (!root) throw fault(() => T("The position in the FEN header cannot be read."));
  }
  // What only looks like a position is given to readPosition() as a whole: it says what is wrong there.
  const lead = LEAD.exec(rest)?.[0] ?? rest, given = readPosition(lead);
  if (given) { root = given; rest = rest.slice(lead.length); }
  const first = {parent: null, children: []}, open = [];
  let at = first;
  for (const token of rest.match(TOKEN) || []) {
    if (token[0] === "{" || token[0] === ";") {
      const said = token.replace(/^[{;]|\}$/g, "").trim();
      if (said) at.comment = at.comment ? at.comment + "\n" + said : said;
    } else if (token === "(") {
      if (!at.parent) throw fault(() => T("A variation begins before the first move."));
      open.push(at); at = at.parent;
    } else if (token === ")") {
      if (!open.length) throw fault(() => T("A bracket closes that was never opened."));
      at = open.pop();
    } else if (RESULT.test(token)) {
      if (!open.length && token !== "*") result = token;
    } else if (token[0] === "$") {
      const sign = MARKS[token.slice(1)];
      if (sign && at.parent) at.sign = sign;
    } else if (!/^\d+$/.test(token)) {
      const [sign] = /[!?]*$/.exec(token.replace(/[+#]+$/, ""));
      if (token === sign && MARKS.includes(sign) && at.parent) { at.sign = sign; continue; }  // with a blank before it
      let move = token.replace(/^\d+[.…]+|^[.…]+/, "").replace(/[!?+#]+$/, "").toLowerCase();
      if (!move) continue;
      if (/^([1-9]|[12]\d|3[0-2])([-:x×*]([1-9]|[12]\d|3[0-2]))+$/.test(move)) move = move.replace(/\d+/g, n => field(+n));
      if (!/^[a-h][1-8]?([-:x×*]?[a-h][1-8])+$/.test(move)) throw fault(() => T("“{token}” is not a move.", {token}));
      const next = {move, parent: at, children: [], ...MARKS.includes(sign) && sign && {sign}};
      at.children.push(next); at = next;
    }
  }
  if (open.length) throw fault(() => T("A variation is not closed."));
  return {root, first, tags, result};
}

// The games in a file or a text that was pasted: {tags, result, read}, where `read` gives the tree.
function readFile(bytes) {
  if (new TextDecoder("latin1").decode(bytes.subarray(0, 15)) === "SQLite format 3") return readRvb(bytes);
  let text;
  try { text = new TextDecoder("utf-8", {fatal: true}).decode(bytes); }
  catch { text = new TextDecoder("windows-1251").decode(bytes); }  // older Russian programs
  return readText(text);
}
function readText(text) {
  return splitGames(text).map(one => {
    const tags = readTags(one), end = one.match(TOKEN).findLast(t => RESULT.test(t));
    return {tags, result: end && end !== "*" ? end : tags.Result || "*", read: () => readGame(one)};
  });
}
