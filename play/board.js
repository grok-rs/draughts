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
    this.now = {fen, legal, last, below, hint};
    this.picks = null;
    this.draw();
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

function listMoves(element, moves) {
  element.replaceChildren(...moves.flatMap((m, i) => {
    const cell = document.createElement("div"); cell.textContent = m;
    if (i % 2) return [cell];
    const n = document.createElement("span"); n.textContent = i / 2 + 1 + ".";
    return [n, cell];
  }));
  element.scrollTop = 1e6;
}
