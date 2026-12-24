// For the owner of the site: takes somebody out of the lists, with name, rating and results, as "Delete my data" does.
//   node play/wasm/remove.mjs          everybody whose name is on the page now, with the id
//   node play/wasm/remove.mjs ID       removes this player
// Run build.py first, and give the settings of the database, KV_REST_API_URL and KV_REST_API_TOKEN, as environment variables.
const at = path => new URL("./target/site/" + path, import.meta.url);
const {storeFrom} = await import(at("private/store.mjs")), {online} = await import(at("private/rooms.mjs"));
process.chdir(at(".").pathname);
const {engine} = await import(at("api/online.mjs"));

export async function remove(store, id, say = console.log) {
  const service = online({store, ...engine, commands: 0});
  if (id) {
    if (!/^[0-9a-f]{24}$/.test(id)) throw new Error("An id has 24 signs, 0 to 9 and a to f.");
    await service.remove(id);
    return say("Removed.");
  }
  const {online: {players}, top, recent, open, live} = await service.lobby(), all = new Map();
  for (const p of [...players, ...top, ...[...recent, ...open, ...live].flatMap(r => [r.white, r.black])]) if (p?.id && !p.bot) all.set(p.id, p.name);
  for (const [id, name] of all) say(id + "  " + name);
}

if (process.argv[1] === new URL(import.meta.url).pathname) {
  const store = storeFrom(process.env);
  if (!store) { console.error("Set KV_REST_API_URL and KV_REST_API_TOKEN first."); process.exit(1); }
  await remove(store, process.argv[2]);
}
