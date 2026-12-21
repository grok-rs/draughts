// As much of a browser's canvas as `painter` in gif.js uses, for the server: full circles, corners joined by lines, and
// the letters of letters.json. The edges are smooth: a pixel gets as much color as its middle is inside.
import {readFileSync} from "node:fs";
import {join} from "node:path";

const letters = JSON.parse(readFileSync(join(process.cwd(), "private/letters.json"), "utf8"), (key, value) =>
  Array.isArray(value) ? {advance: value[0], left: value[1], top: value[2], wide: value[3], mask: Buffer.from(value[4], "base64")} : value);

export class Pen {
  constructor(width, height) {
    Object.assign(this, {width, height, data: new Uint8ClampedArray(4 * width * height), globalAlpha: 1, lineWidth: 1, points: [], circle: null});
    this.whole = new Uint32Array(this.data.buffer);
  }
  dot(x, y, [r, g, b], share) {
    if (share <= 0 || x < 0 || y < 0 || x >= this.width || y >= this.height) return;
    const {data} = this, i = 4 * (y * this.width + x), a = Math.min(1, share) * this.globalAlpha;
    data[i] += (r - data[i]) * a; data[i + 1] += (g - data[i + 1]) * a; data[i + 2] += (b - data[i + 2]) * a;
  }
  // Paints what is less than half a pixel outside, where `far` tells the distance to the edge and is negative inside.
  shape(left, top, right, bottom, color, far) {
    for (let y = Math.floor(top); y <= bottom; y++) for (let x = Math.floor(left); x <= right; x++) this.dot(x, y, color, .5 - far(x + .5, y + .5));
  }
  beginPath() { this.points = []; this.circle = null; }
  arc(x, y, radius) { this.circle = {x, y, radius}; }
  lineTo(x, y) { this.points.push([x, y]); }

  fill() {
    const color = rgb(this.fillStyle), {circle, points} = this;
    if (circle) return this.round(circle.x, circle.y, circle.radius + 1, color, d => d - circle.radius);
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
    const color = rgb(this.strokeStyle), {circle, points} = this, half = this.lineWidth / 2;
    if (circle) return this.round(circle.x, circle.y, circle.radius + half + 1, color, d => Math.abs(d - circle.radius) - half);
    for (let i = 1; i < points.length; i++) {
      // The lines are diagonals: in every row only the pixels near the line are looked at.
      const [a, b] = [points[i - 1], points[i]], slope = (b[0] - a[0]) / (b[1] - a[1] || 1), wide = 2 * half + 2;
      for (let y = Math.floor(Math.min(a[1], b[1]) - half - 1); y <= Math.max(a[1], b[1]) + half + 1; y++) {
        const middle = a[0] + (y + .5 - a[1]) * slope;
        this.shape(middle - wide, y, middle + wide, y, color, (u, v) => distance(u, v, a, b) - half);
      }
    }
  }
  round(x, y, reach, color, far) { this.shape(x - reach, y - reach, x + reach, y + reach, color, (u, v) => far(Math.hypot(u - x, v - y))); }

  fillRect(left, top, wide, high) {
    const [r, g, b] = rgb(this.fillStyle), color = (0xff000000 | b << 16 | g << 8 | r) >>> 0;
    for (let y = top; y < top + high; y++) this.whole.fill(color, y * this.width + left, y * this.width + left + wide);
  }
  fillText(text, x, y, most = Infinity) {
    const font = letters[this.font.replace(/ system-ui.*/, "")], color = rgb(this.fillStyle), all = [...text].map(c => font[c] || font["?"]);
    const squeeze = Math.min(1, most / all.reduce((sum, c) => sum + c.advance, 0));
    for (const {advance, left, top, wide, mask} of all) {
      mask.forEach((share, i) => this.dot(Math.round(x) + left + i % wide, y + top + Math.floor(i / wide), color, share / 255));
      x += advance * squeeze;
    }
  }
  scale() {}
  getImageData() { return this; }
}
const colors = new Map();
function rgb(text) {
  if (!colors.has(text)) colors.set(text, [1, 3, 5].map(i => parseInt(text.slice(i, i + 2), 16)));
  return colors.get(text);
}
function distance(x, y, [ax, ay], [bx, by]) {
  const dx = bx - ax, dy = by - ay, t = Math.max(0, Math.min(1, ((x - ax) * dx + (y - ay) * dy) / (dx * dx + dy * dy || 1)));
  return Math.hypot(x - ax - t * dx, y - ay - t * dy);
}
