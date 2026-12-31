# The bots of the website

`BOTS` in [src/lib.rs](src/lib.rs) says what they are made of, [bots.mjs](bots.mjs) what people read. All run in the same module as the
front page: one thread, a 4 MiB hash, no endgame tables, and one of the moves of `book.json` where the position is in it.

| Bot | Judges a position by | Positions a move | Learned from | Endgames by principle | Processor time a move, mean / most |
|---|---|---:|---:|---|---:|
| Beginner | rules written by hand | 60 | nothing | no | 6 / 26 ms |
| Learner | the same rules | 600 | nothing | no | 6 / 21 ms |
| Handmade | the same rules | 25,000 | nothing | no | 9 / 24 ms |
| Champion 1 | a network 128 wide | 25,000 | 14 million positions | no | 11 / 27 ms |
| Champion 2 | a network 256 wide | 25,000 | 46 million | no | 13 / 29 ms |
| Champion 3 | a network 256 wide | 25,000 | 150 million | no | 14 / 31 ms |
| Champion 4 | a network 256 wide | 25,000 | 152 million, half of the loss from positions inside the search | no | 14 / 41 ms |
| Champion 5+ | the front page's network of 22 December: 256 wide and 4 small layers | 100,000 | 302 million, then endings | yes | 86 / 143 ms |
| Champion 6.1 | the front page's network: 512 wide and 4 small layers, and a second one for endings | 100,000 on average | 3.6 billion, then endings and how long lost ones last | yes | 142 / 351 ms |

* Champion 6.1 takes more positions for a move in doubt, up to 220,000, and fewer for a clear one. In an ending of up to five pieces both
  sides ask a second network, which says how long the win takes; with six only the weaker side does.
* The Beginner plays a random move one time in six, but only where nothing has to be taken.
* The principles for endings (three kings against one, for example) were written after champion 5. Without them the older bots
  let some won endings slip.
* Champions 5+ and 6.1 keep to their 100,000 positions in endings, where the front page looks at up to 3.2 million.
* A bot with only one possible move plays it without a search.

Whoever plays a bot or watches two can ask for about one second a move, or two, instead of the usual time. The Beginner and the Learner
stay as they are.

| Bot | Positions in about 1 s | in about 2 s |
|---|---:|---:|
| Handmade | 4,800,000 | 9,600,000 |
| Champion 1 | 3,300,000 | 6,600,000 |
| Champions 2 to 4 | 2,900,000 | 5,800,000 |
| Champion 5+ | 1,500,000 | 3,000,000 |
| Champion 6.1, with a second look | 1,050,000 | 2,100,000 |

That is the average on the server over positions from whole games, which takes about 1.45 times as long as the laptop. Champion 6.1 needs a
third of it for a clear move. Twice the time is the end for all: then the best move so far is played.

Times are from a busy laptop (Node 26), those of champion 6.1 from champion 6, whose networks have the same size, over 40 positions: openings, middlegames, endings and boards full of kings. The first move after
the module is loaded takes about twice as long.

A few games to see that the order is right, from random openings of the table, both colours each. They are too few to measure
strength, and champions 2 and 3 cannot be told apart by them. Longer matches between the networks are in the [README](../../README.md).

| | won | drawn | lost |
|---|---:|---:|---:|
| Learner against Beginner | 39 | 1 | 0 |
| Handmade against Beginner | 20 | 0 | 0 |
| Handmade against Learner | 35 | 5 | 0 |
| Champion 1 against Handmade | 20 | 18 | 2 |
| Champion 2 against Champion 1 | 12 | 21 | 7 |
| Champion 3 against Champion 2 | 5 | 29 | 6 |
| Champion 4 against Champion 3 | 11 | 27 | 2 |
| Champion 4 against Champion 1 | 18 | 20 | 2 |
| Champion 4 against Handmade | 33 | 7 | 0 |
| Champion 5+ against Champion 4 | 14 | 10 | 0 |
| Champion 5+ against Handmade | 11 | 1 | 0 |

The networks are not in the repository. The build expects them as `shashki/nets/bots/champion1.bin` to `champion4.bin` and compares
them with the hashes in [release.json](release.json). `node play/wasm/check-bots.mjs` tests the bots after the build.
