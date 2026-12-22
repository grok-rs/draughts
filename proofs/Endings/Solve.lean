import Shashki.Survival
import Std.Data.HashSet.Lemmas
/-!
# Three kings against one, solved

A small solver, written in Lean over the rules of `Rules.lean`, and the proof that what it says is true.
It works backwards from the ends: a position is won for White within n + 1 plies when White has a move to
one won within n, or when all moves of Black lead to such positions. What is never reached this way is
kept by Black for ever, because the solver also checks that Black can stay among those positions.
-/
namespace Shashki.Solve
open Shashki Survival Std

/-- White forces the end within `n` plies: Black is left without a move. -/
def WinIn : Nat → State → Prop
  | 0, p => p.turn = .black ∧ children p = []
  | n + 1, p => if p.turn = .white then ∃ q ∈ children p, WinIn n q else ∀ q ∈ children p, WinIn n q

theorem WinIn.step : ∀ n p, WinIn n p → WinIn (n + 1) p := by
  intro n
  induction n with
  | zero => intro p ⟨a, b⟩; rw [WinIn, ite_eq_right (by rw [a]; decide), b]; intro q hq; cases hq
  | succ n ih =>
    intro p hp; rw [WinIn] at hp ⊢; split
    · next e => rw [ite_eq_left e] at hp; obtain ⟨q, hq, hw⟩ := hp; exact ⟨q, hq, ih q hw⟩
    · next e => rw [ite_eq_right e] at hp; exact fun q hq => ih q (hp q hq)

/-- A position and its successors, worked out once. -/
abbrev Row := State × List State
def row (p : State) : Row := (p, children p)

def good (s : HashSet State) (r : Row) : Bool :=
  match r.1.turn with
  | .white => r.2.any s.contains
  | .black => r.2.all s.contains

def addAll (s : HashSet State) : List Row → HashSet State
  | [] => s
  | r :: l => addAll (s.insert r.1) l

/-- `n` rounds; what is left over and what is won. -/
def rounds : Nat → List Row → HashSet State → List Row × HashSet State
  | 0, l, s => (l, s)
  | n + 1, l, s => rounds n (l.filter fun r => !good s r) (addAll s (l.filter (good s)))

def ended (r : Row) : Bool := decide (r.1.turn = .black) && r.2.isEmpty

def solve (n : Nat) (l : List Row) : List Row × HashSet State :=
  rounds n (l.filter fun r => !ended r) (addAll ∅ (l.filter ended))

theorem mem_addAll {p : State} : ∀ (l : List Row) (s : HashSet State),
    p ∈ addAll s l → p ∈ s ∨ ∃ r ∈ l, r.1 = p := by
  intro l
  induction l with
  | nil => intro s h; exact Or.inl h
  | cons r l ih =>
    intro s h
    rcases ih _ h with h | ⟨t, ht, e⟩
    · rcases HashSet.mem_insert.mp h with e | h
      · exact Or.inr ⟨r, List.mem_cons_self, by simpa using e⟩
      · exact Or.inl h
    · exact Or.inr ⟨t, List.mem_cons_of_mem _ ht, e⟩

theorem good_sound {n : Nat} {s : HashSet State} (hs : ∀ p ∈ s, WinIn n p) {r : Row} (hr : r = row r.1)
    (h : good s r = true) : WinIn (n + 1) r.1 := by
  have e : r.2 = children r.1 := congrArg Prod.snd hr
  unfold good at h
  rw [e] at h
  rw [WinIn]
  split at h
  · next t =>
    rw [ite_eq_left t]
    obtain ⟨q, hq, hc⟩ := List.any_eq_true.mp h
    exact ⟨q, hq, hs q (HashSet.mem_iff_contains.mpr hc)⟩
  · next t =>
    rw [ite_eq_right (by rw [t]; decide)]
    exact fun q hq => hs q (HashSet.mem_iff_contains.mpr (List.all_eq_true.mp h q hq))

theorem rounds_sound : ∀ (n k : Nat) (l : List Row) (s : HashSet State), (∀ r ∈ l, r = row r.1) →
    (∀ p ∈ s, WinIn k p) → ∀ p ∈ (rounds n l s).2, WinIn (k + n) p := by
  intro n
  induction n with
  | zero => intro k l s _ hs p hp; exact hs p hp
  | succ n ih =>
    intro k l s hl hs p hp
    have := ih (k + 1) _ _ (fun r hr => hl r (List.mem_filter.mp hr).1) (fun q hq => by
      rcases mem_addAll _ _ hq with h | ⟨r, hr, e⟩
      · exact WinIn.step _ _ (hs q h)
      · have hr := List.mem_filter.mp hr
        exact e ▸ good_sound hs (hl r hr.1) hr.2) p hp
    rwa [Nat.add_right_comm, Nat.add_assoc] at this

