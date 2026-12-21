// Moves of a game as an animated GIF, and a position as an image, for index.html. Uses `pieces` and `squares` of board.js.
const SQUARE = 60, FOOT = 44, WIDTH = 8 * SQUARE, HEIGHT = WIDTH + FOOT;  // pixels
const place = sq => ["abcdefgh".indexOf(sq[0]), sq[1] - 1];  // [column, row] from a1

// An animated GIF that runs for ever. A picture has one byte for each pixel, its place in `colors`: up to 128 numbers of
// the form 0xRRGGBB. Of every picture only the part is kept that differs from the one before.
class Gif {
  constructor(width, height, colors) {
    this.width = width; this.height = height; this.before = null; this.bytes = [];
    this.text("GIF89a"); this.short(width, height); this.bytes.push(0xf6, 0, 0);
    for (let i = 0; i < 128; i++) this.bytes.push(colors[i] >> 16 & 255, colors[i] >> 8 & 255, colors[i] & 255);
    this.bytes.push(0x21, 0xff, 11); this.text("NETSCAPE2.0"); this.bytes.push(3, 1, 0, 0, 0);
  }
  text(text) { for (const c of text) this.bytes.push(c.charCodeAt()); }
  short(...numbers) { for (const n of numbers) this.bytes.push(n & 255, n >> 8); }

  // `time` is how long the picture stays, in 1/100 s.
  add(picture, time) {
    const {width, height, before} = this;
    let left = 0, top = 0, right = width - 1, bottom = height - 1;
    if (before) {
      left = width; top = height; right = bottom = -1;
      for (let i = 0; i < picture.length; i++) if (picture[i] !== before[i]) {
        const x = i % width, y = (i - x) / width;
        if (x < left) left = x;
        if (x > right) right = x;
        if (y < top) top = y;
        bottom = y;
      }
      if (bottom < 0) left = top = right = bottom = 0;  // nothing has changed, but the time counts
    }
    const across = right - left + 1, down = bottom - top + 1, part = new Uint8Array(across * down);
    for (let y = 0; y < down; y++) part.set(picture.subarray((top + y) * width + left, (top + y) * width + right + 1), y * across);
    this.bytes.push(0x21, 0xf9, 4, 4); this.short(time); this.bytes.push(0, 0, 0x2c);
    this.short(left, top, across, down); this.bytes.push(0);
    this.pack(part);
    this.before = picture;
  }

  // The LZW code of GIF, in blocks of up to 255 bytes. 128 begins a new table and 129 ends the picture.
  pack(pixels) {
    const packed = [], after = Gif.table.fill(0);  // the code for a code and one more pixel
    let bits = 0, count = 0, size = 8, free = 130, code = pixels[0];
    const put = value => {
      bits |= value << count; count += size;
      for (; count >= 8; count -= 8) { packed.push(bits & 255); bits >>>= 8; }
    };
    put(128);
    for (let i = 1; i < pixels.length; i++) {
      const longer = code << 7 | pixels[i];
      if (after[longer]) { code = after[longer]; continue; }
      put(code);
      if (free === 4096) { put(128); after.fill(0); size = 8; free = 130; }
      else {
        after[longer] = free;
        if (free === 1 << size) size++;
        free++;
      }
      code = pixels[i];
    }
    put(code);
    if (free === 1 << size && size < 12) size++;  // who reads it has one more code by now
    put(129);
    if (count) packed.push(bits & 255);
    this.bytes.push(7);
    for (let i = 0; i < packed.length; i += 255) {
      const block = packed.slice(i, i + 255);
      this.bytes.push(block.length, ...block);
    }
    this.bytes.push(0);
  }
  end() { this.bytes.push(0x3b); return new Uint8Array(this.bytes); }
}
Gif.table = new Uint16Array(4096 << 7);

// What stands under a position when no move is shown.
const caption = (fen, result = "*") => result === "*" ? (fen[0] === "W" ? "White" : "Black") + " to move" :
  result.endsWith("wins") ? result : "Draw · " + result;

