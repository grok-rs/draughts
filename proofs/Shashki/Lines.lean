import Shashki.Geometry
/-!
# Flying kings: the lookup tables of `tables.rs`

An entry is found by multiplying the occupancy of a line by a "magic" number. Shown here: the entry
says what the rules say, only the line's own squares matter, and no two occupancies of a line share
a table slot, so nothing is overwritten when the table is built.
-/
namespace Shashki.Lines
open Shashki Shashki.Bits

/-- The squares from `s` on in one direction. -/
def ray (d : Dir) : Nat → Square → List Square
  | 0, _ => []
  | n + 1, s =>
    match step d s with
    | some t => t :: ray d n t
    | none => []

/-- The first piece, if the square right behind it is empty. `e` tells which squares are empty. -/
def hit (e : Square → Bool) : List Square → Option Square
  | v :: l :: rest => if e v then hit e (l :: rest) else if e l then some v else none
  | _ => none

theorem slide_eq (b : Board) (d : Dir) :
    ∀ n s, slide b d n s = (ray d n s).takeWhile fun t => b t = none := by
  intro n
  induction n with
  | zero => intro s; rfl
  | succ n ih =>
    intro s
    simp only [slide, ray]
    cases step d s with
    | none => rfl
    | some t => by_cases h : b t = none <;> simp [h, ih]

/-- The part of `jump` that looks for the victim of a king. -/
def victim (b : Board) (d : Dir) (n : Nat) (s : Square) : Option Square :=
  match step d ((slide b d n s).getLast?.getD s) with
  | none => none
  | some v =>
    if b v = none then none
    else
      match step d v with
      | some l => if b l = none then some v else none
      | none => none

theorem victim_eq (b : Board) (d : Dir) :
    ∀ n s, victim b d n s = hit (fun t => b t = none) (ray d (n + 2) s) := by
  intro n
  induction n with
  | zero =>
    intro s
    simp only [victim, slide, ray, List.getLast?_nil, Option.getD_none]
    cases step d s with
    | none => rfl
    | some v =>
      dsimp only
      cases step d v with
      | none => simp [hit]
      | some l => by_cases h : b v = none <;> simp [hit, h]
  | succ n ih =>
    intro s
    cases h : step d s with
    | none => simp [victim, slide, ray, h, hit]
    | some t =>
      by_cases e : b t = none
      · have : victim b d (n + 1) s = victim b d n t := by
          simp only [victim, slide, h, e, ite_true]
          cases hl : slide b d n t <;> simp [List.getLast?_cons]
        rw [this, ih t]
        conv => rhs; rw [ray, h]
        simp only [ray]
        cases step d t <;> simp [hit, e]
      · simp only [victim, slide, h, e, ite_false, List.getLast?_nil, Option.getD_none, ray]
        cases step d t <;> simp [hit, e]

/-- A king's jump, in terms of `victim`. -/
theorem king_jump (b : Board) (c : Color) (taken : List Square) (s : Square) (d : Dir) :
    jump b c true taken s d =
      match victim b d 7 s with
      | none => none
      | some v =>
        match b v with
        | none => none
        | some q => if q.color = c ∨ v ∈ taken then none else some (v, slide b d 7 v) := by
  simp only [jump, victim, ite_true]
  cases step d ((slide b d 7 s).getLast?.getD s) with
  | none => rfl
  | some v =>
    dsimp only
    cases hq : b v with
    | none => simp
    | some q =>
      have unfold_once : slide b d 7 v =
          match step d v with
          | some t => if b t = none then t :: slide b d 6 t else []
          | none => [] := rfl
      cases hl : step d v with
      | none =>
        have : slide b d 7 v = [] := by rw [unfold_once, hl]
        simp [this]
      | some l =>
        by_cases e : b l = none
        · have : slide b d 7 v = l :: slide b d 6 l := by rw [unfold_once, hl]; simp [e]
          simp [this, e, hq]
        · have : slide b d 7 v = [] := by rw [unfold_once, hl]; simp [e]
          simp [this, e]

/-! ## Table entries -/

def first : Nat → Dir | 0 => .upLeft | _ => .upRight
def second : Nat → Dir | 0 => .downRight | _ => .downLeft

def bitsOf : List Nat → Set32
  | [] => 0#32
  | i :: l => 1#32 <<< i ||| bitsOf l

