import Shashki.Geometry
/-! A certificate is a closed set of states. At our nodes we keep one
successor, at opposing nodes we must keep every successor. Ignoring early
draws is conservative for non-loss: they can only shorten a safe play. -/
namespace Survival
open Shashki Shashki.Bits

deriving instance Hashable for Shashki.Color
structure State where
  w : Nat
  b : Nat
  k : Nat
  turn : Color
  deriving DecidableEq, Hashable, Repr

def board (p : State) : Board := fun s =>
  if darkSquares.contains s then
    let i := index s
    if p.w.testBit i then some ⟨.white,p.k.testBit i⟩
    else if p.b.testBit i then some ⟨.black,p.k.testBit i⟩
    else none
  else none

def after (p : State) (m : Move) : State :=
  let next := play (board p) p.turn m
  darkSquares.foldl (fun a s =>
    let bit := 1 <<< index s
    match next s with
    | none => a
    | some q => {w := if q.color == .white then a.w ||| bit else a.w
                 b := if q.color == .black then a.b ||| bit else a.b
                 k := if q.king then a.k ||| bit else a.k
                 turn := a.turn}) (⟨0,0,0,if p.turn == .white then .black else .white⟩ : State)

def children (p : State) := (legalMoves (board p) p.turn).map (after p)

def closed (us : Color) (inside : State → Bool) (p : State) :=
  if p.turn = us then (children p).any inside else (children p).all inside

def Safe (us : Color) : Nat → State → Prop
| 0, _ => True
| n+1, p => if p.turn = us then ∃ q ∈ children p, Safe us n q
            else ∀ q ∈ children p, Safe us n q

theorem sound (us : Color) (inside : State → Bool)
    (ok : ∀ p, inside p = true → closed us inside p = true) :
    ∀ n p, inside p = true → Safe us n p := by
  intro n
  induction n with
  | zero => intro p _; trivial
  | succ n ih =>
    intro p hp
    have h := ok p hp
    unfold closed at h
    rw [Safe]
    split
    · next eq =>
      rw [ite_eq_left eq, List.any_eq_true] at h
      obtain ⟨q,hq,hmem⟩ := h
      exact ⟨q,hq,ih q hmem⟩
    · next ne =>
      rw [ite_eq_right ne, List.all_eq_true] at h
      exact fun q hq => ih q (h q hq)

-- A win certificate has a strict decreasing rank. Limit this version
-- to four plies from a fresh setup, before any repetition or move limit.
def wins (us : Color) : Nat → State → Bool
| 0, p => p.turn != us && (children p).isEmpty
| n+1, p => closed us (wins us n) p

end Survival
