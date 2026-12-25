// The page /growth: the count of collected positions, from a file that the collection renews after every finished job.
const SOURCE = "https://raw.githubusercontent.com/grok-rs/draughts/stats/growth.json";
const $ = s => document.querySelector(s), NS = "http://www.w3.org/2000/svg";
const full = (n, digits) => n.toLocaleString(lang === "en" ? "en-US" : LOCALES[lang], digits);
const short = n => n >= 1e9 ? T("{n} billion", {n: full(n / 1e9, {minimumFractionDigits: 2, maximumFractionDigits: 2})}) : T("{n} million", {n: Math.round(n / 1e6)});
const day = t => new Date(t * 1000).toLocaleDateString(LOCALES[lang], {day: "numeric", month: "short"});
const moment = t => new Date(t * 1000).toLocaleString(LOCALES[lang], {day: "numeric", month: "short", hour: "2-digit", minute: "2-digit"});
let data, width = 0;

function add(parent, name, about, text) {
  const e = document.createElementNS(NS, name);
  for (const [k, v] of Object.entries(about)) e.setAttribute(k, v);
  if (text !== undefined) e.textContent = text;
  parent.append(e);
  return e;
}

function draw() {
  const W = $("#plot").clientWidth, H = Math.max(220, Math.min(340, W * .5)), L = 34, R = 10, UP = 12, B = H - 28;
  if (!W || W === width) return;
  width = W;
  $("#plot svg")?.remove();
  $("#tip").hidden = true;
  const points = data.points, first = points[0][0], last = Math.max(data.updated, points.at(-1)[0]), most = Math.max(data.total * 1.05 / 1e9, .5);
  const power = 10 ** Math.floor(Math.log10(most)), step = [.1, .2, .5, 1, 2, 5].map(s => s * power).find(s => 5 * s >= most), top = Math.ceil(most / step) * step;
  const x = t => L + (W - L - R) * (t - first) / (last - first), y = n => B - (B - UP) * n / 1e9 / top;
  const svg = add($("#plot"), "svg", {viewBox: `0 0 ${W} ${H}`, height: H, role: "img", tabindex: 0, "aria-label": T("Line chart, billions of positions over time, now {now}. Arrow keys read the points.", {now: short(data.total)})});
  for (let v = 0; v <= top + step / 2; v += step) {
    add(svg, "line", {x1: L, x2: W - R, y1: y(v * 1e9), y2: y(v * 1e9), stroke: "#484d36", "stroke-opacity": v ? .15 : .55});
    add(svg, "text", {x: L - 8, y: y(v * 1e9) + 4, "text-anchor": "end"}, full(+v.toPrecision(3)));
  }
  const ticks = W < 500 ? 3 : 5;
  for (let i = 0; i <= ticks; i++) { const t = first + (last - first) * i / ticks; add(svg, "text", {x: x(t), y: H - 6, "text-anchor": i === ticks ? "end" : i ? "middle" : "start"}, day(t)); }
  const line = [...points, [last, data.total]].map(([t, n]) => `${x(t).toFixed(1)},${y(n).toFixed(1)}`).join(" ");
  add(svg, "path", {d: `M${x(first)},${B} L${line} L${x(last)},${B}z`, fill: "#364426", opacity: .12});
  add(svg, "polyline", {points: line, fill: "none", stroke: "#364426", "stroke-width": 2, "stroke-linejoin": "round"});
  const rule = add(svg, "line", {y1: UP, y2: B, stroke: "#484d36", visibility: "hidden"});
  const dot = add(svg, "circle", {r: 5, fill: "#364426", stroke: "#e8dcc7", "stroke-width": 2, cx: x(last), cy: y(data.total)});
  let at = points.length - 1;
  const show = i => {
    at = Math.max(0, Math.min(points.length - 1, i));
    const [t, n] = points[at], tip = $("#tip");
    for (const k of ["x1", "x2"]) rule.setAttribute(k, x(t));
    rule.setAttribute("visibility", "visible"); dot.setAttribute("cx", x(t)); dot.setAttribute("cy", y(n));
    tip.hidden = false; tip.replaceChildren(Object.assign(document.createElement("b"), {textContent: full(n)}), moment(t));
    tip.style.left = Math.max(0, Math.min(W - tip.offsetWidth, x(t) - tip.offsetWidth / 2)) + "px";
  };
  const hide = () => { $("#tip").hidden = true; rule.setAttribute("visibility", "hidden"); dot.setAttribute("cx", x(last)); dot.setAttribute("cy", y(data.total)); };
  const near = e => { const t = first + (last - first) * (e.clientX - svg.getBoundingClientRect().left - L) / (W - L - R); show(points.reduce((best, p, i) => Math.abs(p[0] - t) < Math.abs(points[best][0] - t) ? i : best, 0)); };
  svg.onpointermove = svg.onpointerdown = near; svg.onpointerleave = svg.onblur = hide; svg.onfocus = () => show(at);
  svg.onkeydown = e => { const by = {ArrowLeft: -1, ArrowRight: 1}[e.key]; if (by) { e.preventDefault(); show(at + by); } };
}

