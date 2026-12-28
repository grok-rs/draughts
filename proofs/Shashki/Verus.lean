/-!
# What the Verus constructs in `verus/rules.rs` mean

`verus/to_lean.py` translates that file into `VerusRules.lean` with these. Where Verus leaves a value open, such as an
element past the end of a sequence, it is `anything` here: a constant of which nothing is known.
-/
namespace Verus

opaque anything {α : Type} [Inhabited α] : α

abbrev U32 := BitVec 32

/-- `x as u32` -/
def u32 (x : Int) : U32 := if 0 ≤ x ∧ x < 4294967296 then BitVec.ofNat 32 x.toNat else anything

/-- `x as nat` -/
def nat (x : Int) : Nat := if 0 ≤ x then x.toNat else anything

/-- `a >> b` and `a << b` -/
def shr (a b : U32) : U32 := if b < 32#32 then a >>> b else anything
def shl (a b : U32) : U32 := if b < 32#32 then a <<< b else anything

/-- `seq![...][i]` -/
def at' (l : List Int) (i : Int) : Int := if 0 ≤ i ∧ i < l.length then l.getD i.toNat 0 else anything

/-- `l.first()` and `l.drop_first()` -/
def first (l : List Int) : Int := match l with | x :: _ => x | [] => anything
def dropFirst (l : List Int) : List Int := match l with | _ :: r => r | [] => anything

theorem dropFirst_shorter {l : List Int} (h : l.length > 0) : (dropFirst l).length < l.length := by
  cases l with
  | nil => simp at h
  | cons x r => simp [dropFirst]

/-- `x->0` -/
def get (x : Option Int) : Int := match x with | some v => v | none => anything

end Verus
