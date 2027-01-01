# Online play: the design all parts keep to

Rooms for two people, watching, bots, statistics, who is online. Hosted on Vercel's free plan, no accounts, no build tools,
no npm packages in what is deployed (the site has none today). English texts, short and plain.

## Limits that decide the design
* Vercel Hobby, a month: 1 million function calls, 1 million requests to the CDN (those answered from its cache count here, too), **4 hours of active processor time**, 360 GB-hours of memory; whoever
  goes over may lose the functions for 30 days, and with them the whole site. A search of 500,000 nodes is about a second.
* Upstash Redis free: 500,000 commands and 10 GB of traffic a month, 250 MB. A Lua `EVAL` counts as 1 + the calls in it, see below.
* Functions share no memory. Everything lives in Redis; every change is one atomic step.
* So: polling of public GET answers that the CDN may keep for a second or some; watchers then cost nearly nothing.

## Files
| file | what | part |
|---|---|---|
| `play/wasm/online.mjs` -> `api/online.mjs` | HTTP: checks the request, calls the core | server |
| `play/wasm/rooms.mjs` -> `private/rooms.mjs` | the core: rooms, clocks, results, statistics. Gets `{store, rules, bot, now}`, so tests own the clock | server |
| `play/wasm/store.mjs` -> `private/store.mjs` | `memoryStore()` and `redisStore(url, token)` (REST by `fetch`), one interface | server |
| `play/wasm/serve.mjs` | the built site on this machine with the memory store, for tests: `node serve.mjs PORT` | server |
| `play/wasm/check-online.mjs` | tests, run after build.py | server |
| `play/wasm/remove.mjs` | for the owner: takes a player off the page | server |
| `play/wasm/bots.mjs` -> `private/bots.mjs`, `play/wasm/src/lib.rs` | the bots | bots |
| `play/online.html`, `play/online.js`, `play/online.css` -> `public/` | lobby and room | page |
| `play/wasm/build.py` | copies all that, routes, navigation link | server (the others tell what they need) |

Without storage settings (`KV_REST_API_URL` + `KV_REST_API_TOKEN`, or `UPSTASH_REDIS_REST_URL` + `UPSTASH_REDIS_REST_TOKEN`)
the page says "Online play is not switched on yet" and everything else on the site works as before.

## Who somebody is
The browser makes a random token of 32 hex digits and keeps it in localStorage. Player id = first 24 hex digits of
SHA-256(token). The token goes only into POST bodies and never into an answer, a log or a key. Names: 1 to 20 characters, trimmed,
letters of any script, digits, space, `_-.`, but no addresses of websites and not the names of the bots; a guest gets "Guest 1234". Names are not unique, so the page shows a short tag of the id
beside a name where it matters. No e-mail, no password, no chat. "Delete my data" removes name, statistics and rating, and turns
the name in finished games to "Deleted player".

## Requests (JSON). GET answers are public and equal for everybody, `Cache-Control: public, max-age=0, s-maxage=N`: only the CDN keeps them
* `GET /online/lobby` (N=3) -> `{now, online:{count, players:[{id,name,status:"lobby|playing|private|watching|bot"}] (at most 50)}, open:[room summary], live:[room
  summary], recent:[finished, 20], top:[{id,name,rating,games,won,drawn,lost}] (20, from 5 rated games on), totals:{games, people, today}, bots:[{id,name,about,won,drawn,lost}], botsResting:bool}`
* `GET /online/room?code=ABCD12` (N=1) -> the room, see below; 404 `{error}` if there is none.
* `GET /online/player?id=` (N=10) -> `{id,name,rating,games,won,drawn,lost,streak,bots:{won,drawn,lost},friends:{won,drawn,lost},recent:[20]}`; `friends` are the games with people that were not rated
* `POST /online/act` `{token, act, ...}`, never cached; answers with the room (or `{ok}`), errors `{error}` in words for people:
  `hello {name, where, code?, rooms?}` presence, every 30 s, `where` lobby|playing|private|watching|bot; `create {side:"W|B|random", clock, start:"classic"|"random"|index of openings.json, private:bool}`;
  `quick {clock}` joins the oldest open public room with that clock or creates one; `bot {bot, side, clock, start, think}`; `exhibition {white, black, think}` two bots to watch; `think` is null for the usual time of a bot, or 1 or 2 seconds a move;
  `join {code}`; `cancel {code}` before it began; `move {code, ply, move}`; `resign {code}`; `draw {code}` offers or accepts, `nodraw {code}` declines;
  `flag {code}` whoever sees that time is over; `claim {code}` a win when the opponent of a game without a clock has not been seen for 3 minutes or has not moved for an hour;
  `think {code}` lets the bot whose turn it is move: anybody in the room may ask, a lock makes sure it searches once; `rematch {code}` both ask, sides change; `forget {}`.
