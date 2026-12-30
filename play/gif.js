// Moves of a game as an animated GIF, and a position as an image, for index.html. Uses `pieces` and `squares` of board.js.
const SQUARE = 60, FOOT = 44, WIDTH = 8 * SQUARE, HEIGHT = WIDTH + FOOT;  // of the drawing
const ZOOM = 1.5, TICK = 2;  // pixels of a GIF for each of these, and the time of a picture in 1/100 s: browsers go no faster
const place = sq => ["abcdefgh".indexOf(sq[0]), sq[1] - 1];  // [column, row] from a1

// An animated GIF that runs for ever. Its pictures are numbers of `colors`, up to 255 of the form 0xRRGGBB. The number 255
// is for pixels that stay as they are, and of every picture only the part is written in which something changes.
const SAME = 255, NOTHING = [Infinity, Infinity, -1, -1];  // no part: [first column, first row, last column, last row]
class Gif {
  constructor(width, height, colors) {
    this.width = width; this.picture = new Uint8Array(width * height).fill(SAME); this.bytes = []; this.whole = [0, 0, width, height];
    this.next = this.picture.slice(); this.changed = NOTHING;
    this.text("GIF89a"); this.short(width, height); this.bytes.push(0xf7, 0, 0);
    for (let i = 0; i < 256; i++) this.bytes.push(colors[i] >> 16 & 255, colors[i] >> 8 & 255, colors[i] & 255);
    this.bytes.push(0x21, 0xff, 11); this.text("NETSCAPE2.0"); this.bytes.push(3, 1, 0, 0, 0);
  }
  text(text) { for (const c of text) this.bytes.push(c.charCodeAt()); }
  short(...numbers) { for (const n of numbers) this.bytes.push(n & 255, n >> 8); }

  // `part` is what stands in a box [left, top, across, down] of the next picture.
  put(part, [left, top, across, down] = this.whole) {
    const {width, picture, next} = this;
    let [x0, y0, x1, y1] = this.changed;
    for (let y = top, i = 0; y < top + down; y++) for (let x = left, at = y * width + left; x < left + across; x++, i++, at++) {
      const color = next[at] = part[i];
      if (color === picture[at]) continue;
      if (x < x0) x0 = x;
      if (x > x1) x1 = x;
      if (y < y0) y0 = y;
      if (y > y1) y1 = y;
    }
    this.changed = [x0, y0, x1, y1];
  }
  // Writes the next picture with all that was put into it. `time` is how long it stays, in 1/100 s.
  add(time) {
    const {width, picture, next, changed} = this, [x0, y0, x1, y1] = changed[3] < 0 ? [0, 0, 0, 0] : changed;  // nothing has changed, but the time counts
    const wide = x1 - x0 + 1, high = y1 - y0 + 1, pixels = new Uint8Array(wide * high);
    for (let y = 0, i = 0, before; y < high; y++) for (let x = 0, at = (y0 + y) * width + x0; x < wide; x++, i++, at++) {
      const color = next[at];
      // A pixel that stays may as well be painted again. That is shorter where it goes on with the color before it.
      before = pixels[i] = color === picture[at] && color !== before ? SAME : color;
      picture[at] = color;
    }
    this.bytes.push(0x21, 0xf9, 4, 5); this.short(time); this.bytes.push(SAME, 0, 0x2c);
    this.short(x0, y0, wide, high); this.bytes.push(0);
    this.pack(pixels); this.changed = NOTHING;
  }

