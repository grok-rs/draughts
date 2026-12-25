// The board and the clicks on it, for the game and for the puzzles.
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

class Board {
  // `played` gets the text of the move that the clicks choose.
  constructor(element, played) { this.element = element; this.played = played; this.picks = null; }

  // `legal` are the moves that can be clicked; `last` is the move to highlight; `hint` a square to show.
  show({fen, legal = [], last = "", below = "W", hint = ""}) {
    const before = this.now?.fen;
    this.now = {fen, legal, last, below, hint};
    this.picks = null;
    this.draw();
    if (last && before && before !== fen) this.slide(before, last);
  }

  // Lets the piece of a move that was just made travel there. Not for steps back, or to somewhere else in a game.
  slide(before, move) {
    const path = squares(move), at = pieces(this.now.fen), place = name => this.element.querySelector(`[data-sq=${name}]`);
    const end = path.at(-1), piece = place(end)?.querySelector(".p");
    if (!piece || pieces(before)[path[0]]?.color !== at[end].color || (path[0] !== end && at[path[0]])) return;
    if (matchMedia("(prefers-reduced-motion: reduce)").matches) return;
    const to = place(end).getBoundingClientRect();
    piece.style.zIndex = 3;
    piece.animate(path.map(name => {
      const from = place(name).getBoundingClientRect();
      return {transform: `translate(${from.left - to.left}px, ${from.top - to.top}px)`};
    }), {duration: Math.min(180 * (path.length - 1), 540), easing: path.length > 2 ? "linear" : "ease-out"})
      .onfinish = () => { piece.style.zIndex = ""; };
  }

  // An arrow along a move, or none. Laid over the squares and not drawn with them: draw() makes the squares anew,
  // and that would cut short the slide of a move that was just made.
  point(move) {
    this.element.querySelector(".way")?.remove();
    if (!move) return;
    const way = squares(move).map(name => {
      const sq = this.element.querySelector(`[data-sq=${name}]`);
      return `${sq.offsetLeft / sq.offsetWidth + .5},${sq.offsetTop / sq.offsetHeight + .5}`;
    });
    this.element.insertAdjacentHTML("beforeend", `<svg class="way" viewBox="0 0 8 8"><marker id="tip" viewBox="0 0 4 4" refX="2.5" refY="2" markerWidth="3.4" markerHeight="3.4" orient="auto"><path d="M0 0L4 2L0 4z"/></marker><polyline points="${way.join(" ")}" marker-end="url(#tip)"/></svg>`);
  }

  draw() {
    const {fen, legal, last, below, hint} = this.now, at = pieces(fen), picks = this.picks;
    const marked = last ? squares(last) : [], can = new Set(legal.map(m => m.slice(0, 2)));
    const to = new Set((picks || []).flatMap(p => [p.path[p.at + 1], p.path.at(-1)]).filter(Boolean));
    const here = picks && picks[0].path[picks[0].at];
    const keep = document.activeElement?.dataset?.sq;
    this.element.replaceChildren(...Array.from({length: 64}, (_, i) => {
      let row = i >> 3, col = i & 7;
      if (below === "W") row = 7 - row; else col = 7 - col;
      const name = "abcdefgh"[col] + (row + 1), dark = (row + col) % 2 === 0;
      const sq = document.createElement(dark ? "button" : "div");
      sq.className = "sq" + (dark ? " d" : "");
      if (!dark) return sq;
      sq.dataset.sq = name;
      const p = at[name];
      sq.ariaLabel = name + (p ? `, ${p.color === "W" ? "white" : "black"} ${p.king ? "king" : "man"}` : "");
      sq.innerHTML = `<i>${name}</i>` + (p ? `<span class="p ${p.color.toLowerCase()}${p.king ? " k" : ""}"></span>` : "");
      if (marked.includes(name)) sq.classList.add("last");
      if (can.has(name)) sq.classList.add("can");
      if (here === name || hint === name || (picks && picks[0].path[0] === name)) sq.classList.add("sel");
      if (to.has(name)) sq.classList.add("to");
      sq.onclick = () => this.click(name);
      return sq;
    }));
    if (keep) document.querySelector(`[data-sq=${keep}]`)?.focus();
  }

  click(name) {
    if (this.setup) return this.setup(name);
    const {legal} = this.now;
    if (!legal.length) return;
    if (this.picks) {
      const done = this.picks.find(p => p.path[p.at] === name && p.at === p.path.length - 1);
      if (done) return this.played(done.text);
      const next = this.picks.flatMap(p => p.path[p.at + 1] === name ? [{...p, at: p.at + 1}]
        : p.path.at(-1) === name ? [{...p, at: p.path.length - 1}] : []);
      if (next.length === 1) return this.played(next[0].text);
      if (next.length) { this.picks = next; return this.draw(); }
    }
    const own = legal.filter(m => m.startsWith(name));
    this.picks = own.length ? own.map(text => ({text, path: squares(text), at: 0})) : null;
    this.draw();
  }
}