* Room: `{code, v, state:"open|playing|finished", white:{id,name,bot?,rating?}|null, black, start:fen, startName, moves:[...], fen, legal:[...], last, clock:{base,inc}|null,
  left:{W,B} ms at `turnAt`, turnAt, now, result:null|"White wins|Black wins|Draw", why, offer:"W|B"|null, seen:{W,B}, watchers, rematch:{W,B,code}, private, rated, unrated?, created, think}`; `unrated` is
  "bot", "private", "near" (same address) or "often" (more than five a day with the same person). A person with fewer than 5 rated games has `fresh:true`.
  `v` goes up with every change. A page ignores an answer with a lower `v` than it has.

## Rules
* The engine decides what is legal and when a game is over (`run(input, 0)` of `game.mjs`), from the start position and all moves. The page's word is never trusted.
* Clocks belong to the server: 3+2, 5+3, 10+5, 15+10 (minutes + seconds), or none. The first move of each side does not cost time, but must come within 60 s, else the game is
  called off and counts for nobody. Out of time loses.
* `move` carries `ply`; the same request again (a repeated send) is answered with the room, not with an error.
* Every change of a room: read, decide, compare-and-set on `v`, try again if somebody was faster. A result is booked exactly once.
* Rated: two people, not private, both have moved, not at the same address, and not more than five games a day with the same person. Rating starts at 1500, Elo with K=40 for the first 20 games, then 20. Bots have no rating; results against them are counted apart. We have measured no rating for them, so the page claims none.
* Codes: 6 of `ABCDEFGHJKMNPQRSTUVWXYZ23456789`, random. Public open rooms end after 30 minutes, or when the creator has been away for 2 minutes; private ones after 24 hours, three at once. Running games
  of two people and finished ones are kept 7 days; after a day without a move the side to move loses.
* Limits by player and by address (hashed, kept for minutes): 10 new rooms in 10 minutes (30 for an address; a rematch is one), one open public room and three running games each, 150 changes a minute (300 for an address, counted by each function for itself; a quick game with a bot is two changes a move). Body at most 4 KB.
* What one address may cost: 24,000 commands an hour and half of a day's share, 900 questions a minute, 10 minutes of processor time an hour for the computer of the front page (`/go`, and `/moves` for all moves of a position), and 10 for GIFs behind links. Then 429 or 503 in words.
* **A day's share.** `REDIS_COMMANDS` (450,000) a month; a day may use what is left of it divided by the days left, at most by 8. From 80 % on no new game begins (409), at 100 % everything answers 503
  `{error, rests:true}` without asking Redis, until midnight UTC. Each function notes what it used every 50 commands or 5 minutes, so a day may end a little over.
* Bots: the processor milliseconds of every bot search are added up by month. From 2.5 hours on (setting `BOT_HOURS`) bots rest until the next month and the page says so. One exhibition at a time;
  it only goes on while somebody watches, at most a move every 2 s, each bot with its own nodes.
* A bot can be asked to think longer, about 1 or 2 s a move. Such a game takes ten times as much of the month and more, so from half of the hours on (`botsHurried` in the lobby) every new game goes on at
  the usual time, a rematch too. The two weakest bots (`quick`) never take longer: they are weak because they look at so little.

## The page
`/online` lobby and `/r/CODE` room, one file. The style of the site (style.css, class `match`, board.js). Works on a phone from 360 px and with the keyboard.
Lobby: name; Play now; Create a room; Bots; Open rooms; Games now (Watch); Players online; Statistics (best players, last games, totals). Empty lists say what to do.
Room: board, both names with clocks and who is here, moves, Offer draw / Resign (asks again in the page, never with a browser dialog), Copy link, Rotate; watchers see "Watching", can step back and
forward and return to the live position; after the end: result and reason, Rematch, Copy game (PDN by writeGame), Analyse (opens `/` with the game). Title and a quiet sound (off by default) when it is your turn.
Polling: own game 1 s while the opponent thinks, 2 s after a minute, 4 s after five; own turn 5 s; watching 2 s; lobby 5 s; a hidden tab 15 s. A failed request shows "Connection lost, trying again" and doubles the wait up to 15 s.
Names and all other text from people only by `textContent`.

