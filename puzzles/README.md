# Puzzles

Composes puzzles for Russian draughts. They need not look like a game: men may stand anywhere. White moves and wins, by a
strike that takes or locks every black piece, or by quiet moves until every move that Black has left loses.

`collection.jsonl` has the collection, one puzzle on each line, and `puzzles.json` the first 53 of them as the website
reads them. The other 3,563 come from one run of `farm.py` for 11 hours on Kaggle and from shorter trials. Solve them [online](https://shashki-champion-4.vercel.app/puzzles), or with
`python3 play/play.py` and the page `/puzzles`. That page also composes new strikes in the browser.

## What every puzzle guarantees

- **White wins** against every answer. Simple strikes are searched to the end. For quiet play, and for the side answers in
  hard strikes, there is a proof: a tree in which every answer of Black is met, and which ends in the endgame tables.
- **One solution**: at each step of the main line exactly one white move wins. For each other move the program proves
  that White does not win, by such a tree, or by a set of positions which Black never has to leave and in which nothing is
  lost. Puzzles without such a proof are dropped.
- **No spare pieces**: a piece that neither moves nor is taken goes if every move of the solution stays without it, and is
  still proved to be the only one that wins. A king becomes a man on the same condition. Pieces are tried one at a time, so two
  that could only go together may stay, and so may one that is spare only by a proof that was not found.

`check.rs` proves all this from the board and the moves, for the composers and once more, with nothing remembered, before a
puzzle joins the collection.

Where Black has several answers, the main line has the one that holds out longest, or, in quiet play, the one that asks
the most of White. In a hard strike it is the one that lets the strike go on; after others White may just have a won
ending. After the others White wins too, but perhaps in more than one way. "Wins" and "does not win" are exact; which
puzzle is *beautiful* is a formula, `beauty` in `src/compose.rs`.

## A line of the collection

| Field | |
|---|---|
| `id` | A number, as text. A new puzzle gets the next one when it joins the collection, and no number is given twice. Until then it has a name of six letters and digits |
| `fen`, `moves` | The position, White to move, and the main line, which begins and ends with White |
| `end` | `taken` or `locked`: nothing is left for Black. `zugzwang`: every move of Black loses, but if White had to move there he would not win |
| `answers` | For `zugzwang`: each move of Black with one that wins for White |
| `types` | What the solution shows |
| `rating` | About how strong a player has to be to find it |
| `white`, `black`, `kings`, `crowned`, `length` | Pieces of both sides, kings among them, men that become kings on the way, white moves |
| `proof` | Positions in the proofs that there is one solution |
| `family` | Puzzles with the same number are variations of one idea |
| `score` | Beauty |
| `best` | Only there if true: begins without a capture and with a choice, the sides differ by two pieces at most, and nothing like it was there before. It says nothing about difficulty or beauty |

## How it works

Strikes:

1. `compose.rs` begins with a finale: a last strike, or black men that cannot move.
2. `undo.rs` goes backwards: a black capture is undone by putting white pieces on its way, then the white move before it.
3. `solve.rs` checks that the longer solution is still the only one, and the engine looks for other wins.
4. Small random changes are tried too. The best of each kind (length, types, material) have children; a kind can only
   hold one puzzle, so one trick cannot take over. A strike that the collection has already costs points.

Hard strikes:

1. `compose.rs` makes simple ones for a few seconds, with another reward: the estimate of the rating, so many pieces that
   take part, and even forces. Pieces given away count up to six, because with more it is easy to raise the estimate.
2. `climb.rs` goes back from the best of them. It asks for less than `solve.rs` does: that every other answer of Black loses,
   not that a strike follows it. It also moves single pieces, which opens other ways back, and takes special care of the first
   move, which must not capture. `check.rs` proves the result.

Quiet play:

1. `zugzwang.rs` finds small zugzwangs in the endgame tables and lets them grow: Black loses because he has to move. Those
   that quiet play has used before come up again and again, and give little the next time. So the others come first.
2. `quiet.rs` goes back from there over quiet moves, captures and crownings, as long as no other white move wins and every
   other answer of Black loses. The most promising line goes back next, and each step is proved before the steps that
   come before it are tried. A line that is a puzzle on a full board gets much more time for its proof.
3. A puzzle does not begin with a capture, but most steps back on a full board are captures. So of those the ones come
   first before which White can have made a quiet move that gives something away, which the rules alone tell.
4. The composer looks for lines that are hard to find, and leaves those below 1,800 alone. `--network` tells that better.

Both:

1. `types.rs` reads from the solution which of 74 types it shows.
2. `proof.rs` proves it, by a proof-number search, and then goes over the proof with the rules and the tables only. For what
   it cannot prove, `refute.rs` makes some attempts of another kind.
3. `collection.rs` puts what is proved into families, by the strike, the moves and the boards at the start and at a quiet
   end, so that a hundred variations of one idea do not count as a hundred puzzles. A family has three at most, and one that
   comes to it has to show a type that those before it do not. Three at most have the same main strike, and the same white
   moves with other pieces around them are the same puzzle. No more than ten end on the same board, and none goes on for
   more than two moves against the last piece. (Family 6 is older than this rule and has four.)

## Types

Each type is a fact about squares and moves, with its definition in `types.rs`: how the strike is built (lure, take
away, clearing the way), how time is won (free tempo, counter-blow), quiet moves, black and white kings, the shape of
the strike and the end. A puzzle has several, on average about eight. Two need a solution that stops while Black can still
move, and come from quiet play alone: zugzwang finish and one against one. A zugzwang can also come in the middle of a strike:
after a quiet move that leaves Black a choice.

`fill.rs` shares out the time. A part of it goes to hard strikes, see below. A composer lives for a few seconds and works
for the type that has the fewest puzzles. In a life for strikes one that shows the type, or what comes one step before it,
is worth more and has more children. Then the composer begins again with nothing.

## Run

```
cargo build --release
target/release/puzzles fill --minutes 10 --threads 8 --floor 50 --out new.jsonl
target/release/puzzles fill --types "lock, quiet move + king given" --kings no --minutes 2 --out some.jsonl
target/release/puzzles fill --types "zugzwang" --network ../shashki/nets/champion.bin --minutes 10 --threads 8 --out zugzwang.jsonl
target/release/puzzles fill --hard 0.1 --quiet 0.9 --floor 10 --network ../shashki/nets/champion.bin --minutes 10 --threads 8 --out hard.jsonl
target/release/puzzles rate new.jsonl --network ../shashki/nets/champion.bin
target/release/puzzles check new.jsonl --collection collection.jsonl --network ../shashki/nets/champion.bin --out good.jsonl
target/release/puzzles join collection.jsonl new.jsonl --floor 50 --ceiling 500 --network ../shashki/nets/champion.bin
target/release/puzzles solve "W:Wb4,g5,f6,h6:Bb2,d2,d4,e5,b6,d6,f8"
target/release/puzzles solve "W:Wb2,e5:Bb4,h6" e5-f6 h6-g5 f6:h4 b4-a3 b2-c3 a3-b2 c3:a1
cargo test --release
```

`fill` writes each puzzle as soon as it is proved, and goes on from a file that is there. `--floor` is how many families
each type should have; a puzzle is kept if it shows the type that was asked for or one below the floor. Puzzles of three
moves are held at 15%, also if their type was asked for. A *hard* puzzle has a rating of 2100, 12 pieces, and sides that
differ by two at most. It is kept also if there is enough of its types, so a low floor leaves out easy ones only. `--hard`
is the share of the lives of composers for hard strikes: a fifth without `--types`, and with it nothing. These keep hard
puzzles only. `--quiet` is the share of the other lives for quiet play: half without `--types`, and with it nothing, half
or all, as some or all of the types need it. In `--types` a comma separates wishes, and a plus joins types that one puzzle
has to have together. At the end it lists how many families each type has and, in brackets, how many lives were spent on
it. The same seed with one thread composes the same puzzles in the same order from the same files, and only the clock decides
where it stops. The zugzwangs that quiet play has used are in a file beside the other, with `.roots` after its name, so that
`fill` begins with others when it goes on. With those of 1,260 gardens in it, quiet play found 90 puzzles that the collection
did not have, and 45 without it (20 seeds, 27 minutes each way). If the file is lost, only time is lost with it.

`check` judges puzzles from anybody. It needs only the position and the moves, and believes nothing else in the file:

```
{"fen":"W:Wa1,c1,...","moves":["g3-f4","e5:g3",...],"by":"octocat","source":"program","found":"a note"}
```

`by` (a name on GitHub), `source` (`program` or `person`) and `found` may be left out. The lines of `fill`, `harden` and the
collection can be read, too. For each puzzle it says whether there is one solution without a spare piece, whether it is hard, and
whether it is new, and why not:

```
new.jsonl:1  W:Wa1,c1,e1,g1,a3,g3,c5,g5:Bb2,f2,h2,c3,e3,b4,a5,e5,d6,e7
one solution   yes, proved with 6383 positions
spare pieces   none
hard           yes: rating 2251, and move 2 is not found within 100000 positions
new            no: the same as 53
```

- **Spare** is a piece without which the solution stays and is still proved, also one that is only taken along with others, and a king
  that could be a man. The smaller position comes with it.
- **Hard** is a rating of 2,100, 12 pieces, sides that differ by two at most, and one white move for which champion 6 needs more
  than 1,000 positions, without tables: until it wants to play the move and does not change its mind up to 100,000. Both count
  up to the first zugzwang.
- **New** is explained below. A puzzle that is there already, shifted, mirrored, or from a later move on, is not. If it only comes
  after some moves of this one, the longer puzzle may be better, so a person should look.

New means that `join` would find a place for it, next to the collection and to the good ones before it in the files. `--out` writes
what is good in all of these. The status is 0 if that is everything, and 1 if not. The engine looks at 400 million
positions at most for the proof and the rating of a puzzle, twice what any here needs, and at as many again for spare pieces. With the same tables the answers are the same, with any number of
threads. `--accepted` names a file or a folder with offers that people have accepted and that are not in the collection yet: they
keep others away, too. `--by` and `--source` are written into the lines that do not have them. **To send puzzles of your own, see
[offers](offers/README.md)**.

`join` takes from such files, and from offers, what the collection misses. An offer keeps its `by`, and each one that is left out
is named with the reason. First come all hard puzzles that find a place. Then every type gets
its floor of families, the rarest type first, and others follow until their types have reached the ceiling. The more
difficult and beautiful ones choose first. Every puzzle that is taken is proved again, and one without a proof, or with a
spare piece, is named and left out. It works out all ratings itself, so it needs `--network`. The collection only grows, and
what is in it stays as it is. One program at a time can write to a file.

`solve` looks for the solution of a position and proves it: a strike or, with endgame tables, quiet play until a zugzwang.
With tables of six pieces it solves all 3,616 puzzles here, most in less than a tenth of a second and the slowest in six.
With tables of four pieces it solved 153 of 181 (every twentieth puzzle): 139 of 145 strikes and 14 of 36 that end in
zugzwang. Moves after the position are taken for the solution, and only proved. A line without a proof is no more than a
guess, and it says so. Where nothing is found there may be a solution all the same. Of 300 boards from games nine in ten had
an answer within five seconds, and the slowest took 27.

The `rating` comes from the first look of champion 6 at every move, the pieces given and the answers that Black has
(`rating.rs`). On 170 puzzles that people had rated by solving them it was wrong by 260 points on average, so take it as
a rough order. It counts the solution up to the first zugzwang only: the solver has seen everything then, and the line could
go on for as long as one likes. The puzzles up to number 3,616 are older than this rule: 145 of the 431 that count as hard would
have less than 2,100 by it, and keep the rating they have. Without `--network` the field is missing, and `rate` adds it.

`harden` starts from puzzles in files and makes them harder for an engine instead of more beautiful. It counts the
positions that the engine has to look at before it sees the win, the least of two evaluations. A piece may then stay
because it makes the puzzle harder.

```
target/release/puzzles harden collection.jsonl --minutes 10 --threads 16 --pieces 16 --network ../shashki/nets/champion.bin --out hardest.jsonl
```

That number depends on the engine's settings. Over 20 settings the median was 800,000 positions for puzzle 53, the hardest
of the first 53, 270,000 for puzzle 52, and between 300 and 15,000 for the others measured. It says nothing certain about
people, and nobody can know whether a harder puzzle exists.

`prove` asks the same question about any position, for both sides: a win or a loss from the tables or from a search that
ends on them, or a draw, when `refute.rs` proves that White cannot win and that Black cannot. A draw is checked once
more without the engine; a win or a loss from the search is not. Every answer names its `source`. It answers `unknown`
when its time is up. Of the game before, only the plies without a capture or a man's move are counted, from the counter
in the FEN, and no other drawing rule: `W:WKd2,Kd4,Kf6:BKc7:28` is a draw from the tables, and a win without the `:28`.
A draw with the source `proof` holds whatever came before.

```
printf 'W:Wb4,a5,h6,Kf8:Bd4,Kf4,Kg5,a7\n' > positions.txt
target/release/prove positions.txt --ms 10000 --network ../shashki/nets/champion.bin
```

Another `--seed` gives other puzzles. `--pieces` is the least number of pieces; crowded boards are harder to solve and
to compose. Most puzzles that `fill` finds are easy ones. With the options for hard ones above, `--hard 0.1 --quiet 0.9
--floor 10`, 37 of 287 were hard (seeds 301 and 302, 8 processor minutes in all, 13 and 24 of them), and `join` took 35
of 241. Without these options it was 8 of 1,228. Of the 35, 28 end in zugzwang and 7 are strikes. The rating says more
than an engine confirms: at 1,000 positions the engine misses the first move in about a quarter of them, and in more
than half of the players' puzzles with such ratings. Without `--network` the rating is estimated with the hand-written
evaluation. Rare types come seldom in a run of minutes, or not at all: a Turkish strike, three men crowned, a fork, an
arch and a long row of gifts.

Endgame tables (see [shashki](../shashki)) are taken from `../shashki/db`. In the same time `fill` proved 581 strikes with
tables of six pieces, 393 with four pieces and 77 without tables (6 threads, three runs of 20 seconds each, on a busy
laptop). Quiet play and hard strikes need tables of four pieces at least, and those of six give more.

`farm/farm.py` runs `fill` for hours as a private job on Kaggle. It goes on from what the session before has written, and
`join` takes the puzzles into the collection. Five of six shifts look for hard puzzles, the sixth for all types.