  // The LZW code of GIF, in blocks of up to 255 bytes. 256 begins a new table and 257 ends the picture.
  pack(pixels) {
    const {bytes} = this, {table, used} = Gif;  // the code for a code and one more pixel, and where the table has one
    let bits = 0, count = 0, size = 9, free = 258, code = pixels[0], block = bytes.push(8, 0) - 1;
    const byte = value => {
      if (bytes[block] === 255) block = bytes.push(0) - 1;
      bytes.push(value); bytes[block]++;
    };
    const put = value => {
      bits |= value << count; count += size;
      for (; count >= 8; count -= 8) { byte(bits & 255); bits >>>= 8; }
    };
    const clear = () => { for (let i = 258; i < free; i++) table[used[i]] = 0; free = 258; };
    put(256);
    for (let i = 1; i < pixels.length; i++) {
      const longer = code << 8 | pixels[i];
      if (table[longer]) { code = table[longer]; continue; }
      put(code);
      if (free === 4096) { put(256); clear(); size = 9; }
      else {
        table[longer] = free; used[free] = longer;
        if (free === 1 << size) size++;
        free++;
      }
      code = pixels[i];
    }
    put(code);
    if (free === 1 << size && size < 12) size++;  // who reads it has one more code by now
    put(257);
    if (count) byte(bits & 255);
    bytes.push(0);
    clear();
  }
  end() { this.bytes.push(0x3b); return new Uint8Array(this.bytes); }
}
Gif.table = new Uint16Array(4096 << 8); Gif.used = new Uint32Array(4096);

// What stands under a position when no move is shown.
const caption = (fen, result = "*") => result === "*" ? T(fen[0] === "W" ? "White to move" : "Black to move") :
  result.endsWith("wins") ? T(result) : T("Draw · {why}", {why: T(result)});

// The pictures of a line of positions, {fen, move, result}. The first position has no move that counts, the others are
// reached by theirs. `moving` is the piece on its way, and `faint` tells how much is still seen of the pieces it takes.
function* scenes(line) {
  const soft = part => (1 - Math.cos(Math.PI * part)) / 2;  // starts and stops slowly
  yield {at: pieces(line[0].fen), text: caption(line[0].fen), time: 130};
  for (let i = 1; i < line.length; i++) {
    const {fen, move, result} = line[i], path = squares(move), trail = [place(path[0])], text = T(line[i - 1].fen[0] === "W" ? "White: {move}" : "Black: {move}", {move});
    const {[path[0]]: {color, king}, ...at} = pieces(line[i - 1].fen);
    const moving = {color, king}, faint = {};
    for (const sq of path.slice(1)) {
      const [x, y] = trail.at(-1), [toX, toY] = place(sq), far = Math.abs(toX - x), steps = 11 + 3 * far;
      const over = Array.from({length: far - 1}, (_, k) => [k + 1, "abcdefgh"[x + (toX - x) / far * (k + 1)] + (y + (toY - y) / far * (k + 1) + 1)])
        .filter(([, sq]) => at[sq]);
      for (let k = 1; k <= steps; k++) {
        const part = k === steps ? 1 : soft(k / steps), here = [x + (toX - x) * part, y + (toY - y) * part];
        if (k === steps) moving.king ||= sq[1] === (color === "W" ? "8" : "1");
        for (const [behind, taken] of over) faint[taken] = 1 - .65 * Math.min(1, Math.max(0, part * far - behind));
        if (k < steps || over.length) yield {at, faint: {...faint}, moving: {...moving, here}, trail: [...trail, here], text, time: k < steps ? TICK : 4 * TICK};
      }
      trail.push([toX, toY]);
    }
    // What was taken leaves the board only now.
    for (let left = .55; Object.keys(faint).length && left > 0; left -= .2) {
      for (const sq in faint) faint[sq] = .65 * left;
      yield {at, faint: {...faint}, moving: {...moving, here: trail.at(-1)}, trail, text, time: TICK};
    }
    const end = i === line.length - 1, over = end && result && result !== "*";
    yield {at: pieces(fen), trail, text, time: end && !over ? 300 : 90};
    if (over) yield {at: pieces(fen), text: caption(fen, result), time: 300};
  }
}

