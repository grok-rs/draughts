# Playing and checking positions

From the project root, with Rust 1.100+ and Lean 4.34.1 installed, run

```sh
(cd shashki && cargo build --release --bins --example survive)
(cd puzzles && cargo build --release)
(cd proofs && lake build Shashki cert)
python3 play/test_play.py
python3 play/play.py
```

The tests of *Prove* also need the endgame tables in `shashki/db` and the network `shashki/nets/champion.bin`, both as in the
[root README](../README.md). Tables of four pieces are enough, and after `python3 play/wasm/networks.py` a copy of
`web-champion.bin` serves as the network.

The board supports classical play, removing any one engine man, relocating men before play,
the [IDF 780-entry table](https://idf64.org/tables-of-draw/), the women's table of 2016 and a full editor. White starts
in classical and handicap games. *Flying men* offers the 413 variants of the IDF table in which men stand on other squares
before the first move; to place them yourself select a piece and then an empty destination.
In the editor choose a piece, then click squares; another click with the same piece removes it. For example, load `W:Wa1:Bc3` and choose to play White.
A game or a position can be pasted anywhere on the page, without *Import*. If moves have been played, or a position has been set up, paste twice to replace it.
With `play.py` the same works for a picture of a board: it opens in the position editor, and *Load position* sends it to Claude: to Sonnet, and
to Opus too when Sonnet is not sure. The squares to check are marked, and the picture stays below the field. It needs
`pip install anthropic`, and `ant auth login` or `ANTHROPIC_API_KEY`. Some Claude plans include credits for the API; otherwise a picture costs
about half a cent, or two to three cents when it is hard to read.
Check survival for the engine. Black can force a win in one reply. For a defensive certificate
try `W:WKa1:BKh6`. Press Play to follow a checked strategy. The browser check starts from scratch
and expands up to 40,000 states. A bound reached without success gives **Unresolved**.

Who plays can change at any time: player against computer, player against player, or computer against computer. *Rotate
board* turns the board around. The game is kept as a tree, so going back and playing another move begins a variation and
loses nothing; click a move to see its position, or use the arrow keys, Home and End. Looking at a position stops the
computer until *Continue*. *Explore moves* lets you move both sides and shows what a short search thinks of every possible
move, sorted by that estimate, and the best one marked. Beside an estimate in men a small number says what the move gives
away against the best one. The list has eight rows, seven on a touch screen; *Taller* makes it sixteen, and is offered once
the moves of a position do not fit. On a phone held upright the board and the buttons for going back and forward stay in sight
above the list. A forced win or loss is given in plies, moves of either side,
counting the move itself: it takes at most that many. A win known only from the endgame tables has no such count and reads
*Wins* or *Loses*. Pointing at a move with the mouse draws an arrow along it on the board, and with `play.py` also shows
the line that the search expects after it. With `play.py`, *Baseline depth* sets how deep the moves are searched, 14 or 16
plies, and *Deeper* searches the moves of the position on the board again, to 16, 18, 20 or 22 plies, for up to 8 seconds
each. *Delete from here* removes a move and all that follows it.

Loading the page again keeps the game in its tab: the moves and notes, the place in it, the side below and who plays, and the
computer goes on if it was its turn. *New game* forgets it. Exploring is off then, and of several games in a file only the
open one stays.

*Prove*, shown while exploring, asks [`prove`](../puzzles/README.md) about the position on the board for up to 10
seconds: a win or a loss from the endgame tables or from a search that ends on them, or a draw that is proved and
checked. It does the same for every move not already shown as a win or a loss, for up to 3 seconds each, until the
position is left: ✓ marks a draw that is proved and checked, ? a move not settled in that time. Of the game before, only
the plies without a capture or a man's move are counted, and no other drawing rule. It needs `cd puzzles && cargo build
--release` and the endgame tables, and is not on the website.
`node play/test_moves.mjs` tests the estimates and the proofs of the moves.

If a player's only move is a capture it is made without a click, unless *Capture automatically* is off or somebody is
looking around in the game; *Take back* then leads to the last real decision. The computer answers at once, without a
search, when it has only one move.

With the keyboard, Tab goes through the pieces that can move, Enter picks one up and leads to where it can go, and Escape leads
back. A screen reader says these squares, and what the computer played.

*Copy game* copies the game as PDN, with variations and the notes written under *Note for this position*. *Copy board*
copies only the position. *Import game or board* reads both, and also plain moves, `c3xe5`, `ce5`, `22-18` and captures
without the squares between. If a capture can be read in two ways, the one is taken with which the rest of the game is
possible. Every move is checked by the engine; a game with an impossible move is read up to that move.
A position may have its squares in letters or in numbers with ranges, as in `W:W21-32:B1-12`, small letters, spaces, and either side
first: in Import, in the header of a game, in the editor and in the search of the puzzles alike. Long dashes and Cyrillic letters
that look like Latin ones count as what they look like, except in comments. `node play/test_notation.mjs` tests the reading and writing.

*Copy image* copies the position as a picture. *Share moves* takes the current line from one move to another, seen from the
side that is at the bottom of the board; *From move* begins with the move after the position on the board. *Copy GIF link*
copies a link to the website, which makes the GIF from the link alone (up to 60 moves); Telegram plays it in the chat. *Copy
pictures* copies one image with a board for each move, up to 15, which can be pasted into a chat. *Make GIF* makes an animation.
Browsers let no page put a GIF on the clipboard, so `play.py` does it, with `wl-copy` or `xclip`: it copies the file
`play/draughts.gif`. The hosted game copies the GIF inside a piece of a page, which e-mail and documents usually take but
chats do not; there use *Save GIF*, or *Share* on a phone. `gif.js` draws and writes all this, and
`node play/test_gif.mjs` tests it.

*Open a file* reads `.pdn` files and `.rvb` databases. With several games in it a list appears to choose from. The file
stays in the browser; only the moves of the game that is opened go to the server that checks them.

`.rvb` is an SQLite database without a public description. `rvb.js` holds what was worked out from one with 84 games. A
game is a start position of two bitboards and one byte per move: its number in the list of legal moves in the order of the
program that wrote it, which is `listed` in `play.py` and `wasm/game.mjs`. All 84 games replay to the end with that order.
Games that begin with kings are refused, because none was there to learn from.

## Languages

The pages speak English, Ukrainian and Russian. The first visit takes the language of the browser, the menu beside the links
changes it, and `?lang=uk` in an address sets it. The texts in the code are English; `words.js` has the other two under
them, and `T` in `i18n.js` finds them. The servers answer in English only, and the pages translate that, too. A text without
words stays English. `node play/test_words.mjs` finds missing and unused words, wrong plural forms and mixed-up letters.

To add a text, write it as `T("{n} {n|move|moves}", {n})` in the code, or plainly in the HTML, and give it its words. The GIFs
behind links are written on the server, which has its letters from `wasm/letters.py`; the link says in which language.

## Puzzles

`/puzzles` shows an easy puzzle at once, and has a library: puzzles by type, and all of them with filters, a search and an order.
A puzzle that is solved without help earns a king, with a hint or the solution a man. *Again* finds those with a man. All of this,
favourites and new puzzles are kept in the browser, by position. Every view has an address: `#41` is a puzzle,
`#boards?type=lock&level=2,3` a selection and `#12?type=lock` a puzzle of a selection.

[`library.py`](library.py) turns `puzzles/collection.jsonl` and its parts `collection-2.jsonl`, `collection-3.jsonl` and so on, or
`puzzles/puzzles.json` while there is none of them, into what the page loads from `/library/`: `index.json` with everything that
filters need, 24 KB for a thousand puzzles after compression, and the solutions in parts of fifty. `play.py` does it when a file has changed, and the website when it is built. With 20,000 puzzles
that takes two seconds and a search 10 ms. [`library.js`](library.js) reads and searches the index, [`types.js`](types.js) has the
types and what they mean in all languages, and `puzzles.js` is the page. The server is asked once for each move of White, and once after a wrong one.

*Make a new puzzle* runs the composer in the browser, in up to four
workers: `wasm/composer` as WebAssembly, without a network or endgame tables. It takes ten seconds, and about half a minute
or more for puzzles of six moves. Each has a proof that there is no second solution, like those of the collection. To make
that possible within seconds without tables, only puzzles count in which every other move leaves Black clearly ahead. If the
module has `types()`, a JSON list of the types that it can aim at, the page asks which one, and `start(seed, shortest, wanted)`
gets its place in that list, from 1. The local page needs `python3 play/wasm/build.py` once, and only there puzzles get stars.

`node play/test_puzzles.mjs` compares every filter with a plain count, and tests addresses, progress and the search. It fails
when the crate in `puzzles` has a type without a name and a meaning in `types.js`, and `test_words.mjs` when a language lacks them.

## Analysis in the browser

[`explorer.js`](explorer.js) is a worker that analyses a position for as long as somebody looks at it: the best moves, each with its value and
its whole line, deeper and deeper, until it is stopped or every line leads to the end of the game. It says at its top what the page and it tell
each other. The search is that of `shashki` as WebAssembly, `wasm/explorer`, and the two networks of the champion are files beside it:
7.6 MB to load, once. The server has no part in it.

A worker hears nothing while it computes. So the search asks every 15 ms whether to go on: Chrome suspends the module for that, and a browser that
cannot gets the search in slices. Three lines cost about two and a half times the positions of one, all lines six times. So the moves without a
line get their exact value from a search that is four half-moves shallower, which takes 1.3 times the positions of three lines alone. The work of one position stays in one worker: workers that
share out the first moves are no faster, and memory that they share needs a standard library of Rust that is built for it.

The worker also looks through a whole game, in rounds that go deeper and deeper: on a laptop 60 positions reached depth 8 in a second, 13 in 7
and 16 in 23. Positions where something may still change come first. When somebody looks at a position the game waits, and the answer begins
after some 25 ms, or 100 in slices, with what the game has found there. The worker keeps what it knows of the last 1,000 positions.

The numbers are those of the page for playing, on the scale of the engine: chances, not men. What a move is worth in points, and which sign it
gets (!!, !, ? or ??), is in [`symbols.js`](symbols.js).

The page is [`analysis.html`](analysis.html), at `/analysis`. *Analyse* under the moves of a game leads there, and the game goes along with its
variations and notes: both pages keep it in the tab's storage under `game`, so *Play* finds it where it stood. A game or a position that is
brought to the analysis stays there, and *Play from here* takes it to *Play*. `/analysis#fen=…` opens a position and `/analysis#game=…` a game.

- [`analysis.js`](analysis.js) keeps for every position what was found, so stepping away and back shows it at once. A value that was found
  deeper along a line corrects the positions before it. The last 150 positions stay in the tab when the page is loaded again.
- [`rules.js`](rules.js) has the rules in JavaScript; `wasm/check.mjs` compares them with the engine.
- [`story.js`](story.js) tells what a line does: which men are given and taken, and the small boards of its key moments.
- A sign is pale while it can still change. A copied game has the signs behind its moves, and *Import* reads them, also as `$1` to `$6`.
- A hidden tab rests, unless the reader wants otherwise.

`node play/test_analysis.mjs` tests this without a browser, and `node play/wasm/check-pages.mjs` the page itself.

`python3 play/wasm/build.py` makes both modules, for `play.py` as well. `node play/wasm/check-explorer.mjs` tests the worker of the built site.

## Independent checks

```sh
python3 play/survival.py /tmp/odds-frontiers 25000
python3 play/survival.py /tmp/odds-frontiers 75000
```

This searches all 24 setups. The second run adds another 75,000 expansions per unresolved root.
The checkpoints contain the full queue and graph and can grow large. Only checked survival sets
get a .cert file. Each row is white, black and king bitboards in decimal plus side (0 white or 1 black).
Run `proofs/.lake/build/bin/cert W "white black kings side" file.cert` using the numeric root.
Use B to protect Black. The checker reconstructs every successor. See [proof scope](../proofs/IDF.md).

## Opening data and benchmark

The IDF source is the [January 2024 table](https://idf64.org/wp-content/uploads/2024/01/IDF-Draw-780-positions-01.01.2024.pdf).
Regenerate with `pdftotext -layout table.pdf table.txt` and `python3 play/openings.py table.txt`.
The women's table is made from `pdftotext -bbox women.pdf women.html` and `python3 play/openings.py women.html`.
Each entry retains its table number, original move or relocation codes and verified resulting FEN.
A single relocation with no reply leaves Black to move. A dash placeholder consumes the named side's turn.
A library position is a new start. Opening history does not count toward later repetitions.

Install [champion4.bin](https://huggingface.co/dromix/shashki/blob/main/champion4.bin) as `shashki/nets/champion4.bin`.
The reference SHA-256 is `31b806e9719542e0e9fa83cf5fb1a174b720d15ffc802c70b6521d2965521d36`.
Build the six-piece tables as in the root README. Rebuild the book with `python3 play/book.py`.
It uses 40,000 nodes per reply. At a known position in the first eight plies the browser samples moves
within ten evaluation points of the best, preferring checked strategy moves. The book contains no match
frequency claims. Neither book nor certificate assistance is used in the raw network benchmark.

```sh
python3 play/odds.py results.jsonl --net shashki/nets/champion4.bin
python3 play/odds.py slow.jsonl --ms 100 --losses results.jsonl
python3 play/odds.py deep.jsonl --ms 1000 --losses results.jsonl
```

Use `--no-tables` to disable tables for **both** sides when testing a web
candidate. The reference stays fixed at champion 4. For example,

```sh
python3 play/odds.py web-results.jsonl --net shashki/nets/web-champion.bin --no-tables
```

Each row records a fresh game. The removed square determines which colour the challenger plays.
The reference divides its move budget among alternatives in the first six plies and uses seeded
selection. Time-based search varies between runs. The supplied results in [baseline.md](baseline.md)
describe a specific engine build. An existing output resumes only a matching configuration.

## Isolated research

Run `python lab/handicap.py --games results.jsonl` using the lab environment to prepare and
validate the private Kaggle script. Add `--submit` to spend GPU quota. It carries a frozen
copy of recipe 4, the pinned network, engine sources and derived positions. No hub secret is
included. It generates 1.2M records in a 50/25/15/10 split of standard, handicap, opening and
defensive continuations, trains eight width-256 seeds, and screens the best against #4 in 600
ordinary games. This small pilot is a smoke and viability test. Promotion still requires the regular
lab gate and an independent handicap benchmark. `python lab/strategy.py` queues five separate
training-only feature experiments on benchmark 2 against recipe 4. They do not change engine inputs.

For a new candidate, run the full IDF suite and the handicap suite separately.
The IDF suite plays both colours from every numbered position without book moves.
Each JSONL output can resume with the same engine, network and policy.

```sh
python3 play/odds.py idf.jsonl --net candidate.bin --idf
python3 play/odds.py handicap.jsonl --net candidate.bin
python3 play/defence.py handicap.jsonl decisions.jsonl
python3 play/defence.py handicap.jsonl endings.jsonl --endings
```

The two diagnostic commands require new output files. They use champion 4
as the analyst and only inspect losses. Keep these review games out of training.

## Compact hosted game

The [public game](https://shashki-champion-4.vercel.app) uses the [website champion](wasm/release.json) in a server-side
WebAssembly module, one thread, a 4 MiB search hash and no endgame tables.
It searches 25,000, 100,000 or 500,000 nodes per turn. From 100,000 on, a position with few pieces gets
more: 3.2 million nodes with up to five, 1.6 million with six or seven. With 500,000 a second look (`second_look` 25,
`EndWeaker` false, see [shashki](../shashki/README.md)) searches for a sacrifice that was missed. *Explore moves* asks once for
a position: 150,000 nodes go to the position itself, fewer if its best move is clear and up to 330,000 if it is not, and then
10,000 to each of the moves, with the option `analysis`, which finds sacrifices sooner. `play.py` is asked move by move, and
searches each to the baseline depth, or to a million nodes or 1.5 seconds if they come first. The local proof checker
is excluded. Late-game moves can differ from the table-assisted engine. With up to five pieces a second network says how long a win
takes, for the side that wins and the one that loses. With more, the side that is winning goes by that network only at
500,000 nodes, and else by principles (`shashki/src/eval/endgame.rs`, the `Endgame` option): three or more kings
against a lone king count where it can still go, and with men the leading one runs to the crown first. Such scores show as "Wins by method". The book and numbered opening library are included.

`python3 play/wasm/networks.py` downloads the public networks to their places. By hand: install the network of
[release.json](wasm/release.json) as `shashki/nets/web-champion.bin`. It is
[champion6.1.bin](https://huggingface.co/dromix/shashki/blob/main/champion6.1.bin) on Hugging Face. Its second network, which
says how long an ending lasts, is that of champion 6,
[champion6-endings.bin](https://huggingface.co/dromix/shashki/blob/main/champion6-endings.bin) there; install it as
`shashki/nets/web-endings.bin`.
The [bots](wasm/bots.md) of the online page need champions 1 to 4 as `shashki/nets/bots/champion1.bin` to `champion4.bin`,
and the network of the website before champion 6 as `champion5-plus.bin` (champion 5 after a fine-tuning on endings, `lab/endnet.py`).
The build checks all networks and the opening book against the release hashes.
The production lab and the local comparison opponent keep their own weights.
From the repository root, run

```sh
rustup target add --toolchain 1.100.1 wasm32-unknown-unknown
python3 play/wasm/build.py
node play/wasm/check.mjs
node play/wasm/check-bots.mjs
node play/wasm/check-online.mjs
python3 play/wasm/check-native.py
node play/wasm/check-pages.mjs
node play/wasm/check-explorer.mjs
node play/test_online.mjs
node play/test_words.mjs
node play/test_puzzles.mjs
node play/test_symbols.mjs
```

Two files are not public: the opening book and `champion5-plus.bin`. Without them add `--stand-ins`:
`networks.py` puts champion 5 in the place of the second, and `build.py --stand-ins` makes a book of all legal moves. All checks
work on such a build, and so does `serve.mjs`. It says "(stand-ins)" on the page, and Vercel does not deploy it.
`check-native.py` tests that the site and every bot have their networks and settings, and compares the module with the same engine
built for this machine. `check-pages.mjs` plays on the pages in Chrome or Chromium.

The scripts of a page share their names, and [Biome](https://biomejs.dev), which looks for faults in them, reads one file at a time.
So `biome.jsonc` lists what each file takes from the others, and a new shared name needs its place there. `node play/test_pages.mjs`
compares these lists with the pages.

Only the generated directory `play/wasm/target/site` is the Vercel project.
Use the Other preset with output directory `public`. The function reads
`private/champion.wasm`, which contains the network. Keep the build
directory private. Do not serve it as a static directory or commit the module.
A deployment should return 404 for /private/champion.wasm, /private/book.json and /private/rooms.mjs.

Vercel blocks a deployment that carries the details of a commit whose author is not in the team. Until that is settled in
the account, copy `play/wasm/target/site` with its `.vercel` folder to a place outside the repository and deploy from there,
with `--prod`.

## Online play

`/online` on the website is for games between people, without an account. *Play now* finds whoever waits for the same time,
or opens a room and waits. *Create a room* gives a link, `/r/CODE`, to send to a friend; it can be private or open to everybody, with a
clock or without, from the start or from an opening of the table. Everybody else who opens the link watches, and can step back and forward
meanwhile. There are nine [bots](wasm/bots.md) to play against, and two of them can play each other while somebody watches.
The lobby shows who is online, the games of the moment, open rooms, the last games, the best players and the totals; pressing a name shows
the results of that player. The server checks every move with the engine and keeps the clocks. A browser is recognised by a random key that it
keeps; *Delete my data* removes the name, rating and results of a player.

* A game counts for the rating as soon as both have moved, if the room was open to everybody. Five a day count with the same person, and none
  between two at the same internet address, such as two browsers in one house.
* A private link works for 24 hours. Whoever sent it may leave the page or play a bot meanwhile; each page of Online tells when the friend has come.
* In a game without a clock the other side may claim the win after 3 minutes of absence, or after an hour without a move.

To try it on this machine, with the data in memory until it stops:

```sh
python3 play/wasm/networks.py             # the networks that are public
python3 play/wasm/build.py --stand-ins    # two files are not public; this puts others in their place
node play/wasm/serve.mjs 8787      # http://127.0.0.1:8787/online; --off is a site without storage
```

Open it in two browsers, or in a normal and a private window, to be two people. Their games are not rated, because both have the same address.

On Vercel it needs a Redis database. Until there is one, `/online` says that online play is not switched on yet, and the rest of the site
works as before. To switch it on:

1. In the dashboard of the Vercel project open *Storage*, choose *Upstash for Redis* with the free plan, in a region next to that of the functions, and
   connect it to the project.
2. Look under *Settings, Environment Variables* for `KV_REST_API_URL` and `KV_REST_API_TOKEN`. `UPSTASH_REDIS_REST_URL` and
   `UPSTASH_REDIS_REST_TOKEN` do as well.
3. Give the site a limit for each address, because one script could use up the free month of Vercel and with it the whole site. *Firewall*, *Configure*,
   *New Rule*: if *Request Path* starts with `/`, then *Rate Limit*, fixed window, 60 seconds, 400 requests, by IP address, then *Too Many
   Requests (429)*. Save it, *Review Changes*, *Publish*. The free plan has one such rule.
4. Deploy again. Settings reach only new deployments.
5. Play one game on two devices. Look at `/online/room?code=...` of it in the browser's network view: `x-vercel-cache` should often say `HIT`. Look at the
   number of commands in the dashboard of Upstash: a game of 60 moves is about a thousand.

Two settings are optional. After a change, deploy again.

| setting | what | if not set |
|---|---|---|
| `BOT_HOURS` | hours of processor time that bots may use in a month; Vercel's free plan has 4 for the whole site | 2.5 |
| `REDIS_COMMANDS` | commands that online play may use in a month; 0 for no limit, with a paid database | 450000 |

Each day has its share of the commands. When most of it is used, no new game begins until midnight (UTC); when all is used, online play rests until
then and says so. The free database is enough for about 250 games and 150 hours of somebody in the lobby a month;
[ONLINE.md](ONLINE.md) has the count and the design. `play/online.html` holds the address of the site for the preview picture in chats; change it
if the site moves.

To take a player with a bad name off the page, put the two `KV_REST_API_...` settings into the environment, and after `build.py`:

```sh
node play/wasm/remove.mjs          # everybody whose name is on the page, with the id
node play/wasm/remove.mjs ID       # removes the name, rating and results
```
