# Changelog

What players, and people who use the engine, the networks or the positions, notice. Newest first. There are no version numbers:
the engine is known by its champion and by the commit. What is on `main`, but not on the
[website](https://shashki-champion-4.vercel.app) yet, stands under "Waiting for the website".

## 28 December 2026

- **Explore:** with `play.py`, four moves of a position are searched at the same time, each by an engine of its own, so the estimates
  and a deeper search come about three times sooner. The numbers are the same, unless a search now runs out of its time on a computer with few cores.
- **Kaggle:** the three public notebooks are written anew, with boards that move, charts to point at, and one structure: the answer
  first, then data, method, results and limits.
- **Website:** champion 6 wins won endings of up to five pieces sooner. At 100,000 positions and more it takes the shortest way in
  135 of 143 hard ones, before in 112. A move in such an ending takes about a fifth longer than before, 0.6 seconds on average.
- **Engine:** won endings of up to five pieces are won sooner: with 100,000 positions a move 0.9 half-moves later than the shortest
  way instead of 3.7, against a perfect opponent. For that the engine has to be kept for the whole game, and by hand it needs
  `EndStronger` true and `EndTriangle` false; `Champion` sets both.
- **README:** how a won ending is won faster, an ending solved backwards, and the mathematics of the board, with three new pictures.
- **Engine:** the same moves in less time, 22 to 25% less for champion 6 as the website uses it, measured on Kaggle (#25).
- **Explore:** a small number beside each estimate says what the move gives away against the best one. Each move has a row of
  its own, and *Taller* shows sixteen rows instead of eight, or of seven on a touch screen (#17).
- **Endgame tables:** `shashki tables pack` makes a table file less than a third of its size, and the engine reads it as it is:
  six pieces in 0.75 GB instead of 2.6. Tables of seven pieces can be built too, with 38 GB of memory (#22).
- **Explore:** with `play.py`, the estimates and the Puzzles page no longer wait until the computer has thought about its move.
- **Explore:** with `play.py`, every estimate is a search up to 14 half-moves deep, so the same position gets the same numbers each
  time. A search that needs more than 1.5 s stops earlier. Before, it was what 150 ms found.
- **Explore:** with `play.py`, a baseline depth of 14 or 16 half-moves can be chosen for the estimates, and the buttons 16 to
  22 beside "Prove" search the moves of the position on the board deeper. A proved win keeps its place when the list is sorted.
  "Prove" is shown only while exploring.

## 27 December 2026

- **Engine:** one option loads champion 6 with both networks and its settings: `setoption name Champion value nets/champion.bin`.
  In a library it is `Options::champion6` (#30).
- **Engine:** built from the main folder it was many times slower with a network, and said nothing. Mended, and `uci` answers
  how it was built (#30).
- **Engine:** [shashki/README.md](shashki/README.md) explains the protocol for other programs (#30).
- **README:** a report with charts and moving pictures: what worked, what failed, and what is not known (#25).
- **For contributors:** tests for every pull request, also of strength and of endings, forms for issues, and checks before a
  commit. [CONTRIBUTING.md](CONTRIBUTING.md) has the rules (#24, #28, #29, #31, #32, #34).

## 25 and 26 December 2026

- **Website:** in English, Ukrainian and Russian.
- **Website:** a move is shown at once, and each taken man leaves the board when the piece passes it.
- **Explore:** the moves are sorted by estimate, a forced win shows its number of half-moves, and pointing at a move draws an
  arrow along it (#5, #6, #7).
- **Explore:** a move that leaves one reply gets a full estimate. Before, a sacrifice that wins could look like a loss (#21).
- **Prove:** a button on the local page: a win, a loss, or a draw that is proved and checked (#4, #15).
- **Collection:** games on Colab as well as on Kaggle, and more different openings and endings on trial.

## 24 December 2026: champion 6

- **Champion 6:** twice as wide as champion 5, with a second network for the weaker side of an ending. It beats the engine that
  the website had before by 5.2 ± 1.3 Elo in 6,000 games as on the website, and in lost endings it gives away 1.1 half-moves
  against a perfect opponent instead of 6.2.
- **Online:** play against people and nine bots, watch, ratings and statistics.
- **Collection:** free machines play for the next champion day and night. `/growth` on the website shows how far they are.
- **Prove:** draws, where neither side can win, for any position (#3).
- **Engine:** a new game no longer depends on the searches before it (#1).

## 22 December 2026: endings

- **Engine:** plays endings without tables, by method: Petrov's triangle with three kings against one, the way to the crown, and
  the shot against king and man (option `Endgame`).
- **Website:** searches take a half to a fifth of the time, with the same moves.
- **Website:** share moves as a GIF, a link to a GIF, or pictures.
- **Proofs:** three kings against one is solved in Lean, and the rules of draws are proved for the Rust code.

## 20 and 21 December 2026: champion 5

- **Champion 5:** a deeper network, which weighs who holds the centre, trained on 302 million positions.
- **Networks:** champions 1 to 5 are public on [Hugging Face](https://huggingface.co/dromix/shashki).
- **Website:** variations, notes, import of PDN and `.rvb` files, flying men, the women's table, and puzzles to compose.
- **Engine:** a third less time with a deep network, a tenth less with a plain one, and the same search.

## 17 December 2026

- The first version: the engine, its lab, a board to play on, puzzles with one proved solution, and a move generator that is
  proved to list exactly the legal moves. The networks were not public yet.