// Draws scenes on a canvas of its own. `below` is the side at the bottom of the board, and `zoom` the pixels for each one of
// the drawing. The server has a `pen` of its own, wasm/pen.mjs.
function painter(below, zoom, pen = Object.assign(document.createElement("canvas"), {width: zoom * WIDTH, height: zoom * HEIGHT})
    .getContext("2d", {willReadFrequently: true})) {
  pen.scale(zoom, zoom);
  const spot = ([x, y]) => (below === "W" ? [x, 7 - y] : [7 - x, y]).map(n => Math.round((n + .5) * SQUARE * zoom) / zoom);
  const disc = (x, y, radius) => { pen.beginPath(); pen.arc(x, y, radius, 0, 7); };
  const piece = ([x, y], {color, king}) => {
    const white = color === "W";
    pen.fillStyle = white ? "#41492a" : "#3c4427"; disc(x, y + 2, 22.5); pen.fill();
    pen.fillStyle = white ? "#f8f4e8" : "#2a2725"; disc(x, y, 22.5); pen.fill();
    pen.strokeStyle = white ? "#c8b384" : "#8a7753"; pen.lineWidth = 2; disc(x, y, 17.5); pen.stroke();
    if (!king) return;
    pen.fillStyle = white ? "#8a6a14" : "#e8bf4d"; pen.beginPath();
    for (const [dx, dy] of [[-9, 8], [9, 8], [11, -5], [5, 1], [0, -9], [-5, 1], [-11, -5]]) pen.lineTo(x + dx, y + dy);
    pen.fill();
  };
  const whole = [0, 0, zoom * WIDTH, zoom * HEIGHT];
  // Only what is inside a box [left, top, across, down] of pixels is drawn.
  const draw = ({at, faint = {}, moving, trail = [], text}, box = whole) => {
    const [left, top, across, down] = box.map(n => n / zoom);
    const near = ([x, y]) => x + SQUARE / 2 > left && x - SQUARE / 2 < left + across && y + SQUARE / 2 > top && y - SQUARE / 2 < top + down;
    pen.save(); pen.beginPath(); pen.rect(left, top, across, down); pen.clip();
    for (let x = 0; x < 8; x++) for (let y = 0; y < 8; y++) {
      const middle = spot([x, y]), [cornerX, cornerY] = middle.map(n => n - SQUARE / 2), dark = (x + y) % 2 === 0;
      if (!near(middle)) continue;
      pen.fillStyle = dark ? "#606c38" : "#d4b895"; pen.fillRect(cornerX, cornerY, SQUARE, SQUARE);
      if (!dark) continue;
      pen.font = "10px system-ui, sans-serif"; pen.fillStyle = "#cfd2c3";
      pen.fillText("abcdefgh"[x] + (y + 1), cornerX + 2, cornerY + SQUARE - 3);
    }
    pen.strokeStyle = "#ffc668"; pen.lineWidth = 3; pen.lineJoin = pen.lineCap = "round"; pen.beginPath();
    for (const step of trail) pen.lineTo(...spot(step));
    pen.stroke();
    for (const [sq, one] of Object.entries(at)) if (near(spot(place(sq)))) {
      pen.globalAlpha = faint[sq] ?? 1;
      piece(spot(place(sq)), one);
    }
    pen.globalAlpha = 1;
    if (moving) piece(spot(moving.here), moving);
    if (top + down > WIDTH) {
      pen.fillStyle = "#e8dcc7"; pen.fillRect(0, WIDTH, WIDTH, FOOT);
      pen.font = "bold 18px system-ui, sans-serif"; pen.fillStyle = "#272f21"; pen.fillText(text, 12, WIDTH + 28, WIDTH - 24);
    }
    pen.restore();
    return pen;
  };
  // The boxes in which two scenes differ: one on the board, and the words. A trail that only becomes longer differs near the moving piece.
  const differ = (a, b) => {
    const look = ({at, faint}, sq) => at[sq] && [at[sq].color, at[sq].king, faint?.[sq] ?? 1].join(), [from, to] = [a.trail || [], b.trail || []];
    const places = [a, b].flatMap(s => s.moving ? [s.moving.here] : []);
    for (const sq of Object.keys({...a.at, ...b.at})) if (look(a, sq) !== look(b, sq)) places.push(place(sq));
    let common = 0;
    while (common < Math.min(from.length, to.length) && from[common].join() === to[common].join()) common++;
    if (common < Math.max(from.length, to.length)) {
      const last = common && from.length === common + 1 && to.length === common + 1 ? common : Math.max(0, common - 1);
      places.push(...from.slice(last), ...to.slice(last));
    }
    const spots = places.map(spot), xs = spots.map(s => s[0]), ys = spots.map(s => s[1]), half = SQUARE / 2, boxes = [];
    if (places.length) boxes.push([Math.min(...xs) - half, Math.min(...ys) - half, Math.max(...xs) + half, Math.max(...ys) + half]);
    if (a.text !== b.text) boxes.push([0, WIDTH, WIDTH, HEIGHT]);
    return boxes.map(edges => {
      const [left, top, right, bottom] = edges.map((n, i) => Math.round(Math.min(whole[2 + i % 2], Math.max(0, n * zoom))));
      return [left, top, right - left, bottom - top];
    });
  };
  return {draw, differ, whole};
}

