/-!
# The rules of Russian draughts

Written from https://ru.wikipedia.org/wiki/Русские_шашки, section «Правила игры», on plain
coordinates. Nothing here knows about the engine. The quoted sentences are the specification.
-/
namespace Shashki

inductive Color | white | black
  deriving DecidableEq, Repr

structure Piece where
  color : Color
  king : Bool
  deriving DecidableEq, Repr

/-- File and rank from 0 (a, 1) to 7 (h, 8). -/
abbrev Square := Nat × Nat

/-- What stands where; `none` is an empty square. -/
abbrev Board := Square → Option Piece

inductive Dir | upLeft | upRight | downRight | downLeft
  deriving DecidableEq, Repr

def Dir.all : List Dir := [.upLeft, .upRight, .downRight, .downLeft]

/-- One diagonal step, if it stays on the board. -/
def step : Dir → Square → Option Square
  | .upLeft, (f, r) => if 0 < f ∧ r < 7 then some (f - 1, r + 1) else none
  | .upRight, (f, r) => if f < 7 ∧ r < 7 then some (f + 1, r + 1) else none
  | .downRight, (f, r) => if f < 7 ∧ 0 < r then some (f + 1, r - 1) else none
  | .downLeft, (f, r) => if 0 < f ∧ 0 < r then some (f - 1, r - 1) else none

/-- «слева от играющего находилось тёмное угловое поле»: a1 is dark. -/
def darkSquares : List Square :=
  (List.range 8).flatMap fun r => (List.range 8).filterMap fun f => if (f + r) % 2 = 0 then some (f, r) else none

/-- «Простая шашка ходит по диагонали вперёд на одну клетку.» -/
def forward : Color → List Dir
  | .white => [.upLeft, .upRight]
  | .black => [.downRight, .downLeft]

/-- «последнего (восьмого от себя) горизонтального ряда» -/
def lastRank : Color → Nat
  | .white => 7
  | .black => 0

/-- The empty squares from `s` on in one direction, up to the first piece. -/
def slide (b : Board) (d : Dir) : Nat → Square → List Square
  | 0, _ => []
  | n + 1, s =>
    match step d s with
    | some t => if b t = none then t :: slide b d n t else []
    | none => []

structure Move where
  src : Square
  dst : Square
  /-- Captured pieces, the last one first. -/
  taken : List Square
  king : Bool
  deriving DecidableEq, Repr

def quietMoves (b : Board) (s : Square) (p : Piece) : List Move :=
  if p.king then
    -- «Дамка ходит по диагонали на любое свободное поле как вперёд, так и назад, но не может
    -- перескакивать свои шашки или дамки.»
    Dir.all.flatMap fun d => (slide b d 7 s).map fun t => ⟨s, t, [], true⟩
  else
    (forward p.color).flatMap fun d =>
      ((slide b d 1 s).map fun t => ⟨s, t, [], t.2 = lastRank p.color⟩)

/-- One jump from `s` in direction `d`: the victim, and the squares to land on. A man needs the
victim next to it and lands right behind it; a king needs neither. Pieces already taken are still
on the board and cannot be taken again («турецкий удар»), so they block. -/
def jump (b : Board) (c : Color) (king : Bool) (taken : List Square) (s : Square) (d : Dir) :
    Option (Square × List Square) :=
  let before := if king then slide b d 7 s else []
  match step d (before.getLast?.getD s) with
  | none => none
  | some v =>
    match b v with
    | none => none
    | some q =>
      if q.color = c ∨ v ∈ taken then none
      else
        match slide b d (if king then 7 else 1) v with
        | [] => none
        | l :: ls => some (v, l :: ls)

def canJump (b : Board) (c : Color) (king : Bool) (taken : List Square) (s : Square) : Bool :=
  Dir.all.any fun d => (jump b c king taken s d).isSome

/-- «Если есть возможность продолжить взятие …, то это взятие продолжается, пока бьющая шашка не
достигнет положения, из которого бой невозможен.» «должна бить до тех пор, пока это возможно»:
where some landing squares allow going on, one of those has to be chosen. «При бое через дамочное
поле простая шашка превращается в дамку и продолжает бой по правилам дамки.»

`b` is the board without the moving piece. `fuel` bounds the number of jumps. A side has at
most twelve pieces and each is taken once (`taken_once`), so thirteen calls always suffice. -/
def captures (b : Board) (c : Color) (src : Square) : Nat → Bool → List Square → Square → List Move
  | 0, _, _, _ => []
  | fuel + 1, king, taken, s =>
    if canJump b c king taken s then
      Dir.all.flatMap fun d =>
        match jump b c king taken s d with
        | none => []
        | some (v, landings) =>
          let crowned (t : Square) : Bool := king || t.2 = lastRank c
          let on := landings.filter fun t => canJump b c (crowned t) (v :: taken) t
          (if on = [] then landings else on).flatMap fun t => captures b c src fuel (crowned t) (v :: taken) t
    else if taken = [] then [] else [⟨src, s, taken, king⟩]

def lift (b : Board) (s : Square) : Board := fun t => if t = s then none else b t

def captureMoves (b : Board) (s : Square) (p : Piece) : List Move :=
  captures (lift b s) p.color s 13 p.king [] s

def ownMovesOn (gen : Board → Square → Piece → List Move) (b : Board) (c : Color) (squares : List Square) :
    List Move :=
  squares.flatMap fun s =>
    match b s with
    | some p => if p.color = c then gen b s p else []
    | none => []

def ownMoves (gen : Board → Square → Piece → List Move) (b : Board) (c : Color) : List Move :=
  ownMovesOn gen b c darkSquares

/-- «Взятие обязательно.» «При нескольких вариантах взятия … игрок выбирает вариант взятия по
своему усмотрению.» -/
def legalMoves (b : Board) (c : Color) : List Move :=
  match ownMoves captureMoves b c with
  | [] => ownMoves quietMoves b c
  | m :: ms => m :: ms

/-- «Побитые шашки и дамки снимаются только после завершения хода.» -/
def play (b : Board) (c : Color) (m : Move) : Board := fun t =>
  if t = m.dst then some ⟨c, m.king⟩
  else if t = m.src ∨ t ∈ m.taken then none
  else b t

/-- «если у одного из соперников побиты все шашки»; «не имеет возможности сделать ход, когда пришла
его очередь». The first is a case of the second. -/
def hasLost (b : Board) (c : Color) : Bool := (legalMoves b c).isEmpty

def start : Board := fun (f, r) =>
  if (f + r) % 2 ≠ 0 then none
  else if r < 3 then some ⟨.white, false⟩
  else if 5 ≤ r ∧ r < 8 then some ⟨.black, false⟩
  else none

end Shashki