async function ask(path, body, signal) {
  const r = await fetch(path, {method: "POST", headers: {"Content-Type": "application/json"}, body: JSON.stringify(body), signal});
  const answer = await r.json();
  if (!r.ok) throw new Error(answer.error);
  return answer;
}

function listMoves(element, moves, startsBlack=false) {
  if (startsBlack && moves.length) moves = ["…", ...moves];
  element.replaceChildren(...moves.flatMap((m, i) => {
    const cell = document.createElement("div"); cell.textContent = m;
    if (i % 2) return [cell];
    const n = document.createElement("span"); n.textContent = i / 2 + 1 + ".";
    return [n, cell];
  }));
  element.scrollTop = 1e6;
}

// Games as text, in PDN: headers, moves, (variations) and {comments}. A game is a tree of {move, comment, children};
// the first child continues the line and the others are variations.

const START = "W:Wa1,c1,e1,g1,b2,d2,f2,h2,a3,c3,e3,g3:Bb6,d6,f6,h6,a7,c7,e7,g7,b8,d8,f8,h8";
const TOKEN = /\{[^}]*\}|;[^\n]*|\[\s*\w+\s+"(?:[^"\\]|\\.)*"\s*\]|[()]|[^\s(){};]+/g;
const RESULT = /^(\*|[012]-[012]|1\/2-1\/2|½-½)$/;
const isTag = token => /^\[\s*\w+\s+"/.test(token);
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
      out.push(n.move, ...note(n));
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
  const fen = text.trim().replace(/\.$/, "").replace(/\s/g, "");
  if (!/^[WB]:[WB][^:]*:[WB][^:]*(:[HF]\d+)*$/i.test(fen)) return null;
  const sides = {W: [], B: []};
  for (const part of fen.split(":").slice(1, 3)) {
    for (const item of part.slice(1).split(",").filter(Boolean)) {
      const [, king, square] = /^(K?)([a-h][1-8]|[1-9]|[12]\d|3[0-2])$/i.exec(item) || [];
      if (!square) throw new Error(`“${item}” is not a square. Squares are written like c3, and kings like Kc3.`);
      sides[part[0].toUpperCase()].push((king ? "K" : "") + (/^\d/.test(square) ? field(+square) : square.toLowerCase()));
    }
  }
  return `${fen[0].toUpperCase()}:W${sides.W}:B${sides.B}`;
}

// The texts of the games in a file. A game begins with headers, or after the result of the one before.
function splitGames(text) {
  text = text.replace(/^\uFEFF/, "");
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
  if (GameType && !/^25\b/.test(GameType)) throw new Error("This is not a game of Russian draughts.");
  let rest = text.replace(TOKEN, t => isTag(t) ? " " : t).trim(), root = START, result = RESULT.test(Result) ? Result : "*";
  if (FEN) {
    root = readPosition(FEN);
    if (!root) throw new Error("The position in the FEN header cannot be read.");
  }
  const lead = /^[WB]:\s*[WB][^:]*:\s*[WB](\s*K?[a-h][1-8]\s*(,|(?=[\s.:]|$)))*(:[HF]\d+)*\.?(?=\s|$)/i.exec(rest);
  if (lead) { root = readPosition(lead[0]); rest = rest.slice(lead[0].length); }
  const first = {parent: null, children: []}, open = [];
  let at = first;
  for (const token of rest.match(TOKEN) || []) {
    if (token[0] === "{" || token[0] === ";") {
      const said = token.replace(/^[{;]|\}$/g, "").trim();
      if (said) at.comment = at.comment ? at.comment + "\n" + said : said;
    } else if (token === "(") {
      if (!at.parent) throw new Error("A variation begins before the first move.");
      open.push(at); at = at.parent;
    } else if (token === ")") {
      if (!open.length) throw new Error("A bracket closes that was never opened.");
      at = open.pop();
    } else if (RESULT.test(token)) {
      if (!open.length && token !== "*") result = token;
    } else if (token[0] !== "$" && !/^\d+$/.test(token)) {
      let move = token.replace(/^\d+[.…]+|^[.…]+/, "").replace(/[!?+#]+$/, "").toLowerCase();
      if (!move) continue;
      if (/^([1-9]|[12]\d|3[0-2])([-:x×*]([1-9]|[12]\d|3[0-2]))+$/.test(move)) move = move.replace(/\d+/g, n => field(+n));
      if (!/^[a-h][1-8]?([-:x×*]?[a-h][1-8])+$/.test(move)) throw new Error(`“${token}” is not a move.`);
      const next = {move, parent: at, children: []};
      at.children.push(next); at = next;
    }
  }
  if (open.length) throw new Error("A variation is not closed.");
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