theorem getLsbD_bitsOf (l : List Nat) (i : Nat) (hi : i < 32) :
    (bitsOf l).getLsbD i = decide (i ∈ l) := by
  induction l with
  | nil => simp [bitsOf]
  | cons j l ih =>
    simp only [bitsOf, BitVec.getLsbD_or, ih, BitVec.getLsbD_shiftLeft, hi, decide_true, Bool.true_and,
      List.mem_cons]
    by_cases h : i = j
    · subst h; simp
    · by_cases h' : i < j
      · simp [h, h']
      · have : i - j ≠ 0 := by omega
        simp [h, h', BitVec.getLsbD_one, this]

/-- `tables.rs: entry`: (`reach`, `targets`) -/
def entry (s : Square) (line : Nat) (occ : Set32) : Set32 × Set32 :=
  let e t := !has occ t
  let (r₁, r₂) := (ray (first line) 7 s, ray (second line) 7 s)
  (bitsOf ((r₁.takeWhile e ++ r₂.takeWhile e).map index),
   bitsOf (((hit e r₁).toList ++ (hit e r₂).toList).map index))

def lineSquares (s : Square) (line : Nat) : List Nat :=
  (ray (first line) 7 s ++ ray (second line) 7 s).map index

def mask (s : Square) (line : Nat) : Set32 := bitsOf (lineSquares s line)

theorem rays_are_dark :
    ∀ s ∈ darkSquares, ∀ d ∈ Dir.all, (∀ t ∈ ray d 7 s, t ∈ darkSquares) ∧ ray d 9 s = ray d 7 s := by
  decide +kernel

theorem mem_all (d : Dir) : d ∈ Dir.all := by cases d <;> decide

theorem hit_congr {e e' : Square → Bool} :
    ∀ l : List Square, (∀ t ∈ l, e t = e' t) → hit e l = hit e' l
  | [], _ => rfl
  | [_], _ => rfl
  | v :: l :: rest, h => by
    have ih := hit_congr (l :: rest) fun t ht => h t (List.mem_cons_of_mem _ ht)
    simp only [hit, ih, h v (by simp), h l (by simp)]

theorem takeWhile_congr {e e' : Square → Bool} :
    ∀ l : List Square, (∀ t ∈ l, e t = e' t) → l.takeWhile e = l.takeWhile e'
  | [], _ => rfl
  | v :: l, h => by
    have ih := takeWhile_congr l fun t ht => h t (List.mem_cons_of_mem _ ht)
    simp only [List.takeWhile, ih, h v (by simp)]

/-- What `reach` lists is what the rules let a king slide to, and `targets` are the pieces that
`king_jump` finds, whenever `occ` describes the board. -/
theorem entry_is_right (b : Board) (occ : Set32) (h : ∀ t ∈ darkSquares, has occ t = (b t).isSome)
    (s : Square) (hs : s ∈ darkSquares) (line : Nat) :
    entry s line occ =
      (bitsOf ((slide b (first line) 7 s ++ slide b (second line) 7 s).map index),
       bitsOf (((victim b (first line) 7 s).toList ++ (victim b (second line) 7 s).toList).map index)) := by
  have key (d : Dir) : ∀ t ∈ ray d 7 s, (!has occ t) = decide (b t = none) := by
    intro t ht
    rw [h t ((rays_are_dark s hs d (mem_all d)).1 t ht)]
    cases b t <;> simp
  simp only [entry, slide_eq, victim_eq, (rays_are_dark s hs _ (mem_all _)).2,
    takeWhile_congr _ (key _), hit_congr _ (key _)]

/-- Only the squares of the line matter, so a table over their occupancies is enough. -/
theorem entry_needs_only_the_line (s : Square) (line : Nat) (occ : Set32) :
    entry s line (occ &&& mask s line) = entry s line occ := by
  have hi (t : Square) : index t < 32 := Nat.mod_lt _ (by decide)
  have key (t : Square) (ht : index t ∈ lineSquares s line) :
      (!has (occ &&& mask s line) t) = !has occ t := by
    simp only [has, mask, BitVec.getLsbD_and, getLsbD_bitsOf _ _ (hi t), ht, decide_true, Bool.and_true]
  have h₁ : ∀ t ∈ ray (first line) 7 s, (!has (occ &&& mask s line) t) = !has occ t := fun t ht =>
    key t (by simp only [lineSquares, List.map_append, List.mem_append]; exact .inl (List.mem_map_of_mem ht))
  have h₂ : ∀ t ∈ ray (second line) 7 s, (!has (occ &&& mask s line) t) = !has occ t := fun t ht =>
    key t (by simp only [lineSquares, List.map_append, List.mem_append]; exact .inr (List.mem_map_of_mem ht))
  simp only [entry, takeWhile_congr _ h₁, takeWhile_congr _ h₂, hit_congr _ h₁, hit_congr _ h₂]

/-! ## The multipliers -/

/-- `MAGICS`, by `2 * index + line` -/
def magics : List Nat := [
  0x01820504, 0x0300400D, 0x08812888, 0x08801015, 0x27310090, 0x14400023, 0x00000000, 0x02010805,
  0x00001114, 0x12401005, 0x00089241, 0x08202090, 0x00430411, 0x01401401, 0x80B18208, 0x02400000,
  0x08C29008, 0x01040800, 0x94400411, 0x46803000, 0x03058209, 0x00110200, 0x50406020, 0x22300320,
  0x11008221, 0x03848002, 0x40840405, 0x05088000, 0x800A0610, 0x40144000, 0x40201884, 0x40020820,
  0x01010082, 0x00003100, 0x62844241, 0x00148886, 0x81090190, 0x40404400, 0x18228020, 0x22042000,
  0x20210841, 0x41000402, 0xA0B20120, 0x10A00E40, 0x8988000A, 0x000000B0, 0x22021002, 0x80100230,
  0x02410403, 0x22081050, 0x60501084, 0x48040082, 0x08209010, 0x00911110, 0x19404460, 0x00002020,
  0x00000000, 0x31000101, 0x08C40140, 0x21004101, 0x04042860, 0x41004009, 0x03010880, 0x0200C282]

/-- `Line::magic_index` -/
def slot (s : Square) (line : Nat) (occ : Set32) : Nat :=
  ((occ &&& mask s line).toNat * magics.getD (2 * index s + line) 0 % 2 ^ 32) >>>
    (32 - (lineSquares s line).length)

/-- All occupancies of some squares. -/
def subsets : List Nat → List Set32
  | [] => [0#32]
  | i :: l => subsets l ++ (subsets l).map (1#32 <<< i ||| ·)

theorem restrict_mem (occ : Set32) (l : List Nat) :
    occ &&& bitsOf l ∈ subsets l := by
  have : occ &&& bitsOf l = bitsOf (l.filter occ.getLsbD) := by
    apply BitVec.eq_of_getLsbD_eq
    intro i hi
    simp [getLsbD_bitsOf _ i hi, -BitVec.getLsbD_eq_getElem, Bool.and_comm]
  rw [this]
  clear this
  induction l with
  | nil => simp [subsets, bitsOf]
  | cons i l ih =>
    simp only [subsets, List.mem_append, List.filter_cons]
    split
    · exact .inr (List.mem_map_of_mem ih)
    · exact .inl ih

theorem mem_subsets_and {l : List Nat} : ∀ {x : Set32}, x ∈ subsets l → x &&& bitsOf l = x := by
  induction l with
  | nil => intro x h; simp [subsets] at h; simp [h]
  | cons i l ih =>
    intro x h
    simp only [subsets, List.mem_append, List.mem_map] at h
    simp only [bitsOf]
    generalize 1#32 <<< i = bit at h ⊢
    rcases h with h | ⟨y, h, rfl⟩
    · have := ih h
      generalize bitsOf l = m at this
      bv_decide
    · have := ih h
      generalize bitsOf l = m at this
      bv_decide

/-! The check itself runs on plain numbers, which Lean's kernel computes quickly. -/

def subsetsNat : List Nat → List Nat
  | [] => [0]
  | i :: l => subsetsNat l ++ (subsetsNat l).map ((1 <<< i) % 2 ^ 32 ||| ·)

theorem subsets_toNat (l : List Nat) : (subsets l).map BitVec.toNat = subsetsNat l := by
  induction l with
  | nil => rfl
  | cons i l ih =>
    simp only [subsets, subsetsNat, List.map_append, List.map_map, ← ih]
    congr 1

/-- No number occurs twice, and none is in `seen`. -/
def distinct : List Nat → Nat → Bool
  | [], _ => true
  | x :: l, seen => !seen.testBit x && distinct l (seen ||| 2 ^ x)

theorem distinct_nodup : ∀ (l : List Nat) (seen : Nat), distinct l seen = true →
    l.Nodup ∧ ∀ x ∈ l, seen.testBit x = false
  | [], _, _ => by simp
  | x :: l, seen, h => by
    simp only [distinct, Bool.and_eq_true, Bool.not_eq_true'] at h
    have ⟨h₁, h₂⟩ := distinct_nodup l _ h.2
    simp only [Nat.testBit_or, Nat.testBit_two_pow, Bool.or_eq_false_iff, decide_eq_false_iff_not] at h₂
    refine ⟨List.nodup_cons.mpr ⟨fun hx => (h₂ x hx).2 rfl, h₁⟩, ?_⟩
    intro y hy
    rcases List.mem_cons.mp hy with rfl | hy
    · exact h.1
    · exact (h₂ y hy).1

def slotNat (magic bits x : Nat) : Nat := (x * magic % 2 ^ 32) >>> (32 - bits)

def lineIsFine (s : Square) (line : Nat) : Bool :=
  let l := lineSquares s line
  let slots := (subsetsNat l).map (slotNat (magics.getD (2 * index s + line) 0) l.length)
  slots.all (· < 2 ^ l.length) && distinct slots 0

theorem lines_are_fine : ∀ s ∈ darkSquares, ∀ line ∈ [0, 1], lineIsFine s line = true := by
  decide +kernel

/-- The magic property, checked for all 2562 occupancies: slots stay inside the line's block and
are all different. -/
theorem slots_differ (s : Square) (hs : s ∈ darkSquares) (line : Nat) (hl : line ∈ [0, 1]) :
    (∀ x ∈ subsets (lineSquares s line), slot s line x < 2 ^ (lineSquares s line).length) ∧
    ((subsets (lineSquares s line)).map (slot s line)).Nodup := by
  have fine := lines_are_fine s hs line hl
  have same : (subsets (lineSquares s line)).map (slot s line) =
      (subsetsNat (lineSquares s line)).map
        (slotNat (magics.getD (2 * index s + line) 0) (lineSquares s line).length) := by
    rw [← subsets_toNat, List.map_map]
    apply List.map_congr_left
    intro x hx
    simp only [slot, slotNat, mask, mem_subsets_and hx, Function.comp]
  simp only [lineIsFine, ← same, Bool.and_eq_true, List.all_eq_true, decide_eq_true_eq] at fine
  exact ⟨fun x hx => fine.1 _ (List.mem_map_of_mem hx), (distinct_nodup _ _ fine.2).1⟩

theorem nodup_map {α β} {f : α → β} :
    ∀ {l : List α}, (l.map f).Nodup → ∀ x ∈ l, ∀ y ∈ l, f x = f y → x = y
  | [], _, _, hx, _, _, _ => by simp at hx
  | a :: l, h, x, hx, y, hy, e => by
    simp only [List.map_cons, List.nodup_cons, List.mem_map, not_exists, not_and] at h
    rcases List.mem_cons.mp hx with rfl | hx' <;> rcases List.mem_cons.mp hy with rfl | hy'
    · rfl
    · exact absurd e.symm (h.1 y hy')
    · exact absurd e (h.1 x hx')
    · exact nodup_map h.2 x hx' y hy' e

/-- Reading the table gives the right entry for *every* occupancy of the board, and never reads
outside the line's block. `table` is any table filled the way `build` does it. -/
theorem lookup_is_right (s : Square) (hs : s ∈ darkSquares) (line : Nat) (hl : line ∈ [0, 1])
    (table : Nat → Set32 × Set32)
    (filled : ∀ x ∈ subsets (lineSquares s line), table (slot s line x) = entry s line x) (occ : Set32) :
    table (slot s line occ) = entry s line occ ∧ slot s line occ < 2 ^ (lineSquares s line).length := by
  have mem := restrict_mem occ (lineSquares s line)
  have same : slot s line (occ &&& mask s line) = slot s line occ := by
    simp only [slot, BitVec.and_assoc, BitVec.and_self]
  constructor
  · exact (congrArg table same.symm).trans ((filled _ mem).trans (entry_needs_only_the_line s line occ))
  · exact Nat.lt_of_le_of_lt (Nat.le_of_eq same.symm) ((slots_differ s hs line hl).1 _ mem)

/-- `build` never writes two different entries to one slot. -/
theorem build_overwrites_nothing (s : Square) (hs : s ∈ darkSquares) (line : Nat) (hl : line ∈ [0, 1]) :
    ∀ x ∈ subsets (lineSquares s line), ∀ y ∈ subsets (lineSquares s line),
      slot s line x = slot s line y → x = y :=
  nodup_map (slots_differ s hs line hl).2

/-- The size of the whole table. -/
theorem table_size :
    (darkSquares.map fun s => 2 ^ (lineSquares s 0).length + 2 ^ (lineSquares s 1).length).sum = 2562 := by
  decide +kernel

end Shashki.Lines
