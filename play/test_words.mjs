// The languages: every text of the pages has its words in words.js, and the words fit together with their English text.
import assert from "node:assert/strict";
import {readFileSync} from "node:fs";
import {runInNewContext} from "node:vm";

const source = name => readFileSync(new URL(name, import.meta.url), "utf8");
export const languages = source("i18n.js").split("// From here on only for pages")[0];  // the part that needs no page
// The page of puzzles has more words, in types.js. The other pages must not need them.
const {T, WORDS, speak, common} = runInNewContext(languages + source("words.js") + "\nconst common = Object.keys(WORDS);\n" + source("types.js") + "\n;({T, WORDS, common: new Set(common), speak: code => { lang = code; }})");
const problems = [], wrong = (key, what) => problems.push(`${what}: ${JSON.stringify(key)}`);

// Every entry: the same values as in English, three forms for a number, and no letters of another alphabet inside a word.
const values = text => [...text.matchAll(/\{(\w+)((?:\|[^|{}]*)*)\}/g)], plain = text => [...new Set(values(text).map(v => v[1]))].sort().join();
for (const [key, both] of Object.entries(WORDS)) {
  if (!Array.isArray(both) || both.length !== 2 || both.some(t => typeof t !== "string" || !t.trim())) { wrong(key, "Not two texts"); continue; }
  for (const [i, text] of both.entries()) {
    const name = ["uk", "ru"][i];
    if (plain(text) !== plain(key)) wrong(key, `${name}: other values than in English`);
    for (const [, , forms] of values(text)) if (forms && forms.split("|").length !== 4) wrong(key, `${name}: a number needs three forms`);
    if (/[A-Za-z][а-яёіїєґ]|[а-яёіїєґ][A-Za-z]/i.test(text.replace(/\{[^}]*\}/g, " "))) wrong(key, `${name}: Latin and Cyrillic letters in one word`);
    if ((i ? /[іїєґ]/i : /[ыэъё]/i).test(text)) wrong(key, `${name}: a letter that the language does not have`);
    if (/['"]/.test(text)) wrong(key, `${name}: straight quotes`);
    if (text !== text.trim() || /  /.test(text)) wrong(key, `${name}: spaces`);
  }
  for (const [, , forms] of values(key)) if (forms && forms.split("|").length !== 3) wrong(key, "en: a number needs two forms");
}

// Every text that is written as T("…") in the code, and everything that stands in the pages.
const pages = ["index.html", "analysis.html", "online.html", "puzzles.html", "growth.html"], scripts = ["i18n.js", "board.js", "rvb.js", "gif.js", "picture.js", "online.js", "growth.js", "puzzles.js", "library.js", "symbols.js", "rules.js", "known.js", "story.js", "analysis.js"];
const used = new Set(), use = key => { used.add(key); if (!Object.hasOwn(WORDS, key)) wrong(key, "No words"); };
for (const name of [...pages, ...scripts]) {
  const text = source(name), use = key => { used.add(key); if (!common.has(key)) wrong(key, "No words in words.js"); };
  for (const [, body] of text.matchAll(/\bT\(((?:[^()"'`]|"(?:[^"\\]|\\.)*"|\((?:[^()"]|"(?:[^"\\]|\\.)*")*\))*)/g))
    // The first argument may choose between texts: T(a ? "one" : "two", {…}). What is compared is no text.
    for (const [, written] of body.split(/,\s*\{/)[0].replace(/[=!]==?\s*"[^"]*"/g, "").matchAll(/"((?:[^"\\]|\\.)*)"/g)) if (/\p{L}/u.test(written)) use(JSON.parse(`"${written}"`));
}
const decode = text => text.replaceAll("&amp;", "&").replaceAll("&lt;", "<").replaceAll("&gt;", ">").replaceAll("&quot;", '"').replace(/\s+/g, " ").trim();
const SAME = /^(\d|\{\{|W:W|1\. c3|[A-Z]$)/;  // clocks, the name of the engine, examples of what to type and the letters of keys
export function standing(html) {
  const found = [], bare = html.replace(/<(script|style)\b[^]*?<\/\1>/g, "").replace(/<!--[^]*?-->/g, "");
  for (const [, tag, about, text] of bare.matchAll(/<(\/?\w+)((?:\s+[\w-]+(?:="[^"]*")?)*)\s*>([^<]*)/g)) {
    const note = /data-note="([^"]*)"/.exec(about)?.[1];
    if (/\p{L}/u.test(text)) found.push(decode(text) + (note ? "##" + note : ""));
    for (const [, value] of about.matchAll(/\s(?:title|aria-label|placeholder|alt)="([^"]+)"/g)) found.push(decode(value));
    if (tag === "meta" && /name="description"/.test(about)) found.push(decode(/content="([^"]*)"/.exec(about)[1]));
  }
  return found.filter(text => /\p{L}/u.test(text) && !SAME.test(text));
}
for (const name of pages) standing(source(name)).forEach(use);

// What the servers say. Their texts are English, and the pages look them up.
const servers = {
  "wasm/game.mjs": /(?:new Error\(|error: ?|source: ?)"([^"]+)"/g, "wasm/bots.mjs": /(?:name|about): "([^"]+)"/g,
  "wasm/rooms.mjs": /(?:\bno\(|TOO_MUCH = |\? |: )"([A-Z][^"]* [^"]*\.)"/g, "wasm/online.mjs": /(?:error|new Error\()[: ]*"([^"]+)"/g,
  "diagram.py": /ValueError\("([^"]+)"/g, "play.py": /(?:(?:Value|Runtime)Error\(|"source": ?)"([^"]+)"/g, "../shashki/src/game.rs": /Draw::\w+ => "([^"]+)"/g, "symbols.js": /\["([A-Z][^"]+)"/g, "composer.js": /new Error\((?:answer\.status === 404 \? )?"([^"]+)"/g, "explorer.js": /new Error\((?:answer\.status === 404 \? )?"([^"]+)"/g, "board.js": /new Error\("([^"]+)"/g, "puzzles.js": /new Error\("([^"]+)"/g,
};
const INNER = /^(There is no such bot|Written without|Unknown endpoint)$/;
for (const [name, form] of Object.entries(servers)) for (const [, text] of source(name).matchAll(form)) if (!INNER.test(text)) use(text);
// The names of types, levels and filters stand in lists.
const {GROUPS, TYPES, named, LEVELS, ORDERS, KINDS, MINE, FACETS} = runInNewContext(["board.js", "types.js", "library.js"].map(source).join("\n") + "\n;({GROUPS, TYPES, named, LEVELS, ORDERS, KINDS, MINE, FACETS})", {T, WORDS});
for (const [, name] of GROUPS) use(name);
for (const [type, says] of TYPES) { use(named(type)); use(says); }
for (const list of [LEVELS, ORDERS, KINDS, MINE, Object.values(FACETS).map(f => f.name)]) Object.values(list).forEach(use);
use("White wins"); use("Black wins"); use("Draw");
// The website puts its own words into the page of the game, see build.py.
for (const text of [JSON.parse(source("wasm/release.json")).name, "Endgames by principle, no tables", "Search nodes", "Online", "Growth"]) use(text);

// Numbers.
const say = (code, ...what) => { speak(code); const text = T(...what); speak("en"); return text; };
WORDS["{n} {n|game|games} by {who}"] = ["{n} {n|гра|гри|ігор}: {who}", "{n} {n|игра|игры|игр}: {who}"];
const games = (code, n) => say(code, "{n} {n|game|games} by {who}", {n, who: "$& {n}"});
assert.deepEqual([1, 2, 11, 1500].map(n => games("en", n)), ["1 game by $& {n}", "2 games by $& {n}", "11 games by $& {n}", "1,500 games by $& {n}"]);
assert.deepEqual([1, 3, 5, 11, 21, 22, 112].map(n => games("uk", n)), ["1 гра", "3 гри", "5 ігор", "11 ігор", "21 гра", "22 гри", "112 ігор"].map(t => t + ": $& {n}"));
assert.deepEqual([1, 4, 12, 101].map(n => games("ru", n)), ["1 игра", "4 игры", "12 игр", "101 игра"].map(t => t + ": $& {n}"));
assert.equal(say("uk", "Something new"), "Something new"); assert.equal(say("ru", "Same##note"), "Same"); assert.equal(say("en", "Same##note"), "Same");
delete WORDS["{n} {n|game|games} by {who}"];

// Words that nothing uses any more. A few texts are put together by the servers, and some come from the browser or the engine.
const everything = [...pages, ...scripts, "composer.js", "explorer.js", "play.py", "survival.py", "wasm/build.py", "wasm/game.mjs", "wasm/rooms.mjs", "wasm/bots.mjs", "wasm/online.mjs", "../collect/collect.py", "../collect/colab.py", "../collect/status.py",
  "../collect/publish.py"].map(name => { try { return source(name); } catch { return ""; } }).join("\n");
const MADE = /^(White|Black) (resigned|left|wins|did not |ran out )|^Kaggle|^Colab|^info string/;
for (const key of Object.keys(WORDS)) if (!used.has(key) && !MADE.test(key) && !everything.includes(key) && !everything.includes(key.replace(/##.*/, "").replaceAll('"', '\\"'))) wrong(key, "Not used");

assert.equal(problems.length, 0, "\n" + problems.join("\n"));
console.log(`Passed ${Object.keys(WORDS).length} texts in three languages, ${used.size} of them found in the pages and servers.`);
