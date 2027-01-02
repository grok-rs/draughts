// The scripts of a page share their names, and a linter reads one file at a time. So this joins them as the page does. No name may be
// there twice: the browser would drop the whole second script. And what biome.jsonc calls known in a file has to come from a script
// of a page with that file.
import assert from "node:assert/strict";
import {readdirSync, readFileSync} from "node:fs";
import {Script} from "node:vm";

const read = name => readFileSync(new URL(name, import.meta.url), "utf8");
const pages = readdirSync(new URL(".", import.meta.url)).filter(name => name.endsWith(".html")).map(name => {
  const html = read(name), scripts = [...html.matchAll(/<script(?: src="\/([^"]+)")?>(.*?)<\/script>/gis)];
  assert.equal(scripts.length, html.toLowerCase().split("<script").length - 1, `${name} has a script in a form that this test does not know`);
  return {name, files: [name, ...scripts.flatMap(([, file]) => file ?? [])], text: scripts.map(([, file, inside]) => file ? read(file) : inside).join("\n")};
});
// A worker takes its scripts itself.
for (const name of ["explorer.js"]) {
  const files = [...read(name).matchAll(/^importScripts\("\/([^"]+)"\)/gm)].map(([, file]) => file);
  pages.push({name, files: [name, ...files], text: [...files, name].map(read).join("\n")});
}
// Inside of braces and strict, a second function of the same name is an error, too.
const compile = (text, more = "") => new Script(`"use strict"; {${text}\n${more}}`);
const has = (page, name) => { try { compile(page.text, `let ${name};`); return false; } catch { return true; } };
for (const {name, text} of pages) assert.doesNotThrow(() => compile(text), undefined, name);

// Two lists name the scripts by hand. A script that play.py does not serve breaks the local board, and one that test_words.mjs does
// not read hides texts without words. words.js and types.js have no place there: each text of theirs would be found in themselves.
const served = new Map([...read("play.py").matchAll(/^ {4}"\/([^"]*)": \("([^"]+)"/gm)].map(([, path, file]) => [file, path]));
const worded = JSON.parse(/\bscripts = (\[[^\]]*\])/.exec(read("test_words.mjs"))[1]);
for (const page of ["index.html", "puzzles.html"]) assert.ok(served.has(page), `play.py serves no ${page}, or its list has a form that this test does not know`);
for (const {name, files: [, ...scripts]} of pages) for (const file of scripts) {
  if (served.has(name)) assert.equal(served.get(file), file, `${name} needs ${file}, which is not in FILES of play.py`);
  if (!["words.js", "types.js"].includes(file)) assert.ok(worded.includes(file), `${name} needs ${file}, which is not in the scripts of test_words.mjs`);
}

// The list of possible moves cuts off what stands out of it, and the ring of the focus around "Taller" ends at its edge.
const rings = [...read("style.css").matchAll(/#replies p button:focus-visible ?\{([^}]*)\}/g)].map(([, rule]) => rule);
assert.equal(rings.length, 2, "style.css has the ring around Taller in a form that this test does not know");
for (const rule of rings) {
  const [width, offset] = ["width", "offset"].map(name => parseFloat(new RegExp(`outline-${name}:([^;]*)`).exec(rule)?.[1]));
  assert.ok(width > 0 && width + offset <= 0, `the ring around Taller stands out of its button and is cut: ${rule}`);
}

let count = 0;
for (const {includes, javascript} of JSON.parse(read("../biome.jsonc").replace(/(^|\s)\/\/.*$/gm, "")).overrides) for (const path of includes) {
  const file = path.replace("play/", ""), on = pages.filter(page => page.files.includes(file));
  assert.ok(on.length, `biome.jsonc has names for ${path}, which is on no page`);
  for (const name of javascript.globals) {
    assert.ok(on.some(page => has(page, name)), `biome.jsonc says that ${path} knows ${name}, but no script of ${on.map(page => page.name).join(", ")} has it`);
    count++;
  }
}
console.log(`Passed the scripts of ${pages.length} pages and workers together, and ${count} names that they take from each other.`);
