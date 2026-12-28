# Won endings: what the research found

On 28 December 2026 AI agents worked on one question: how does the engine win a won ending as fast as it can be won? This page says what
helped, what did not, and why. The rules of the loop are in [program.md](program.md), every experiment is in [results.tsv](results.tsv),
and the diary with more numbers is in [notes.md](../notes.md). The results as a chart are on the
[main page](../../README.md#a-won-ending-is-not-over-either).

The measure is the number of half-moves above the shortest win against a perfect opponent, and 60 for a win given away. "±" is a 95%
margin.

## What helped

By what the engine loses without it, at 25,000 positions a move:

| | Half-moves |
|---|---:|
| **It remembers.** What the search found out about a position is kept from move to move | 0.61&nbsp;±&nbsp;0.15 |
| **It learns in the game.** If a win does not come nearer, the network was wrong about it, and so it is about every position with the hunted king and the men on the same squares | 0.49&nbsp;±&nbsp;0.17 |
| **A mirror image is the same position**, as long as there are only kings | 0.35&nbsp;±&nbsp;0.08 |
| **Three kings trust the network**, no longer Petrov's steps | 0.30&nbsp;±&nbsp;0.03 |
| **The last half-move asks the hash table first** | 0.23&nbsp;±&nbsp;0.10 |

All of them serve one change: the second network now also guides the side that wins.

## Why that had failed before

It had been tried for champion 6: the winner was quicker with the network, but gave away 4 of 120 wins instead of 1. The network was not
the reason. At every move the winner went to the position that looked nearest to the end, and so to the network's largest error, where it
said "31 to go" again and again. Memory cures that, so an engine has to be kept for the whole game.

The website makes a new engine for every move, so the first two rows of the table work there only within one search. With its own code:

| Level of the website | Won endings | Half-moves above the shortest win | Wins given away |
|---|---:|---:|---:|
| 25,000 positions | 707 | 5.88 ± 0.80 → **2.54 ± 0.48** | 13 → **6** |
| 100,000 and more | 143 | 1.29 ± 0.59 → **0.11 ± 0.08** | 0 → 0 |

## The rule that passed the exam and was wrong

"With four pieces, catch at once" is true of all but 115 of 3.9 million quiet positions with White to move. The first version of that rule
left out the exception: a single king with men on h4, g5 and h6 mostly cannot win while the lone king holds the main road. Leaving it out
had changed nothing in the exam, which ends at five pieces. Another agent, told to refute the result, looked at six pieces, at 406 won
positions in which a move into that set-up was possible. The engine threw away 90 of them, and 1 before the change. Now it is 1 again.

So a principle also needs the count over all solved boards, and its exceptions, before it is called done.

## What did not get better

- **Six pieces.** Of 368 hard won endings 164 were not won before and 169 are not won now, at 25,000 positions a move.
- **Lost endings** are defended as well as before, not better.
- **Time.** A search takes about 7% more work in endings.
- **Whole games.** The match of the pull request, 1,784 games at 20 ms a move, came out level at −0.8 ± 3.5 Elo. But in it the second
  network guided only the weaker side, so it says nothing about the main change.

Of the 32 experiments that the agents judged, 21 were thrown away. They also tried about 350 settings on the way, which are not in the log.
That many tries find false winners, so the numbers on the main page are from starts that were not used to choose anything.
