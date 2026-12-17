import Std.Tactic.BVDecide
/-!
# The packed and narrow numbers of the engine lose nothing
-/
namespace Shashki.Arithmetic

/-! ## `moves.rs`: a move in 64 bits -/

def pack (src dst : BitVec 5) (taken : BitVec 32) (king final : BitVec 1) : BitVec 64 :=
  taken.zeroExtend 64 ||| src.zeroExtend 64 <<< 32 ||| dst.zeroExtend 64 <<< 37 |||
    king.zeroExtend 64 <<< 42 ||| final.zeroExtend 64 <<< 43

theorem move_fields (src dst : BitVec 5) (taken : BitVec 32) (king final : BitVec 1) :
    let m := pack src dst taken king final
    m.truncate 32 = taken ∧ (m >>> 32).truncate 5 = src ∧ (m >>> 37).truncate 5 = dst ∧
      (m >>> 42).truncate 1 = king ∧ (m >>> 43).truncate 1 = final := by
  unfold pack; refine ⟨?_, ?_, ?_, ?_, ?_⟩ <;> bv_decide

/-! ## `tt.rs`: an entry in 64 bits -/

def entry (hash : BitVec 64) (age : BitVec 4) (bound : BitVec 2) (depth : BitVec 7) (score : BitVec 14)
    (best : BitVec 7) : BitVec 64 :=
  hash <<< 34 ||| age.zeroExtend 64 <<< 30 ||| bound.zeroExtend 64 <<< 28 |||
    depth.zeroExtend 64 <<< 21 ||| score.zeroExtend 64 <<< 7 ||| best.zeroExtend 64

theorem entry_fields (hash : BitVec 64) (age : BitVec 4) (bound : BitVec 2) (depth : BitVec 7)
    (score : BitVec 14) (best : BitVec 7) :
    let e := entry hash age bound depth score best
    (e >>> 30).truncate 4 = age ∧ (e >>> 28).truncate 2 = bound ∧ (e >>> 21).truncate 7 = depth ∧
      (e >>> 7).truncate 14 = score ∧ e.truncate 7 = best := by
  unfold entry; refine ⟨?_, ?_, ?_, ?_, ?_⟩ <;> bv_decide

/-- The key test compares the low 30 bits of two hashes and nothing else. -/
theorem key_test (hash other : BitVec 64) (age : BitVec 4) (bound : BitVec 2) (depth : BitVec 7)
    (score : BitVec 14) (best : BitVec 7) :
    (entry hash age bound depth score best ^^^ other <<< 34) >>> 34 = 0#64 ↔
      hash.truncate 30 = other.truncate 30 := by
  unfold entry; constructor <;> intro h <;> bv_decide

/-- `bucket`: the index is inside the table. -/
theorem bucket_in_range (hash len : Nat) (h : hash < 2 ^ 64) (hl : 0 < len) : hash * len / 2 ^ 64 < len := by
  rw [Nat.div_lt_iff_lt_mul (by decide), Nat.mul_comm]
  exact Nat.mul_lt_mul_of_pos_left h hl

/-- Scores from -8192 to 8191 survive the 14 bits. -/
theorem score_round_trip (s : Int) (h : -8192 ≤ s) (h' : s < 8192) :
    (((s + 8192).toNat % 2 ^ 14 : Nat) : Int) - 8192 = s := by omega

/-! ## `nnue.rs`: 16 and 32 bits are enough -/

/-- The bias and at most 24 columns, each within ±1260. -/
theorem accumulator_fits (bias : Int) (column : List Int) (hb : bias.natAbs ≤ 1260)
    (hc : ∀ w ∈ column, w.natAbs ≤ 1260) (hl : column.length ≤ 24) :
    -32768 ≤ bias + column.sum ∧ bias + column.sum ≤ 32767 := by
  have : column.sum.natAbs ≤ 1260 * column.length := by
    clear hl
    induction column with
    | nil => simp
    | cons w l ih =>
      have h₁ := hc w (by simp)
      have h₂ := ih fun x hx => hc x (by simp [hx])
      simp only [List.sum_cons, List.length_cons]
      omega
  omega

/-- Updates wrap around at 16 bits. That does no harm, whatever the order of additions and
subtractions, as long as the true sum fits at the end. -/
theorem wrapping_is_harmless (start : Int) (changes : List Int)
    (h : -32768 ≤ start + changes.sum) (h' : start + changes.sum ≤ 32767) :
    (changes.foldl (fun a w => a + BitVec.ofInt 16 w) (BitVec.ofInt 16 start)).toInt = start + changes.sum := by
  have : ∀ s, changes.foldl (fun a w => a + BitVec.ofInt 16 w) (BitVec.ofInt 16 s) =
      BitVec.ofInt 16 (s + changes.sum) := by
    clear h h'
    induction changes with
    | nil => simp
    | cons w l ih =>
      intro s
      simp only [List.foldl_cons, ← BitVec.ofInt_add, ih, List.sum_cons, Int.add_assoc]
  rw [this, BitVec.toInt_ofInt]
  simp only [Int.bmod_def]
  omega

/-- `a * w` with a clipped activation and an output weight fits 16 bits: the reason for the
limit 181. With 182 it would not. -/
theorem product_fits (a w : BitVec 16) (h₀ : (0#16).sle a) (h₁ : a.sle 181#16)
    (h₂ : (-181#16).sle w) (h₃ : w.sle 181#16) :
    (a * w).signExtend 32 = a.signExtend 32 * w.signExtend 32 := by bv_decide

theorem one_more_would_not_fit : (182#16 * 182#16).toInt ≠ 182 * 182 := by decide

/-- `validate` bounds the sum of all magnitudes, so no partial sum of the output layer can leave
32 bits either, in whatever order it is added up. -/
theorem output_fits (terms : List (Int × Int)) (limit : Nat)
    (ha : ∀ t ∈ terms, 0 ≤ t.1 ∧ t.1 ≤ 181)
    (hs : (terms.map fun (t : Int × Int) => t.2.natAbs * (181 * 181)).sum ≤ limit) :
    (terms.map fun (t : Int × Int) => t.1 * t.1 * t.2).sum.natAbs ≤ limit := by
  refine Nat.le_trans ?_ hs
  clear hs
  induction terms with
  | nil => simp
  | cons t l ih =>
    have ih := ih fun x hx => ha x (by simp [hx])
    have ⟨h₀, h₁⟩ := ha t (by simp)
    have sq : (t.1 * t.1).natAbs ≤ 181 * 181 := by
      rw [Int.natAbs_mul]; exact Nat.mul_le_mul (by omega) (by omega)
    have : (t.1 * t.1 * t.2).natAbs ≤ t.2.natAbs * (181 * 181) := by
      rw [Int.natAbs_mul, Nat.mul_comm]; exact Nat.mul_le_mul_left _ sq
    simp only [List.map_cons, List.sum_cons]
    omega

end Shashki.Arithmetic
