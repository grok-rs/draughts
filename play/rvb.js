// Reads .rvb game databases: SQLite files with one row per game in the table BParty. The format is not documented;
// what is here was worked out from a file with 84 games, which all replay to the end.

// The rows of the tables in an SQLite file, as objects.
function readTables(bytes, wanted) {
  const view = new DataView(bytes.buffer, bytes.byteOffset, bytes.byteLength);
  const size = view.getUint16(16) === 1 ? 65536 : view.getUint16(16), usable = size - bytes[20];
  const text = new TextDecoder({2: "utf-16le", 3: "utf-16be"}[view.getUint32(56)] || "utf-8");
  const number = at => {  // a varint, and where it ends
    let value = 0;
    for (let i = 0; i < 8; i++) { const b = bytes[at++]; value = value * 128 + (b & 127); if (b < 128) return [value, at]; }
    return [value * 256 + bytes[at], at + 1];
  };
  const record = data => {
    const own = new DataView(data.buffer, data.byteOffset, data.byteLength), out = [];
    const varint = at => { let v = 0, b; do { b = data[at++]; v = v * 128 + (b & 127); } while (b > 127); return [v, at]; };
    let [end, at] = varint(0), from = end;
    while (at < end) {
      let type; [type, at] = varint(at);
      if (type > 11) {
        const part = data.subarray(from, from += (type - 12 - type % 2) / 2);
        out.push(type % 2 ? text.decode(part) : part);
      } else if (type === 7) { out.push(own.getFloat64(from)); from += 8; }
      else if (type > 7) out.push(type - 8);
      else {
        const length = [0, 1, 2, 3, 4, 6, 8][type];
        let value = length ? own.getInt8(from) : null;
        for (let i = 1; i < length; i++) value = value * 256 + data[from + i];
        out.push(value); from += length;
      }
    }
    return out;
  };
  const rows = (page, seen = new Set()) => {
    if (seen.has(page) || page < 1 || page * size > bytes.length) throw fault(() => T("The database is damaged."));
    seen.add(page);
    const start = (page - 1) * size, head = start + (page === 1 ? 100 : 0), kind = bytes[head], count = view.getUint16(head + 3);
    const cells = Array.from({length: count}, (_, i) => start + view.getUint16(head + (kind === 5 ? 12 : 8) + 2 * i));
    if (kind === 5) return [...cells.map(at => view.getUint32(at)), view.getUint32(head + 8)].flatMap(p => rows(p, seen));
    if (kind !== 13) throw fault(() => T("The database is damaged."));
    return cells.map(at => {
      let length, id; [length, at] = number(at); [id, at] = number(at);
      const least = ((usable - 12) * 32 / 255 | 0) - 23, most = usable - 35, some = least + (length - least) % (usable - 4);
      let here = length <= most ? length : some <= most ? some : least;
      const data = new Uint8Array(length); data.set(bytes.subarray(at, at + here));
      for (let next = here < length && view.getUint32(at + here); next && here < length;) {  // the rest is on other pages
        const from = (next - 1) * size, part = Math.min(length - here, usable - 4);
        data.set(bytes.subarray(from + 4, from + 4 + part), here); here += part; next = view.getUint32(from);
      }
      return {id, values: record(data)};
    });
  };
  const found = {};
  for (const {values: [type, name, , page, sql]} of rows(1)) {
    if (type !== "table" || !wanted.includes(name)) continue;
    const columns = sql.slice(sql.indexOf("(") + 1).replace(/\([^)]*\)/g, "").split(",").map(c => c.trim().split(/\s+/));
    found[name] = rows(page).map(({id, values}) => Object.fromEntries(columns.map(([column, ...rest], i) =>
      [column, /INTEGER PRIMARY KEY/i.test(rest.join(" ")) ? id : values[i] ?? null])));
  }
  return found;
}

// The games: headers, the first position, and moves as "#7", the seventh in the list of legal moves of the program
// that wrote the file. The server knows the order of that list, see `listed` in wasm/game.mjs and play.py.
function readRvb(bytes) {
  const {BParty: games, P_name = [], Event: events = [], Site: sites = []} = readTables(bytes, ["BParty", "P_name", "Event", "Site"]);
  if (!games) throw fault(() => T("There are no games in this database."));
  const names = rows => { const all = new Map(rows.map(r => [r.Code, String(r.Name ?? "")])); return code => all.get(code) || ""; };
  const player = names(P_name), event = names(events), site = names(sites), two = n => String(n).padStart(2, "0");
  return games.map(g => {
    const when = g.data || 0, day = when >> 11 & 31, month = when >> 16 & 15, year = when >>> 20;
    const tags = {
      Event: event(g.Event_name), Site: site(g.Site_name), Date: day && month ? `${year}.${two(month)}.${two(day)}` : "",
      Round: g.rnd ? `${g.rnd >> 8}.${g.rnd & 255}` : "", White: player(g.w_name), Black: player(g.b_name),
    };
    for (const name in tags) if (!tags[name]) delete tags[name];
    return {tags, result: {1: "2-0", 2: "1-1", 4: "0-2"}[g.result] || "*", read: () => readMoves(g)};
  });
}

function readMoves({Pos_mas: data, Kom_name: notes}) {
  if (!data || data.length < 16) throw fault(() => T("This game has no moves that can be read."));
  // Two bitboards, b8 first and g1 last. White men cannot stand on b8, so that bit says whose turn it is.
  const men = from => Array.from({length: 32}, (_, i) => i).filter(i => (data[from + (i >> 3)] >> (i & 7) & 1) && (from || i > 3)).map(i => field(i + 1));
  if (data.subarray(8, 16).some(Boolean)) throw fault(() => T("This game begins with kings, which cannot be read yet."));
  const first = {parent: null, children: []}, said = String(notes ?? "").split("@").map(t => t.trim());
  let at = first, rest = 0;
  for (const [i, b] of data.subarray(16).entries()) {
    if (b === 0xfd) { const note = said.shift(); if (note) at.comment = at.comment ? at.comment + "\n" + note : note; }
    else if (b > 0 && b < 0xf0) { const next = {move: "#" + b, parent: at, children: []}; at.children.push(next); at = next; }
    else { rest = data.length - 16 - i; break; }  // a sign that no known file explains
  }
  return {root: `${data[0] & 1 ? "W" : "B"}:W${men(0)}:B${men(4)}`, first, rest};
}
