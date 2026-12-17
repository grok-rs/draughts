# Puzzles

Composes combinations for Russian draughts. They need not look like a game: men may stand anywhere, and Black is often
far ahead. White moves and wins by taking or locking every black piece.

`puzzles.json` has a first collection. Solve them with `python3 play/play.py` and the page `/puzzles`.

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
target/release/puzzles solve "W:Wb4,g5,f6,h6:Bb2,d2,d4,e5,b6,d6,f8"
cargo test --release
```

Another `--seed` gives other puzzles. The ideas: pull, take away, clearing the way, lock, Turkish strike, new king, king
in mid-capture, quiet wait, capture in between, big final strike, big gift.

Endgame tables (see [shashki](../shashki)) are taken from `../shashki/db`. Without them fewer puzzles can be proved.
