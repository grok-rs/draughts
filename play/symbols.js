// The signs of moves: !! ! ? ??, or none. A script without needs: no page, no other file. Everything here is a pure function.
// Every value is for the player who makes the move: {kind: "cp"|"win"|"method", score, depth, exact}. `kind` and `score` are as explorer.js
// sends them, `exact` is for a result that is proved, also a draw. A sign rests on expected points, not on hundredths of a man: +2 and +5
// are both won.
const Signs = (() => {
  // 0 is lost, 0.5 drawn, 1 won. Champion 6.1 played 309 positions out against itself: from +1.60 up it won all 197, within ±0.40 it drew all
  // 46, and from +0.80 to +1.60 it won 24 of 35.
  const TURN = 100, WIDTH = 30;
  // Depths are those of explorer.js, which count the move itself. show, sure and firm were tried on 4,514 moves of 601 positions, with values
  // as explorer.js sends them: of the first signs 98% stayed, and 51 of 3,869 that were called sure did not.
  const LIMITS = {
    changed: .35,  // points between two moves that lead to another result; at the end of a search nearly every error is above it
    worse: .15,    // points that a bad move gives away without that
    slack: .08,    // a sign that is shown stays until it misses its limit by this much
    stands: .2,    // points by which a move stands out, or another one looks better, in a search on its way
    late: 5,       // an only move is not obvious if it stands out only from this depth on
    lost: 9,       // it is hard to see if another move still looked better at this depth: that is as far as a quick look goes,
    many: 2,       // or if it gives so many men that do not come back at once,
    quiet: 7,      // or if it wins only because the opponent has to move, and stands out only from this depth on
    show: 13,      // no sign before both moves were searched so deep,
    held: 2,       // and before the comparison has come out the same for so many depths more. Until then: nothing.
    sure: 15,      // from here on the sign is no longer pale. "?" is not shown earlier, because most of them become ?? or nothing,
    firm: 3,       // and also this needs the same outcome for so many depths
  };
  // What a move gets that turns a win into a draw. With "?" here ?? is left for the moves that lose.
  const WIN_TO_DRAW = "??";

  const curve = x => 1 / (1 + Math.exp(-Math.max(-60, Math.min(60, x))));
  const points = ({kind, score}) => kind !== "cp" ? score > 0 ? 1 : 0 : (curve((score - TURN) / WIDTH) + curve((score + TURN) / WIDTH)) / 2;
  const result = p => p >= .75 ? "win" : p > .25 ? "draw" : "loss";
  const compared = gap => gap <= -LIMITS.changed ? -2 : gap <= -LIMITS.worse ? -1 : gap >= LIMITS.changed ? 1 : 0;

  // The exchange with which a chain of moves begins. It goes on as long as a capture comes at once or with the next half-move.
  // -> {given, short, gain, king, stays, moves}. given: how often the player lets the opponent take. short: the most that was missing after the
  // player had moved again. gain: what is left at the end. A king counts as three men; `king` says that one of the player's was taken.
  // stays: whether a loss is still there LATER half-moves on, or later still if something is being taken then. Men that come right back were not lost.
  const LATER = 6;
  function chain(fen, line) {
    const board = new Map(), side = fen[0], men = [];
    for (const part of fen.split(":").slice(1)) for (const item of part.slice(1).split(",")) if (item) board.set(item.slice(-2), {color: part[0], king: item.length === 3});
    const count = () => [...board.values()].reduce((sum, p) => sum + (p.king ? 3 : 1) * (p.color === side ? 1 : -1), 0), first = count();
    const takes = i => line[i]?.includes(":");
    let king = false, given = 0, short = 0;
    const play = i => {
      const way = line[i].split(/[-:]/), piece = {...board.get(way[0])};
      board.delete(way[0]);
      for (let k = 1; k < way.length; k++) {
        const x = way[k - 1].charCodeAt(0), y = +way[k - 1][1], right = Math.sign(way[k].charCodeAt(0) - x), up = Math.sign(way[k][1] - y);
        for (let n = 1; y + n * up !== +way[k][1]; n++) {
          const on = String.fromCharCode(x + n * right) + (y + n * up), taken = board.get(on);
          if (taken?.color === side) king ||= taken.king;
          board.delete(on);
        }
        piece.king ||= way[k][1] === (piece.color === "W" ? "8" : "1");
      }
      board.set(way.at(-1), piece);
      return count() - first;
    };
    let i = 0;
    for (; takes(i) || takes(i + 1); i++) {
      men.push(play(i));
      if (i % 2 && takes(i) && !takes(i - 1)) given++;
    }
    // If the opponent took last, nothing came back, and the player has moved on without it.
    for (let i = 2; i <= men.length; i += 2) short = Math.max(short, -men[Math.min(i, men.length - 1)]);
    const gain = men.at(-1) ?? 0, taken = king;
    let after = gain, n = i;
    for (; n < line.length && (n < i + LATER || takes(n) || takes(n + 1)); n++) after = play(n);
    return {given, short, gain, king: taken, stays: gain < 0 && n >= i + LATER && after <= gain, moves: line.slice(0, men.length)};
  }

  // What `looked` and `restless` need, from what explorer.js says about the finished depths: `past` is [{depth, all}], and `move` the one that
  // the sign is about.
  const order = ({kind, score}) => kind === "win" ? Math.sign(score) * (1e4 - Math.abs(score)) : score;
  function history(past, move) {
    return past.flatMap(({depth, all}) => {
      const played = all.find(value => value.move === move), other = all.filter(value => value !== played).sort((a, b) => order(b) - order(a))[0];
      return played ? {depth, played, other: other ?? played} : [];
    });
  }

  // How the comparison came out on the way. `history` has one {depth, played, other} for each depth; `other` is the value of the best of the
  // other moves at that depth. found: the depth from which on the move has always stood out, Infinity if it does not. wrong: the last depth
  // at which another move looked better, 0 if none did. since: the depth from which on it has come out as it does now.
  function looked(history) {
    let found = Infinity, wrong = 0, since = Infinity, now, open = true, same = true;
    for (const {depth, played, other} of [...history].sort((a, b) => b.depth - a.depth)) {
      const gap = points(played) - points(other), out = compared(gap);
      now ??= out;
      if (same && out === now) since = depth; else same = false;
      if (open && gap >= LIMITS.stands) found = depth; else open = false;
      if (!wrong && gap <= -LIMITS.stands) wrong = depth;
    }
    return {found, wrong, since};
  }
  // Whether more time may still change what is said about a move. A game is looked through to depth 8, and then these come first.
  function restless(history) {
    const all = [...history].filter(h => h.depth >= 5).sort((a, b) => b.depth - a.depth).map(h => [points(h.played), points(h.other)]);
    if (!all.length) return true;
    const [[mine, best]] = all, gap = mine - best, open = p => p > .03 && p < .97 && Math.abs(p - .5) > .06;
    return open(mine) || open(best) || Math.abs(gap) > .05 && Math.abs(gap) < .45 || all.some(([a, b]) => Math.abs(a - b - gap) > .1);
  }

  // about: {
  //   moves    how many moves are possible
  //   move     the move, as "c1-b2"
  //   played   its value
  //   other    {move, ...value} of the best of the other moves
  //   looked   see `looked`
  //   chain    see `chain`, of the best line that begins with the move
  //   taken    what the opponent's last move took, a king counted as three; 0 if it was no capture
  //   idle     may be left out: the value if the player had to move once more. Only after a quiet move, and if neither side can capture
  //   planned  the sign of the combination to which the move belongs, if that has one already, see signsOf. After a move with only !
  //            the one that is hard to see still gets its !!
  // }
  // before: what this function said last about the same move.
  // -> {sign, why, state, firm}. why: [[text, values], …] for T of i18n.js, also for an only move that gets no sign.
  // state: "wait" show nothing yet · "likely" show the sign pale · "sure". firm: the sign was sure once. Such a one is pale while the search
  // hesitates, and goes only when there is another sign or none.
  function signOf(about, before) {
    const {moves, move, played, other, looked: {found, wrong, since} = {found: 0, wrong: 0, since: 0}, chain: line, taken = 0, idle, planned} = about;
    if (moves < 2 || !other) return {sign: "", why: [], state: "sure"};
    const depth = Math.min(...[played, other].map(v => v.exact || v.kind === "win" ? Infinity : v.depth));
    const state = depth === Infinity || depth >= LIMITS.sure && depth - since >= LIMITS.firm ? "sure" : depth >= LIMITS.show && depth - since >= LIMITS.held ? "likely" : "wait";
    const say = (sign, ...why) => {
      const firm = !!sign && (state === "sure" || !!before?.firm && before.sign === sign);
      return {sign, why, state: firm && state === "wait" ? "likely" : state, firm};
    }, better = {move: other.move};
    const mine = points(played), best = points(other), gap = mine - best;
    const limit = (points, signs) => points - (signs.includes(before?.sign || "none") ? LIMITS.slack : 0);

    if (-gap >= limit(LIMITS.changed, ["??"]) && result(mine) !== result(best)) {
      if (result(best) === "draw") return say("??", ["Loses: {move} held the draw", better]);
      return result(mine) === "draw" ? say(WIN_TO_DRAW, ["Gives away the win: {move} was winning", better]) : say("??", ["Loses a won game: {move} was winning", better]);
    }
    if (-gap >= limit(LIMITS.worse, ["?", "??"])) {
      if (state !== "sure" && !(before?.firm && before.sign === "?")) return say("");
      const lost = line?.gain < 0 && line.stays && !line.king && line.moves.length > 1;
      return lost ? say("?", ["Loses {n} {n|man|men} after {line}: {move} was better", {n: -line.gain, line: line.moves.slice(1).join(" "), ...better}])
        : say("?", ["Gives away a good part of the chances: {move} was better", better]);
    }
    if (gap < limit(LIMITS.changed, ["!", "!!"])) return say("");

    // It is the only move. A sign needs more: it must not be obvious.
    const only = [result(mine) === "win" ? "The only move that wins" : "The only move that does not lose", {}];
    const quiet = !move.includes(":"), error = wrong >= LIMITS.lost;
    // To give something in order to get back what the opponent has just taken is no offer.
    const offers = quiet && line && (line.short > 0 || line.given > 1 || line.given > 0 && line.gain > taken), missing = offers ? line.short : 0;
    const waits = quiet && idle && mine - points(idle) >= LIMITS.changed;
    if (!quiet && taken && !error || !offers && !waits && !error && found < LIMITS.late) return say("", only);
    const great = error || missing >= LIMITS.many || missing > 0 && found >= LIMITS.late || waits && result(mine) === "win" && found >= LIMITS.quiet;
    const why = [only];
    if (missing) why.push(line.king ? ["Gives a king", {}] : ["Gives {n} {n|man|men}", {n: missing}]);
    if (waits) why.push(["Works only because the opponent has to move", {}]);
    if (error) why.push(["At first it looks like an error", {}]);
    return say(great ? planned && planned !== "!" ? "!" : "!!" : planned ? "" : "!", ...why);
  }

  // A whole game or variation: `list` has {about, line} for each half-move, `line` being the best line that begins with the move, as texts.
  // The later moves of a combination were seen with its first one, so they get less. before: what this function said last.
  function signsOf(list, before = []) {
    const said = [];
    for (const [i, {about}] of list.entries()) {
      let planned = "";
      for (let j = i - 2; j >= 0 && planned !== "!!"; j -= 2) {
        if (said[j].sign.includes("!") && list[j].line?.length > i - j && list.slice(j, i + 1).every((x, k) => x.about.move === list[j].line[k])) planned = said[j].sign;
      }
      said.push(signOf({...about, planned}, before[i]));
    }
    return said;
  }
  return {LIMITS, points, result, chain, history, looked, restless, signOf, signsOf};
})();
