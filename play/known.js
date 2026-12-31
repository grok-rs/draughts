// What the engine has found, for every position by itself, for the page of the analysis: how the reports of explorer.js are put together,
// so that values stay calm and nothing is lost by stepping about. Only rules.js is needed, and no page, so test_analysis.mjs tries it alone.
// The game is a tree of nodes, see analysis.js; here a node needs only `state`, `parent` and `move`.

// ---- Values. The engine counts for the side to move; everything on the page counts for White, and says so once.
const sideOf = fen => fen[0] === "W" ? 1 : -1;
const flip = v => ({...v, score: -v.score});
const facing = (v, side) => side > 0 ? v : flip(v);
const worth = ({kind, score}) => kind === "win" ? Math.sign(score) * (1e5 - Math.abs(score)) : kind === "method" ? Math.sign(score) * 5e4 + score : score;
// White's part of the bar and the graph: the result to be expected on the scale of the engine, see score.rs.
const share = v => v.kind !== "cp" ? (v.score > 0 ? 1 : 0) : Math.max(.015, Math.min(.985, 1 / (1 + Math.exp(-v.score / 100))));
// The words for a value change at these limits. From 1.00 on it is a win for symbols.js, because the champion won most of such games against
// itself, and from 2.50 on nearly all.
const LEVELS = [40, 100, 250], MARGIN = 20;
const grade = score => Math.sign(score) * LEVELS.filter(l => Math.abs(score) >= l).length;

// ---- A position, as the draw rules see it. With kings on the board they count the moves before it, so the same pieces can be won or
// drawn. Then the key also says how long there was no capture and no move of a man, how long both sides have had the same pieces, and how
// often the position has been there. Everywhere else it is the position alone, however it came about.
const forces = fen => fen.split(":").slice(1).map(part => [part.length > 1 ? part.split(",").length : 0, part.split("K").length - 1]);
function keyOf(n) {
  if (n.key) return n.key;
  const fen = Rules.keyOf(n.state.fen), mine = forces(fen), same = mine.join();
  if (!mine.some(([, kings]) => kings)) return n.key = fen;
  const counts = mine.every(([, kings]) => kings) && mine[0][0] + mine[1][0] <= 7;
  let quiet = 0, still = 0, seen = 1, king = true;
  for (let m = n; m.parent; m = m.parent) {
    const before = Rules.keyOf(m.parent.state.fen);
    if (forces(before).join() !== same) break;
    king &&= before.includes("K" + m.move.slice(0, 2));
    if (!king && !counts) break;
    if (king) quiet++;
    still++;
    if (before === fen) seen++;
  }
  return n.key = quiet || counts && still ? [fen, quiet, counts ? still : 0, seen].join(" ") : fen;
}

