import Shashki.Verus
/-!
# The rules of `verus/rules.rs`

Written by `verus/to_lean.py`. Do not edit; `Link.lean` proves that these are the rules of `Rules.lean`.
-/
set_option linter.unusedVariables false

namespace VerusRules
open Verus
open scoped Classical
noncomputable section

def file (s : Int) : Int :=
  (at' [(4 : Int), (5 : Int), (6 : Int), (7 : Int), (0 : Int), (1 : Int), (2 : Int), (3 : Int), (4 : Int), (5 : Int), (6 : Int), (7 : Int), (0 : Int), (1 : Int), (2 : Int), (3 : Int), (4 : Int), (5 : Int), (6 : Int), (7 : Int), (0 : Int), (1 : Int), (2 : Int), (3 : Int), (4 : Int), (5 : Int), (6 : Int), (7 : Int), (0 : Int), (1 : Int), (2 : Int), (3 : Int)] s)

def rank (s : Int) : Int :=
  (at' [(4 : Int), (5 : Int), (6 : Int), (7 : Int), (2 : Int), (3 : Int), (4 : Int), (5 : Int), (6 : Int), (7 : Int), (0 : Int), (1 : Int), (4 : Int), (5 : Int), (6 : Int), (7 : Int), (0 : Int), (1 : Int), (2 : Int), (3 : Int), (6 : Int), (7 : Int), (0 : Int), (1 : Int), (2 : Int), (3 : Int), (4 : Int), (5 : Int), (0 : Int), (1 : Int), (2 : Int), (3 : Int)] s)

def number (f : Int) (r : Int) : Int :=
  ((((((28 : Int) + ((f + r) / (2 : Int))) + ((7 : Int) * (((r + (8 : Int)) - f) / (2 : Int)))) + (32 : Int)) - (28 : Int)) % (32 : Int))

def step (d : Int) (s : Int) : Option Int :=
  (let f := ((file s) + (if ((d = 0) ∨ (d = 3)) then (-(1 : Int)) else 1)); let r := ((rank s) + (if ((d = 0) ∨ (d = 1)) then (1 : Int) else (-(1 : Int)))); (if ((0 ≤ f ∧ f < 8) ∧ (0 ≤ r ∧ r < 8)) then (some (number f r)) else none))

def contains (set : U32) (s : Int) : Prop :=
  (((shr set (u32 s)) &&& 1) = 1)

def bit (s : Int) : U32 :=
  (shl (1 : U32) (u32 s))

def room (d : Int) (s : Int) : Nat :=
  (let up := (if ((d = 0) ∨ (d = 1)) then ((7 : Int) - (rank s)) else (rank s)); let side := (if ((d = 0) ∨ (d = 3)) then (file s) else ((7 : Int) - (file s))); (nat (if (up < side) then up else side)))

theorem step_comes_nearer : ∀ d ∈ [(0 : Int), 1, 2, 3], ∀ s ∈ (List.range 32).map Int.ofNat,
    ∀ t, step d s = some t → room d t < room d s := by
  have h : ∀ d ∈ [(0 : Int), 1, 2, 3], ∀ s ∈ (List.range 32).map Int.ofNat,
      (step d s).all (fun t => room d t < room d s) = true := by decide +kernel
  intro d hd s hs t ht
  simpa [ht] using h d hd s hs

theorem room_shrinks {d s t : Int} (h : (0 ≤ d ∧ d < 4) ∧ (0 ≤ s ∧ s < 32)) (ht : step d s = some t) :
    room d t < room d s := by
  refine step_comes_nearer d ?_ s ?_ t ht
  · simp only [List.mem_cons, List.not_mem_nil, or_false]; omega
  · simp only [List.mem_map, List.mem_range]; exact ⟨s.toNat, by omega, by simp; omega⟩

theorem one_less {n : Nat} (h : n > 0) : nat ((n : Int) - 1) < n := by
  unfold nat; split <;> omega

macro "recursion_ends" : tactic => `(tactic| first
  | (apply room_shrinks <;> assumption)
  | (apply Prod.Lex.left; apply one_less; assumption)
  | (apply Prod.Lex.right; decide)
  | (apply dropFirst_shorter; assumption))

def slides (occ : U32) (d : Int) (s : Int) (t : Int) : Prop :=
  if _h : ((0 ≤ d ∧ d < 4) ∧ (0 ≤ s ∧ s < 32)) then (match _h : (step d s) with | some u => (∃ _ : (¬ (contains occ u)), ((t = u) ∨ (slides occ d u t))) | none => False) else anything
termination_by ((room d s))
decreasing_by all_goals recursion_ends

def exposed (occ : U32) (d : Int) (s : Int) : Option Int :=
  if _h : ((0 ≤ d ∧ d < 4) ∧ (0 ≤ s ∧ s < 32)) then (match _h : (step d s) with | some u => (if (¬ (contains occ u)) then (exposed occ d u) else (match _h : (step d u) with | some l => (if (¬ (contains occ l)) then (some u) else none) | none => none)) | none => none) else anything
termination_by ((room d s))
decreasing_by all_goals recursion_ends

def exposed_next (occ : U32) (d : Int) (s : Int) : Option Int :=
  (match (step d s) with | some u => (match (step d u) with | some l => (if ((contains occ u) ∧ (¬ (contains occ l))) then (some u) else none) | none => none) | none => none)

@[ext] structure Hunt where
  occ : U32
  enemy : U32
  last : U32

@[ext] structure End where
  to : Int
  taken : U32
  king : Prop

def victim (h : Hunt) (king : Prop) (taken : U32) (s : Int) (d : Int) : Option Int :=
  (match (if king then (exposed h.occ d s) else (exposed_next h.occ d s)) with | some v => (if ((contains h.enemy v) ∧ (¬ (contains taken v))) then (some v) else none) | none => none)

def lands (h : Hunt) (king : Prop) (d : Int) (v : Int) (t : Int) : Prop :=
  (if king then (slides h.occ d v t) else (((step d v) = (some t)) ∧ (¬ (contains h.occ t))))

def can_jump (h : Hunt) (king : Prop) (taken : U32) (s : Int) : Prop :=
  (((victim h king taken s 0) ≠ none) ∨ ((victim h king taken s 1) ≠ none) ∨ ((victim h king taken s 2) ≠ none) ∨ ((victim h king taken s 3) ≠ none))

def may_land (h : Hunt) (king : Prop) (taken : U32) (d : Int) (v : Int) (t : Int) : Prop :=
  ((lands h king d v t) ∧ ((can_jump h (king ∨ (contains h.last t)) (taken ||| (bit v)) t) ∨ (∀ (u : Int), (((0 ≤ u ∧ u < 32) ∧ (lands h king d v u)) → (¬ (can_jump h (king ∨ (contains h.last u)) (taken ||| (bit v)) u))))))

mutual
def ends (h : Hunt) (n : Nat) (king : Prop) (taken : U32) (s : Int) (e : End) : Prop :=
  (if (can_jump h king taken s) then (∃ (d : Int), (∃ _ : (∃ _ : (0 ≤ d ∧ d < 4), ((victim h king taken s d) ≠ none)), (ends_after h n king taken d (get (victim h king taken s d)) e))) else (∃ _ : (taken ≠ 0), (e = ({ to := s, taken := taken, king := king } : End))))
termination_by (n, (1 : Nat))
decreasing_by all_goals recursion_ends

def ends_after (h : Hunt) (n : Nat) (king : Prop) (taken : U32) (d : Int) (v : Int) (e : End) : Prop :=
  (∃ _ : (n > 0), (∃ (t : Int), (∃ _ : (∃ _ : (0 ≤ t ∧ t < 32), (may_land h king taken d v t)), (ends h (nat ((n : Int) - (1 : Int))) (king ∨ (contains h.last t)) (taken ||| (bit v)) t e))))
termination_by (n, (0 : Nat))
decreasing_by all_goals recursion_ends
end

@[ext] structure Pieces where
  white : U32
  black : U32
  kings : U32

@[ext] structure Act where
  «from» : Int
  «end» : End

def own (b : Pieces) (white : Prop) : U32 :=
  (if white then b.white else b.black)

def last_rank (white : Prop) : Int :=
  (if white then 7 else 0)

def WHITE_PROMOTES : U32 := 0x00208208

def BLACK_PROMOTES : U32 := 0x10410400

mutual
def hunt (b : Pieces) (white : Prop) («from» : Int) : Hunt :=
  ({ occ := ((b.white ||| b.black) &&& (~~~(bit «from»))), enemy := (own b (¬ white)), last := (promotion white) } : Hunt)

def promotion (white : Prop) : U32 :=
  (if white then WHITE_PROMOTES else BLACK_PROMOTES)
end

def captures (b : Pieces) (white : Prop) (a : Act) : Prop :=
  ((0 ≤ a.«from» ∧ a.«from» < 32) ∧ (contains (own b white) a.«from») ∧ (ends (hunt b white a.«from») 32 (contains b.kings a.«from») 0 a.«from» a.«end»))

def quiet (b : Pieces) (white : Prop) (a : Act) : Prop :=
  (let occ := (b.white ||| b.black); let king := (contains b.kings a.«from»); ((0 ≤ a.«from» ∧ a.«from» < 32) ∧ (contains (own b white) a.«from») ∧ (a.«end».taken = 0) ∧ (a.«end».king = (king ∨ ((rank a.«end».to) = (last_rank white)))) ∧ (if king then (∃ (d : Int), ((0 ≤ d ∧ d < 4) ∧ (slides occ d a.«from» a.«end».to))) else ((¬ (contains occ a.«end».to)) ∧ (if white then (((step 0 a.«from») = (some a.«end».to)) ∨ ((step 1 a.«from») = (some a.«end».to))) else (((step 2 a.«from») = (some a.«end».to)) ∨ ((step 3 a.«from») = (some a.«end».to))))))))

def legal (b : Pieces) (white : Prop) (a : Act) : Prop :=
  ((captures b white a) ∨ ((quiet b white a) ∧ (∀ (c : Act), (¬ (captures b white c)))))

mutual
def plays (b : Pieces) (white : Prop) (a : Act) (after : Pieces) : Prop :=
  ((moved (own b white) (own after white) a) ∧ (robbed (own b (¬ white)) (own after (¬ white)) a) ∧ (crowned b.kings after.kings a))

def moved (before : U32) (after : U32) (a : Act) : Prop :=
  (∀ (s : Int), ((0 ≤ s ∧ s < 32) → ((contains after s) = ((s = a.«end».to) ∨ ((contains before s) ∧ (s ≠ a.«from»))))))

def robbed (before : U32) (after : U32) (a : Act) : Prop :=
  (∀ (s : Int), ((0 ≤ s ∧ s < 32) → ((contains after s) = ((contains before s) ∧ (¬ (contains a.«end».taken s))))))

def crowned (before : U32) (after : U32) (a : Act) : Prop :=
  (∀ (s : Int), ((0 ≤ s ∧ s < 32) → ((contains after s) = (if (s = a.«end».to) then a.«end».king else (((contains before s) ∧ (s ≠ a.«from»)) ∧ (¬ (contains a.«end».taken s)))))))
end

def leads (h : Hunt) (king : Prop) (taken : U32) (s : Int) (path : List Int) (e : End) : Prop :=
  (if (can_jump h king taken s) then (∃ _ : ((List.length path) > 0), (∃ (d : Int), (∃ _ : (∃ _ : (∃ _ : (0 ≤ d ∧ d < 4), ((victim h king taken s d) ≠ none)), (may_land h king taken d (get (victim h king taken s d)) (first path))), (leads h (king ∨ (contains h.last (first path))) (taken ||| (bit (get (victim h king taken s d)))) (first path) (dropFirst path) e)))) else (∃ _ : (∃ _ : ((List.length path) = 0), (taken ≠ 0)), (e = ({ to := s, taken := taken, king := king } : End))))
termination_by ((List.length path))
decreasing_by all_goals recursion_ends

def names (b : Pieces) (white : Prop) (a : Act) (path : List Int) : Prop :=
  (if (a.«end».taken = 0) then (((List.length path) = 1) ∧ ((first path) = a.«end».to)) else (leads (hunt b white a.«from») (contains b.kings a.«from») 0 a.«from» path a.«end»))

def fine (b : Pieces) : Prop :=
  (((b.white &&& b.black) = 0) ∧ ((b.kings &&& (~~~(b.white ||| b.black))) = 0) ∧ (((b.white &&& (~~~b.kings)) &&& WHITE_PROMOTES) = 0) ∧ (((b.black &&& (~~~b.kings)) &&& BLACK_PROMOTES) = 0))

def WHITE_START : U32 := 0x71C70C10

def BLACK_START : U32 := 0x0830E38E

end

end VerusRules
