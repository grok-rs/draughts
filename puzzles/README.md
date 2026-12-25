# Puzzles

Composes combinations for Russian draughts. They need not look like a game: men may stand anywhere, and Black is often
far ahead. White moves and wins by taking or locking every black piece.

`puzzles.json` has a first collection. Solve them [online](https://shashki-champion-4.vercel.app/puzzles), or with
`python3 play/play.py` and the page `/puzzles`. That page also composes new ones in the browser.

## What every puzzle guarantees

- **White wins** against every answer. The solver tries them all.
- **One solution**: at each step of the main line exactly one white move wins. For each other move the program proves
  that Black can hold for ever: it finds a set of positions which Black never has to leave and in which nothing is lost.
  Puzzles without such a proof are dropped.
- **No spare pieces**: a piece goes if the solution keeps its length and ideas without it, and a king becomes a man if
  that changes nothing.

Where Black has several answers, the one that holds out longest is the main line. After the others White wins too, but
perhaps in more than one way. "Wins" and "cannot win" are exact; which puzzle is *beautiful* is a formula, `beauty` in
`src/compose.rs`.

## How it works

1. `compose.rs` begins with a finale: a last strike, or black men that cannot move.
2. `undo.rs` goes backwards: a black capture is undone by putting white pieces on its way, then the white move before it.
3. `solve.rs` checks that the longer solution is still the only one, and the engine looks for other wins.
4. Small random changes are tried too. The best of each kind (length, ideas, material) have children; a kind can only
   hold one puzzle, so one trick cannot take over.
5. `ideas.rs` reads the ideas from the solution, and `refute.rs` proves at the end that there is no other.

## Run

```
cargo build --release
target/release/puzzles compose --minutes 2 --threads 8 --count 24 --out puzzles.json
target/release/puzzles compose --ideas "lock,Turkish strike" --shortest 5 --kings no --out locks.json
target/release/puzzles compose --pieces 16 --shortest 6 --minutes 10 --threads 16 --out hard.json
target/release/puzzles solve "W:Wb4,g5,f6,h6:Bb2,d2,d4,e5,b6,d6,f8"
cargo test --release
```

`harden` starts from puzzles in files and makes them harder for an engine instead of more beautiful. It counts the
positions that the engine has to look at before it sees the win, the least of two evaluations. A piece may then stay
because it makes the puzzle harder.

```
target/release/puzzles harden puzzles.json --minutes 10 --threads 16 --pieces 16 --network ../shashki/nets/champion.bin --out hardest.txt
```

That number depends on the engine's settings. Over 20 settings the median was 800,000 positions for puzzle 53, the hardest
found so far, 270,000 for puzzle 52, and between 300 and 15,000 for the others measured. It says nothing certain about
people, and nobody can know whether a harder puzzle exists.

`prove` asks the same question about any position, for both sides: a win or a loss from the tables or from a search that
ends on them, or a draw, when `refute.rs` proves that White cannot win and that Black cannot. A draw is checked once
more without the engine; a win or a loss from the search is not. Every answer names its `source`. It answers `unknown`
when its time is up. A win or a loss counts the plies without a capture or a man's move from the counter in the FEN
(`W:WKd2,Kd4,Kf6:BKc7:28`), and nothing else of the game before: not repetitions, nor the moves already made of three
kings against one or of a five-move ending. A draw holds whatever came before.

```
printf 'W:Wb4,a5,h6,Kf8:Bd4,Kf4,Kg5,a7\n' > positions.txt
target/release/prove positions.txt --ms 10000 --network ../shashki/nets/champion.bin
```

Another `--seed` gives other puzzles. `--pieces` asks for crowded boards, which are harder to solve and to compose:
expect about one a minute. The ideas: pull, take away, clearing the way, lock, Turkish strike, new king, king
in mid-capture, quiet wait, capture in between, big final strike, big gift.

Endgame tables (see [shashki](../shashki)) are taken from `../shashki/db`. Without them fewer puzzles can be proved.
