// The languages of the pages. The texts in the code are English, and words.js has the others under them. This file comes first
// in the head of every page; `translate` at the end of the body turns what stands in the page itself.
const LANGUAGES = {en: "Eng", uk: "Укр", ru: "Рус"}, LOCALES = {en: "en-GB", uk: "uk-UA", ru: "ru-RU"};
let lang = "en";

const inNumbers = n => n.toLocaleString(lang === "en" ? "en" : LOCALES[lang]);
// The text in the language of the page. {name} is a value, and {name|game|games} the word that goes with its number: two forms
// in English, three in the others (1, 2 and 5 of them). What stands after ## tells two equal English texts apart and is not
// shown. A text without a translation, like a new message of the server, stays English, and so does all if words.js is missing.
function T(text, values = {}) {
  const other = lang === "en" || typeof WORDS === "undefined" ? undefined : WORDS[text]?.[lang === "uk" ? 0 : 1];
  return (other ?? text).replace(/##.*$/s, "").replace(/\{(\w+)((?:\|[^|{}]*)*)\}/g, (all, name, forms) => {
    if (!Object.hasOwn(values, name)) return all;
    const value = values[name];
    if (!forms) return typeof value === "number" ? inNumbers(value) : value;
    const words = forms.slice(1).split("|"), rule = new Intl.PluralRules(other === undefined ? "en" : lang).select(value);
    return words.length === 2 ? words[rule === "one" ? 0 : 1] : words[{one: 0, many: 2}[rule] ?? 1];
  });
}

// From here on only for pages: build.py gives the part above to the server, which writes on GIFs, and the tests use it, too.

// ?lang=uk in a link counts most, then what was chosen before, then the languages of the browser.
const Language = {
  known: code => Object.hasOwn(LANGUAGES, code ?? "") && code,
  get kept() { try { return this.known(localStorage.getItem("lang")); } catch { return false; } },
  set kept(code) { try { localStorage.setItem("lang", code); } catch {} },
  first() {
    const here = new URL(location.href), asked = this.known(here.searchParams.get("lang"));
    if (asked) { this.kept = asked; if (this.kept === asked) { here.searchParams.delete("lang"); history.replaceState(history.state, "", here); } }
    return asked || this.kept || (navigator.languages ?? [navigator.language]).map(l => this.known(String(l).slice(0, 2).toLowerCase())).find(Boolean) || "en";
  },
};
lang = document.documentElement.lang = Language.first();

// The texts that stand in the page, each with its English original, so that they can be turned again.
const standing = [], TOLD = ["title", "aria-label", "placeholder", "alt"];
const turn = ({put, text, note}) => { const [, before, middle, behind] = /^(\s*)(.*?)(\s*)$/s.exec(text); put(before + T(middle.replace(/\s+/g, " ") + (note ? "##" + note : "")) + behind); };
function translate(root = document.documentElement) {
  const found = [], look = node => {
    const note = node.parentElement?.dataset.note;  // for equal texts, as ## does in the code
    if (node.nodeType === 3 && /\p{L}/u.test(node.data)) found.push({text: node.data, note, put: text => { node.data = text; }});
    if (node.nodeType !== 1 && node.nodeType !== 11 || /^(SCRIPT|STYLE)$/.test(node.tagName)) return;
    if (node.nodeType === 1) for (const name of TOLD) if (node.getAttribute(name)) found.push({text: node.getAttribute(name), put: text => node.setAttribute(name, text)});
    if (node.tagName === "META" && node.name === "description") found.push({text: node.content, put: text => { node.content = text; }});
    if (node.tagName === "NAV") node.append(chooser());
    for (const inside of (node.tagName === "TEMPLATE" ? node.content : node).childNodes) if (inside.className !== "lang") look(inside);
  };
  look(root);
  found.forEach(turn); standing.push(...found);
  document.documentElement.classList.remove("turning");
}

// The menu in the navigation.
const menus = [];
function chooser() {
  const menu = document.createElement("select");
  menu.className = "lang"; menu.setAttribute("aria-label", "Language · Мова · Язык");
  menu.autocomplete = "off";  // or the browser puts an older choice back into it
  menu.append(...Object.entries(LANGUAGES).map(([code, name]) => Object.assign(new Option(name, code), {lang: code})));
  menus.push(menu); mark(menu);
  return menu;
}
// By the attribute, too, because a copy of a template keeps nothing else.
const mark = menu => { for (const option of menu.options) option.defaultSelected = option.selected = option.value === lang; };
// A page that can say everything again where it stands has a function `relabel`; the others are loaded again.
function speak(code) {
  if (typeof relabel !== "function") return location.replace(Object.assign(new URL(location.href), {search: "?lang=" + code}));
  lang = document.documentElement.lang = code;
  standing.forEach(turn); menus.forEach(mark); relabel();
}
document.addEventListener("change", e => {
  if (e.target.matches?.("select.lang")) speak(Language.kept = e.target.value);
});
// A page that the browser kept while another one changed the language.
addEventListener("pageshow", e => { if (e.persisted && Language.kept && Language.kept !== lang) speak(Language.kept); });
// The page is not seen in English first. The class goes away with `translate`.
if (lang !== "en") {
  document.documentElement.classList.add("turning");
  document.head.append(Object.assign(document.createElement("style"), {textContent: ".turning body {visibility:hidden}"}));
}