// The pictures of a line of positions, {fen, move, result}. The first position has no move that counts, the others are
// reached by theirs. A captured piece stays until the move has ended.
function* scenes(line) {
  yield {at: pieces(line[0].fen), text: caption(line[0].fen), time: 150};
  for (let i = 1; i < line.length; i++) {
    const {fen, move, result} = line[i], path = squares(move), trail = [place(path[0])], text = (line[i - 1].fen[0] === "W" ? "White: " : "Black: ") + move;
    const {[path[0]]: {color, king}, ...at} = pieces(line[i - 1].fen);
    const moving = {color, king}, gone = [];
    for (const sq of path.slice(1)) {
      const [x, y] = trail.at(-1), [toX, toY] = place(sq), far = Math.abs(toX - x), steps = far + 3;
      for (let k = 1; k < steps; k++) {
        const here = [x + (toX - x) * k / steps, y + (toY - y) * k / steps];
        yield {at, gone: [...gone], moving: {...moving, here}, trail: [...trail, here], text, time: 4};
      }
      trail.push([toX, toY]);
      for (let k = 1; k < far; k++) {
        const over = "abcdefgh"[x + (toX - x) / far * k] + (y + (toY - y) / far * k + 1);
        if (at[over]) gone.push(over);
      }
      moving.king ||= sq[1] === (color === "W" ? "8" : "1");
      if (gone.length) yield {at, gone: [...gone], moving: {...moving, here: [toX, toY]}, trail: [...trail], text, time: 22};
    }
    const end = i === line.length - 1, over = end && result && result !== "*";
    yield {at: pieces(fen), trail, text, time: end && !over ? 300 : 90};
    if (over) yield {at: pieces(fen), text: caption(fen, result), time: 300};
  }
}

// Draws scenes on a canvas of its own. `below` is the side at the bottom of the board.
// The server has a `pen` of its own, wasm/pen.mjs.
function painter(below, zoom = 1, pen = Object.assign(document.createElement("canvas"), {width: zoom * WIDTH, height: zoom * HEIGHT})
    .getContext("2d", {willReadFrequently: true})) {
  pen.scale(zoom, zoom);
  const spot = ([x, y]) => (below === "W" ? [x, 7 - y] : [7 - x, y]).map(n => Math.round((n + .5) * SQUARE));
  const disc = (x, y, radius) => { pen.beginPath(); pen.arc(x, y, radius, 0, 7); };
  const piece = (place, {color, king}) => {
    const [x, y] = spot(place), white = color === "W";
    pen.fillStyle = white ? "#41492a" : "#3c4427"; disc(x, y + 2, 22.5); pen.fill();
    pen.fillStyle = white ? "#f8f4e8" : "#2a2725"; disc(x, y, 22.5); pen.fill();
    pen.strokeStyle = white ? "#c8b384" : "#8a7753"; pen.lineWidth = 2; disc(x, y, 17.5); pen.stroke();
    if (!king) return;
    pen.fillStyle = white ? "#8a6a14" : "#e8bf4d"; pen.beginPath();
    for (const [dx, dy] of [[-9, 8], [9, 8], [11, -5], [5, 1], [0, -9], [-5, 1], [-11, -5]]) pen.lineTo(x + dx, y + dy);
    pen.fill();
  };
  return ({at, gone = [], moving, trail = [], text}) => {
    for (let x = 0; x < 8; x++) for (let y = 0; y < 8; y++) {
      const [left, top] = spot([x, y]).map(n => n - SQUARE / 2), dark = (x + y) % 2 === 0;
      pen.fillStyle = dark ? "#606c38" : "#d4b895"; pen.fillRect(left, top, SQUARE, SQUARE);
      if (!dark) continue;
      pen.font = "10px system-ui, sans-serif"; pen.fillStyle = "#cfd2c3";
      pen.fillText("abcdefgh"[x] + (y + 1), left + 2, top + SQUARE - 3);
    }
    pen.strokeStyle = "#ffc668"; pen.lineWidth = 3; pen.lineJoin = pen.lineCap = "round"; pen.beginPath();
    for (const step of trail) pen.lineTo(...spot(step));
    pen.stroke();
    for (const [sq, one] of Object.entries(at)) {
      pen.globalAlpha = gone.includes(sq) ? .35 : 1;
      piece(place(sq), one);
    }
    pen.globalAlpha = 1;
    if (moving) piece(moving.here, moving);
    pen.fillStyle = "#e8dcc7"; pen.fillRect(0, WIDTH, WIDTH, FOOT);
    pen.font = "bold 18px system-ui, sans-serif"; pen.fillStyle = "#272f21"; pen.fillText(text, 12, WIDTH + 28, WIDTH - 24);
    return pen;
  };
}

// A position as a PNG, twice as large as in a GIF because it costs little.
const still = (fen, text, below) => new Promise(done => painter(below, 2)({at: pieces(fen), text}).canvas.toBlob(done, "image/png"));

