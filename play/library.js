// What puzzles.js knows of all puzzles: the index that library.py makes, what this browser remembers, and the search. One pass
// over the columns finds what fits, counts what every other choice would give, and what one condition less would give.
const LEVELS = ["First steps", "Easy", "Medium", "Hard", "Very hard"], ENDS = ["taken", "locked", "zugzwang"];
const levelOf = rating => !rating ? 0 : rating < 1500 ? 1 : rating < 1800 ? 2 : rating < 2100 ? 3 : rating < 2400 ? 4 : 5;  // 0: not known
const levelName = level => T(LEVELS[level - 1]);
const PART = 50;  // as in library.py

/* ---- Boards as three numbers with a bit for each dark square, from a1, c1 to h8 ---- */
const PLACES = Array.from({length: 32}, (_, i) => "abcdefgh"[2 * (i & 3) + (i >> 2 & 1)] + ((i >> 2) + 1)), PLACE = Object.fromEntries(PLACES.map((name, i) => [name, i]));
const count = x => { x -= x >>> 1 & 0x55555555; x = (x & 0x33333333) + (x >>> 2 & 0x33333333); return Math.imul(x + (x >>> 4) & 0x0f0f0f0f, 0x01010101) >>> 24; };
const lowest = x => 31 - Math.clz32(x & -x);
function bits(fen) {
  let white = 0, black = 0, kings = 0;
  for (const [square, {color, king}] of Object.entries(pieces(fen))) {
    const bit = 1 << PLACE[square];
    if (color === "W") white |= bit; else black |= bit;
    if (king) kings |= bit;
  }
  return [white >>> 0, black >>> 0, kings >>> 0];
}

/* ---- What this browser remembers ---- */
// Without a storage everything works until the page is left.
const Store = {
  get(key, other) { try { return JSON.parse(localStorage.getItem(key)) ?? other; } catch { return other; } },
  // A list that is damaged counts as missing, so that the page still opens.
  list(key, other = []) { const all = this.get(key); return Array.isArray(all) ? all : other; },
  set(key, value) { try { localStorage.setItem(key, JSON.stringify(value)); } catch {} },
};
// Single entries may be damaged as well, and are left out.
const readable = fen => { try { return typeof fen === "string" && !!readPosition(fen); } catch { return false; } };
const whole = p => readable(p?.fen) && /^N\d+$/.test(p.id) && Array.isArray(p.moves) && !!p.moves.length && p.moves.every(move => typeof move === "string") && [p.ideas ?? [], p.types ?? []].every(Array.isArray);
// Positions under a name. Another tab may have written meanwhile, so a change is made to what is stored now.
class Kept {
  constructor(name) { this.name = name; this.all = new Map(); this.read(); }
  read() { const stored = Store.list(this.name, null); if (stored) this.all = new Map(stored.filter(readable).map(fen => [bits(fen).join(), fen])); }
  has(fen) { return this.all.has(bits(fen).join()); }
  put(fen, on) {
    this.read();
    if (on) this.all.set(bits(fen).join(), fen); else this.all.delete(bits(fen).join());
    Store.set(this.name, [...this.all.values()]);
  }
}
const User = {
  solved: new Kept("solved"),
  helped: new Kept("helped"),  // needed a hint, had a wrong move, or was shown the solution
  liked: new Kept("favourites"),
  made: Store.list("made").filter(whole).map(modern),
  // 0 not solved, 1 solved with help, a man, 2 solved alone, a king
  state(fen) { return !this.solved.has(fen) ? 0 : this.helped.has(fen) ? 1 : 2; },
  // Whether a change in the storage, made by another tab, is one of these.
  heard(name) { const kept = [this.solved, this.helped, this.liked].find(kept => kept.name === name); kept?.read(); return !!kept; },
  // A king stays a king, whatever happens later, and whichever tab it was earned in.
  finish(fen, solved, alone) {
    this.solved.read(); this.helped.read();
    if (this.state(fen) === 2) return;
    if (solved) this.solved.put(fen, true);
    this.helped.put(fen, !alone);
  },
  // Gives it the next number of those made here.
  keep(p) {
    this.made = Store.list("made", this.made).filter(whole).map(modern);
    const one = modern({...p, id: "N" + (1 + Math.max(0, ...this.made.map(({id}) => +id.slice(1))))});
    this.made.push(one); Store.set("made", this.made);
    return one;
  },
};
// The composer, and puzzles made before there were types, name some of them differently.
function modern({ideas, locked, ...p}) {
  const OLD = {pull: "lure", "quiet wait": "quiet move", "big final strike": "big strike"};
  return {end: locked ? "locked" : "taken", types: (ideas ?? []).map(name => OLD[name] ?? name), ...p};
}

