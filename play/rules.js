// The rules of Russian draughts for the page of the analysis, which asks no server: the moves of a position, what a move makes of it, and
// the moves of a game as people write them. The engine has the last word: check.mjs compares both.
// A field is a number: file + 8 * rank, a1 is 0. A board is an Int8Array(64): 1 a white man, 2 a white king, -1 and -2 black.
const Rules = (() => {
  const nameOf = i => "abcdefgh"[i & 7] + ((i >> 3) + 1), indexOf = sq => sq.charCodeAt(0) - 97 + 8 * (sq[1] - 1);
  const WAYS = [[1, 1], [-1, 1], [1, -1], [-1, -1]];
  const STEP = WAYS.map(([x, y]) => x + 8 * y);
  // How many fields there are from each field to the edge, in each direction.
  const ROOM = WAYS.map(([x, y]) => Int8Array.from({length: 64}, (_, i) => Math.min(x > 0 ? 7 - (i & 7) : i & 7, y > 0 ? 7 - (i >> 3) : i >> 3)));

  function readBoard(fen) {
    const at = new Int8Array(64);
    for (const field of fen.split(":").slice(1)) {
      if (!"WB".includes(field[0])) continue;
      for (const item of field.slice(1).split(",").filter(Boolean)) at[indexOf(item.slice(-2))] = (field[0] === "W" ? 1 : -1) * (item.length === 3 ? 2 : 1);
    }
    return {at, side: fen[0] === "W" ? 1 : -1};
  }
  function writeBoard({at, side}) {
    const list = s => Array.from(at, (p, i) => p * s > 0 ? (Math.abs(p) === 2 ? "K" : "") + nameOf(i) : "").filter(Boolean).join(",");
    return `${side > 0 ? "W" : "B"}:W${list(1)}:B${list(-1)}`;
  }

  // All moves: {from, to, way, taken, piece}. `piece` is what stands there afterwards. Of two ways that end alike only the first is kept.
  function movesOf({at, side}) {
    const found = [], seen = new Set();
    const jumps = (from, here, piece, way, taken) => {
      let on = false;
      for (let d = 0; d < 4; d++) {
        let over = here, left = ROOM[d][here];
        do { over += STEP[d]; left--; } while (Math.abs(piece) === 2 && left > 0 && !at[over]);
        if (left < 1 || at[over] * side >= 0 || taken.includes(over)) continue;
        const lands = [];
        for (let land = over + STEP[d]; left > 0 && !at[land]; land += STEP[d], left--) { lands.push(land); if (Math.abs(piece) === 1) break; }
        if (!lands.length) continue;
        on = true;
        // Behind a piece a king has to choose a field from where the capture goes on, if there is one.
        const more = [...taken, over], next = lands.map(land => ({land, as: Math.abs(piece) === 1 && (land >> 3) === (side > 0 ? 7 : 0) ? 2 * side : piece}));
        const going = next.filter(({land, as}) => canJump(land, as, more));
        for (const {land, as} of going.length ? going : next) jumps(from, land, as, [...way, land], more);
      }
      if (!on && taken.length) {
        const key = from + "/" + here + "/" + [...taken].sort((a, b) => a - b) + "/" + piece;
        if (!seen.has(key)) { seen.add(key); found.push({from, to: here, way, taken, piece}); }
      }
    };
    const canJump = (here, piece, taken) => {
      for (let d = 0; d < 4; d++) {
        let over = here, left = ROOM[d][here];
        if (left < 2) continue;
        do { over += STEP[d]; left--; } while (Math.abs(piece) === 2 && left > 1 && !at[over]);
        if (left > 0 && at[over] * side < 0 && !taken.includes(over) && !at[over + STEP[d]]) return true;
      }
      return false;
    };
    for (let i = 0; i < 64; i++) if (at[i] * side > 0) { const p = at[i]; at[i] = 0; jumps(i, i, p, [i], []); at[i] = p; }
    if (found.length) return found;
    for (let i = 0; i < 64; i++) {
      const p = at[i];
      if (p * side <= 0) continue;
      for (let d = 0; d < 4; d++) {
        const king = Math.abs(p) === 2;
        if (!king && (WAYS[d][1] !== side)) continue;
        for (let to = i + STEP[d], left = ROOM[d][i]; left > 0 && !at[to]; to += STEP[d], left--) {
          found.push({from: i, to, way: [i, to], taken: [], piece: !king && (to >> 3) === (side > 0 ? 7 : 0) ? 2 * side : p});
          if (!king) break;
        }
      }
    }
    return found;
  }
  const textOf = m => m.way.map(nameOf).join(m.taken.length ? ":" : "-");
  function doMove({at, side}, m) {
    const next = at.slice();
    next[m.from] = 0; for (const i of m.taken) next[i] = 0; next[m.to] = m.piece;
    return {at: next, side: -side};
  }
  // The same position gives the same text, however it was written.
  const keyOf = fen => writeBoard(readBoard(fen));
  // A move by its text, also when the way is written differently or squares are left out. Null if there is none, or more than one.
  function findMove(position, text) {
    const way = text.split(/[-:]/).map(indexOf), all = movesOf(position).filter(m => m.from === way[0] && m.to === way.at(-1));
    if (all.length < 2) return all[0] ?? null;
    const exact = all.filter(m => m.way.join() === way.join());
    if (exact.length) return exact[0];
    const near = all.filter(m => { let k = 0; for (const i of m.way) if (i === way[k]) k++; return k === way.length; });
    return near[0] ?? all[0];
  }
  // What the pages keep of a position, as the server says it: {fen, moves, result}. Draws by the rules depend on the game before, so they
  // are not seen here; the engine says them.
  const states = new Map();
  function stateOf(fen) {
    if (!states.has(fen)) {
      const position = readBoard(fen), moves = movesOf(position).map(textOf);
      if (states.size > 5000) states.clear();
      states.set(fen, {fen, moves, result: moves.length ? "*" : fen[0] === "W" ? "Black wins" : "White wins"});
    }
    return states.get(fen);
  }
  // The position after a move, or null if it is not possible.
  const follow = (fen, move) => { const position = readBoard(fen), m = findMove(position, move); return m && writeBoard(doMove(position, m)); };

  // The moves in the order of the program that writes .rvb files: see `listed` in wasm/game.mjs, which this repeats.
  function listed(fen, legal) {
    const kings = new Set(fen.match(/K[a-h][1-8]/g)?.map(k => k.slice(1))), white = fen[0] === "W";
    const at = sq => [sq.charCodeAt(0) - 97, sq[1] - 1], far = (a, b) => Math.abs(at(a)[0] - at(b)[0]);
    const bit = sq => { const [x, y] = at(sq); return (7 * (x + y) / 2 + (y - x) / 2 + 32) % 32; };
    const way = (a, b) => { const [x, y] = at(a), [u, v] = at(b); return (v > y ? 0 : 2) + (u > x ? 1 : 0); };
    const key = m => {
      const path = m.split(/[-:]/), [from, to] = path, d = way(from, to), king = kings.has(from);
      if (m.includes(":")) {
        const turns = path.slice(1).map((sq, i) => [[0, 2, 3, 1][way(path[i], sq)], king ? far(path[i], sq) : 0]).flat();
        return king ? [1, bit(from), ...turns] : [0, turns[0], bit(to), ...turns];
      }
      if (king) return [1, bit(from), [3, 0, 1, 2][d], d === 3 ? -far(from, to) : far(from, to)];
      return white ? [0, d % 2, bit(to)] : [0, 1 - d % 2, bit(from)];
    };
    const keys = new Map(legal.map(m => [m, key(m)]));
    return [...legal].sort((a, b) => {
      const [k, l] = [keys.get(a), keys.get(b)], i = k.findIndex((v, j) => v !== l[j]);
      return i < 0 ? 0 : k[i] - (l[i] ?? -1);
    });
  }

  // Replays moves as people and programs write them: "c3xe5" or "c3e5" for c3:e5 or c3:g7:e5, "ce5", or "#7", see `listed`. Where one can be
  // read in two ways, that is taken with which the game goes on. -> {states: [{fen, moves, result, move}, …], doubt}, as far as they fit, the
  // first position in front; `doubt` is the move that has two meanings to the end, or null. As `line` in wasm/game.mjs does it.
  function replay(fen, written) {
    let left = 4 * written.length + 100, best = [], whole = null, doubt = null;
    const plain = m => m.replace(/[-:x×*]/g, "");
    const walk = states => {
      const here = states.at(-1), at = states.length - 1, seen = new Set();
      if (states.length > best.length) best = states;
      if (at === written.length) {
        if (whole) doubt ??= states.findIndex((s, i) => s.move !== whole[i]?.move); else whole = states;
        return;
      }
      const text = plain(written[at]);
      let fits;
      if (text[0] === "#") fits = listed(here.fen, here.moves).slice(text.slice(1) - 1).slice(0, 1);
      else {
        const form = new RegExp("^" + (text.match(/[a-h][1-8]|[a-h]/g) ?? ["-"]).map(s => s[1] ? s : s + "[1-8]").join("(..)*") + "$");
        fits = here.moves.filter(m => plain(m) === text);
        if (!fits.length) fits = here.moves.filter(m => form.test(plain(m)));
      }
      for (const move of fits) {
        if (doubt !== null || left-- <= 0) return;
        const next = {...stateOf(follow(here.fen, move)), move};
        if (seen.has(next.fen)) continue;  // another way to the same position
        seen.add(next.fen);
        walk([...states, next]);
      }
    };
    walk([stateOf(keyOf(fen))]);
    return {states: whole ?? best, doubt};
  }
  return {keyOf, stateOf, follow, listed, replay};
})();