## What the page relies on (written by the page part, 2026-12-23 22:35; the lines above say it less exactly)
* **Id**: SHA-256 of the token *as text* (its 32 characters), first 24 hex digits. `hello` with an empty `name` is a guest and answers with the name given to him.
* **`hello`** -> `{ok, id, name, rooms:[room summary]}`: the rooms, open or running, private ones too, in which this player has a side. That is how somebody who closed the tab finds the way back.
* **`forget`** -> `{ok}`. The page then throws the token away and makes a new one.
* **`clock` in requests** is `"3+2" | "5+3" | "10+5" | "15+10" | null`; in answers `{base, inc}` in **seconds**, or null. `left`, `turnAt`, `now`, `created`, `ended`, `seen.W/B` are in **ms**.
* **`side`** `"W"|"B"|"random"`; **`start`** `"classic"|"random"|number`.
* **Room summary** (open, live, `hello`): `{code, state, white, black, clock, startName, private, rated, created, count, watchers, fen, last}` - `white`/`black` as in the room, `count` the
  number of moves made, `fen`/`last` the position now and the last move (the lobby shows the newest game on a board). **Finished** (recent, player.recent): `{code, white, black, result, why, count, ended, fen, last}`.
* **`result:null` with `state:"finished"`** is a game that was called off or a room that was cancelled; `why` says it. `why` is a short piece of text that can stand after "White wins: ", without a full stop, such as
  `Black ran out of time`, `Black resigned`, `no moves left`, `agreed`, `threefold repetition`, `White did not begin in time`.
* **`flag`** also when the 60 s for a first move are over. The page sends it when its own count reaches zero, again every 3 s; too early is answered with the room, not with an error.
* **`think`** while somebody else's search runs, or too early for an exhibition: answered with the room as it is, not with an error.
* **`seen`** of a bot is null. Away = not seen for 90 s; `claim` after 180 s.
* **Not switched on**: every request answers 503 `{error, off:true}`.
* **An open *private* room does not end because its creator is away**, only after 24 hours (`due`): who sends the link in Telegram on a phone leaves the page, and the phone stops it. If the creator is away when the
  friend joins, both have 30 minutes for the first moves. Playing a bot or pressing Play now does not close it.
* **A friend who comes while one is elsewhere**: as long as `hello` has named another open or running room of one's own, the page sends `rooms:true` and gets them again: every 10 s if a game with somebody runs there or
  the room is younger than 10 minutes, else every 30 s. The bar at the bottom, the title and the sound then tell. A game with a bot never calls.
* **Private games** are on no list. The page keeps the last ten of its own in localStorage (`online.past`) and shows those of the last 7 days; *Delete my data* clears them.
* **For ears and keys**: `#aloud` is the only live text of a room and has the move, the state and the question without running seconds. A square chosen with a key leads to where it can go, Escape leads back. `holding`
  keeps the focus near when its button goes away.
* **Join when it is too late** (somebody was faster): an `error` in words; the page then shows the room to watch. `join` of one's own room answers with the room.
* **Analyse** opens `/#game=` + `encodeURIComponent(PDN)`; `index.html` imports it.
* **Polling, to save requests**: waiting for an opponent 3 s. Lobby and watching stop while the tab is hidden; the lobby slows to 15 s after 5 minutes without any input and then sends no `hello`, to 60 s after 30 minutes.
  A game or room of one's own goes on at 15 s in a hidden tab, 60 s after 30 minutes without a change. After the end: 2 s for two minutes, then 15 s, and nothing more after 15 minutes.
  A game of one's own against a bot 15 s (since 2026-12-23 22:58): the bot's moves are the answers to `think`, so the questions only serve a second tab.
