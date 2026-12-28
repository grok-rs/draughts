import Shashki.Geometry
/-!
Reads positions with the moves the Rust engine generates for them, and checks every line against
`legalMoves`. This is what ties the theorems, which are about Lean definitions, to the program.

A line is `white black kings side: move move …`, all decimal, side 0 for White; a move is the
engine's 64-bit number without bit 43.
-/
open Shashki Shashki.Bits

def boardOf (white black kings : Nat) : Board := fun s =>
  if darkSquares.contains s then
    let i := index s
    if white.testBit i then some ⟨.white, kings.testBit i⟩
    else if black.testBit i then some ⟨.black, kings.testBit i⟩
    else none
  else none

def number (m : Move) : Nat :=
  m.taken.foldl (fun n s => n ||| 1 <<< index s) 0 ||| index m.src <<< 32 ||| index m.dst <<< 37 |||
    (if m.king then 1 <<< 42 else 0)

def unique (l : List Nat) : List Nat := (l.mergeSort (· ≤ ·)).eraseReps

def perft : Nat → Board → Color → Nat
  | 0, _, _ => 1
  | n + 1, b, c =>
    let other := if c = .white then .black else .white
    let moves := legalMoves b c
    let moves := moves.foldl (fun l m => if l.any (number · == number m) then l else m :: l) []
    (moves.map fun m =>
      let next := play b c m
      -- Squares looked up once: a chain of closures would be evaluated again and again.
      let cells := darkSquares.filterMap fun s => (next s).map fun p => (s, p)
      perft n (fun s => cells.lookup s) other).sum

def main (args : List String) : IO UInt32 := do
  let counts := (List.range 6).map fun n => perft n start .white
  IO.println s!"moves from the start, by depth: {counts}"
  let lines ← IO.FS.lines args.head!
  if lines.isEmpty then
    IO.println "no positions"
    return 1
  let mut moves := 0
  let mut captures := 0
  for line in lines do
    match line.splitOn ":" with
    | [position, list] =>
      let numbers (s : String) := (s.splitOn " ").filterMap String.toNat?
      let [w, b, k, side] := numbers position | IO.println s!"cannot read {line}"; return 1
      let legal := legalMoves (boardOf w b k) (if side = 0 then .white else .black)
      let expected := unique (legal.map number)
      let found := unique (numbers list)
      if expected ≠ found then
        IO.println s!"DIFFERENT: {position}\n rules  {expected}\n engine {found}"
        return 1
      moves := moves + found.length
      if legal.any (!·.taken.isEmpty) then captures := captures + 1
    | _ => IO.println s!"cannot read {line}"; return 1
  IO.println s!"{lines.size} positions agree, {captures} of them with captures, {moves} moves"
  return 0