/* ---- The index ---- */
const Index = {
  n: 0,
  load({runs, types, examples, ratings, ...columns}) {
    const read = (name, form) => new form(Uint8Array.from(atob(columns[name]), c => c.charCodeAt(0)).buffer);
    this.ids = runs.flatMap(([from, to]) => Array.from({length: to - from + 1}, (_, i) => String(from + i)));
    Object.assign(this, {n: this.ids.length, types, examples, wide: types.length + 31 >> 5, own: new Uint8Array(this.ids.length), ratings});
    for (const name of ["white", "black", "kings", "words"]) this[name] = read(name, Uint32Array);
    for (const name of ["length", "end", "best"]) this[name] = read(name, Uint8Array);
    for (const name of ["rating", "score"]) this[name] = read(name, Uint16Array);
    this.add(User.made);
  },
  // Puzzles made in this browser stand behind the others.
  add(made) {
    const more = (name, values) => { const all = new this[name].constructor(this[name].length + values.length); all.set(this[name]); all.set(values, this[name].length); this[name] = all; };
    const boards = made.map(p => bits(p.fen)), words = made.flatMap(p => {
      const its = Array(this.wide).fill(0);
      for (const t of p.types) { const at = this.types.indexOf(t); if (at >= 0) its[at >> 5] |= 1 << (at & 31); }
      return its;
    });
    this.ids.push(...made.map(p => p.id)); this.n = this.ids.length;
    ["white", "black", "kings"].forEach((name, k) => { more(name, boards.map(b => b[k])); });
    more("words", words); more("length", made.map(p => p.length)); more("end", made.map(p => ENDS.indexOf(p.end))); more("rating", made.map(p => p.rating ?? 0));
    more("score", made.map(p => 10 * (p.score ?? 0))); more("best", made.map(() => 0)); more("own", made.map(() => 1));
    this.orders = {}; this.place = new Map(this.ids.map((id, i) => [id, i]));
    this.level = Uint8Array.from(this.rating, levelOf);
    this.pieces = Uint8Array.from(this.white, (w, i) => count(w) + count(this.black[i]));
    this.boards = new Map();
    for (let i = this.n - 1; i >= 0; i--) this.boards.set(`${this.white[i]},${this.black[i]},${this.kings[i]}`, i);
    this.remember();
  },
  // Takes over what the browser remembers: of one position, or of all.
  remember(fens) {
    if (!fens) for (const name of ["state", "helped", "liked"]) this[name] = new Uint8Array(this.n);
    for (const fen of fens ?? [User.solved, User.helped, User.liked].flatMap(kept => [...kept.all.values()])) {
      const i = this.find(fen);
      if (i >= 0) [this.state[i], this.helped[i], this.liked[i]] = [User.state(fen), User.helped.has(fen), User.liked.has(fen)];
    }
    if (!fens) this.rate(this.ratings);
  },
  // The stars that somebody gave on the local page, by position. The website has none.
  rate(ratings) {
    this.ratings = ratings; this.stars = new Uint8Array(this.n);
    for (const fen in ratings) if (this.find(fen) >= 0) this.stars[this.find(fen)] = ratings[fen];
  },
  // The puzzle with exactly this position, or -1.
  find(fen) { return this.boards.get(bits(fen).join()) ?? -1; },
  typesOf(i) { return this.types.filter((_, t) => this.has(i, t)); },
  has(i, t) { return this.words[this.wide * i + (t >> 5)] >>> (t & 31) & 1; },
  // All puzzles in an order. "easy" begins as library.py chooses the first one.
  order(name) {
    const {rating, length, score, pieces} = this, easy = (a, b) => (rating[a] || 9999) - (rating[b] || 9999) || length[a] - length[b] || pieces[a] - pieces[b];
    const ways = new Map(Object.entries({hard: (a, b) => rating[b] - rating[a], short: (a, b) => length[a] - length[b] || easy(a, b), long: (a, b) => length[b] - length[a] || easy(a, b), best: (a, b) => score[b] - score[a], number: () => 0}));
    const by = ways.has(name) ? ways.get(name) : easy;
    return this.orders[name] ??= Int32Array.from({length: this.n}, (_, i) => i).sort((a, b) => by(a, b) || a - b);
  },
};

