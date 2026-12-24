// Where online play keeps everything: a Redis database behind the REST interface of Upstash, or the memory of this process
// for tests. Both offer the same:
//   read(keys)          the texts under some keys, null where there is none
//   swap(old, writes)   all at once: if every key of `old` still holds that text (null: nothing), write {key: [text, seconds
//                       to live]}, or null to delete, and say true. Otherwise change nothing and say false
//   add(key, n, life)   adds to a number, says the sum; the number goes away `life` seconds after it was begun
//   greet(key, fields, life)  writes into a hash, {field: text}, that goes away after `life` seconds
//   here(key)           all of a hash
//   gone(key, fields)   forgets some of it
// The keys to write have to be among the keys of `old`.

export function memoryStore(now = Date.now) {
  const kept = new Map(), hashes = new Map();
  const look = key => {
    const found = kept.get(key);
    if (found && found.until > now()) return found.text;
    kept.delete(key);
    return null;
  };
  const hash = key => { if (!(hashes.get(key)?.until > now())) hashes.set(key, {until: Infinity, fields: new Map()}); return hashes.get(key); };
  return {
    read: async keys => keys.map(look),
    async swap(old, writes) {
      check(old, writes);
      if (Object.entries(old).some(([key, text]) => look(key) !== text)) return false;
      for (const [key, write] of Object.entries(writes)) {
        if (write) kept.set(key, {text: write[0], until: now() + write[1] * 1000}); else kept.delete(key);
      }
      return true;
    },
    async add(key, n, life) {
      const old = look(key), sum = Number(old ?? 0) + Math.round(n);
      kept.set(key, {text: String(sum), until: old === null ? now() + life * 1000 : kept.get(key).until});
      return sum;
    },
    async greet(key, fields, life) {
      const all = hash(key);
      if (all.until === Infinity) all.until = now() + life * 1000;
      for (const [field, text] of Object.entries(fields)) all.fields.set(field, text);
    },
    here: async key => Object.fromEntries(hash(key).fields),
    async gone(key, fields) { for (const field of fields) hash(key).fields.delete(field); },
  };
}

const check = (old, writes) => {
  for (const key of Object.keys(writes)) if (!(key in old)) throw new Error("Written without being read: " + key);
};

// For every key three arguments: the text it must have, what to write, the seconds to live. A first letter tells apart
// "nothing" from an empty text. Upstash counts the script as one command and each call in it as another.
export const SWAP = `local now = redis.call('MGET', unpack(KEYS))
for i = 1, #KEYS do
  if (now[i] and '=' .. now[i] or '-') ~= ARGV[3 * i - 2] then return 0 end
end
for i = 1, #KEYS do
  local new = ARGV[3 * i - 1]
  if new == '-' then redis.call('DEL', KEYS[i])
  elseif new ~= '' then redis.call('SET', KEYS[i], string.sub(new, 2), 'EX', ARGV[3 * i]) end
end
return 1`;

export function redisStore(url, token, wait = 4000) {
  const own = key => "draughts:" + key;  // the free plan has one database for everything somebody has
  const run = async (...command) => {
    const answer = await fetch(url, {method: "POST", headers: {Authorization: `Bearer ${token}`, "Content-Type": "application/json"},
      body: JSON.stringify(command), signal: AbortSignal.timeout(wait)});
    // An error comes as {error} with status 400 or 401.
    const {result, error} = await answer.json().catch(() => ({error: `status ${answer.status}`}));
    if (error || !answer.ok) throw new Error(`Redis, ${command[0]}: ${error || "status " + answer.status}`);
    return result;
  };
  let dated = "";  // the hash that this process has given its end; once is enough
  return {
    read: async keys => keys.length ? run("MGET", ...keys.map(own)) : [],
    async swap(old, writes) {
      check(old, writes);
      const keys = Object.keys(old);
      return await run("EVAL", SWAP, keys.length, ...keys.map(own), ...keys.flatMap(key => {
        const write = writes[key];
        return [old[key] === null ? "-" : "=" + old[key], !(key in writes) ? "" : write ? "=" + write[0] : "-", String(write?.[1] ?? 0)];
      })) === 1;
    },
    async add(key, n, life) {
      const sum = Number(await run("INCRBY", own(key), Math.round(n)));
      if (sum === Math.round(n)) await run("EXPIRE", own(key), life);
      return sum;
    },
    async greet(key, fields, life) {
      await run("HSET", own(key), ...Object.entries(fields).flat());
      if (dated !== key) { await run("EXPIRE", own(key), life); dated = key; }
    },
    async here(key) {
      const flat = await run("HGETALL", own(key)) ?? [], all = {};
      for (let i = 0; i < flat.length; i += 2) all[flat[i]] = flat[i + 1];
      return all;
    },
    async gone(key, fields) { if (fields.length) await run("HDEL", own(key), ...fields); },
  };
}

// The settings that a Redis database connected on Vercel brings along. Null: online play is not switched on.
export function storeFrom(env) {
  const url = env.KV_REST_API_URL || env.UPSTASH_REDIS_REST_URL, token = env.KV_REST_API_TOKEN || env.UPSTASH_REDIS_REST_TOKEN;
  return url && token ? redisStore(url, token) : null;
}
