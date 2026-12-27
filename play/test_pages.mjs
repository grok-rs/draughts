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
// Inside of braces and strict, a second function of the same name is an error, too.
const compile = (text, more = "") => new Script(`"use strict"; {${text}\n${more}}`);
const has = (page, name) => { try { compile(page.text, `let ${name};`); return false; } catch { return true; } };
for (const {name, text} of pages) assert.doesNotThrow(() => compile(text), undefined, name);

let count = 0;
for (const {includes, javascript} of JSON.parse(read("../biome.jsonc").replace(/(^|\s)\/\/.*$/gm, "")).overrides) for (const path of includes) {
  const file = path.replace("play/", ""), on = pages.filter(page => page.files.includes(file));
  assert.ok(on.length, `biome.jsonc has names for ${path}, which is on no page`);
  for (const name of javascript.globals) {
    assert.ok(on.some(page => has(page, name)), `biome.jsonc says that ${path} knows ${name}, but no script of ${on.map(page => page.name).join(", ")} has it`);
    count++;
  }
}
console.log(`Passed the scripts of ${pages.length} pages together, and ${count} names that they take from each other.`);