/* ---- What somebody looks for. It stands in the address: type=lure&level=1,2&on=Wc3,KBe1 ---- */
const ORDERS = {easy: "Easiest first", hard: "Hardest first", short: "Shortest first", long: "Longest first", best: "Most beautiful first", number: "By number"};
const KINDS = {W: "white man", KW: "white king", B: "black man", KB: "black king", "-": "empty square"};
const MINE = {new: "Not solved", solved: "Solved##filter", again: "Again", liked: "Favourites", own: "Made in this browser"};
const mine = {new: i => !Index.state[i], solved: i => Index.state[i] > 0, again: i => Index.helped[i] > 0, liked: i => Index.liked[i] > 0, own: i => Index.own[i] > 0};
// Conditions with a few choices, of which any may be true. `of` gives the place of a puzzle in `options`, or -1.
const FACETS = {
  best: {name: "Selection", options: ["1"], label: () => T("The best ones"), of: i => Index.best[i] - 1},
  level: {name: "Level", options: ["1", "2", "3", "4", "5"], label: levelName, of: i => Index.level[i] - 1},
  moves: {name: "Moves of White", options: ["3", "4", "5", "6", "7", "8"], label: o => o === "3" ? T("up to 3") : o === "8" ? T("8 or more") : o,
    chip: o => o === "3" ? T("up to 3 moves") : o === "8" ? T("8 moves or more") : T("{n} {n|move|moves}", {n: +o}), of: i => Math.min(8, Math.max(3, Index.length[i])) - 3},
  pieces: {name: "Pieces on the board", options: ["7", "8-9", "10-11", "12-13", "14"], label: o => o === "7" ? T("up to 7") : o === "14" ? T("14 or more") : o.replace("-", "–"),
    chip: o => o === "7" ? T("up to 7 pieces") : o === "14" ? T("14 pieces or more") : T("{range} pieces", {range: o.replace("-", "–")}), of: i => Math.min(4, Math.max(0, (Index.pieces[i] >> 1) - 3))},
  kings: {name: "Kings at the start", options: ["none", "white", "black", "both"], label: o => ({none: T("none##kings"), white: T("White only"), black: T("Black only"), both: T("both sides")})[o],
    chip: o => ({none: T("no kings"), white: T("kings: White only"), black: T("kings: Black only"), both: T("kings on both sides")})[o], of: i => (Index.kings[i] & Index.white[i] ? 1 : 0) + (Index.kings[i] & Index.black[i] ? 2 : 0)},
  end: {name: "How it ends", options: ENDS, label: o => ({taken: T("All black pieces taken"), locked: T("Black is locked in"), zugzwang: T("Every black move loses")})[o], of: i => Index.end[i]},
};

// What a choice is called where it stands alone.
const labelOf = (name, value) => name === "type" ? nameOf(value) : name === "mine" ? T(MINE[value]) : (FACETS[name].chip ?? FACETS[name].label)(value);

const Wish = {
  empty: () => ({type: [], best: [], level: [], moves: [], pieces: [], kings: [], end: [], mine: [], on: {}, order: "easy"}),
  read(query) {
    const q = new URLSearchParams(query), wish = this.empty(), list = (name, known) => [...new Set((q.get(name) ?? "").split(","))].filter(known);
    wish.type = list("type", t => TYPES.has(t)); wish.mine = list("mine", m => Object.hasOwn(MINE, m));
    for (const name in FACETS) wish[name] = list(name, o => FACETS[name].options.includes(o));
    for (const item of list("on", item => Object.hasOwn(KINDS, item.slice(0, -2)) && Object.hasOwn(PLACE, item.slice(-2)))) wish.on[item.slice(-2)] = item.slice(0, -2);
    if (Object.hasOwn(ORDERS, q.get("order") ?? "")) wish.order = q.get("order");
    return wish;
  },
  write(wish) {
    const all = {type: wish.type, ...Object.fromEntries(Object.keys(FACETS).map(name => [name, FACETS[name].options.filter(o => wish[name].includes(o))])),
      mine: wish.mine, on: Object.entries(wish.on).map(([square, kind]) => kind + square), order: wish.order === "easy" ? [] : [wish.order]};
    return Object.entries(all).filter(([, list]) => list.length).map(([name, list]) => name + "=" + list.map(encodeURIComponent).join().replace(/%20/g, "+")).join("&");
  },
  // The conditions one by one: a name to show, and the same wish without it.
  parts(wish) {
    const one = name => wish[name].map(o => ({key: name === "type" || name === "mine" ? name + ":" + o : name, label: labelOf(name, o), rest: {...wish, [name]: wish[name].filter(x => x !== o)}}));
    return [...["type", ...Object.keys(FACETS), "mine"].flatMap(one),
      ...Object.entries(wish.on).map(([square, kind]) => ({key: "on", label: `${T(KINDS[kind])}: ${square}`, rest: {...wish, on: Object.fromEntries(Object.entries(wish.on).filter(([s]) => s !== square))}}))];
  },
};

