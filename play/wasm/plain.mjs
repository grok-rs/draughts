// Every way to write an address has its own place in the cache of the CDN, so only one is answered: `?&`, `?action=1` or %6c
// would lead past it. Whether Vercel adds `action` or `code` to the address that the function sees is not documented; both are fine.
export function plain(url, ...parts) {
  const [, path, query] = /^([^?]*)\??(.*)$/s.exec(url), given = query ? query.split("&") : [];
  return !/%|\/\/|.\/$/.test(path) && new Set(given).size === given.length && given.every(part => parts.includes(part));
}
