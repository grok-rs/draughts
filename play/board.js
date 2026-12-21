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
      sq.innerHTML = `<i>${name}</i>` + (p ? `<span class="p ${p.color.toLowerCase()}">${p.king ? "♛" : ""}</span>` : "");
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

async function ask(path, body) {
  const r = await fetch(path, {method: "POST", headers: {"Content-Type": "application/json"}, body: JSON.stringify(body)});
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

function writeGame(root, first, result = "*") {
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
  const head = ['[GameType "25"]', ...(root === START ? [] : [`[FEN "${root}"]`]), `[Result "${result}"]`];
  return head.join("\n") + "\n\n" + [...note(first), ...(first.children.length ? [line(first.children[0], 0)] : []), result].join(" ");
}

// A position in the form the engine reads, or null.
function readPosition(text) {
  const fen = text.trim().replace(/\.$/, "").replace(/\s/g, "");
  if (!/^[WB]:[WB][^:]*:[WB][^:]*(:[HF]\d+)*$/i.test(fen)) return null;
  const sides = {W: [], B: []};
  for (const field of fen.split(":").slice(1, 3)) {
    for (const item of field.slice(1).split(",").filter(Boolean)) {
      if (!/^K?[a-h][1-8]$/i.test(item)) throw new Error(`“${item}” is not a square. Squares are written like c3, and kings like Kc3.`);
      sides[field[0].toUpperCase()].push((item.length === 3 ? "K" : "") + item.slice(-2).toLowerCase());
    }
  }
  return `${fen[0].toUpperCase()}:W${sides.W}:B${sides.B}`;
}

// The tree in a text: PDN, moves alone, or a position with or without moves. Moves are as written, not yet checked.
function readGame(text) {
  let rest = text.replace(/^\uFEFF/, "").trim(), root = START;
  for (let m; (m = /^\[\s*(\w+)\s+"([^"]*)"\s*\]\s*/.exec(rest)); rest = rest.slice(m[0].length))
    if (m[1].toUpperCase() === "FEN") {
      root = readPosition(m[2]);
      if (!root) throw new Error("The position in the FEN header cannot be read.");
    }
  const lead = /^[WB]:\s*[WB][^:]*:\s*[WB](\s*K?[a-h][1-8]\s*(,|(?=[\s.:]|$)))*(:[HF]\d+)*\.?(?=\s|$)/i.exec(rest);
  if (lead) { root = readPosition(lead[0]); rest = rest.slice(lead[0].length); }
  const first = {parent: null, children: []}, open = [];
  let at = first;
  for (const token of rest.match(/\{[^}]*\}|;[^\n]*|[()]|[^\s(){};]+/g) || []) {
    if (token[0] === "{" || token[0] === ";") {
      const said = token.replace(/^[{;]|\}$/g, "").trim();
      if (said) at.comment = at.comment ? at.comment + "\n" + said : said;
    } else if (token === "(") {
      if (!at.parent) throw new Error("A variation begins before the first move.");
      open.push(at); at = at.parent;
    } else if (token === ")") {
      if (!open.length) throw new Error("A bracket closes that was never opened.");
      at = open.pop();
    } else if (/^(\*|[012]-[012]|1\/2-1\/2)$/.test(token)) {
      if (!open.length) break;  // a file can hold more games; the first is read
    } else if (token[0] !== "$") {
      const move = token.replace(/^\d*[.…]*/, "").replace(/[!?+#]+$/, "").toLowerCase();
      if (!move) continue;
      if (!/^[a-h][1-8]?([-:x×*]?[a-h][1-8])+$/.test(move)) throw new Error(`“${token}” is not a move.`);
      const next = {move, parent: at, children: []};
      at.children.push(next); at = next;
    }
  }
  if (open.length) throw new Error("A variation is not closed.");
  return {root, first};
}

// The legal move that is meant: also c3xe5, c3e5, ce5 and captures without the squares between.
function findMove(written, legal) {
  const named = written.match(/[a-h][1-8]/g), short = !/^[a-h][1-8]/.test(written);
  const fits = legal.filter(m => {
    const path = squares(m);
    if (short ? path[0][0] !== written[0] : path[0] !== named[0]) return false;
    if (path.at(-1) !== named.at(-1)) return false;
    let i = 0;
    for (const sq of path) if (sq === named[i]) i++;
    return short || i === named.length;
  });
  return legal.find(m => m === written) || (fits.length === 1 ? fits[0] : null);
}
