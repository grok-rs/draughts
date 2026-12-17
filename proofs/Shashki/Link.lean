import Shashki.VerusRules
import Shashki.Lines
import Shashki.RulesProofs
/-!
# The rules that the Rust code is proved to follow are the rules of `Rules.lean`

Verus proves the move generator against `verus/rules.rs`. `VerusRules.lean` is that file in Lean, translated by a
program. The theorems at the end say that its legal moves, and the positions after them, are those of `Rules.lean`.
-/
namespace Shashki.Link
open Shashki Shashki.Bits Verus
open scoped Classical

/-! ## Squares and sets -/

/-- The number of a square. -/
def ix (s : Square) : Int := index s

def dn : Dir → Int
  | .upLeft => 0
  | .upRight => 1
  | .downRight => 2
  | .downLeft => 3

theorem index_lt (s : Square) : index s < 32 := Nat.mod_lt _ (by decide)

theorem ix_range (s : Square) : 0 ≤ ix s ∧ ix s < 32 := by
  have := index_lt s; unfold ix; omega

theorem dn_range (d : Dir) : 0 ≤ dn d ∧ dn d < 4 := by cases d <;> decide

theorem exists_square (i : Int) (h : 0 ≤ i ∧ i < 32) : ∃ s ∈ darkSquares, ix s = i := by
  have key : ∀ k ∈ List.range 32, ∃ s ∈ darkSquares, index s = k := by decide +kernel
  obtain ⟨s, hs, e⟩ := key i.toNat (List.mem_range.mpr (by omega))
  exact ⟨s, hs, by unfold ix; omega⟩

theorem exists_dir (i : Int) (h : 0 ≤ i ∧ i < 4) : ∃ d, dn d = i := by
  have : i = 0 ∨ i = 1 ∨ i = 2 ∨ i = 3 := by omega
  rcases this with rfl | rfl | rfl | rfl
  · exact ⟨.upLeft, rfl⟩
  · exact ⟨.upRight, rfl⟩
  · exact ⟨.downRight, rfl⟩
  · exact ⟨.downLeft, rfl⟩

theorem index_inj {s t : Square} (hs : s ∈ darkSquares) (ht : t ∈ darkSquares) (h : index s = index t) : s = t := by
  have key : ∀ s ∈ darkSquares, ∀ t ∈ darkSquares, index s = index t → s = t := by decide +kernel
  exact key s hs t ht h

theorem ix_inj {s t : Square} (hs : s ∈ darkSquares) (ht : t ∈ darkSquares) : ix s = ix t ↔ s = t :=
  ⟨fun h => index_inj hs ht (by unfold ix at h; omega), fun h => h ▸ rfl⟩