// A position as a PNG, twice as large as in a GIF because it costs little.
const still = (fen, text, below) => new Promise(done => painter(below, 2).draw({at: pieces(fen), text}).canvas.toBlob(done, "image/png"));

// Boards side by side in one PNG: the position before some moves, and the one after each of them. `names` are the moves.
function sheet(line, names, below) {
  const boards = [...scenes(line)].filter(s => !s.moving).slice(0, line.length);  // without the last one, which only tells the result
  const across = Math.ceil(Math.sqrt(boards.length)), gap = 16, {draw} = painter(below, 1);
  const canvas = document.createElement("canvas"), pen = canvas.getContext("2d");
  canvas.width = across * (WIDTH + gap) + gap; canvas.height = Math.ceil(boards.length / across) * (HEIGHT + gap) + gap;
  pen.fillStyle = "#e8dcc7"; pen.fillRect(0, 0, canvas.width, canvas.height);
  boards.forEach((board, i) => {
    const {result = "*", fen} = line[i], end = i && i === boards.length - 1 && result !== "*";
    const text = i ? names[i - 1] + (end ? " · " + caption(fen, result) : "") : board.text;
    pen.drawImage(draw({...board, text}).canvas, gap + i % across * (WIDTH + gap), gap + Math.floor(i / across) * (HEIGHT + gap));
  });
  return new Promise(done => canvas.toBlob(done, "image/png"));
}

// Moves as a part of a link: who moves and who is below, the position as a number with a digit for each dark square, and
// the squares of each move. The server makes the GIF from nothing else. Chats keep what a link has shown them, so the number
// at the beginning has to change with the look of the GIFs; links with an older one, or none, still work. After it stands the
// language of the words under the board, if it is not English.
const LONGEST = 60, SQUARES = Array.from({length: 32}, (_, i) => "abcdefgh"[i % 4 * 2 + (i >> 2) % 2] + ((i >> 2) + 1));
const SIGNS = "abcdefghijklmnopqrstuvwxyz234567", KINDS = ["", "W", "WK", "B", "BK"];
function writeCode(line, below) {
  const at = pieces(line[0].fen), kind = sq => at[sq] ? KINDS.indexOf(at[sq].color + (at[sq].king ? "K" : "")) : 0;
  const board = SQUARES.reduce((n, sq) => 5n * n + BigInt(kind(sq)), 0n).toString(36);
  return ["2" + ({uk: "u", ru: "r"}[lang] ?? "") + (line[0].fen[0] + below).toLowerCase() + board, ...line.slice(1).map(({move}) => squares(move).map(sq => SIGNS[SQUARES.indexOf(sq)]).join(""))].join("-");
}
function readCode(code) {
  const [, words, turn, below, board, moves] = /^(?:2([ur]?))?([wb])([wb])([0-9a-z]{1,15})((?:-[a-z2-7]{2,13})+)$/.exec(code) || [];
  if (!turn) throw new Error("Not a code");
  const list = moves.slice(1).split("-"), sides = {W: [], B: []};
  if (list.length > LONGEST) throw new Error("Too many moves");
  let n = [...board].reduce((sum, c) => 36n * sum + BigInt(parseInt(c, 36)), 0n);
  for (const sq of SQUARES.toReversed()) {
    const kind = KINDS[n % 5n]; n /= 5n;
    if (kind) sides[kind[0]].unshift(kind.slice(1) + sq);
  }
  return {fen: `${turn.toUpperCase()}:W${sides.W}:B${sides.B}`, below: below.toUpperCase(), words: {u: "uk", r: "ru"}[words] ?? "en",
    moves: list.map(m => [...m].map(c => SQUARES[SIGNS.indexOf(c)]).join(""))};
}