// Boards side by side in one PNG: the position before some moves, and the one after each of them. `names` are the moves.
function sheet(line, names, below) {
  const boards = [...scenes(line)].filter(s => !s.moving).slice(0, line.length);  // without the last one, which only tells the result
  const across = Math.ceil(Math.sqrt(boards.length)), gap = 16, draw = painter(below);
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
// the squares of each move. The server makes the GIF from nothing else.
const LONGEST = 60, SQUARES = Array.from({length: 32}, (_, i) => "abcdefgh"[i % 4 * 2 + (i >> 2) % 2] + ((i >> 2) + 1));
const SIGNS = "abcdefghijklmnopqrstuvwxyz234567", KINDS = ["", "W", "WK", "B", "BK"];
function writeCode(line, below) {
  const at = pieces(line[0].fen), kind = sq => at[sq] ? KINDS.indexOf(at[sq].color + (at[sq].king ? "K" : "")) : 0;
  const board = SQUARES.reduce((n, sq) => 5n * n + BigInt(kind(sq)), 0n).toString(36);
  return [(line[0].fen[0] + below).toLowerCase() + board, ...line.slice(1).map(({move}) => squares(move).map(sq => SIGNS[SQUARES.indexOf(sq)]).join(""))].join("-");
}
function readCode(code) {
  const [, turn, below, board, moves] = /^([wb])([wb])([0-9a-z]{1,15})((?:-[a-z2-7]{2,13})+)$/.exec(code) || [];
  if (!turn) throw new Error("Not a code");
  const list = moves.slice(1).split("-"), sides = {W: [], B: []};
  if (list.length > LONGEST) throw new Error("Too many moves");
  let n = [...board].reduce((sum, c) => 36n * sum + BigInt(parseInt(c, 36)), 0n);
  for (const sq of SQUARES.toReversed()) {
    const kind = KINDS[n % 5n]; n /= 5n;
    if (kind) sides[kind[0]].unshift(kind.slice(1) + sq);
  }
  return {fen: `${turn.toUpperCase()}:W${sides.W}:B${sides.B}`, below: below.toUpperCase(),
    moves: list.map(m => [...m].map(c => SQUARES[SIGNS.indexOf(c)]).join(""))};
}

// The most frequent colors of a picture, and a function that gives other pictures in the nearest of them.
function reduce(sample) {
  const rgb = pixel => (pixel & 255) << 16 | pixel & 0xff00 | pixel >> 16 & 255, often = new Map(), nearest = new Map();
  for (const pixel of sample) often.set(pixel, (often.get(pixel) || 0) + 1);
  const colors = [...often].sort((a, b) => b[1] - a[1]).slice(0, 128).map(([pixel]) => rgb(pixel));
  const find = pixel => {
    const far = c => [16, 8, 0].reduce((sum, shift) => sum + ((c >> shift & 255) - (rgb(pixel) >> shift & 255)) ** 2, 0);
    const all = colors.map(far);
    return all.indexOf(Math.min(...all));
  };
  return {colors, turn: pixels => {
    const picture = new Uint8Array(pixels.length);
    for (let i = 0, last, color; i < pixels.length; i++) {
      if (pixels[i] !== last) {
        last = pixels[i]; color = nearest.get(last);
        if (color === undefined) nearest.set(last, color = find(last));
      }
      picture[i] = color;
    }
    return picture;
  }};
}

// The bytes of the GIF for a line of positions as `scenes` takes it. `told` hears how much is done, from 0 to 1.
async function film(line, below, told, pen) {
  const draw = painter(below, 1, pen), paint = scene => new Uint32Array(draw(scene).getImageData(0, 0, WIDTH, HEIGHT).data.buffer);
  const man = (color, king = false) => ({color, king});
  // Every kind of piece on both kinds of squares, for the colors.
  const {colors, turn} = reduce(paint({
    at: {a1: man("W"), b1: man("B"), c1: man("W", true), d1: man("B", true), e1: man("B"), f1: man("W"), g1: man("B", true), h1: man("W", true),
      c5: man("W"), e5: man("B"), g5: man("W", true), a5: man("B", true)}, gone: ["c5", "e5", "g5", "a5"],
    trail: [[0, 2], [5, 7]], text: "White: abcdefgh 12345678"}));
  const gif = new Gif(WIDTH, HEIGHT, colors), all = [...scenes(line)];
  let since = performance.now();
  for (const [i, scene] of all.entries()) {
    gif.add(turn(paint(scene)), scene.time);
    if (performance.now() - since < 40) continue;
    told(i / all.length);
    await new Promise(done => setTimeout(done));  // the page stays alive
    since = performance.now();
  }
  return gif.end();
}
