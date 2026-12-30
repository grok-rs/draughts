# Russian draughts on the board

Audit against the [IDF rules](https://idf64.org/rules-of-the-game/) on 19 December 2026.
The automatic profile is for untimed games. Free placement and odds change the start by agreement.
Neither is an assertion that a position is reachable from the standard start.

| Articles | Implementation and evidence | Remaining boundary |
|---|---|---|
| 1 | Two players, alternating colours | Player definitions are descriptive |
| 2.1–2.2 | Lean Geometry, Rules.start and Link.starts_agree, Verus starts, browser orientation | Physical board dimensions and equipment are external |
| 3.1–3.3, 3.5–3.8 | Board and move generation, Lean Rules and Link, Verus movegen and board, Rust rules tests | The controller chooses the side for custom starts |
| 3.4, 3.9–3.13 | A complete legal move commits when selected | No physical touch-move, hand or adjustment procedure |
| 4.1–4.15 | Men capture in either direction. Flying kings must continue where possible. Captured men block until completion. Promotion changes a continuing capture immediately. Choices need not maximize victims. Lean RulesProofs and Link, Verus movegen, Rust rules tests | The physical gestures and order of lifting pieces do not occur on a digital board |
| 4.16 | Brazilian differences excluded | Separate variant |
| 5.1–5.9 including 5.4.1–17 | Illegal actions are rejected by generated move lists and parsing. Undo is a practice tool | No arbiter, penalties, acceptance of irregular moves or tournament correction procedure |
| 6.1.2–3 | No legal move loses, including elimination. Lean hasLost and Results.blocked, Rust result | Resignation, refusal and agreement in 6.1.1/4, 6.2 and 7.2.1 are player or arbiter actions |
| 7.2.2 | Continue until an objective termination condition | No general decision procedure for dead positions |
| 7.2.3 | Count identical pieces, crowns and side three times, ignoring clocks. Lean third, Verus verdict | Search can independently evaluate a cycle conservatively |
| 7.2.4 | Count the stronger side's turns with at least three kings against one king, on the long diagonal too. Verus verdict | Three kings and a man count as three kings |
| 7.2.5 | Thirty consecutive plies of kings only with no capture. Lean fifteenPairs, Verus verdict and fifteen_moves_of_kings | Earlier table format represents only this clock |
| 7.2.6 | With kings on both sides, 60 plies for four/five pieces, 120 for six/seven. Capture or promotion resets. Verus verdict, Lean reset | Assumes a move for each player per full move |
| 7.2.7–8 | Five moves for the stronger side in the listed endings. Long diagonal a1–h8 for three vs one. Verus verdict, Lean fiveMoves | Every forced capture allowing immediate recapture of the lone king counts as a winning position. Lean takes this observation as input. More distant wins may still require an arbiter. The five-move window restarts if the relation breaks, and with every capture: 7.2.7 and 7.2.8 each have their own five moves, and the count of 7.2.4 begins with the correlation of forces. The [Russian rules of 2022](https://pravo.ppt.ru/pravila/264594) say so for endings of two and three pieces, 6.1.8.6: five moves in which nothing was taken |
| 7.2.9–10 | Regulation draw classification | Special sudden-death clock and obvious-win exceptions excluded |
| 8.1–8.5 | Algebraic coordinates, hyphens, colons, intermediate capture landings. Rust notation tests. Abbreviated IDF table tokens are expanded by the importer | The order of the landing squares is proved (`Paths.lean`, `paths.rs`). Permissive input grammar, no proof of parsing |
| 9 | Records moves and captures | No automatic annotation of move quality |
| 10 and rapid/blitz 1–7 | Arena supports fixed time and increment | No tournament clock certification, tie breaks, flags, claims or referee |

## Verification boundary

The Lean safety theorem quantifies over all finite play lengths on the encoded board.
A safety certificate contains a root and a closed set of states. No move by the opponent can escape
that set, and the protected player has at least one legal continuation at every one of their turns.
A premature draw cannot spoil non-loss. The verifier ignores table scores and neural evaluations.
Short wins/losses use exhaustive four-ply minimax from a fresh setup, before a draw clock can expire.
Input validation and conversion from FEN, executable I/O and the compiled hash-set iteration remain
trusted. The current proofs do not verify search, the network, endgame files, all Rust history
reconstruction, or the equivalence of the entire web application to IDF tournament procedure.

Run `lake build Shashki cert` from this directory, then run the Verus checker as described in README.md.
The checker lists unverified functions explicitly. The search orders and evaluates moves using the old
tables after checking current deadlines. No table score can by itself end a browser or arena game.
