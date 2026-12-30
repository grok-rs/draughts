// The GIF files that gif.js writes, read by a decoder that follows the format, and the pictures it shows of a move.
import assert from "node:assert/strict";
import {readFileSync} from "node:fs";
import {runInNewContext} from "node:vm";

const source = name => readFileSync(new URL(name, import.meta.url), "utf8");
const languages = source("i18n.js").split("// From here on only for pages")[0];
const {Gif, scenes, reduce} = runInNewContext(languages + source("board.js") + source("gif.js") + "\n;({Gif, scenes, reduce})");
const same = (a, b) => assert.equal(JSON.stringify(a), JSON.stringify(b));

// The whole pictures in a file, with their times. Pixels of the color that is named as transparent stay as they were.
function decode(bytes) {
  let at = 0;
  const byte = () => bytes[at++], short = () => byte() + 256 * byte(), text = n => String.fromCharCode(...bytes.subarray(at, at += n));
  const blocks = () => { const all = []; for (let n; (n = byte());) all.push(...bytes.subarray(at, at += n)); return all; };
  assert.equal(text(6), "GIF89a");
  const width = short(), height = short(), depth = (byte() & 7) + 1, shown = new Uint8Array(width * height), pictures = [];
  at += 2;
  const colors = Array.from({length: 1 << depth}, () => byte() << 16 | byte() << 8 | byte());
  for (let time = 0, stays, kind; (kind = byte()) !== 0x3b;) {
    if (kind === 0x21) {
      const label = byte(), data = blocks();
      if (label === 0xf9) { time = data[1] + 256 * data[2]; stays = data[0] & 1 ? data[3] : -1; }
      continue;
    }
    assert.equal(kind, 0x2c);
    const left = short(), top = short(), across = short(), down = short();
    assert.equal(byte(), 0);
    const low = byte(), data = blocks(), clear = 1 << low, out = [];
    assert.equal(low, depth);
    let bit = 0, size = low + 1, table = [], before = null;
    const read = () => { let v = 0; for (let i = 0; i < size; i++, bit++) v |= (data[bit >> 3] >> (bit & 7) & 1) << i; return v; };
    for (let code; (code = read()) !== clear + 1;) {
      assert.ok(bit <= 8 * data.length, "the picture has no end");
      if (code === clear) { table = Array.from({length: clear + 2}, (_, i) => [i]); size = low + 1; before = null; continue; }
      if (before) {
        assert.ok(code <= table.length);
        table.push([...before, (table[code] || before)[0]]);
        if (table.length === 1 << size && size < 12) size++;
      }
      before = table[code];
      out.push(...before);
    }
    assert.ok(8 * data.length - bit < 8);
    assert.equal(out.length, across * down);
    out.forEach((color, i) => { if (color !== stays) shown[(top + (i / across | 0)) * width + left + i % across] = color; });
    pictures.push({time, across, down, picture: shown.slice()});
  }
  assert.equal(at, bytes.length);
  return {width, height, colors, pictures};
}

