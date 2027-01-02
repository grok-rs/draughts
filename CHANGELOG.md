# Changelog

What players, and people who use the engine, the networks or the positions, notice. Newest first. There are no version numbers:
the engine is known by its champion and by the commit. What is on `main`, but not on the
[website](https://shashki-champion-4.vercel.app) yet, stands under "Waiting for the website".

## Waiting for the website

- **Pages:** they also say "Russian checkers", the name of the game in the USA, on the main page and in the descriptions that search engines show.
  The game itself is still called Russian draughts (#190).
- **Engine:** on ARM processors, as in newer Macs, it looks at about 7% more positions a second with champion 6, measured on one Mac. The moves are
  the same. This is for the engine built on the computer itself, as for `play.py`; the website is not faster.
- **Engine:** on ARM processors the network takes less time too: about another 10% more positions a second with champion 6, measured on the same
  Mac. The moves are the same. The website is not faster.
- **Board:** with `play.py`, a thought that is given up, by *New game*, *Pause*, going back or in any other way, is stopped. Before, the
  computer's next move waited for its end: a move of 1 s took 6.5 s when a thought of 6 s had been given up after half a second (#163).
- **Endgame tables:** `shashki tables verify` also checks the index of every packed file, also of one beside its raw file. It names the
  file and, in most cases, the block where its index goes wrong. With `--samples 0` it does only that.
- **Endgame tables:** `shashki tables build` or `pack` that fails leaves no unfinished file behind, and two of them can run at once.
- **Explore:** with `play.py`, a baseline depth of 14 or 16 half-moves can be chosen for the estimates, and the buttons 16 to
  22 beside "Prove" search the moves of the position on the board deeper. A move that is proved to win stands above
  the estimates when the list is sorted again. "Prove" is shown only while exploring.
- **Explore:** with `play.py`, the left and right arrow keys go through the game also right after a baseline depth was chosen. On some
  computers they changed the depth back. Under a finger "Prove" and the buttons beside "Deeper" are taller.
- **Explore:** with `play.py`, up to four moves of a position are searched at the same time, fewer where there are fewer cores. On a Mac with
  18 cores a deeper search comes about three times sooner, and the estimates come sooner too. The numbers are the same, unless a search
  runs out of its time.
- **Explore:** the ring of the keyboard focus around *Taller* is whole also where scrollbars take no room, as on a Mac with a trackpad. With a
  mouse it is thinner.

## 1 January 2027

- **Collection:** self-play is paused, at 9.64 billion positions. The free machines build endgame tables instead.

## 31 December 2026

- **Online:** whoever plays a bot, or lets two of them play, can choose how long they think: their usual time, or about one or two seconds a
  move. Only the Beginner and the Learner always answer at once. When the bots have used half of their hours for the month, new games go on
  at the usual time.
- **Engine:** the option `second_look` (0 to 100, tried in games with 25) finds more sacrifices in games. After the search an analysis with so many percent
  of its nodes looks for a win that was missed, and a move is changed only if a search of the position after it confirms that. It is off
  unless it is asked for. The website does it at 500,000 nodes, the level that is chosen at first: +2.1 ± 1.2 Elo in 6,000 games against
  champion 6.1 without it.
- **Engine:** it can look for several moves at once, each with an exact score and a long line: the option `MultiPV`, and `Engine::analyse` for
  those who use it as a library. That can also give every move a value, look at one move beside the best, and go to and fro between
  positions. A search for one move is as before.
- **Analysis:** a page of its own, opened by *Analyse* under a game. The engine runs on the reader's device and looks deeper and deeper until it is
  stopped. The page shows the best lines, from one to all, how the best move changed with the depth, and small boards with the key moments of
  a line. Every line opens to its end, and can be walked along, played, kept as a variation or copied. Whoever stops on the way sees the
  best other moves of that position. A finished game is looked through at once.
- **Analysis:** moves get signs, !!, !, ? and ??, each with its reason, and the whole game is told by its turning points. Copied games carry the
  signs, and *Import* reads them.
- **Board:** notes and variations are no longer lost when somebody goes from one page to another with the browser's own *Back*.
- **Explore:** a sacrifice that wins reads as a win far more often. For 158 puzzles with a rating of 2300 or more the
  solution gets +3.00 or better in 88% instead of 11%. It was nearly always the first of the list there; of 453 harder
  positions it is in 91% instead of 87. On the website the position itself is searched first and each of its moves after
  that, by an analysis that looks further where a piece is offered and where a side has few moves. On positions from games
  this takes 10 to 20% more time, and for a few positions several times as much as before.
- **Engine:** the option `analysis` (0 or 1) switches that search on. It is for looking at positions and not for games, where
  it plays worse, so it is off unless it is asked for.
- **Explore:** with `play.py`, every estimate is a search up to 14 half-moves deep, so the same position gets the same numbers each
  time. Where that takes more than a million positions, as with several kings, or more than 1.5 s, it stops earlier. Before, it was
  what 150 ms found.

## 30 December 2026

- **Engine:** the website plays champion 6.1. It has learned from twelve times as many positions as champion 6, and is a little stronger:
  +1.4 ± 1.2 Elo in 6,000 games. Endings of up to five pieces are played as before.
- **Networks:** `champion6.1.bin` is on [Hugging Face](https://huggingface.co/dromix/shashki). It needs `champion6-endings.bin` beside it, under
  the name that belongs to it, such as `champion.bin` and `champion-endings.bin`.
- **Puzzles:** a puzzle that somebody has offered names who that was (#141).
- **Explore:** on a phone held upright the board and the buttons for going back and forward stay in sight above the possible
  moves (#91).
- **Explore:** on the website the estimates of a position come in little more than half the time, with one request instead
  of two for each move. Stepping through a game quickly no longer comes near the limit of requests (#90).
- **Board:** loading the page again keeps the game, with its variations and notes, and the computer goes on if it was its turn. It
  stays in its tab until *New game* (#86).
- **Board:** *Take back*, *‹*, the left arrow and *Delete from here* no longer lead one decision too far back while a move is on its
  way. After a moment the page says that it is sending the move (#87).
- **Board:** the main page can be played with the keyboard, as Online can: Tab goes through the pieces that can move, Enter picks one
  up, Escape leads back. For a screen reader the squares have names, and the computer's move is said (#88).
- **Board:** *Import* and the position editor read positions as other programs write them: squares in numbers and ranges, as in
  `W:W21-32:B1-12`, small letters, spaces, and either side first. Moves, results and positions may have long dashes, and Cyrillic
  letters that look like Latin ones (#89).
- **Board:** the lists of openings are fetched only when *Flying men* or *Opening library* is chosen. If that fails the page says so,
  and choosing again repairs it; before, the list stayed empty until the page was loaded again (#103).
- **GIFs** of games are ready in about half the time, on the page and behind a link. They look the same as before (#92).
- **Website:** three men against a king are played by the network for endings, too, as all other endings of up to five pieces. Such
  an ending reads as won when it is, and far fewer wins and draws are given away (#94).
- **Website:** a won position is answered sooner, because the search ends soon after it has found the win (#101).
- **Puzzles:** 3,616 instead of 53, each composed here and proved to have one solution. 709 end in zugzwang, 1,974 begin with a king
  on the board, and 431 are hard: a rating of 2100 or more, at least 12 pieces, and even sides.
- **Puzzles:** the composer tells 74 types of puzzles apart instead of 11, and composes towards those of which there are too
  few: `puzzles fill`, which takes the place of `puzzles compose`. Much of its time goes to a new kind, quiet play that ends
  in zugzwang. Each puzzle has an estimate of how hard it is for people, and with `--hard` it composes fuller and harder
  strikes.
- **Puzzles:** `puzzles solve` solves quiet play and hard strikes too: with endgame tables of six pieces all 3,616
  puzzles, 2,516 before. It proves moves that are given after the position, and no longer denies a solution that it did not find.
- **Puzzles:** a library by type with examples, filters, a search and levels, and an easy puzzle at once for a first visit. A puzzle
  solved without help earns a king, with help a man, and *Again* finds those to repeat. Old links and progress stay.
  On a phone "Next" is always in sight and "back" closes the filters, and a lost connection is said in the language of the page.
- **Board:** when two captures end on the same square, the board asks for the way instead of choosing one, on all pages.
- **Engine:** when a piece is given up against a lone king, the five moves until a draw begin again, in games as in the search. So a
  win that the engine announces there no longer ends as a draw (#95).
- **Engine:** the text of a capture by a king always names its landing squares in an order that the rules allow. In rare
  positions with many kings the last two jumps came in the wrong order; the moves themselves were right. Now it is proved.
- **Engine:** `shashki starts` prints positions that a search calls level, for matches in which nobody begins worse off. In
  `shashki arena` the second engine can have another number of positions (`--nodes2`), and `--out` keeps every game (#44).
- **Engine:** a match of `shashki arena` can also open with the official tables (`--table`) and with flying men (`--flying`). Both
  are mixed with random moves, and the report tells the score for each kind.
- **Engine:** no opening comes twice in a match of `shashki arena`, so its margin is no longer too small. If there are too few, it
  says so before the first game. Pairs open with 10 random moves instead of 6, and `--skip N` goes on where a match of N pairs has
  stopped (#80).
- **Engine:** the network for endings is asked in every ending of up to five pieces, also when both sides weigh the same, as three
  men and a king do (#94).
- **Engine:** with endgame tables it no longer gives up lost endings at once, and it tries to win drawn ones. Against a perfect
  opponent it loses 0.7 half-moves sooner than it must, before 16, and of 300 drawn endings with more material it won 83
  against a weak one, before 22. The tables still choose the moves that hold and say the score (#79). A program that only
  asks for the score sets `Options::tables_alone`.
- **Engine:** a search with a limit of positions or time ends soon after it has found a win, instead of using all of it (#101).
- **Engine:** a program that asks about both sides of an ending in turn no longer waits while the hash table is emptied, 20 ms a
  move and more with 256 MB, and `go movetime` keeps its time there (#96).
- **Engine:** in a library, a search whose report sets the stop flag ends at once. Before, it could go on for 1,024 positions (#81).
- **Puzzles:** `puzzles` and `prove` refuse options that they do not know, 0 threads and negative minutes, where they used to go on
  without them. `rate` no longer makes an empty file when there is none, and `join` says when it begins a new collection (#106).
- **Puzzles:** `puzzles check` judges puzzles from anybody: one solution, no spare piece, hard, new, or why not (#141). A rating counts the solution up to
  the first zugzwang only. `join` works out all ratings itself and needs `--network`.
- **Explore:** with `play.py`, the estimates and the Puzzles page no longer wait until the computer has thought about its move.

## 29 December 2026

- **Prove:** more positions are proved, and sooner: with tables of six pieces 368 of 399 positions from games within ten seconds,
  321 before. The two proofs of a draw run side by side (#33, #77).

## 28 December 2026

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