* **`GET` answers** are asked for with the normal `fetch`, never `cache:"no-store"`: that sends `Pragma: no-cache`, and the CDN might then ask the function every time.
* **The page and its tests**: `online.html` holds the lobby and the room as templates, `online.js` puts one of them into `<main>`; going from one to the other loads nothing. Looking back asks nobody:
  `after` in `online.js` works out the positions, and `node play/test_online.mjs` (after build.py) compares it with the engine. `online.png` is the picture that Telegram shows with a link.

## What the server does (written by the server part, 2026-12-23 22:45; it wins over the lines above)
* **Upstash bills a Lua script as 1 command + 1 for every `redis.call` in it** (their billing page), and a request that reads many keys as 1. So a room is one key, everything in a
  GET answer comes from as few reads as possible, and every change is one script `MGET, compare, SET...`. The lobby reads the hall
  together with the rooms of its last answer, and only rooms that are new with a second request. The changes a minute are counted in the memory of the function, which costs no command.
* **`turnAt` is up to 1 s in the future after a move**: the page learns of the opponent's move by asking once a second, and that second is a present to the one who has to move. Count `left - max(0, now - turnAt)`.
* **`due`** in the room: the server time at which the game ends by time (also for the first moves), or null. The page needs no rule of its own: it counts to `due` and then sends `flag`.
* First moves: 60 s, in private games 3 minutes. Without a clock there is no such limit. A bot never runs out of time, its clock loses only the time it searched.
* **`hello`** gives `rooms` for `where:"lobby"`, elsewhere only with `rooms:true` (it costs about three commands more).
* **`create`/`quick`** with an open room of one's own: the same wishes -> that room again; other wishes -> the old one is closed. Joining a game or starting one with a bot closes one's own open *public* room.
  A fourth running game takes the place of the oldest game with a bot; it is refused if all three are against people.
* **`online.players[i].code`** is there when that person is in a public game that can be watched.
* In a finished room `left` is what the clocks show at the end: 0 for whoever ran out of time.
* **`gain:{W,B}`** in a finished rated room: how much the ratings changed. `rated` in a finished room says whether it was counted.
* **`draw`**: not before both have moved, not to bots, and after an offer the same side waits 10 plies; refused with an `error` in words. A move by the other side declines the offer.
* **`claim`** only while it is the absent player's turn. **`resign`** before both have moved calls the game off. **`rematch`** for 15 minutes after the end; against a bot it begins at once.
* A deleted player is `{id:null, name:"Deleted player"}`.
* **One way of writing an address**: another order, a second `?` or `&`, small letters in a code, or an `Authorization` header are refused (400 or 404) before Redis, because each would go past the cache.
* **Play now** passes over rooms whose creators let two games in 10 minutes die without a first move.
* Errors: `{error}` with 400 (not possible), 404 (no such room), 409 (somebody was faster; not your turn), 429 (too often), 503 (storage cannot be reached: try again; or `off:true`). Some carry `code`, the room to go to.
* Names may be Arabic or Hebrew: put them into `<bdi>`.

## State
* **2026-12-23, joined and tested as a whole.** `python3 play/wasm/build.py`, then `node play/wasm/serve.mjs 8787` -> http://127.0.0.1:8787/online with all requests, the real rules and the real
  bots; the data are gone when it stops. `--random` lets the bots play any move at once, `--off` is a site without a database. It keeps public answers as long as the CDN would, so what
  the page sees is as old as it will be on the website. build.py copies `online.html/js/css/png`, makes the routes and puts the link "Online" on the other pages.
* Tests after build.py: `check.mjs`, `check-bots.mjs` and `check-online.mjs` in `play/wasm`, `play/test_online.mjs`. `check-online.mjs` (under a minute; `--no-redis` without docker, a word runs only the tests
  with it in their name) runs the same 28 tests with the memory store, with the Redis store against a stand-in for Upstash, and against a real Redis 7 if this machine has one; then requests over HTTP and the count below.
* **2026-12-24, after two reviews**: what they found and what was done about it is in the rules above; what stays is under "Known and left".
* Whole stories in a browser, each person with a browser context, not in the repository: an invitation, a game to its end and a rematch; two strangers; watching; bots; two bots; time running out;
  no storage; the end of a day's share; the old pages. All in Chromium at phone, tablet and desktop size, the first of them also in Firefox and in WebKit, the engine of Safari.
* On a protected test copy with a real Upstash database: a game of two people with a watcher, games against bots, and `x-vercel-cache` HIT for 5 of 6 requests of `/online/room`. Never tried: a real phone.