let seed = 1;
const random = n => (seed = seed * 48271 % 2147483647) % n;
const colors = Array.from({length: 256}, (_, i) => i < 255 ? i * 0x010101 : 0);
// Noise fills the table of codes several times, stripes give long codes, and the small sizes end the table at every width.
const kinds = [() => random(255), i => i >> 6 & 1, () => 5, () => random(40) ? 7 : random(255)];
for (const [width, height] of [[1, 1], [7, 5], [200, 150], ...Array.from({length: 60}, (_, i) => [1 + random(90), 1 + i])]) {
  const gif = new Gif(width, height, colors), wanted = [];
  for (const kind of [...kinds, null, kinds[1]]) {
    const picture = kind ? Uint8Array.from({length: width * height}, (_, i) => kind(i)) : wanted.at(-1).slice();
    wanted.push(picture); gif.put(picture); gif.add(4 + wanted.length);
  }
  const read = decode(gif.end());
  same([read.width, read.height, read.colors], [width, height, colors]);
  read.pictures.forEach(({time, picture}, i) => { assert.equal(time, 5 + i); assert.ok(Buffer.from(picture).equals(Buffer.from(wanted[i]))); });
  assert.equal(read.pictures.length, wanted.length);
}
// Only what has changed is written again.
const gif = new Gif(100, 100, colors), first = new Uint8Array(10000), second = first.slice();
second[2030] = second[2535] = 1; for (const picture of [first, second, second]) { gif.put(picture); gif.add(4); }
// The same when a part is given, which stands at [28, 18]. Two parts make one picture, with what is between them.
gif.put(new Uint8Array(400).fill(3), [28, 18, 20, 20]); gif.add(4);
gif.put(new Uint8Array(100).fill(4), [30, 10, 10, 10]); gif.put(new Uint8Array(300).fill(5), [0, 97, 100, 3]); gif.add(4);
const parts = decode(gif.end()).pictures, inside = (i, left, top, across, down) => i % 100 >= left && i % 100 < left + across && i >= 100 * top && i < 100 * (top + down);
same(parts.map(p => [p.across, p.down]), [[100, 100], [6, 6], [1, 1], [20, 20], [100, 90]]);
assert.ok(parts[3].picture.every((color, i) => color === (inside(i, 28, 18, 20, 20) ? 3 : 0)));
assert.ok(parts[4].picture.every((color, i) => color === (inside(i, 30, 10, 10, 10) ? 4 : inside(i, 0, 97, 100, 3) ? 5 : inside(i, 28, 18, 20, 20) ? 3 : 0)));

// A man takes, becomes a king on the way and goes on; what it took stays until the end.
const show = line => [...scenes(line)], man = "W:Wb6:Bc7,e7,f4,g3,b4";
const all = show([{fen: man}, {move: "b6:d8:h4:e1:a5", fen: "B:WKa5:Bf4", result: "White wins"}]);
same([all[0].text, all.at(-2).text, all.at(-1).text], ["White to move", "White: b6:d8:h4:e1:a5", "White wins"]);
const stops = all.filter(s => s.moving && s.time > 2);
same(stops.map(s => [s.moving.king, Object.keys(s.faint).join()]), ["c7", "c7,e7", "c7,e7,g3", "c7,e7,g3,b4"].map(taken => [true, taken]));
assert.ok(stops.every(s => Object.values(s.faint).every(n => Math.abs(n - .35) < 1e-9)));
assert.ok(all.filter(s => s.moving && s.trail.length === 2 && s.time === 2).every(s => !s.moving.king));
// It moves in small steps, and slowly at both ends.
const way = all.filter(s => s.moving && s.trail.length === 2).map(s => s.moving.here[0]), steps = way.map((x, i) => x - (way[i - 1] ?? 1));
assert.ok(steps.every(d => d > 0 && d < .25) && steps[0] < .05 && steps.at(-1) < .05);
same(Object.keys(stops.at(-1).at).sort(), ["b4", "c7", "e7", "f4", "g3"]);
same(all.at(-2).trail, [[1, 5], [3, 7], [7, 3], [4, 0], [0, 4]]);
// A quiet move by Black, with the game going on.
const quiet = show([{fen: "B:Wa1:Bc3"}, {move: "c3-d2", fen: "W:Wa1:Bd2", result: "*"}]);
same([quiet[0].text, quiet.at(-1).text, quiet.at(-1).at], ["Black to move", "Black: c3-d2", {a1: {color: "W", king: false}, d2: {color: "B", king: false}}]);
assert.ok(quiet.slice(1, -1).every(s => !s.at.c3 && Object.keys(s.faint || {}).length === 0));

// Colors that are frequent stay exact, and others become the nearest.
const pixels = new Uint32Array(1000).fill(0xff112233); pixels[1] = pixels[2] = 0xff0000ff;
const {colors: few, turn} = reduce(pixels);
same(few, [0x332211, 0xff0000]);
same([...turn(new Uint32Array([0xff112233, 0xff0000ff, 0xff0505f0, 0xff112234]))], [0, 1, 1, 0]);
console.log("Passed writing of GIFs, and the pictures of moves and captures.");