// `list` has what fits, in the order wished for, `state` how many of them are solved. `counts`, `types` and `mine` say how many there
// would be with a choice more, `without` how many with a condition less.
function search(wish) {
  const {words, wide, white, black, kings, state} = Index, tests = [], names = Object.keys(FACETS), MINES = Object.keys(MINE);
  for (const t of wish.type) { const at = Index.types.indexOf(t); tests.push({key: "type:" + t, test: i => at >= 0 && Index.has(i, at)}); }
  for (const name of names) if (wish[name].length) {
    const {of, options} = FACETS[name], mask = wish[name].reduce((all, o) => all | 1 << options.indexOf(o), 0);
    tests.push({key: name, facet: name, test: i => of(i) >= 0 && mask >> of(i) & 1});
  }
  for (const m of wish.mine) tests.push({key: "mine:" + m, test: mine[m]});
  if (Object.keys(wish.on).length) {
    const need = {W: 0, KW: 0, B: 0, KB: 0, "-": 0}, all = (have, want) => (have & want) === want;
    for (const [square, kind] of Object.entries(wish.on)) need[kind] |= 1 << PLACE[square];
    tests.push({key: "on", test: i => all(white[i] & ~kings[i], need.W) && all(white[i] & kings[i], need.KW) && all(black[i] & ~kings[i], need.B) && all(black[i] & kings[i], need.KB) && !((white[i] | black[i]) & need["-"])});
  }
  const list = [], counts = Object.fromEntries(names.map(name => [name, FACETS[name].options.map(() => 0)])), types = new Uint32Array(Index.types.length), own = Object.fromEntries(MINES.map(m => [m, 0])), without = {};
  const tally = (name, i) => { const at = FACETS[name].of(i); if (at >= 0) counts[name][at]++; };
  let solved = 0;
  for (const i of Index.order(wish.order)) {
    let wrong = null, many = false;
    for (const t of tests) if (!t.test(i)) { many = !!wrong; wrong = t; if (many) break; }
    if (many) continue;
    if (wrong) {
      without[wrong.key] = (without[wrong.key] ?? 0) + 1;
      if (wrong.facet) tally(wrong.facet, i);
      continue;
    }
    list.push(i); if (state[i]) solved++;
    for (const name of names) tally(name, i);
    for (const m of MINES) if (mine[m](i)) own[m]++;
    for (let w = 0; w < wide; w++) for (let its = words[wide * i + w]; its; its &= its - 1) types[(w << 5) + lowest(its)]++;
  }
  return {list, solved, counts, types: Object.fromEntries(Index.types.map((t, k) => [t, types[k]])), mine: own, without};
}

// For the shelves: how many puzzles each type has, how many are solved, and the easiest one that is not.
function shelves() {
  const rows = Index.types.map(() => ({n: 0, solved: 0, next: -1}));
  for (const i of Index.order("easy")) for (let w = 0; w < Index.wide; w++) for (let its = Index.words[Index.wide * i + w]; its; its &= its - 1) {
    const row = rows[(w << 5) + lowest(its)];
    row.n++;
    if (Index.state[i]) row.solved++; else if (row.next < 0) row.next = i;
  }
  return Object.fromEntries(Index.types.map((t, k) => [t, rows[k]]));
}

/* ---- The search field: types in any language, numbers, positions ---- */
const flat = text => text.toLowerCase().replace(/ё/g, "е").replace(/[’'ʼ`]/g, "").trim();
const namesOf = type => [named(type), ...WORDS[named(type)] ?? []];
function typesLike(text) {
  const q = flat(text), rank = type => Math.min(...namesOf(type).map(flat).map(n => n.startsWith(q) ? 0 : n.split(/[\s(]+/).some(word => word.startsWith(q)) ? 1 : n.includes(q) ? 2 : 9));
  return q ? [...TYPES.keys()].map(t => [rank(t), t]).filter(([r]) => r < 9).sort((a, b) => a[0] - b[0]).map(([, t]) => t) : [];
}
