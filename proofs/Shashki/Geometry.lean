import Shashki.Rules
import Std.Tactic.BVDecide
/-!
# The bitboard formulas of the engine agree with the rules

The definitions copy `bitboard.rs` and `movegen.rs`. Each theorem says what a formula means on
coordinates, for *every* board: the boards are variables, only the squares are enumerated.
-/
namespace Shashki.Bits
open Shashki

abbrev Set32 := BitVec 32

/-- `bitboard.rs: square` -/
def index : Square → Nat
  | (f, r) => (28 + (f + r) / 2 + 7 * ((r + 8 - f) / 2) + 32 - 28) % 32

def has (b : Set32) (s : Square) : Bool := b.getLsbD (index s)

def squares (p : Square → Bool) : Set32 :=
  darkSquares.foldl (fun b s => if p s then b ||| (1#32 <<< index s) else b) 0#32

def FILE_A : Set32 := 0x10101010#32
def FILE_H : Set32 := 0x08080808#32
/-- Squares where a piece can be captured. -/
def INNER : Set32 := 0xE78661E7#32

def RANK_1 : Set32 := squares (fun s => s.2 = 0)
def RANK_8 : Set32 := squares (fun s => s.2 = 7)

theorem ranks : RANK_1 = 0x10410400#32 ∧ RANK_8 = 0x00208208#32 := by decide +kernel

theorem masks_are_right :
    FILE_A = squares (fun s => s.1 = 0) ∧ FILE_H = squares (fun s => s.1 = 7) ∧
    INNER = squares (fun s => 0 < s.1 ∧ s.1 < 7 ∧ 0 < s.2 ∧ s.2 < 7) := by decide +kernel

/-- The 32 dark squares get the 32 different bits. -/
theorem index_is_one_to_one :
    (darkSquares.map index).Nodup ∧ (darkSquares.map index).length = 32 ∧
    ∀ s ∈ darkSquares, index s < 32 := by decide +kernel

/-- `bitboard.rs: step`: the same rotation for every square. -/
def rotate : Dir → Nat
  | .upLeft => 7
  | .upRight => 1
  | .downRight => 25
  | .downLeft => 31

theorem step_is_a_rotation :
    ∀ s ∈ darkSquares, ∀ d ∈ Dir.all, ∀ t, step d s = some t → index t = (index s + rotate d) % 32 := by
  have h : ∀ s ∈ darkSquares, ∀ d ∈ Dir.all,
      (step d s).all (fun t => index t = (index s + rotate d) % 32) = true := by decide +kernel
  intro s hs d hd t ht
  simpa [ht] using h s hs d hd

/-- Turning the board by 180 degrees reverses the bits. -/
theorem half_turn_reverses :
    ∀ s ∈ darkSquares, index (7 - s.1, 7 - s.2) = 31 - index s := by decide +kernel

/-! ## The formulas of `movegen.rs` -/

/-- `man_targets` -/
def whiteLeft (men empty : Set32) : Set32 := men.rotateLeft 7 &&& empty &&& ~~~FILE_H
def whiteRight (men empty : Set32) : Set32 := men.rotateLeft 1 &&& empty &&& ~~~FILE_A
def blackLeft (men empty : Set32) : Set32 := men.rotateRight 1 &&& empty &&& ~~~FILE_H
def blackRight (men empty : Set32) : Set32 := men.rotateRight 7 &&& empty &&& ~~~FILE_A

/-- `jump_origins`, one direction each -/
def originsUL (enemy empty : Set32) : Set32 := ((enemy &&& INNER) &&& empty.rotateRight 7).rotateRight 7
def originsUR (enemy empty : Set32) : Set32 := ((enemy &&& INNER) &&& empty.rotateRight 1).rotateRight 1
def originsDR (enemy empty : Set32) : Set32 := ((enemy &&& INNER) &&& empty.rotateLeft 7).rotateLeft 7
def originsDL (enemy empty : Set32) : Set32 := ((enemy &&& INNER) &&& empty.rotateLeft 1).rotateLeft 1

def origins (enemy empty : Set32) : Set32 :=
  originsUL enemy empty ||| originsUR enemy empty ||| originsDR enemy empty ||| originsDL enemy empty

/-! ## What they should mean -/

/-- `t` can be reached by a quiet step of one of `men` in direction `d`; `back` is the opposite. -/
def arrives (men empty : Set32) (back : Dir) (t : Square) : Bool :=
  match step back t with
  | some s => has men s && has empty t
  | none => false

/-- A man on `s` can jump in direction `d`: an enemy next to it, an empty square right behind. -/
def jumps (enemy empty : Set32) (d : Dir) (s : Square) : Bool :=
  match step d s with
  | some v =>
    match step d v with
    | some l => has enemy v && has empty l
    | none => false
  | none => false

def jumpsAnywhere (enemy empty : Set32) (s : Square) : Bool :=
  jumps enemy empty .upLeft s || jumps enemy empty .upRight s ||
  jumps enemy empty .downRight s || jumps enemy empty .downLeft s

/-- Splits a statement about all dark squares into 32 about bits. -/
macro "each_square" : tactic =>
  `(tactic| (
    intro s hs
    rw [show darkSquares = [(0,0),(2,0),(4,0),(6,0),(1,1),(3,1),(5,1),(7,1),(0,2),(2,2),(4,2),(6,2),
      (1,3),(3,3),(5,3),(7,3),(0,4),(2,4),(4,4),(6,4),(1,5),(3,5),(5,5),(7,5),(0,6),(2,6),(4,6),(6,6),
      (1,7),(3,7),(5,7),(7,7)] by decide +kernel] at hs
    simp only [List.mem_cons, List.not_mem_nil, or_false] at hs
    rcases hs with h|h|h|h|h|h|h|h|h|h|h|h|h|h|h|h|
      h|h|h|h|h|h|h|h|h|h|h|h|h|h|h|h <;> subst h))

macro "bits" : tactic =>
  `(tactic| (
    simp [arrives, jumpsAnywhere, jumps, step, has, index, whiteLeft, whiteRight, blackLeft, blackRight,
      origins, originsUL, originsUR, originsDR, originsDL, FILE_A, FILE_H, INNER, -BitVec.getLsbD_eq_getElem]
    try bv_decide))

/-! The formulas need `valid`: a white man on rank 8 would come out on rank 1. The rules promote
such a man, and `Board::is_valid` in the engine refuses boards that have one. -/

theorem whiteLeft_is_right (men empty : Set32) (valid : men &&& RANK_8 = 0#32) :
    ∀ s ∈ darkSquares, has (whiteLeft men empty) s = arrives men empty .downRight s := by
  rw [ranks.2] at valid
  each_square <;> bits

theorem whiteRight_is_right (men empty : Set32) (valid : men &&& RANK_8 = 0#32) :
    ∀ s ∈ darkSquares, has (whiteRight men empty) s = arrives men empty .downLeft s := by
  rw [ranks.2] at valid
  each_square <;> bits

theorem blackLeft_is_right (men empty : Set32) (valid : men &&& RANK_1 = 0#32) :
    ∀ s ∈ darkSquares, has (blackLeft men empty) s = arrives men empty .upRight s := by
  rw [ranks.1] at valid
  each_square <;> bits

theorem blackRight_is_right (men empty : Set32) (valid : men &&& RANK_1 = 0#32) :
    ∀ s ∈ darkSquares, has (blackRight men empty) s = arrives men empty .upLeft s := by
  rw [ranks.1] at valid
  each_square <;> bits

/-- One mask for all directions is enough: `origins` finds exactly the squares a man can jump from. -/
theorem origins_are_right (enemy empty : Set32) :
    ∀ s ∈ darkSquares, has (origins enemy empty) s = jumpsAnywhere enemy empty s := by
  each_square <;> bits

/-- `men_captures`: whether a first jump can go on is answered with the board *before* the jump.
That is exact although the jump vacates its origin `s` and captures `v`. -/
theorem first_jump_needs_no_update (enemy empty : Set32) (d : Dir) :
    ∀ s ∈ darkSquares, ∀ v l, step d s = some v → step d v = some l →
      has enemy v = true → has empty s = false →
      jumpsAnywhere (enemy &&& ~~~(1#32 <<< index v)) (empty ||| 1#32 <<< index s) l =
        jumpsAnywhere enemy empty l := by
  each_square <;> cases d <;>
    (intro v l hv hl he hs
     simp [step] at hv
     try (subst hv; simp [step] at hl)
     try (subst hl; simp [has, index, -BitVec.getLsbD_eq_getElem] at he hs;
          simp [jumpsAnywhere, jumps, step, has, index, -BitVec.getLsbD_eq_getElem]; try bv_decide))

end Shashki.Bits