// The most frequent colors of a picture, and a function that gives other pictures in the nearest of them.
function reduce(sample) {
  const rgb = pixel => (pixel & 255) << 16 | pixel & 0xff00 | pixel >> 16 & 255, often = new Map();
  const nearest = new Uint8Array(1 << 24);  // for every color the number of the nearest and 1, or 0 as long as nobody has asked
  for (const pixel of sample) often.set(pixel, (often.get(pixel) || 0) + 1);
  const colors = [...often].sort((a, b) => b[1] - a[1]).slice(0, 255).map(([pixel]) => rgb(pixel));
  const find = pixel => {
    const wanted = rgb(pixel);
    let best = 0, least = Infinity;
    for (let i = 0; i < colors.length; i++) {
      const c = colors[i], far = ((c >> 16) - (wanted >> 16)) ** 2 + ((c >> 8 & 255) - (wanted >> 8 & 255)) ** 2 + ((c & 255) - (wanted & 255)) ** 2;
      if (far < least) { least = far; best = i; }
    }
    return best;
  };
  return {colors, turn: pixels => {
    const picture = new Uint8Array(pixels.length);
    for (let i = 0; i < pixels.length; i++) picture[i] = (nearest[pixels[i] & 0xffffff] ||= find(pixels[i]) + 1) - 1;
    return picture;
  }};
}

// The bytes of the GIF for a line of positions as `scenes` takes it. `told` hears how much is done, from 0 to 1.
async function film(line, below, told, pen) {
  const {draw, differ, whole} = painter(below, ZOOM, pen);
  const paint = (scene, box) => new Uint32Array(draw(scene, box).getImageData(...box).data.buffer);
  const man = (color, king = false) => ({color, king});
  // Every kind of piece on both kinds of squares, for the colors.
  const {colors, turn} = reduce(paint({
    at: {a1: man("W"), b1: man("B"), c1: man("W", true), d1: man("B", true), e1: man("B"), f1: man("W"), g1: man("B", true), h1: man("W", true),
      c5: man("W"), e5: man("B"), g5: man("W", true), a5: man("B", true), b8: man("W"), d8: man("B"), f8: man("W"), h8: man("B")},
    faint: {c5: .35, e5: .35, g5: .35, a5: .35, b8: .7, d8: .7, f8: .15, h8: .15},
    trail: [[0, 2], [5, 7]], text: "White: abcdefgh 12345678"}, whole));
  const gif = new Gif(whole[2], whole[3], colors), all = [...scenes(line)];
  let since = performance.now();
  for (const [i, scene] of all.entries()) {
    for (const box of i ? differ(all[i - 1], scene) : [whole]) gif.put(turn(paint(scene, box)), box);
    gif.add(scene.time);
    if (performance.now() - since < 40) continue;
    told(i / all.length);
    await new Promise(done => setTimeout(done));  // the page stays alive
    since = performance.now();
  }
  return gif.end();
}