// ---- What is known of it, so that stepping away and back loses nothing.
//   past    [{depth, all}] from depth 1 on, as the worker sends it: for the side to move
//   below   move -> [{depth, kind, score}] what the position after it has shown, where that goes deeper, see `raise`
//   all     move -> its value now, for White                    chains  move -> its moves, that one first
//   answers move -> {answer: its moves} that the engine expected at an earlier depth
//   order   the moves, best first                               turns   [{depth, move}] since when a move is the best
//   fresh   the last change of the best move, until the reader has done something
//   level   what the words say, see `settle`                    full    whether the engine has come to an end here, at whatever depth
const known = new Map();
let clock = 0;  // goes up with everything that is learned
function record(key, fen) {
  if (!known.has(key)) known.set(key, {key, fen, depth: 0, asked: 0, past: [], below: new Map(), all: new Map(), chains: new Map(), answers: new Map(), order: [], turns: [], fresh: null, signs: new Map(), nodes: 0, ms: 0, at: null, done: "", of: 0, full: false, open: new Set()});
  return known.get(key);
}
const knowledge = n => record(keyOf(n), Rules.keyOf(n.state.fen)), peek = n => known.get(keyOf(n));
// Those that were met last stand at the end: they are the ones that are kept over a reload.
const touch = k => { known.delete(k.key); known.set(k.key, k); };
const best = k => k.all.get(k.order[0]);
// A move that is ahead by less than this is not a new best move but an equal one: the older one stays in front, unless the lead lasts for
// a second depth. Without that two equal moves would change places for ever.
const EVEN = 15;
// The depth before which nothing is shown, which takes well under a second, and the one to which the first round of a game goes. A position
// that is solved earlier never gets there and is shown at once.
const FIRST = 6, SEEN = 8;
const shows = (k, least = FIRST) => !!k?.order.length && (k.full || k.depth >= least);
function learn(k, a) {
  touch(k);
  k.nodes = Math.max(k.nodes, a.nodes); k.asked = a.depth; k.at = a.at;
  if (a.ms) k.ms = Math.max(k.ms, a.ms);
  if (a.done === "solved" || a.done === "deepest") k.full = true;
  // A search that begins again, after the page was loaded again, first repeats what is known. Nobody sees less than was there before.
  if (a.depth < k.depth) return false;
  clock++;
  for (const {move, pv} of a.lines) if (pv?.length) {
    const old = k.chains.get(move);
    if (old?.[1] && old[1] !== pv[1] && k.depth >= 12) { if (!k.answers.has(move)) k.answers.set(move, {}); k.answers.get(move)[old[1]] = old; }
    k.chains.set(move, pv);
  }
  const deeper = a.past.filter(p => p.depth > k.depth);
  for (const p of deeper) step(k, p);
  if (deeper.length) return true;
  // The same depth, and more lines than before: moves of which only the most was known have their value now.
  const last = k.past.at(-1), better = new Map((a.all ?? []).filter(v => v.depth <= k.depth && !v.most).map(v => [v.move, v]));
  if (!last?.all.some(v => v.depth < k.depth || v.most ? better.get(v.move)?.depth > v.depth || v.most && better.has(v.move) : false)) return !!a.done;
  last.all = last.all.map(v => { const b = better.get(v.move); return b && (v.most || b.depth > v.depth) ? b : v; });
  sort(k);
  return true;
}
function step(k, p) {
  const before = k.order[0], leader = k.leader;
  k.past.push(p); k.depth = p.depth;
  sort(k, before, leader);
}
// What every move was worth at each depth. Where the position after a move was searched deeper than the move was here, that counts.
function pastOf(k) {
  if (!k.below.size) return k.past;
  const top = Math.max(k.depth, ...[...k.below.values()].map(list => list.at(-1).depth));
  return Array.from({length: top}, (_, i) => {
    const {all} = k.past[Math.min(i, k.past.length - 1)];
    return {depth: i + 1, all: all.map(v => {
      const deep = k.below.get(v.move)?.findLast(b => b.depth <= i + 1);
      return deep && (deep.depth > v.depth || v.most || i + 1 === top && deep.refutes >= v.depth) ? {...deep, move: v.move} : v;
    })};
  });
}
function sort(k, before = k.order[0], leader = k.leader) {
  const side = sideOf(k.fen), past = k.all;
  k.all = new Map(pastOf(k).at(-1).all.map(({move, ...v}) => [move, facing(v, side)]));
  const value = move => side * worth(k.all.get(move)), exact = move => k.all.get(move).most ? 0 : 1;
  k.order = [...k.all.keys()].sort((x, y) => value(y) - value(x) || exact(y) - exact(x));
  k.leader = k.order[0];
  if (before && k.leader !== before && value(k.leader) - value(before) < EVEN && leader !== k.leader) {
    k.order.splice(k.order.indexOf(before), 1); k.order.unshift(before);
  }
  settle(k);
  if (k.order[0] === k.turns.at(-1)?.move) return;
  if (k.turns.at(-1)?.depth === k.depth) k.turns.pop();
  if (k.turns.at(-1)?.move !== k.order[0]) k.turns.push({depth: k.depth, move: k.order[0]});
  // News is only what matters: not the first second, when the best move changes with every depth, and not one of two moves that are worth
  // almost the same. The ruler shows those, too.
  if (before && k.depth >= 10 && value(k.order[0]) - value(before) >= 2 * EVEN) { k.fresh = {depth: k.depth, move: k.order[0], old: before, was: past.get(before)}; k.news = true; }
}
// The words for the value sound final, so they do not follow it over a limit and back: it has to be past the limit by a margin, or for a
// second depth. The number moves freely.
function settle(k) {
  const v = best(k), now = v.kind === "cp" ? grade(v.score) : Math.sign(v.score) * LEVELS.length, old = k.level;
  if (old === undefined || now === old || v.kind !== "cp") { k.level = now; k.doubt = null; return; }
  const up = Math.sign(now - old), sure = grade(v.score - up * MARGIN);
  if ((sure - old) * up > 0) k.level = sure;
  else if (k.doubt?.level === now && k.depth > k.doubt.depth) k.level = now;
  k.doubt = k.level === now ? null : k.doubt?.level === now ? k.doubt : {level: now, depth: k.depth};
}
// What is found in a position is also what the move that leads there is worth. So whoever goes along a line, looks deeper there and comes
// back, finds the earlier positions corrected, up to the first one.
const topOf = all => all.filter(v => !v.most).reduce((a, b) => worth(b) > worth(a) ? b : a, all[0]);
const worthOf = (all, depth) => { const {kind, score} = topOf(all); return {kind, score: -score - (kind === "win" ? Math.sign(score) : 0), depth: depth + 1}; };
function raise(n) {
  for (; n.parent; n = n.parent) {
    const k = knowledge(n), up = knowledge(n.parent), old = up.all.get(n.move);
    if (!old || !shows(k, SEEN)) return;
    const answer = up.chains.get(n.move)?.[1];
    // It also counts when it refutes the very answer on which the older value stood, however deep that was.
    const refuted = answer && answer !== k.order[0] && k.below.get(answer)?.at(-1).depth;
    const list = k.past.map(({depth, all}) => worthOf(all, depth)), all = pastOf(k).at(-1).all, now = worthOf(all, Math.max(k.depth, Math.min(...all.map(v => v.depth))));
    // One move that was searched deeper says only that the position is worth at least so much, and not that the others are as well known.
    const top = topOf(all), side = sideOf(n.parent.state.fen);
    if (top.depth >= now.depth && worth(now) < side * worth(old)) now.depth = top.depth + 1;
    if (now.depth <= old.depth && up.below.get(n.move)?.at(-1).depth !== now.depth && !(refuted > 0)) return;
    if (refuted) now.refutes = refuted + 1;
    list[list.length - 1] = now;
    const was = up.below.get(n.move)?.at(-1);
    if (was && was.depth === now.depth && was.score === now.score && was.kind === now.kind) return;
    up.below.set(n.move, list);
    if (k.chains.has(k.order[0])) up.chains.set(n.move, [n.move, ...k.chains.get(k.order[0])]);
    clock++; sort(up);
  }
}