theorem contains_ix (set : Set32) (s : Square) : VerusRules.contains set (ix s) ↔ has set s = true := by
  have hk := index_lt s
  unfold has ix VerusRules.contains u32 shr
  generalize index s = k at hk ⊢
  have h₁ : (0 : Int) ≤ k ∧ (k : Int) < 4294967296 := by omega
  have h₂ : BitVec.ofNat 32 k < 32#32 := by
    rw [BitVec.lt_def]; simp only [BitVec.toNat_ofNat]; omega
  have h₃ : k % 2 ^ 32 = k := by omega
  simp only [h₁, and_self, ite_true, Int.toNat_natCast, h₂, BitVec.ushiftRight_eq', BitVec.toNat_ofNat, h₃]
  rw [show (1 : BitVec 32) = 1#32 from rfl, BitVec.and_one_eq_setWidth_ofBool_getLsbD, BitVec.getLsbD_ushiftRight]
  simp only [Nat.add_zero]
  cases set.getLsbD k <;> decide

theorem bit_ix (s : Square) : VerusRules.bit (ix s) = 1#32 <<< index s := by
  have hk := index_lt s
  unfold ix VerusRules.bit u32 shl
  generalize index s = k at hk ⊢
  have h₁ : (0 : Int) ≤ k ∧ (k : Int) < 4294967296 := by omega
  have h₂ : BitVec.ofNat 32 k < 32#32 := by
    rw [BitVec.lt_def]; simp only [BitVec.toNat_ofNat]; omega
  have h₃ : k % 2 ^ 32 = k := by omega
  simp only [h₁, and_self, ite_true, Int.toNat_natCast, h₂, BitVec.shiftLeft_eq', BitVec.toNat_ofNat, h₃]
  rfl

/-- The set of some squares. -/
def setOf (l : List Square) : Set32 := Lines.bitsOf (l.map index)

theorem has_setOf {l : List Square} (hl : ∀ s ∈ l, s ∈ darkSquares) {s : Square} (hs : s ∈ darkSquares) :
    has (setOf l) s = true ↔ s ∈ l := by
  unfold has setOf
  rw [Lines.getLsbD_bitsOf _ _ (index_lt s)]
  simp only [List.mem_map, decide_eq_true_eq]
  exact ⟨fun ⟨t, ht, e⟩ => index_inj (hl t ht) hs e ▸ ht, fun h => ⟨s, h, rfl⟩⟩

theorem setOf_cons (v : Square) (l : List Square) : setOf l ||| VerusRules.bit (ix v) = setOf (v :: l) := by
  rw [bit_ix, BitVec.or_comm]; rfl

theorem setOf_eq_zero {l : List Square} (hl : ∀ s ∈ l, s ∈ darkSquares) : setOf l = 0 ↔ l = [] := by
  constructor
  · intro h
    cases l with
    | nil => rfl
    | cons v l =>
      have := (has_setOf hl (hl v (by simp))).mpr (by simp)
      rw [h] at this
      simp [has] at this
  · rintro rfl; rfl

theorem step_ix {s : Square} (hs : s ∈ darkSquares) (d : Dir) :
    VerusRules.step (dn d) (ix s) = (step d s).map ix := by
  have key : ∀ s ∈ darkSquares, ∀ d ∈ Dir.all, VerusRules.step (dn d) (ix s) = (step d s).map ix := by
    decide +kernel
  exact key s hs d (Lines.mem_all d)

theorem rank_ix {s : Square} (hs : s ∈ darkSquares) : VerusRules.rank (ix s) = s.2 := by
  have key : ∀ s ∈ darkSquares, VerusRules.rank (ix s) = s.2 := by decide +kernel
  exact key s hs

/-! ## Lines -/

/-- `occ` says which squares of a board are not empty. -/
def Occ (occ : Set32) (b : Board) : Prop := ∀ t ∈ darkSquares, VerusRules.contains occ (ix t) ↔ b t ≠ none

theorem room_le {s : Square} (hs : s ∈ darkSquares) (d : Dir) : VerusRules.room (dn d) (ix s) ≤ 7 := by
  have key : ∀ s ∈ darkSquares, ∀ d ∈ Dir.all, VerusRules.room (dn d) (ix s) ≤ 7 := by decide +kernel
  exact key s hs d (Lines.mem_all d)

theorem room_step {s t : Square} (hs : s ∈ darkSquares) {d : Dir} (h : step d s = some t) :
    VerusRules.room (dn d) (ix t) < VerusRules.room (dn d) (ix s) :=
  VerusRules.room_shrinks ⟨dn_range d, ix_range s⟩ (by rw [step_ix hs, h]; rfl)

theorem slides_eq (occ : Set32) {d s : Int} (t : Int) (h : (0 ≤ d ∧ d < 4) ∧ (0 ≤ s ∧ s < 32)) :
    VerusRules.slides occ d s t = match VerusRules.step d s with
      | some u => ¬VerusRules.contains occ u ∧ (t = u ∨ VerusRules.slides occ d u t)
      | none => False := by
  rw [VerusRules.slides, dite_eq_left h]
  split <;> simp_all

theorem exposed_eq (occ : Set32) {d s : Int} (h : (0 ≤ d ∧ d < 4) ∧ (0 ≤ s ∧ s < 32)) :
    VerusRules.exposed occ d s = match VerusRules.step d s with
      | some u =>
        if ¬VerusRules.contains occ u then VerusRules.exposed occ d u
        else match VerusRules.step d u with
          | some l => if ¬VerusRules.contains occ l then some u else none
          | none => none
      | none => none := by
  rw [VerusRules.exposed, dite_eq_left h]
  split
  · next u hu =>
    simp only [hu]
    split
    · rfl
    · split <;> simp_all
  · next hu => simp only [hu]

theorem slides_ix {occ : Set32} {b : Board} (ho : Occ occ b) (d : Dir) (i : Int) :
    ∀ n, ∀ s ∈ darkSquares, VerusRules.room (dn d) (ix s) ≤ n →
      (VerusRules.slides occ (dn d) (ix s) i ↔ ∃ t ∈ slide b d n s, ix t = i) := by
  intro n
  induction n with
  | zero =>
    intro s hs hr
    have : step d s = none := by
      cases h : step d s with
      | none => rfl
      | some t => have := room_step hs h; omega
    rw [slides_eq occ i ⟨dn_range d, ix_range s⟩]
    simp [step_ix hs, this, slide]
  | succ n ih =>
    intro s hs hr
    rw [slides_eq occ i ⟨dn_range d, ix_range s⟩, slide]
    cases h : step d s with
    | none => simp [step_ix hs, h]
    | some t =>
      have ht := step_dark s hs d t h
      have := room_step hs h
      simp only [step_ix hs, h, Option.map_some, ih t ht (by omega), ho t ht, Decidable.not_not]
      by_cases e : b t = none
      · simp [e, eq_comm]
      · simp [e]

theorem exposed_ix {occ : Set32} {b : Board} (ho : Occ occ b) (d : Dir) :
    ∀ n, ∀ s ∈ darkSquares, VerusRules.room (dn d) (ix s) ≤ n →
      VerusRules.exposed occ (dn d) (ix s) = (Lines.hit (fun t => b t = none) (Lines.ray d (n + 2) s)).map ix := by
  intro n
  induction n with
  | zero =>
    intro s hs hr
    have : step d s = none := by
      cases h : step d s with
      | none => rfl
      | some t => have := room_step hs h; omega
    rw [exposed_eq occ ⟨dn_range d, ix_range s⟩]
    simp [step_ix hs, this, Lines.ray, Lines.hit]
  | succ n ih =>
    intro s hs hr
    rw [exposed_eq occ ⟨dn_range d, ix_range s⟩, Lines.ray]
    cases h : step d s with
    | none => simp [step_ix hs, h, Lines.hit]
    | some t =>
      have ht := step_dark s hs d t h
      have := room_step hs h
      simp only [step_ix hs, h, Option.map_some, ih t ht (by omega), ho t ht, Decidable.not_not, step_ix ht]
      simp only [Lines.ray]
      cases h' : step d t with
      | none => by_cases e : b t = none <;> simp [Lines.hit, e]
      | some l =>
        have hl := step_dark t ht d l h'
        by_cases e : b t = none <;> by_cases e' : b l = none <;> simp [Lines.hit, e, e', ho l hl]

/-! ## Captures -/

/-- `h` describes what `captures` gets: a board without the capturing piece, and its colour. -/
structure Hunts (h : VerusRules.Hunt) (b : Board) (c : Color) : Prop where
  occ : Occ h.occ b
  enemy : ∀ t ∈ darkSquares, VerusRules.contains h.enemy (ix t) ↔ ∃ q, b t = some q ∧ q.color ≠ c
  last : ∀ t ∈ darkSquares, VerusRules.contains h.last (ix t) ↔ t.2 = lastRank c

theorem landings (h : VerusRules.Hunt) (b : Board) (ho : Occ h.occ b) (king : Bool) (d : Dir) {v : Square}
    (hv : v ∈ darkSquares) (i : Int) :
    VerusRules.lands h king (dn d) (ix v) i ↔ ∃ t ∈ slide b d (if king then 7 else 1) v, ix t = i := by
  cases king with
  | true =>
    simp only [VerusRules.lands, ite_true]
    exact slides_ix ho d i 7 v hv (room_le hv d)
  | false =>
    simp only [VerusRules.lands, Bool.false_eq_true, ite_false, slide, step_ix hv]
    cases hl : step d v with
    | none => simp
    | some l =>
      have hd := step_dark v hv d l hl
      simp only [Option.map_some, Option.some.injEq]
      constructor
      · rintro ⟨rfl, hn⟩
        have e : b l = none := Decidable.byContradiction fun e => hn ((ho l hd).mpr e)
        exact ⟨l, by simp [e], rfl⟩
      · rintro ⟨t, ht, rfl⟩
        by_cases e : b l = none
        · simp only [e, ite_true, List.mem_singleton] at ht
          subst ht
          exact ⟨rfl, fun hc => (ho t hd).mp hc e⟩
        · simp [e] at ht

/-- The victim before asking whose piece it is. -/
theorem first_piece (h : VerusRules.Hunt) (b : Board) (ho : Occ h.occ b) (king : Bool) (d : Dir) {s : Square}
    (hs : s ∈ darkSquares) :
    @ite _ (king : Prop) (Classical.propDecidable _) (VerusRules.exposed h.occ (dn d) (ix s))
        (VerusRules.exposed_next h.occ (dn d) (ix s)) =
      (Lines.victim b d (if king then 7 else 0) s).map ix := by
  cases king with
  | true =>
    simp only [ite_true, Lines.victim_eq]
    exact exposed_ix ho d 7 s hs (room_le hs d)
  | false =>
    simp only [Bool.false_eq_true, ite_false, Lines.victim, slide, List.getLast?_nil, Option.getD_none,
      VerusRules.exposed_next, step_ix hs]
    cases hv : step d s with
    | none => rfl
    | some v =>
      have hd := step_dark s hs d v hv
      simp only [Option.map_some, step_ix hd]
      cases hl : step d v with
      | none => simp
      | some l =>
        have hd' := step_dark v hd d l hl
        simp only [Option.map_some, ho v hd, ho l hd']
        by_cases e : b v = none <;> by_cases e' : b l = none <;> simp [e, e']

/-- A jump, for men and kings, in terms of `victim`. -/
theorem jump_eq (b : Board) (c : Color) (king : Bool) (taken : List Square) (s : Square) (d : Dir) :
    jump b c king taken s d =
      match Lines.victim b d (if king then 7 else 0) s with
      | none => none
      | some v =>
        match b v with
        | none => none
        | some q => if q.color = c ∨ v ∈ taken then none else some (v, slide b d (if king then 7 else 1) v) := by
  cases king with
  | true => exact Lines.king_jump b c taken s d
  | false =>
    simp only [jump, Lines.victim, slide, Bool.false_eq_true, ite_false, List.getLast?_nil, Option.getD_none]
    cases step d s with
    | none => rfl
    | some v =>
      dsimp only
      cases hq : b v with
      | none => simp
      | some q =>
        cases hl : step d v with
        | none => simp
        | some l => by_cases e : b l = none <;> simp [e, hq, hl]

theorem victim_dark {b : Board} {d : Dir} {n : Nat} {s v : Square} (hs : s ∈ darkSquares)
    (h : Lines.victim b d n s = some v) : v ∈ darkSquares := by
  simp only [Lines.victim] at h
  have hl : (slide b d n s).getLast?.getD s ∈ darkSquares := by
    cases hg : (slide b d n s).getLast? with
    | none => simpa using hs
    | some t => simpa using slide_dark b d n s hs t (List.mem_of_getLast? hg)
  split at h
  · simp at h
  · next w hw =>
    have hd := step_dark _ hl d w hw
    split at h
    · simp at h
    · split at h
      · split at h <;> simp_all
      · simp at h

section
variable {h : VerusRules.Hunt} {b : Board} {c : Color} (hh : Hunts h b c)
include hh

theorem victim_ix (king : Bool) {taken : List Square} (ht : ∀ t ∈ taken, t ∈ darkSquares) {s : Square}
    (hs : s ∈ darkSquares) (d : Dir) :
    VerusRules.victim h king (setOf taken) (ix s) (dn d) = (jump b c king taken s d).map fun j => ix j.1 := by
  simp only [VerusRules.victim, first_piece h b hh.occ king d hs, jump_eq]
  cases hv : Lines.victim b d (if king then 7 else 0) s with
  | none => rfl
  | some v =>
    have hd := victim_dark hs hv
    simp only [Option.map_some, hh.enemy v hd, contains_ix, has_setOf ht hd]
    cases hq : b v with
    | none => simp
    | some q => by_cases e : q.color = c <;> by_cases e' : v ∈ taken <;> simp [e, e']

theorem can_jump_ix (king : Bool) {taken : List Square} (ht : ∀ t ∈ taken, t ∈ darkSquares) {s : Square}
    (hs : s ∈ darkSquares) :
    VerusRules.can_jump h king (setOf taken) (ix s) ↔ canJump b c king taken s = true := by
  have key (d : Dir) : VerusRules.victim h king (setOf taken) (ix s) (dn d) ≠ none ↔
      (jump b c king taken s d).isSome = true := by
    rw [victim_ix hh king ht hs d]; cases jump b c king taken s d <;> simp
  have k₀ := key .upLeft
  have k₁ := key .upRight
  have k₂ := key .downRight
  have k₃ := key .downLeft
  simp only [dn] at k₀ k₁ k₂ k₃
  simp only [VerusRules.can_jump, k₀, k₁, k₂, k₃, canJump, Dir.all, List.any_cons, List.any_nil, Bool.or_false,
    Bool.or_eq_true]

theorem crowned_ix (king : Bool) {t : Square} (ht : t ∈ darkSquares) :
    ((king : Prop) ∨ VerusRules.contains h.last (ix t)) = ((king || t.2 = lastRank c : Bool) : Prop) := by
  simp [hh.last t ht]

omit hh in
theorem mem_choice {l on : List Square} [Decidable (on = [])] {t : Square} :
    t ∈ (if on = [] then l else on) ↔ on = [] ∧ t ∈ l ∨ t ∈ on := by
  split
  · next h => simp [h]
  · next h => simp [h]

/-- The landing squares that the rules allow. -/
theorem may_land_ix (king : Bool) {taken : List Square} (ht : ∀ t ∈ taken, t ∈ darkSquares) {s v : Square}
    {ls : List Square} (hs : s ∈ darkSquares) {d : Dir} (hj : jump b c king taken s d = some (v, ls)) (i : Int) :
    VerusRules.may_land h king (setOf taken) (dn d) (ix v) i ↔
      ∃ t ∈ (if (ls.filter fun t => canJump b c (king || t.2 = lastRank c) (v :: taken) t) = [] then ls
        else ls.filter fun t => canJump b c (king || t.2 = lastRank c) (v :: taken) t), ix t = i := by
  have hd := jump_dark hs hj
  have hls : ls = slide b d (if king then 7 else 1) v := by
    rw [jump_eq] at hj
    split at hj
    · simp at hj
    · split at hj
      · simp at hj
      · split at hj
        · simp at hj
        · simp only [Option.some.injEq, Prod.mk.injEq] at hj; rw [← hj.2, hj.1]
  have land (i : Int) : VerusRules.lands h king (dn d) (ix v) i ↔ ∃ t ∈ ls, ix t = i := by
    rw [hls]; exact landings h b hh.occ king d hd.1 i
  have ht' : ∀ t ∈ v :: taken, t ∈ darkSquares := by
    intro t h; rcases List.mem_cons.mp h with rfl | h
    · exact hd.1
    · exact ht t h
  have on {t : Square} (hm : t ∈ ls) :
      VerusRules.can_jump h ((king : Prop) ∨ VerusRules.contains h.last (ix t))
        (setOf taken ||| VerusRules.bit (ix v)) (ix t) ↔
      canJump b c (king || t.2 = lastRank c) (v :: taken) t = true := by
    rw [crowned_ix hh king (hd.2 t hm), setOf_cons, can_jump_ix hh _ ht' (hd.2 t hm)]
  simp only [VerusRules.may_land, land]
  constructor
  · rintro ⟨⟨t, hm, rfl⟩, hc⟩
    refine ⟨t, ?_, rfl⟩
    rw [mem_choice]
    rcases hc with hc | hc
    · exact .inr (List.mem_filter.mpr ⟨hm, (on hm).mp hc⟩)
    · refine .inl ⟨?_, hm⟩
      rw [List.filter_eq_nil_iff]
      exact fun u hu hn => hc (ix u) ⟨ix_range u, u, hu, rfl⟩ ((on hu).mpr hn)
  · rintro ⟨t, hm, rfl⟩
    rw [mem_choice] at hm
    rcases hm with ⟨he, hm⟩ | hm
    · refine ⟨⟨t, hm, rfl⟩, .inr ?_⟩
      rintro _ ⟨-, u, hu, rfl⟩ hn
      exact List.filter_eq_nil_iff.mp he u hu ((on hu).mp hn)
    · have ⟨hm, hn⟩ := List.mem_filter.mp hm
      exact ⟨⟨t, hm, rfl⟩, .inl ((on hm).mpr hn)⟩

/-- How a move of `Rules.lean` ends. -/
def ending (m : Move) : VerusRules.End := { to := ix m.dst, taken := setOf m.taken, king := m.king }

omit hh in
theorem ended (src : Square) (king : Bool) {taken : List Square} (ht : ∀ t ∈ taken, t ∈ darkSquares) (s : Square)
    (e : VerusRules.End) :
    (∃ _ : setOf taken ≠ 0, e = ({ to := ix s, taken := setOf taken, king := king } : VerusRules.End)) ↔
      ∃ m ∈ (if taken = [] then [] else [(⟨src, s, taken, king⟩ : Move)]), ending m = e := by
  by_cases he : taken = []
  · subst he; simp [(setOf_eq_zero (l := []) (by simp)).mpr rfl]
  · simp only [he, ite_false, List.mem_singleton]
    constructor
    · rintro ⟨-, rfl⟩; exact ⟨_, rfl, rfl⟩
    · rintro ⟨m, rfl, rfl⟩; exact ⟨mt (setOf_eq_zero ht).mp he, rfl⟩

/-- The series of captures are the same. -/
theorem ends_ix (src : Square) (e : VerusRules.End) :
    ∀ n (king : Bool) (taken : List Square) (s : Square), (∀ t ∈ taken, t ∈ darkSquares) → s ∈ darkSquares →
      (VerusRules.ends h n king (setOf taken) (ix s) e ↔
        ∃ m ∈ captures b c src (n + 1) king taken s, ending m = e) := by
  intro n
  induction n with
  | zero =>
    intro king taken s ht hs
    rw [VerusRules.ends, captures]
    by_cases hc : canJump b c king taken s = true
    · simp only [(can_jump_ix hh king ht hs).mpr hc, hc, ite_true]
      constructor
      · rintro ⟨d, -, ha⟩
        rw [VerusRules.ends_after] at ha
        exact absurd ha.1 (by omega)
      · rintro ⟨m, hm, -⟩
        simp only [List.mem_flatMap] at hm
        obtain ⟨d, -, hm⟩ := hm
        split at hm <;> simp [captures] at hm
    · simp only [mt (can_jump_ix hh king ht hs).mp hc, hc, ite_false]
      exact ended src king ht s e
  | succ n ih =>
    intro king taken s ht hs
    rw [VerusRules.ends, captures]
    by_cases hc : canJump b c king taken s = true
    · simp only [(can_jump_ix hh king ht hs).mpr hc, hc, ite_true, List.mem_flatMap]
      have after {d : Dir} {v : Square} {ls : List Square} (hj : jump b c king taken s d = some (v, ls)) :
          VerusRules.ends_after h (n + 1) king (setOf taken) (dn d) (ix v) e ↔
            ∃ t ∈ (if (ls.filter fun t => canJump b c (king || t.2 = lastRank c) (v :: taken) t) = [] then ls
              else ls.filter fun t => canJump b c (king || t.2 = lastRank c) (v :: taken) t),
              ∃ m ∈ captures b c src (n + 1) (king || t.2 = lastRank c) (v :: taken) t, ending m = e := by
        have hd := jump_dark hs hj
        have ht' : ∀ t ∈ v :: taken, t ∈ darkSquares := by
          intro t h; rcases List.mem_cons.mp h with rfl | h
          · exact hd.1
          · exact ht t h
        have less : nat (((n + 1 : Nat) : Int) - 1) = n := by
          unfold nat; rw [ite_eq_left (by omega)]; omega
        have dark {t : Square} (hm : t ∈ (if (ls.filter fun t =>
            canJump b c (king || t.2 = lastRank c) (v :: taken) t) = [] then ls
              else ls.filter fun t => canJump b c (king || t.2 = lastRank c) (v :: taken) t)) :
            t ∈ darkSquares := by
          split at hm
          · exact hd.2 t hm
          · exact hd.2 t (List.mem_filter.mp hm).1
        rw [VerusRules.ends_after, less]
        constructor
        · rintro ⟨-, i, ⟨-, hl⟩, hr⟩
          obtain ⟨t, hm, rfl⟩ := (may_land_ix hh king ht hs hj i).mp hl
          rw [crowned_ix hh king (dark hm), setOf_cons, ih _ _ t ht' (dark hm)] at hr
          exact ⟨t, hm, hr⟩
        · rintro ⟨t, hm, hr⟩
          rw [← ih _ _ t ht' (dark hm), ← crowned_ix hh king (dark hm), ← setOf_cons] at hr
          exact ⟨by omega, ix t, ⟨ix_range t, (may_land_ix hh king ht hs hj _).mpr ⟨t, hm, rfl⟩⟩, hr⟩
      constructor
      · rintro ⟨i, ⟨hi, hv⟩, ha⟩
        obtain ⟨d, rfl⟩ := exists_dir i hi
        rw [victim_ix hh king ht hs d] at hv ha
        cases hj : jump b c king taken s d with
        | none => simp [hj] at hv
        | some j =>
          obtain ⟨v, ls⟩ := j
          rw [hj] at ha
          obtain ⟨t, hm, m, hr, he⟩ := (after hj).mp ha
          refine ⟨m, ⟨d, Lines.mem_all d, ?_⟩, he⟩
          simp only [hj, List.mem_flatMap]
          exact ⟨t, hm, hr⟩
      · rintro ⟨m, ⟨d, -, hm⟩, he⟩
        cases hj : jump b c king taken s d with
        | none => simp [hj] at hm
        | some j =>
          obtain ⟨v, ls⟩ := j
          simp only [hj, List.mem_flatMap] at hm
          obtain ⟨t, hm, hr⟩ := hm
          refine ⟨dn d, ⟨dn_range d, ?_⟩, ?_⟩
          · rw [victim_ix hh king ht hs d, hj]; simp
          · rw [victim_ix hh king ht hs d, hj]
            exact (after hj).mpr ⟨t, hm, m, hr, he⟩
    · simp only [mt (can_jump_ix hh king ht hs).mp hc, hc, ite_false]
      exact ended src king ht s e

end

/-! ## Positions -/

def board (b : VerusRules.Pieces) : Board := fun s =>
  if s ∈ darkSquares then
    if has b.white s then some ⟨.white, has b.kings s⟩
    else if has b.black s then some ⟨.black, has b.kings s⟩
    else none
  else none

def other : Color → Color | .white => .black | .black => .white

theorem ne_iff_other {a c : Color} : a ≠ c ↔ a = other c := by cases a <;> cases c <;> decide

/-- Pieces of one side, as `rules.rs` names them. -/
noncomputable abbrev mine (b : VerusRules.Pieces) (c : Color) : Set32 := VerusRules.own b (c = .white)
noncomputable abbrev theirs (b : VerusRules.Pieces) (c : Color) : Set32 := VerusRules.own b (¬c = .white)

theorem disjoint_at {b : VerusRules.Pieces} (hb : b.white &&& b.black = 0) {s : Square}
    (hw : has b.white s = true) : has b.black s = false := by
  have : has (b.white &&& b.black) s = false := by rw [hb]; simp [has]
  simpa [has, hw, BitVec.getLsbD_and, -BitVec.getLsbD_eq_getElem] using
    (by simpa [has, BitVec.getLsbD_and, -BitVec.getLsbD_eq_getElem] using this : _ → _) (by simpa [has] using hw)

theorem board_at {b : VerusRules.Pieces} (c : Color) {s : Square} (hs : s ∈ darkSquares)
    (hd : ¬(VerusRules.contains (mine b c) (ix s) ∧ VerusRules.contains (theirs b c) (ix s))) :
    board b s = if VerusRules.contains (mine b c) (ix s) then some ⟨c, has b.kings s⟩
      else if VerusRules.contains (theirs b c) (ix s) then some ⟨other c, has b.kings s⟩ else none := by
  cases c <;> simp only [mine, theirs, VerusRules.own, contains_ix, reduceCtorEq, not_true_eq_false,
    not_false_eq_true, ite_true, ite_false] at hd ⊢ <;> simp only [board, hs, ite_true, other] <;>
    cases hw : has b.white s <;> cases hb : has b.black s <;> simp_all

section
variable {b : VerusRules.Pieces} (hb : b.white &&& b.black = 0)
include hb

theorem not_both (c : Color) (s : Square) :
    ¬(VerusRules.contains (mine b c) (ix s) ∧ VerusRules.contains (theirs b c) (ix s)) := by
  have := @disjoint_at b hb s
  cases c <;> simp only [mine, theirs, VerusRules.own, contains_ix, reduceCtorEq, not_true_eq_false,
    not_false_eq_true, ite_true, ite_false] <;> cases h : has b.white s <;> simp_all

theorem mine_ix (c : Color) {s : Square} (hs : s ∈ darkSquares) :
    VerusRules.contains (mine b c) (ix s) ↔ ∃ q, board b s = some q ∧ q.color = c := by
  have hn := not_both hb c s
  rw [board_at c hs hn]
  by_cases h₁ : VerusRules.contains (mine b c) (ix s) <;>
    by_cases h₂ : VerusRules.contains (theirs b c) (ix s) <;> simp [h₁, h₂] <;> cases c <;> simp [other]

theorem theirs_ix (c : Color) {s : Square} (hs : s ∈ darkSquares) :
    VerusRules.contains (theirs b c) (ix s) ↔ ∃ q, board b s = some q ∧ q.color ≠ c := by
  have hn := not_both hb c s
  rw [board_at c hs hn]
  by_cases h₁ : VerusRules.contains (mine b c) (ix s) <;>
    by_cases h₂ : VerusRules.contains (theirs b c) (ix s) <;> simp_all <;> cases c <;> simp [other]

omit hb in
theorem king_ix {s : Square} {q : Piece} (h : board b s = some q) :
    VerusRules.contains b.kings (ix s) ↔ q.king = true := by
  rw [contains_ix]
  simp only [board] at h
  split at h
  · split at h
    · cases h; rfl
    · split at h
      · cases h; rfl
      · simp at h
  · simp at h

omit hb in
theorem occ_ix : Occ (b.white ||| b.black) (board b) := by
  intro t ht
  rw [contains_ix]
  simp only [has, BitVec.getLsbD_or, board, ht, ite_true]
  by_cases h : b.white.getLsbD (index t) = true <;> by_cases h' : b.black.getLsbD (index t) = true <;> simp [h, h']

theorem hunts (c : Color) {s : Square} (hs : s ∈ darkSquares) {p : Piece} (hp : board b s = some p)
    (hc : p.color = c) : Hunts (VerusRules.hunt b (c = .white) (ix s)) (lift (board b) s) c where
  occ t ht := by
    have hbit : has (VerusRules.bit (ix s)) t = decide (t = s) := by
      have := has_setOf (l := [s]) (by simpa using hs) ht
      rw [← setOf_cons] at this
      simp only [List.mem_singleton] at this
      rw [show setOf [] = 0#32 from rfl, BitVec.zero_or] at this
      by_cases e : t = s <;> simp_all
    have ho := occ_ix (b := b) t ht
    rw [contains_ix] at ho ⊢
    simp only [VerusRules.hunt, lift]
    unfold has at ho hbit ⊢
    rw [BitVec.getLsbD_and, BitVec.getLsbD_not, hbit]
    by_cases e : t = s
    · simp [e]
    · simp only [e, decide_false, Bool.not_false, Bool.and_true, index_lt, decide_true, ite_false]; exact ho
  enemy t ht := by
    simp only [VerusRules.hunt, lift]
    rw [show VerusRules.own b (¬c = .white) = theirs b c from rfl, theirs_ix hb c ht]
    by_cases e : t = s
    · subst e; simp [hp, hc]
    · simp [e]
  last t ht := by
    have key : ∀ t ∈ darkSquares, (has VerusRules.WHITE_PROMOTES t = true ↔ t.2 = 7) ∧
        (has VerusRules.BLACK_PROMOTES t = true ↔ t.2 = 0) := by decide +kernel
    simp only [VerusRules.hunt, VerusRules.promotion, contains_ix]
    cases c <;> simp [lastRank, key t ht]

/-! ## Moves -/

/-- A move of `Rules.lean` in the words of `rules.rs`. -/
def act (m : Move) : VerusRules.Act := { «from» := ix m.src, «end» := ending m }

omit hb in
theorem slide_empty (b : Board) (d : Dir) : ∀ n s, ∀ t ∈ slide b d n s, b t = none := by
  intro n
  induction n with
  | zero => intro s t ht; simp [slide] at ht
  | succ n ih =>
    intro s t ht
    simp only [slide] at ht
    split at ht
    · split at ht
      · rcases List.mem_cons.mp ht with rfl | ht
        · assumption
        · exact ih _ t ht
      · simp at ht
    · simp at ht

omit hb in
theorem jump_empty {b : Board} {c king taken s d v ls} (h : jump b c king taken s d = some (v, ls)) :
    ∀ t ∈ ls, b t = none := by
  rw [jump_eq] at h
  split at h
  · simp at h
  · split at h
    · simp at h
    · split at h
      · simp at h
      · simp only [Option.some.injEq, Prod.mk.injEq] at h
        rw [← h.2]; exact slide_empty b d _ _

omit hb in
/-- Where captures start and end. -/
theorem captures_squares (b : Board) (c : Color) (src : Square) (fuel : Nat) :
    ∀ king taken s m, s ∈ darkSquares → b s = none → (∀ t ∈ taken, t ∈ darkSquares) →
      m ∈ captures b c src fuel king taken s →
      m.src = src ∧ m.dst ∈ darkSquares ∧ b m.dst = none ∧ ∀ t ∈ m.taken, t ∈ darkSquares := by
  induction fuel with
  | zero => intro _ _ _ _ _ _ _ h; simp [captures] at h
  | succ n ih =>
    intro king taken s m hs he ht h
    unfold captures at h
    split at h
    · simp only [List.mem_flatMap] at h
      obtain ⟨d, -, h⟩ := h
      split at h
      · simp at h
      · next v ls hj =>
        simp only [List.mem_flatMap] at h
        obtain ⟨t, hm, h⟩ := h
        have hd := jump_dark hs hj
        have hm : t ∈ ls := by
          split at hm
          · exact hm
          · exact (List.mem_filter.mp hm).1
        refine ih _ _ t m (hd.2 t hm) (jump_empty hj t hm) ?_ h
        intro u hu
        rcases List.mem_cons.mp hu with rfl | hu
        · exact hd.1
        · exact ht u hu
    · split at h
      · simp at h
      · simp only [List.mem_singleton] at h
        subst h
        exact ⟨rfl, hs, he, ht⟩

omit hb in
theorem mem_ownMoves {gen : Board → Square → Piece → List Move} {b : Board} {c : Color} {m : Move} :
    m ∈ ownMoves gen b c ↔ ∃ s ∈ darkSquares, ∃ p, b s = some p ∧ p.color = c ∧ m ∈ gen b s p := by
  simp only [ownMoves, ownMovesOn, List.mem_flatMap]
  constructor
  · rintro ⟨s, hs, h⟩
    split at h
    · next p hp =>
      split at h
      · next hc => exact ⟨s, hs, p, hp, hc, h⟩
      · simp at h
    · simp at h
  · rintro ⟨s, hs, p, hp, hc, h⟩
    exact ⟨s, hs, by simp [hp, hc, h]⟩

omit hb in
theorem few_targets (b : Board) (c : Color) (s : Square) (h : (pieces b (other c)).length ≤ 12) :
    (targets (lift b s) c []).length ≤ 12 := by
  refine Nat.le_trans ?_ h
  simp only [targets, pieces, ← List.countP_eq_length_filter]
  apply List.countP_mono_left
  intro t _ ht
  simp only [lift] at ht
  by_cases e : t = s
  · simp [e] at ht
  · cases hq : b t with
    | none => simp [e, hq] at ht
    | some q => simpa [e, hq, ne_iff_other] using ht

/-- Captures are the same. -/
theorem captures_agree (c : Color) (few : (pieces (board b) (other c)).length ≤ 12) (a : VerusRules.Act) :
    VerusRules.captures b (c = .white) a ↔ ∃ m ∈ ownMoves captureMoves (board b) c, act m = a := by
  obtain ⟨i, e⟩ := a
  have series {s : Square} (hs : s ∈ darkSquares) {p : Piece} (hp : board b s = some p) (hc : p.color = c) :
      VerusRules.ends (VerusRules.hunt b (c = .white) (ix s)) 32 (VerusRules.contains b.kings (ix s)) 0 (ix s) e ↔
        ∃ m ∈ captureMoves (board b) s p, ending m = e := by
    rw [propext (king_ix hp)]
    have := ends_ix (hunts hb c hs hp hc) s e 32 p.king [] s (by simp) hs
    rw [show setOf [] = (0 : Set32) from rfl] at this
    rw [this, thirteen_is_enough _ c s p.king s hs (few_targets _ c s few) 20, captureMoves, hc]
  have squares {s : Square} (hs : s ∈ darkSquares) {p : Piece} {m : Move} (hm : m ∈ captureMoves (board b) s p) :=
    captures_squares _ _ s 13 p.king [] s m hs (by simp [lift]) (by simp) hm
  constructor
  · rintro ⟨hi, ho, he⟩
    obtain ⟨s, hs, rfl⟩ := exists_square i hi
    obtain ⟨p, hp, hc⟩ := (mine_ix hb c hs).mp ho
    obtain ⟨m, hm, rfl⟩ := (series hs hp hc).mp he
    exact ⟨m, mem_ownMoves.mpr ⟨s, hs, p, hp, hc, hm⟩, by rw [act, (squares hs hm).1]⟩
  · rintro ⟨m, hm, ha⟩
    obtain ⟨s, hs, p, hp, hc, hm⟩ := mem_ownMoves.mp hm
    rw [act, (squares hs hm).1, VerusRules.Act.mk.injEq] at ha
    obtain ⟨rfl, rfl⟩ := ha
    exact ⟨ix_range s, (mine_ix hb c hs).mpr ⟨p, hp, hc⟩, (series hs hp hc).mpr ⟨m, hm, rfl⟩⟩

/-- Moves without a capture are the same. -/
theorem quiet_agree (c : Color) (a : VerusRules.Act) :
    VerusRules.quiet b (c = .white) a ↔ ∃ m ∈ ownMoves quietMoves (board b) c, act m = a := by
  obtain ⟨i, to, taken, king⟩ := a
  have last {t : Square} (ht : t ∈ darkSquares) :
      (VerusRules.rank (ix t) = VerusRules.last_rank (c = .white)) ↔ t.2 = lastRank c := by
    rw [rank_ix ht]; cases c <;> simp [VerusRules.last_rank, lastRank] <;> omega
  have zero : setOf [] = (0 : Set32) := rfl
  have one {s : Square} (hs : s ∈ darkSquares) {p : Piece} (hp : board b s = some p) (hc : p.color = c) :
      VerusRules.quiet b (c = .white) ⟨ix s, to, taken, king⟩ ↔
        ∃ m ∈ quietMoves (board b) s p, act m = ⟨ix s, to, taken, king⟩ := by
    have own : VerusRules.contains (VerusRules.own b (c = .white)) (ix s) := (mine_ix hb c hs).mpr ⟨p, hp, hc⟩
    have slide (d : Dir) : VerusRules.slides (b.white ||| b.black) (dn d) (ix s) to ↔
        ∃ t ∈ slide (board b) d 7 s, ix t = to := slides_ix occ_ix d to 7 s hs (room_le hs d)
    have walk (d : Dir) : (VerusRules.step (dn d) (ix s) = some to ∧ ¬VerusRules.contains (b.white ||| b.black) to) ↔
        ∃ t ∈ Shashki.slide (board b) d 1 s, ix t = to := by
      have := landings ⟨b.white ||| b.black, 0, 0⟩ (board b) occ_ix false d hs to
      simpa only [VerusRules.lands, Bool.false_eq_true, ite_false] using this
    simp only [VerusRules.quiet, propext (king_ix hp), own, ix_range s, true_and, and_self]
    cases hk : p.king with
    | true =>
      simp only [quietMoves, hk, ite_true, true_or, List.mem_flatMap, List.mem_map]
      constructor
      · rintro ⟨rfl, rfl, i, hi, h⟩
        obtain ⟨d, rfl⟩ := exists_dir i hi
        obtain ⟨t, ht, rfl⟩ := (slide d).mp h
        exact ⟨⟨s, t, [], true⟩, ⟨d, Lines.mem_all d, t, ht, rfl⟩, by simp [act, ending, zero]⟩
      · rintro ⟨m, ⟨d, -, t, ht, rfl⟩, ha⟩
        simp only [act, ending, zero, VerusRules.Act.mk.injEq, VerusRules.End.mk.injEq, true_and] at ha
        obtain ⟨rfl, rfl, rfl⟩ := ha
        exact ⟨rfl, rfl, dn d, dn_range d, (slide d).mpr ⟨t, ht, rfl⟩⟩
    | false =>
      have steps : (¬VerusRules.contains (b.white ||| b.black) to ∧
          if c = .white then VerusRules.step 0 (ix s) = some to ∨ VerusRules.step 1 (ix s) = some to
          else VerusRules.step 2 (ix s) = some to ∨ VerusRules.step 3 (ix s) = some to) ↔
          ∃ d ∈ forward c, ∃ t ∈ Shashki.slide (board b) d 1 s, ix t = to := by
        simp only [← walk]
        cases c <;> simp [forward, dn] <;> grind
      simp only [quietMoves, hk, Bool.false_eq_true, ite_false, false_or, List.mem_flatMap, List.mem_map, steps, hc]
      constructor
      · rintro ⟨rfl, rfl, d, hd, t, ht, rfl⟩
        have hdark := slide_dark _ d 1 s hs t ht
        exact ⟨_, ⟨d, hd, t, ht, rfl⟩, by simp [act, ending, zero, last hdark]⟩
      · rintro ⟨m, ⟨d, hd, t, ht, rfl⟩, ha⟩
        have hdark := slide_dark _ d 1 s hs t ht
        simp only [act, ending, zero, VerusRules.Act.mk.injEq, VerusRules.End.mk.injEq, true_and] at ha
        obtain ⟨rfl, rfl, rfl⟩ := ha
        exact ⟨rfl, by simp [last hdark], d, hd, t, ht, rfl⟩
  constructor
  · intro h
    obtain ⟨s, hs, rfl⟩ := exists_square i h.1
    obtain ⟨p, hp, hc⟩ := (mine_ix hb c hs).mp h.2.1
    obtain ⟨m, hm, ha⟩ := (one hs hp hc).mp h
    exact ⟨m, mem_ownMoves.mpr ⟨s, hs, p, hp, hc, hm⟩, ha⟩
  · rintro ⟨m, hm, ha⟩
    obtain ⟨s, hs, p, hp, hc, hm⟩ := mem_ownMoves.mp hm
    have src : m.src = s := by
      simp only [quietMoves] at hm
      split at hm <;> simp only [List.mem_flatMap, List.mem_map] at hm <;> obtain ⟨_, -, _, -, rfl⟩ := hm <;> rfl
    have : i = ix s := by rw [← src]; exact (congrArg VerusRules.Act.from ha).symm
    subst this
    exact (one hs hp hc).mpr ⟨m, hm, ha⟩

/-- **The legal moves are the same**: those that Verus proves the engine to list are those of `Rules.lean`. -/
theorem legal_moves_agree (c : Color) (few : (pieces (board b) (other c)).length ≤ 12) (a : VerusRules.Act) :
    VerusRules.legal b (c = .white) a ↔ ∃ m ∈ legalMoves (board b) c, act m = a := by
  simp only [VerusRules.legal, captures_agree hb c few, quiet_agree hb c, legalMoves]
  cases h : ownMoves captureMoves (board b) c with
  | nil => simp
  | cons m ms =>
    constructor
    · rintro (h' | ⟨-, hn⟩)
      · exact h'
      · exact absurd ⟨m, by simp, rfl⟩ (hn (act m))
    · exact .inl

omit hb in
/-- What a legal move touches. -/
theorem legal_squares (c : Color) {m : Move} (hm : m ∈ legalMoves (board b) c) :
    m.src ∈ darkSquares ∧ m.dst ∈ darkSquares ∧ (∃ q, board b m.src = some q ∧ q.color = c) ∧
      (board b m.dst = none ∨ m.dst = m.src) ∧ ∀ t ∈ m.taken, t ∈ darkSquares := by
  have cap (hm : m ∈ ownMoves captureMoves (board b) c) : m.src ∈ darkSquares ∧ m.dst ∈ darkSquares ∧
      (∃ q, board b m.src = some q ∧ q.color = c) ∧ (board b m.dst = none ∨ m.dst = m.src) ∧
      ∀ t ∈ m.taken, t ∈ darkSquares := by
    obtain ⟨s, hs, p, hp, hc, hm⟩ := mem_ownMoves.mp hm
    obtain ⟨rfl, hd, he, ht⟩ := captures_squares _ _ s 13 p.king [] s m hs (by simp [lift]) (by simp) hm
    refine ⟨hs, hd, ⟨p, hp, hc⟩, ?_, ht⟩
    by_cases e : m.dst = m.src
    · exact .inr e
    · exact .inl (by simpa [lift, e] using he)
  unfold legalMoves at hm
  split at hm
  · obtain ⟨s, hs, p, hp, hc, hm⟩ := mem_ownMoves.mp hm
    simp only [quietMoves] at hm
    split at hm <;> simp only [List.mem_flatMap, List.mem_map] at hm <;> obtain ⟨d, -, t, ht, rfl⟩ := hm <;>
      exact ⟨hs, slide_dark _ d _ s hs t ht, ⟨p, hp, hc⟩, .inl (slide_empty _ d _ s t ht), by simp⟩
  · next h => exact cap (h ▸ hm)

omit hb in
theorem taken_theirs (c : Color) {m : Move} (hm : m ∈ legalMoves (board b) c) :
    ∀ v ∈ m.taken, ∃ q, board b v = some q ∧ q.color ≠ c := by
  have cap (hm : m ∈ ownMoves captureMoves (board b) c) : ∀ v ∈ m.taken, ∃ q, board b v = some q ∧ q.color ≠ c := by
    obtain ⟨s, hs, p, hp, hc, hm⟩ := mem_ownMoves.mp hm
    intro v hv
    obtain ⟨q, hq, hn⟩ := taken_enemies _ _ s 13 p.king [] s m (by simp) hm v hv
    simp only [lift] at hq
    split at hq
    · cases hq
    · exact ⟨q, hq, hc ▸ hn⟩
  unfold legalMoves at hm
  split at hm
  · obtain ⟨s, hs, p, hp, hc, hm⟩ := mem_ownMoves.mp hm
    simp only [quietMoves] at hm
    split at hm <;> simp only [List.mem_flatMap, List.mem_map] at hm <;> obtain ⟨d, -, t, ht, rfl⟩ := hm <;> simp
  · next h => exact cap (h ▸ hm)

/-- **The positions after a move are the same.** -/
theorem positions_agree (c : Color) {m : Move} (hm : m ∈ legalMoves (board b) c) {after : VerusRules.Pieces}
    (h : VerusRules.plays b (c = .white) (act m) after) : board after = play (board b) c m := by
  obtain ⟨hs, hd, hsrc, hdst, ht⟩ := legal_squares c hm
  obtain ⟨hm₁, hm₂, hm₃⟩ := h
  funext t
  by_cases hdark : t ∈ darkSquares
  · have r := ix_range t
    have a₁ := hm₁ (ix t) r
    have a₂ := hm₂ (ix t) r
    have a₃ := hm₃ (ix t) r
    simp only [act, ending, ix_inj hdark hd, ix_inj hdark hs, ne_eq] at a₁ a₂ a₃
    rw [show VerusRules.contains (setOf m.taken) (ix t) = (t ∈ m.taken) from
      propext ((contains_ix _ _).trans (has_setOf ht hdark))] at a₂ a₃
    have o := mine_ix hb c hdark
    have e := theirs_ix hb c hdark
    have nb := not_both hb c t
    -- The piece that moves does not land on one of the other side.
    have free : t = m.dst → ¬VerusRules.contains (theirs b c) (ix t) := by
      rintro rfl h
      obtain ⟨q, hq, hc⟩ := e.mp h
      rcases hdst with hn | hn
      · rw [hn] at hq; cases hq
      · obtain ⟨q', hq', hc'⟩ := hsrc
        rw [hn, hq'] at hq; cases hq; exact hc hc'
    have both : ¬(VerusRules.contains (mine after c) (ix t) ∧ VerusRules.contains (theirs after c) (ix t)) := by
      simp only [mine, theirs] at nb free ⊢
      rw [a₁, a₂]
      rintro ⟨h₁ | h₁, h₂, -⟩
      · exact free h₁ h₂
      · exact nb ⟨h₁.1, h₂⟩
    rw [board_at c hdark both]
    simp only [play, mine, theirs, a₁, a₂]
    have k := a₃
    rw [contains_ix, contains_ix] at k
    by_cases h₁ : t = m.dst
    · simp only [h₁, ite_true, true_or] at k ⊢
      rw [Bool.eq_iff_iff.mpr (Iff.of_eq k)]
    · simp only [h₁, ite_false, false_or] at k ⊢
      have notTaken : VerusRules.contains (mine b c) (ix t) → t ∉ m.taken := by
        intro ho hmem
        have hall : ∀ v ∈ m.taken, ∃ q, board b v = some q ∧ q.color ≠ c := taken_theirs c hm
        obtain ⟨q, hq, hc⟩ := hall t hmem
        exact nb ⟨ho, e.mpr ⟨q, hq, hc⟩⟩
      have notSrc : VerusRules.contains (theirs b c) (ix t) → t ≠ m.src := by
        rintro he rfl; exact nb ⟨o.mpr hsrc, he⟩
      have kings : t ≠ m.src → t ∉ m.taken → has after.kings t = has b.kings t := by
        intro h₂ h₃
        rw [Bool.eq_iff_iff, k]; simp [h₂, h₃]
      rw [board_at c hdark nb]
      simp only [mine, theirs] at nb notTaken notSrc ⊢
      clear k a₁ a₂ a₃ o e both free hm₁ hm₂ hm₃
      by_cases p₁ : VerusRules.contains (VerusRules.own b (c = .white)) (ix t) <;>
        by_cases p₂ : VerusRules.contains (VerusRules.own b (¬c = .white)) (ix t) <;>
        by_cases p₃ : t = m.src <;> by_cases p₄ : t ∈ m.taken <;>
        simp_all
  · have h₁ : t ≠ m.dst := fun e => hdark (e ▸ hd)
    simp [board, play, hdark, h₁]

end

/-- No side gets more pieces, so the limit of twelve holds in the whole game. -/
theorem pieces_stay_few {b : VerusRules.Pieces} (c c' : Color) {m : Move}
    (hm : m ∈ legalMoves (board b) c) :
    (pieces (play (board b) c m) c').length ≤ (pieces (board b) c').length := by
  obtain ⟨hs, hd, ⟨q, hq, hc⟩, hdst, -⟩ := legal_squares c hm
  simp only [pieces, ← List.countP_eq_length_filter]
  by_cases h : c' = c
  · subst h
    have count (l : List Square) (hn : l.Nodup) :
        l.countP (fun t => (play (board b) c' m t).any (·.color = c')) + (if m.src ∈ l then 1 else 0) ≤
          l.countP (fun t => (board b t).any (·.color = c')) + (if m.dst ∈ l then 1 else 0) := by
      induction l with
      | nil => simp
      | cons t l ih =>
        have ⟨hn₁, hn₂⟩ := List.nodup_cons.mp hn
        have ih := ih hn₂
        simp only [List.countP_cons, List.mem_cons]
        by_cases e₁ : t = m.src
        · subst e₁
          by_cases e₂ : m.src = m.dst
          · simp [hn₁, ← e₂, play, hq, hc] at ih ⊢; omega
          · simp [hn₁, e₂, Ne.symm e₂, play, hq, hc] at ih ⊢; omega
        · by_cases e₂ : t = m.dst
          · subst e₂
            simp [hn₁, Ne.symm e₁, play] at ih ⊢; omega
          · by_cases e₃ : t ∈ m.taken
            · simp [e₁, e₂, e₃, Ne.symm e₁, Ne.symm e₂, play] at ih ⊢; omega
            · simp [e₁, e₂, e₃, Ne.symm e₁, Ne.symm e₂, play] at ih ⊢; omega
    have := count darkSquares (by decide +kernel)
    simpa only [hs, hd, ite_true, Nat.add_le_add_iff_right] using this
  · apply List.countP_mono_left
    intro t _ ht
    simp only [play] at ht
    split at ht
    · simp [Ne.symm h] at ht
    · split at ht
      · simp at ht
      · exact ht

/-- The game starts from the same position, with twelve pieces a side. -/
theorem starts_agree :
    let b : VerusRules.Pieces := ⟨VerusRules.WHITE_START, VerusRules.BLACK_START, 0⟩
    (∀ s ∈ darkSquares, board b s = start s) ∧ b.white &&& b.black = 0 ∧ ∀ c, (pieces (board b) c).length = 12 := by
  refine ⟨by decide +kernel, by decide +kernel, fun c => ?_⟩
  cases c <;> decide +kernel

/-- `fine`, which Verus proves to hold throughout a game, includes what the theorems above ask for. -/
theorem fine_is_enough {b : VerusRules.Pieces} (h : VerusRules.fine b) : b.white &&& b.black = 0 := h.1

end Shashki.Link