async function load() {
  try {
    const answer = await fetch(SOURCE, {cache: "no-cache"});
    if (!answer.ok) throw new Error(answer.status);
    data = await answer.json();
  } catch { if (!data) { $("#total").textContent = T("No count right now"); $("#when").textContent = T("The number could not be loaded. Please try again in a few minutes."); } return; }
  $("#total").textContent = full(data.total);
  $("#when").textContent = T("Updated {when}.", {when: moment(data.updated)}) + " " + (data.running
    ? T("{n} {n|machine is|machines are} playing now; their positions are added when they finish.", {n: data.running}) : T("New positions are added when a machine finishes."));
  const days = new Map();
  for (const [t, n] of data.points) days.set(new Date(t * 1000).toDateString(), [t, n]);
  let before = 0;
  $("details tbody").replaceChildren(...[...days.values()].map(([t, n]) => { const row = document.createElement("tr"); for (const v of [day(t), "+" + full(n - before), full(n)]) row.insertCell().textContent = v; before = n; return row; }).reverse());
  $("details").hidden = false;
  width = 0; draw();
}

// The state of every job: one file from GitHub's run, one from the service that looks after the Colab machines.
const STATES = {running: T("Playing"), playing: T("Playing"), starting: T("Getting ready"), done: T("Finished"), failed: T("Failed"), refused: T("Left out: damaged")};
// The notes and problems in these files are written in English by collect/*.py. What another program said stays as it is.
function told(text = "") {
  const limit = /^Finished: the limit of (\d+) units is reached\.$/.exec(text), [, what, rest] = /^(Kaggle did not take a job|publishing): (.*)$/s.exec(text) ?? [];
  return limit ? T("Finished: the limit of {n} units is reached.", {n: +limit[1]}) : what ? `${T(what)}: ${rest}` : T(text);
}
const read = async url => { try { const a = await fetch(url, {cache: "no-cache"}); return a.ok ? await a.json() : null; } catch { return null; } };
async function machines() {
  const root = "https://raw.githubusercontent.com/grok-rs/draughts/", [kaggle, colab] = await Promise.all([read(root + "stats/status.json"), read(root + "stats-colab/status.json")]);
  if (!kaggle && !colab) return;
  const now = Date.now() / 1000, said = [], late = colab && now - colab.updated > 3600;
  if (kaggle?.problems.length) said.push(T("Needs attention: {what}.", {what: kaggle.problems.map(told).join("; ")}));
  else if (kaggle && now - kaggle.updated > 3 * 3600) said.push(T("Needs attention: no news from GitHub since {when}.", {when: moment(kaggle.updated)}));
  else if (kaggle) said.push(T("No problems."));
  if (kaggle) said.push(T("Last check {when}.", {when: moment(kaggle.updated)}), told(kaggle.note));
  if (late) said.push(T("No news from the Colab machines since {when}: the computer that looks after them is off.", {when: moment(colab.updated)}));
  else if (colab) said.push(told(colab.note));
  $("#health").textContent = said.filter(Boolean).join(" ");
  const old = x => !["running", "playing", "starting"].includes(x.state), all = [...(kaggle?.jobs ?? []), ...(late ? [] : colab?.machines ?? [])].sort((a, b) => old(a) - old(b));
  $("#machines tbody").replaceChildren(...all.map(x => {
    const row = document.createElement("tr"), end = x.end ? moment(x.end) : T("about {when}", {when: moment(x.start + x.hours * 3600)});
    for (const v of [x.name, STATES[x.state] ?? x.state, moment(x.start), end, x.positions ? full(x.positions) : ""]) row.insertCell().textContent = v;
    return row;
  }));
  $("#machines .wide").hidden = !all.length;
  const parts = (kaggle?.parts ?? []).filter(p => p.url);
  $("#parts").replaceChildren(...(parts.length ? [T("Published:") + " ", ...parts.flatMap((p, i) => [i ? ", " : "", Object.assign(document.createElement("a"), {href: p.url, textContent: /^Part \d+$/.test(p.name) ? T("Part {n}", {n: +p.name.slice(5)}) : p.name})])] : []));
  $("#machines").hidden = false;
}
load(); machines();
setInterval(() => { load(); machines(); }, 300000);
addEventListener("resize", () => data && draw());
