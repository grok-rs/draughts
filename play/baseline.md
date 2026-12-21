# Champion 4 handicap baseline, 19 December 2026

Both sides used g0003-a12-v1, one search thread and six-piece tables. The engine giving odds had 0 wins, 1 draw and 2,399 losses. The two slower columns show one replay per square using its first losing seed. W, D and L refer to the engine playing a man down. These games predate the additional search-path draw checks.

Engine SHA-256 `33365569fabad94bd38a04242f52f61be711d71101c0c9072ea4625cfb3752c5`

| Removed | 20 ms W/D/L | 100 ms | 1 second | Survival at 100k states |
|---|---|---|---|---|
| a1 | 0/0/100 | L | L | Unresolved |
| c1 | 0/0/100 | L | L | Unresolved |
| e1 | 0/0/100 | L | L | Unresolved |
| g1 | 0/0/100 | L | L | Unresolved |
| b2 | 0/0/100 | L | L | Unresolved |
| d2 | 0/0/100 | L | L | Unresolved |
| f2 | 0/0/100 | L | L | Unresolved |
| h2 | 0/0/100 | L | L | Unresolved |
| a3 | 0/0/100 | L | L | Unresolved |
| c3 | 0/0/100 | L | L | Unresolved |
| e3 | 0/0/100 | L | L | Unresolved |
| g3 | 0/0/100 | L | L | Unresolved |
| b6 | 0/0/100 | L | L | Unresolved |
| d6 | 0/0/100 | L | L | Unresolved |
| f6 | 0/0/100 | L | L | Unresolved |
| h6 | 0/1/99 | L | L | Unresolved |
| a7 | 0/0/100 | L | L | Unresolved |
| c7 | 0/0/100 | L | L | Unresolved |
| e7 | 0/0/100 | L | L | Unresolved |
| g7 | 0/0/100 | L | L | Unresolved |
| b8 | 0/0/100 | L | L | Unresolved |
| d8 | 0/0/100 | L | L | Unresolved |
| f8 | 0/0/100 | L | L | Unresolved |
| h8 | 0/0/100 | L | L | Unresolved |

## Handicap pilot v1 against champion 4

The pilot played a man down for 100 seeds on each of 24 squares. After reviewing
the final positions, its score was **0 wins, 3 draws and 2,397 losses**. Each of
the other 21 squares had 100 losses. The same 24 baseline losing seeds also
produced 24 pilot losses at 100 ms and 24 at one second.

| Removed | Reviewed 20 ms W/D/L | Drawing seed |
|---|---|---|
| e3 | 0/1/99 | 86 |
| f6 | 0/1/99 | 85 |
| h6 | 0/1/99 | 72 |

The original run logged five draws. Two (g7 seed 72 and f6 seed 94) ended at
`B:Wa1,Kc3,Kb8:BKg7`. The fifth move had achieved a win. The only continuation
is `g7:b2 a1:c3`. The corrected adjudicator allows those captures. The reviewed
score includes these forced continuations, without rerunning the earlier search.
The Lean checker confirmed survival from each remaining drawn final board
and the baseline drawn board. This says nothing about survival from move one.

The engine builds differ in draw handling during search. The pilot also used
continuations from earlier losses in training. These results do not establish
a strength improvement or independent generalization.

Pilot network SHA-256 `1d9dcfb22c5083b1b5589b5a6a83e9fcbd6e891c2c1d8829643b51215ab0f0ca`

Pilot run engine SHA-256 `9fe9cef1080a0f42bfb1bdaf53c7fca484536ad5a3599ea740d19f65343203d5`

## Defensive review of champion 4

The reference run contained 2,399 losses. We examined 39,346 non-forced
decisions, stopping in each game at the first qualifying improvement. At each
decision a fresh 5,000-node and 50,000-node search proposed moves. When the
deeper choice differed from play, both continuations received 200,000 nodes
each. A gap of 50 evaluation points qualified. Decisive scores use ±10,000
for comparison. These are search estimates.

In 1,522 games the first qualifying alternative scored better, typically at
ply 30 (median). In 812 of those the 5,000-node move differed from the deeper
choice. All 1,522 alternatives still scored below −50. Later opportunities
were not examined after the first hit. The other 877 games had no qualifying
hit. Pattern tags overlap and do not establish causality. Opposition was present
in 1,237, a central destination in 585, a possible exchange in 328, kings in 47,
a capture choice in 26, a possible bind in 18 and a promotion race in 7.

As a separate check, the first live board with at most six pieces was
restarted with fresh history and a 10,000-state budget. The Lean checker
confirmed 398 forced losses within four plies. Another 1,394 were unresolved,
and 607 games ended before reaching a live six-piece board. No initial
handicap position is classified by this test.

## Table-free website comparison, 20 December 2026

Both networks played 100 seeds for each removed man against fixed #4. The
native engine had no tables or opening book, one thread, 16 MiB hash and
20 ms per move. The reference split its opening budget across alternatives.
Each column counts draws out of 100. Every remaining game was a loss for
the side giving odds. Both sets have 2,400 unique square and seed pairs.
Timed search can differ across runs. These are observed game outcomes under
the local adjudication profile, with no mathematical claim from the start.

| Removed | #4 | #5 distilled |
|---|---:|---:|
| a1 | 5 | 5 |
| c1 | 2 | 4 |
| e1 | 2 | 4 |
| g1 | 2 | 4 |
| b2 | 2 | 3 |
| d2 | 8 | 9 |
| f2 | 1 | 6 |
| h2 | 5 | 4 |
| a3 | 5 | 10 |
| c3 | 3 | 6 |
| e3 | 6 | 7 |
| g3 | 7 | 10 |
| b6 | 7 | 2 |
| d6 | 7 | 6 |
| f6 | 6 | 12 |
| h6 | 6 | 7 |
| a7 | 2 | 14 |
| c7 | 3 | 6 |
| e7 | 2 | 5 |
| g7 | 4 | 4 |
| b8 | 1 | 2 |
| d8 | 0 | 4 |
| f8 | 2 | 4 |
| h8 | 2 | 3 |
| Total | 90 | 141 |

The distilled model scored 0/141/2259 against 0/90/2310 for #4.
Native engine SHA-256 `463e7ef40b881a7817e4da5e1b15d40b08b6be5c8327c5396b5656e718dc6ca4`.
