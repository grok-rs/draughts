// As much of a browser's canvas as `painter` in gif.js uses, for the server: full circles, corners joined by lines, and
// the letters of letters.json, which are for one zoom. The edges are smooth: a pixel gets as much color as its middle is inside.
import {readFileSync} from "node:fs";
import {join} from "node:path";

const letters = JSON.parse(readFileSync(join(process.cwd(), "private/letters.json"), "utf8"), (key, value) =>
  Array.isArray(value) ? {advance: value[0], left: value[1], top: value[2], wide: value[3], mask: Buffer.from(value[4], "base64")} : value);

export class Pen {
  constructor(width, height) {
    Object.assign(this, {width, height, data: new Uint8ClampedArray(4 * width * height), globalAlpha: 1, zoom: 1, points: [], circle: null});
    this.whole = new Uint32Array(this.data.buffer);
    this.restore();
  }
  scale(zoom) { this.zoom = zoom; }
  // The only thing that is saved and restored is where may be drawn.
  save() {}
  rect(...box) { this.box = box.map(n => Math.round(n * this.zoom)); }
  clip() { const [x, y, wide, high] = this.box; this.edges = [x, y, x + wide - 1, y + high - 1]; }
  restore() { this.edges = [0, 0, this.width - 1, this.height - 1]; }
  dot(x, y, [r, g, b], share) {
    if (share <= 0) return;
    const {data} = this, i = 4 * (y * this.width + x), a = Math.min(1, share) * this.globalAlpha;
    data[i] += (r - data[i]) * a; data[i + 1] += (g - data[i + 1]) * a; data[i + 2] += (b - data[i + 2]) * a;
  }
  // Paints what is less than half a pixel outside, where `far` tells the distance to the edge and is negative inside.
  shape(left, top, right, bottom, color, far) {
    const [x0, y0, x1, y1] = this.edges, first = Math.max(x0, Math.floor(left)), last = Math.min(x1, right);
    for (let y = Math.max(y0, Math.floor(top)); y <= Math.min(y1, bottom); y++)
      for (let x = first; x <= last; x++) this.dot(x, y, color, .5 - far(x + .5, y + .5));
  }
  beginPath() { this.points = []; this.circle = null; }
  arc(x, y, radius) { this.circle = {x: x * this.zoom, y: y * this.zoom, radius: radius * this.zoom}; }
  lineTo(x, y) { this.points.push([x * this.zoom, y * this.zoom]); }

  fill() {
    const color = rgb(this.fillStyle), {circle, points} = this;
    if (circle) return this.round(circle, color);
    const xs = points.map(p => p[0]), ys = points.map(p => p[1]);
    this.shape(Math.min(...xs) - 1, Math.min(...ys) - 1, Math.max(...xs) + 1, Math.max(...ys) + 1, color, (x, y) => {
      let near = Infinity, inside = false;
      points.forEach((a, i) => {
        const b = points[(i + 1) % points.length];
        near = Math.min(near, distance(x, y, a, b));
        if (a[1] > y !== b[1] > y && x < a[0] + (y - a[1]) * (b[0] - a[0]) / (b[1] - a[1])) inside = !inside;
      });
      return inside ? -near : near;
    });
  }
  stroke() {
    const color = rgb(this.strokeStyle), {circle, points} = this, half = this.lineWidth * this.zoom / 2;
    if (circle) return this.round(circle, color, half);
    for (let i = 1; i < points.length; i++) {
      // The lines are diagonals: in every row only the pixels near the line are looked at.
      const [a, b] = [points[i - 1], points[i]], slope = (b[0] - a[0]) / (b[1] - a[1] || 1), wide = 2 * half + 2;
      for (let y = Math.floor(Math.min(a[1], b[1]) - half - 1); y <= Math.max(a[1], b[1]) + half + 1; y++) {
        const middle = a[0] + (y + .5 - a[1]) * slope;
        this.shape(middle - wide, y, middle + wide, y, color, (u, v) => distance(u, v, a, b) - half);
      }
    }
  }
  // A full circle, or a line on it that is `half` wide to each side. The middle is always a whole pixel, see `spot` in gif.js, so
  // how much of the pixels around it is inside is worked out once for each size. Most are inside, and those are just written.
  round({x, y, radius}, color, half) {
    const size = Math.ceil(radius + (half ?? 0)) + 1, key = radius + " " + half, left = Math.round(x) - size, top = Math.round(y) - size;
    if (!circles.has(key)) circles.set(key, Float64Array.from({length: 4 * size * size}, (_, i) => {
      const far = Math.sqrt((i % (2 * size) + .5 - size) ** 2 + (Math.floor(i / 2 / size) + .5 - size) ** 2) - radius;
      return Math.min(1, Math.max(0, .5 - (half ? Math.abs(far) - half : far)));
    }));
    const shares = circles.get(key), {whole, width, globalAlpha, edges: [x0, y0, x1, y1]} = this, full = solid(color);
    for (let v = Math.max(y0, top); v <= Math.min(y1, top + 2 * size - 1); v++) {
      for (let u = Math.max(x0, left), i = (v - top) * 2 * size + u - left; u <= Math.min(x1, left + 2 * size - 1); u++, i++) {
        if (shares[i] * globalAlpha === 1) whole[v * width + u] = full; else this.dot(u, v, color, shares[i]);
      }
    }
  }

  fillRect(left, top, wide, high) {
    const color = solid(rgb(this.fillStyle));
    const [x0, y0, x1, y1] = this.edges, [x, y, right, bottom] = [left, top, left + wide, top + high].map(n => Math.round(n * this.zoom));
    const from = Math.max(x, x0), to = Math.min(right, x1 + 1);
    for (let row = Math.max(y, y0); from < to && row < Math.min(bottom, y1 + 1); row++) this.whole.fill(color, row * this.width + from, row * this.width + to);
  }
  fillText(text, x, y, most = Infinity) {
    const font = letters[this.font.replace(/ system-ui.*/, "")], color = rgb(this.fillStyle), all = [...text].map(c => font[c] || font["?"]);
    const [x0, y0, x1, y1] = this.edges, squeeze = Math.min(1, most * this.zoom / all.reduce((sum, c) => sum + c.advance, 0));
    x *= this.zoom; y = Math.round(y * this.zoom);
    for (const {advance, left, top, wide, mask} of all) {
      mask.forEach((share, i) => {
        const u = Math.round(x) + left + i % wide, v = y + top + Math.floor(i / wide);
        if (u >= x0 && u <= x1 && v >= y0 && v <= y1) this.dot(u, v, color, share / 255);
      });
      x += advance * squeeze;
    }
  }
  getImageData(left, top, wide, high) {
    const part = new Uint32Array(wide * high);
    for (let y = 0; y < high; y++) part.set(this.whole.subarray((top + y) * this.width + left, (top + y) * this.width + left + wide), y * wide);
    return {data: part};
  }
}
const colors = new Map(), circles = new Map();
function rgb(text) {
  if (!colors.has(text)) colors.set(text, [1, 3, 5].map(i => parseInt(text.slice(i, i + 2), 16)));
  return colors.get(text);
}
const solid = ([r, g, b]) => (0xff000000 | b << 16 | g << 8 | r) >>> 0;  // a pixel of `whole`
function distance(x, y, [ax, ay], [bx, by]) {
  const dx = bx - ax, dy = by - ay, t = Math.max(0, Math.min(1, ((x - ax) * dx + (y - ay) * dy) / (dx * dx + dy * dy || 1)));
  return Math.sqrt((x - ax - t * dx) ** 2 + (y - ay - t * dy) ** 2);
}