## What it costs (counted by check-online.mjs with the rhythm of online.js, billed as Upstash writes)
| | Redis commands | function calls | requests to the CDN | fits into a free month |
|---|---|---|---|---|
| a game of 10 minutes, 58 moves, two players, three watchers | 1035 | 757 | 1804 | **480 games** (Redis; by the CDN 550, by function calls 1320) |
| the same without watchers | 956 | 694 | 796 | 520 games (Redis) |
| a game against a bot, 58 moves | 566 | 157 | 157 | 880 games (Redis) |
| two bots, two people watch for five minutes | 1096 | 311 | 457 | 450 times (Redis) |
| an hour in the lobby, no game running | 1351 | 842 | 842 | 370 hours (Redis) |
| an hour in the lobby, a game running | 1353 | 842 | 842 | 369 hours (Redis) |
| an hour in the lobby that nobody touches | 387 | 202 | 202 | 1291 hours (Redis) |
| ten minutes in a bot game while a friend is expected | 180 more | 40 more | 40 more | |

Each line is for a month with nothing else in it; 250 games and 150 hours of lobby together are about a full month. It assumes that everybody is served by one place of the CDN and one function: two players
far apart cost up to twice as many calls and commands. Almost all of it is the question "has he moved?" once a second; asking every 1.5 s would save a fifth. The day's share keeps online play below the free
month (Upstash does not say what happens on the free plan beyond it); the rest of the site goes on. Processor time is small: 0.04 ms for a room or the lobby, 4 ms for a move, 30 ms for a new function (on the laptop, without the
request to Redis and what Vercel itself takes). Bots: 6 to 15 ms a move on average, Champion 5+ 70 to 90 ms. Their limit of 2.5 hours does not know what the front page and the GIFs use of the same 4 hours.

## Switching it on (for the owner)
In the dashboard of Vercel: Storage, Upstash for Redis, the free plan, a region next to that of the functions, connect it to the project; then a rule in the Firewall and a new deployment, step by step in [play/README.md](README.md). After that the project should have the settings
`KV_REST_API_URL` and `KV_REST_API_TOKEN` (or the two that begin with `UPSTASH_`). All keys begin with `draughts:`, so the database can be shared with something else.

## Known and left
* **Someone with many addresses** can use up a day's share within minutes, and then nobody plays until midnight. The month is safe, the day is not. The same for the calls of Vercel: the program cannot count them, only the
  Firewall rule can, and it counts for each region.
* A game with a clock that runs when a day's share ends goes on by time and is lost by whoever has to move. The same if the database cannot be reached for a while.
* All open rooms and running games are in one record. If many people begin at the same moment, some have to press again (after 12 tries).
* `forget` changes the name in the last 500 games of a player; older ones are gone from the server by then, unless somebody plays more than 500 in a week.
* Somebody can pretend to be several watchers or people online, up to 200 for an address in 10 minutes. With two addresses, rated games can still be arranged, five a day.
* The Firewall rule counts a whole house or school as one address: 400 requests a minute are about six people who play at the same moment.
* With a database that needs more than 1.5 s for an answer, joining takes over 10 s.

## The bots (written by the bots part, 2026-12-23 22:39)
* `bots` = `[{id, name, about, quick?}]`, the weakest first: `beginner`, `learner`, `handmade`, `champion1`, `champion2`, `champion3`, `champion4`, `champion5` (named "Champion 5+"), `champion6`.
* `think(botId, fen, moves, time)` -> `{move, depth, ms}`, not a promise. `time` is null or one of `times`, seconds. It throws for an unknown bot or time, an impossible position or move, and a game that is over. `ms` is all the processor time of the call, about 10
  to 20 ms for most bots and 100 for Champion 5+ on the laptop, and about twice that for the first call of a new function. `depth` is 0 for a move without a search: the only one, from the opening book, or a whim of
  the Beginner.
* How much a bot searches is fixed in `src/lib.rs` (`BOTS`), for each of the `times` too, and cannot be asked for. Champion 5+ takes 100,000 nodes in endings too, where the front page takes up to 3.2 million: that would cost 1.6 s a move.
* Which network and how many nodes: `bots.md`. Tests: `node play/wasm/check-bots.mjs` after build.py.