/-- **What the solver calls won within `n` plies is.** -/
theorem solve_sound (n : Nat) (l : List Row) (hl : ∀ r ∈ l, r = row r.1) :
    ∀ p ∈ (solve n l).2, WinIn n p := by
  intro p hp
  have := rounds_sound n 0 _ _ (fun r hr => hl r (List.mem_filter.mp hr).1) (fun q hq => by
    rcases mem_addAll _ _ hq with h | ⟨r, hr, e⟩
    · exact absurd h HashSet.not_mem_empty
    · have hr := List.mem_filter.mp hr
      have h2 := hr.2
      simp only [ended, Bool.and_eq_true, decide_eq_true_eq, List.isEmpty_iff] at h2
      have e2 : r.2 = children r.1 := congrArg Prod.snd (hl r hr.1)
      exact e ▸ ⟨h2.1, e2 ▸ h2.2⟩) p hp
  rwa [Nat.zero_add] at this

/-- Black can stay among the positions of `l`: to every move of White's he has an answer. -/
def stays (s : HashSet State) (l : List Row) : Bool :=
  l.all fun r => match r.1.turn with
    | .white => r.2.all s.contains
    | .black => r.2.any s.contains

/-- **What is left over is safe for Black for ever.** -/
theorem stays_sound (l : List Row) (hl : ∀ r ∈ l, r = row r.1) (h : stays (addAll ∅ l) l = true) :
    ∀ r ∈ l, ∀ n, Safe .black n r.1 := by
  have mem : ∀ (l : List Row) (s : HashSet State) (p : State), (p ∈ s ∨ ∃ r ∈ l, r.1 = p) → p ∈ addAll s l := by
    intro l
    induction l with
    | nil => intro s p h; rcases h with h | ⟨_, h, _⟩
             · exact h
             · cases h
    | cons r l ih =>
      intro s p h
      refine ih _ _ ?_
      rcases h with h | ⟨t, ht, e⟩
      · exact Or.inl (HashSet.mem_insert.mpr (Or.inr h))
      · rcases List.mem_cons.mp ht with rfl | ht
        · exact Or.inl (HashSet.mem_insert.mpr (Or.inl (by simp [e])))
        · exact Or.inr ⟨t, ht, e⟩
  intro r hr n
  refine sound .black (addAll ∅ l).contains ?_ n r.1 (HashSet.mem_iff_contains.mp (mem _ _ _ (Or.inr ⟨r, hr, rfl⟩)))
  intro p hp
  rcases mem_addAll _ _ (HashSet.mem_iff_contains.mpr hp) with h' | ⟨t, ht, e⟩
  · exact absurd h' HashSet.not_mem_empty
  · have h2 := List.all_eq_true.mp h t ht
    have e2 : t.2 = children t.1 := congrArg Prod.snd (hl t ht)
    subst e
    unfold closed
    rw [e2] at h2
    split at h2
    · next c => rw [ite_eq_right (by rw [c]; decide)]; exact h2
    · next c => rw [ite_eq_left c]; exact h2

/-! ## The boards -/

def pick : Nat → List Nat → List Nat
  | 0, _ => [0]
  | _ + 1, [] => []
  | n + 1, a :: l => (pick n l).map (1 <<< a ||| ·) ++ pick (n + 1) l

def kings (n : Nat) (t : Color) : List State :=
  (pick n (List.range 32)).flatMap fun w => (List.range 32).filterMap fun b =>
    if w.testBit b then none else some ⟨w, 1 <<< b, w ||| 1 <<< b, t⟩

/-- All boards of three white kings or fewer against a lone king, and those where he has been taken. -/
def boards : List State :=
  [Color.white, .black].flatMap (fun t => (List.range 4).flatMap fun n => kings n t) ++
    (List.range 4).flatMap fun n => (pick n (List.range 32)).map fun w => ⟨w, 0, w, .black⟩

def rows : List Row := boards.map row
theorem rows_ok : ∀ r ∈ rows, r = row r.1 := by
  intro r hr; obtain ⟨p, _, rfl⟩ := List.mem_map.mp hr; rfl

/-- a1, b2, ..., h8. -/
def road : Nat := [0, 1, 2, 3, 4, 5, 6, 7].foldl (fun a i => a ||| 1 <<< Bits.index (i, i)) 0
def quiet (p : State) : Bool :=
  (ownMoves captureMoves (Survival.board p) .white).isEmpty && (ownMoves captureMoves (Survival.board p) .black).isEmpty
def open' (p : State) : Bool := p.b &&& road != 0 && p.w &&& road == 0
end Shashki.Solve
