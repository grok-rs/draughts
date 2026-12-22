# Playing and checking positions

From the project root, with Rust 1.100+ and Lean 4.34.1 installed, run

```sh
(cd shashki && cargo build --release --bins --example survive)
(cd proofs && lake build Shashki cert)
python3 play/test_play.py
python3 play/play.py
```

The board supports classical play, removing any one engine man, relocating men before play,
the [IDF 780-entry table](https://idf64.org/tables-of-draw/), the women's table of 2016 and a full editor. White starts
in classical and handicap games. *Flying men* offers the 413 variants of the IDF table in which men stand on other squares
before the first move; to place them yourself select a piece and then an empty destination.
In the editor choose a piece, then click squares; another click with the same piece removes it. For example, load `W:Wa1:Bc3` and choose to play White.
Check survival for the engine. Black can force a win in one reply. For a defensive certificate
try `W:WKa1:BKh6`. Press Play to follow a checked strategy. The browser check starts from scratch
and expands up to 40,000 states. A bound reached without success gives **Unresolved**.

Who plays can change at any time: player against computer, player against player, or computer against computer. *Rotate
board* turns the board around. The game is kept as a tree, so going back and playing another move begins a variation and
loses nothing; click a move to see its position, or use the arrow keys, Home and End. Looking at a position stops the
computer until *Continue*. *Explore moves* lets you move both sides and shows what a short search thinks of every possible
move, the best one marked. *Delete from here* removes a move and all that follows it.

If a player's only move is a capture it is made without a click, unless *Capture automatically* is off or somebody is
looking around in the game; *Take back* then leads to the last real decision. The computer answers at once, without a
search, when it has only one move.

*Copy game* copies the game as PDN, with variations and the notes written under *Note for this position*. *Copy board*
copies only the position. *Import game or board* reads both, and also plain moves, `c3xe5`, `ce5`, `22-18` and captures
without the squares between. If a capture can be read in two ways, the one is taken with which the rest of the game is
possible. Every move is checked by the engine; a game with an impossible move is read up to that move.
`node play/test_notation.mjs` tests the reading and writing.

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

## Puzzles

`/puzzles` has the [collection](../puzzles) and *Make a new puzzle*. That runs the composer in the browser, in up to four
workers: `wasm/composer` as WebAssembly, without a network or endgame tables. It takes ten seconds, and about half a minute
or more for puzzles of six moves. Each has a proof that there is no second solution, like those of the collection. To make
that possible within seconds without tables, only puzzles count in which every other move leaves Black clearly ahead. New
puzzles are kept in the browser. The local page needs `python3 play/wasm/build.py` once.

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
more: 3.2 million nodes with up to five, 1.6 million with six or seven. The local proof
checker is excluded. Late-game moves can differ from the
table-assisted engine. Three or more kings against a lone king are played by
principle instead (`shashki/src/eval/endgame.rs`, the `Endgame` option): Petrov's
triangle, taking the main road, the double roads a7-g1 and b8-h2 and the triple
roads a3-f8 and c1-h6 in turn. Three pieces or more with men and a king run to the
crown first, while a king of theirs keeps the main road. Such scores show as "Wins by method". The book and numbered opening library are included.

Install the network of [release.json](wasm/release.json) as `shashki/nets/web-champion.bin`. It is champion 5
after a fine-tuning on endings (`lab/endnet.py`) and is not published yet. Champion 5 itself is
[champion5.bin](https://huggingface.co/dromix/shashki/blob/main/champion5.bin) on Hugging Face; to build with it, put its
hash into release.json.
The build checks the network and opening book against the release hashes.
The production lab and the local comparison opponent keep their own weights.
From the repository root, run

```sh
rustup target add --toolchain 1.100.1 wasm32-unknown-unknown
python3 play/wasm/build.py
node play/wasm/check.mjs
```

Only the generated directory `play/wasm/target/site` is the Vercel project.
Use the Other preset with output directory `public`. The function reads
`private/champion.wasm`, which contains the network. Keep the build
directory private. Do not serve it as a static directory or commit the module.
A deployment should return 404 for /private/champion.wasm and /private/book.json.

Vercel blocks a deployment that carries the details of a commit whose author is not in the team. Until that is settled in
the account, copy `play/wasm/target/site` with its `.vercel` folder to a place outside the repository and deploy from there,
with `--prod`.
