// What a chain of moves tells: where men are given, where they come back and what is left, in small boards with a few words. All of it is
// read from the moves alone.
const Story = (() => {
  const other = side => side === "W" ? "B" : "W";
  const count = (fen, side) => { const own = Object.values(pieces(fen)).filter(p => p.color === side), kings = own.filter(p => p.king).length; return {men: own.length - kings, kings}; };
  const weigh = ({men, kings}) => men + 3 * kings;  // a king is worth about three men
  const plus = (a, b) => ({men: a.men + b.men, kings: a.kings + b.kings});

  // Every move of the chain with the position before and after it.
  function stepsOf(fen, line) {
    const steps = [];
    for (const move of line) {
      const by = fen[0], was = pieces(fen), from = move.slice(0, 2);
      if (was[from]?.color !== by) break;
      const next = after(fen, move), before = count(fen, other(by)), left = count(next, other(by));
      steps.push({move, by, before: fen, fen: next, takes: move.includes(":"), took: {men: before.men - left.men, kings: before.kings - left.kings},
        crowned: !was[from].king && pieces(next)[move.slice(-2)].king ? move.split(/[-:]/).find(sq => sq[1] === (by === "W" ? "8" : "1")) : ""});
      fen = next;
    }
    return steps;
  }

  // Blow and counter-blow belong together: a run of captures, with single quiet moves in between by which the side that began the chain
  // offers more. A quiet move of the other side ends the run. The run begins with the quiet move that offers the first capture. All is
  // counted for the side that began the chain, whoever offers: `gives` is what the run costs it and `takes` what it brings. `peak` is the move that decides.
  function strikes(steps) {
    const found = [], hero = steps[0]?.by, none = {men: 0, kings: 0};
    for (let i = 0; i < steps.length; i++) {
      if (!steps[i].takes) continue;
      let to = i;
      for (let j = i + 1; j < steps.length && steps[j].takes || steps[j]?.by === hero && steps[j + 1]?.takes; j++) if (steps[j].takes) to = j;
      const from = i && !steps[i - 1].takes && i - 1 > (found.at(-1)?.to ?? -1) ? i - 1 : i, run = steps.slice(from, to + 1);
      const sum = side => run.filter(s => s.by === side).reduce((all, s) => plus(all, s.took), none);
      const gives = sum(other(hero)), takes = sum(hero), crowns = run.filter(s => s.crowned && s.by === hero).map(s => s.crowned), won = weigh(takes) >= weigh(gives) || weigh(takes) >= 3;
      const peak = run.reduce((best, s, k) => (s.by === hero) === won && s.takes && (best < 0 || weigh(s.took) >= weigh(run[best].took)) ? k : best, -1);
      const even = gives.men === takes.men && gives.kings === takes.kings;
      found.push({from, to, peak: from + Math.max(0, peak), who: hero, gives, takes, crowns, even, weight: (even ? 0.5 : 1) * (weigh(gives) + weigh(takes)) + 2 * crowns.length});
      i = to;
    }
    return found;
  }

  const things = ({men, kings}) => {
    const parts = [men && (men === 1 ? T("a man##taken") : T("{n} {n|man|men}##taken", {n: men})), kings && (kings === 1 ? T("a king##taken") : T("{n} {n|king|kings}##taken", {n: kings}))].filter(Boolean);
    return parts.length === 2 ? T("{a} and {b}##taken", {a: parts[0], b: parts[1]}) : parts[0] ?? "";
  };
  function tell({who, gives, takes, crowns, even}) {
    const w = weigh(gives), g = weigh(takes), white = who === "W";
    const what = even ? T("Exchange, {n} for {m}", {n: gives.men + gives.kings, m: takes.men + takes.kings}) :
      !w ? T(white ? "White takes {what}" : "Black takes {what}", {what: things(takes)}) :
      !g ? T(white ? "White loses {what}" : "Black loses {what}", {what: things(gives)}) :
      T(white ? "White gives {what} and takes {back}" : "Black gives {what} and takes {back}", {what: things(gives), back: things(takes)});
    return crowns.length ? T("{what} and crowns on {square}", {what, square: crowns[0]}) : what;
  }

  // The pictures of a chain: its first move, the blows that weigh most, and what is left at the end. A picture shows the position in
  // which its move is about to be made, as a diagram in a book does.
  function scenes(steps, most = 4) {
    if (!steps.length) return [];
    const all = strikes(steps), first = all[0]?.from === 0 ? null : {kind: "move", at: 0, from: 0, to: 0};
    const told = [...all].filter(s => s.weight >= 2 || all.length < 2).sort((a, b) => b.weight - a.weight).slice(0, most - (first ? 2 : 1)).sort((a, b) => a.from - b.from);
    const out = [first, ...told.map(s => ({kind: "strike", at: s.peak, from: s.from, to: s.to, strike: s}))].filter(Boolean);
    if (steps.length - 1 > (told.at(-1)?.to ?? 0)) out.push({kind: "end", at: steps.length, from: (told.at(-1)?.to ?? 0) + 1, to: steps.length - 1});
    return out;
  }

  const spotOf = (sq, below) => { const x = "abcdefgh".indexOf(sq[0]), y = sq[1] - 1; return below === "W" ? [x + .5, 7.5 - y] : [7.5 - x, y + .5]; };
  const DARK = Array.from({length: 32}, (_, i) => { const y = i >> 2, x = 2 * (i & 3) + (y % 2 ? 0 : 1); return `M${x} ${y}h1v1h-1z`; }).join("");

  // A diagram: the position, and the move that is about to be made as an arrow. `better` is the move that should have been made.
  function diagram(fen, move, below, better) {
    const at = pieces(fen);
    const gone = move?.includes(":") ? squares(move).slice(1).flatMap((to, i) => between(squares(move)[i], to)).filter(sq => at[sq]) : [];
    const men = Object.entries(at).map(([sq, {color, king}]) => {
      const [x, y] = spotOf(sq, below), c = color === "W" ? "w" : "b";
      return `<g class="${c}${gone.includes(sq) ? " gone" : ""}"><circle cx="${x}" cy="${y}" r=".38"/>${king ? `<path transform="translate(${x - .22} ${y - .2}) scale(.44 .4)" d="M.09 .94H.91L1 .22 .73 .56 .5 0 .27 .56 0 .22z"/>` : ""}</g>`;
    }).join("");
    const arrow = (move, kind) => {
      if (!move) return "";
      const way = move.split(/[-:]/).map(sq => spotOf(sq, below));
      const [a, b] = way.slice(-2), d = Math.hypot(b[0] - a[0], b[1] - a[1]), u = [(b[0] - a[0]) / d, (b[1] - a[1]) / d], tip = [b[0] + .1 * u[0], b[1] + .1 * u[1]], foot = [b[0] - .42 * u[0], b[1] - .42 * u[1]];
      return `<g class="${kind}"><polyline points="${[...way.slice(0, -1), foot].map(p => p.join()).join(" ")}"/><path class="tip" d="M${tip}L${[foot[0] - .3 * u[1], foot[1] + .3 * u[0]]}L${[foot[0] + .3 * u[1], foot[1] - .3 * u[0]]}z"/></g>`;
    };
    return `<svg class="diagram" viewBox="0 0 8 8" aria-hidden="true"><path class="light" d="M0 0h8v8H0z"/><path class="dark" d="${DARK}"/>${men}${arrow(move, better ? "error" : "")}${arrow(better, "")}</svg>`;
  }
  // How many men and kings of each side a position has.
  const left = fen => ({W: count(fen, "W"), B: count(fen, "B")});
  return {stepsOf, strikes, scenes, tell, diagram, left};
})();
