import Shashki.Survival
namespace Survival

/-- Scores are absent. These are observations from a completed legal move.
The counter for three kings overlaps the one for the long diagonal. -/
structure Clocks where
  quiet : Nat := 0
  unchanged : Nat := 0
  five : Nat := 0
  forcedRecapture : Bool := false
  fifteen : Nat := 0
  deriving Repr, DecidableEq

structure Event where
  kingQuiet : Bool
  sameMaterial : Bool
  bothKings : Bool
  keptFive : Bool
  keptFifteen : Bool
  strongerMoved : Bool
  forcedRecapture : Bool

def tick (c : Clocks) (e : Event) : Clocks :=
  {quiet := if e.kingQuiet then c.quiet+1 else 0
   unchanged := if e.sameMaterial && e.bothKings then c.unchanged+1 else 0
   forcedRecapture := e.forcedRecapture
   five := if e.keptFive then c.five + e.strongerMoved.toNat else 0
   fifteen := if e.keptFifteen then c.fifteen + e.strongerMoved.toNat else 0}

def expired (c : Clocks) (total repeats : Nat) : Bool :=
  repeats >= 3 || c.quiet >= 30 || (c.five >= 5 && !c.forcedRecapture) || c.fifteen >= 15 ||
  ((total == 4 || total == 5) && c.unchanged >= 60) ||
  ((total == 6 || total == 7) && c.unchanged >= 120)

inductive Result | loss | draw | ongoing
  deriving DecidableEq, Repr

def adjudicate (p : State) (c : Clocks) (total repeats : Nat) : Result :=
  if (children p).isEmpty then .loss
  else if expired c total repeats then .draw else .ongoing

theorem blocked (p : State) (c : Clocks) (t n : Nat) (h : children p = []) :
    adjudicate p c t n = .loss := by simp [adjudicate,h]

theorem third (p : State) (c : Clocks) (t n : Nat) (h : children p ≠ []) (r : 3 ≤ n) :
    adjudicate p c t n = .draw := by
  simp [adjudicate,expired,h,r]

theorem reset (c : Clocks) (e : Event) (h : e.sameMaterial = false) :
    (tick c e).unchanged = 0 := by simp [tick,h]

theorem fifteenPairs (n : Nat) : n / 2 ≥ 15 ↔ n ≥ 30 := by omega

theorem fiveMoves (c : Clocks) (e : Event) (f : e.keptFive = true)
    (m : e.strongerMoved = true) (ordinary : e.forcedRecapture = false) (h : c.five = 4) (t n : Nat) :
    expired (tick c e) t n = true := by
  simp [expired,tick,f,m,ordinary,h]

/-- The same closed set preserves safety for every finite horizon. -/
theorem certified (us : Shashki.Color) (states : List State)
    (ok : states.all (closed us states.contains) = true)
    (root : State) (member : states.contains root = true) :
    ∀ n, Safe us n root := by
  intro n
  refine sound us states.contains ?_ n root member
  intro p hp
  exact List.all_eq_true.mp ok p (by simpa using hp)

end Survival
