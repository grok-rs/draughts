import Shashki.Link
/-!
# The way of a move

A move of the engine says where it ends and which pieces it takes. Its text, such as `d2:g5:d8:a5:d2`, says more: every
square on which the capturing piece lands. Here is what that way has to be, and that it does its work: every legal move
has one, and no two moves from the same square share one.

A way has to follow the rules at each jump, also at the last: `d2:a5:d8:g5:d2` takes the same pieces and ends on the same
square in the position of `the_last_jump_counts`, but from g5 the king has to land on e3, where it can take one more.
-/
namespace Shashki

/-- The landing squares that the rules allow: «должна бить до тех пор, пока это возможно». -/
def allowed (b : Board) (c : Color) (king : Bool) (taken : List Square) (landings : List Square) : List Square :=
  let on := landings.filter fun t => canJump b c (king || t.2 = lastRank c) taken t
  if on = [] then landings else on

/-- The capturing piece has come to `s`, and lands on the squares of the list one after the other to complete `m`. -/
def Leads (b : Board) (c : Color) (src : Square) : List Square → Bool → List Square → Square → Move → Prop
  | [], king, taken, s, m => canJump b c king taken s = false ∧ taken ≠ [] ∧ m = ⟨src, s, taken, king⟩
  | t :: path, king, taken, s, m => ∃ d v ls, jump b c king taken s d = some (v, ls) ∧
      t ∈ allowed b c king (v :: taken) ls ∧ Leads b c src path (king || t.2 = lastRank c) (v :: taken) t m

/-- The squares that the text of `m` names after the one it starts from. -/
def Names (b : Board) (c : Color) (m : Move) (path : List Square) : Prop :=
  if m.taken = [] then path = [m.dst]
  else ∃ p, b m.src = some p ∧ Leads (lift b m.src) c m.src path p.king [] m.src m

/-! ## Every move has a way -/

theorem canJump_of_jump {b c king taken s d j} (h : jump b c king taken s d = some j) : canJump b c king taken s = true := by
  rw [canJump, List.any_eq_true]
  exact ⟨d, Lines.mem_all d, by rw [h]; rfl⟩

theorem allowed_mem {b c king taken ls t} (h : t ∈ allowed b c king taken ls) : t ∈ ls := by
  simp only [allowed] at h
  split at h
  · exact h
  · exact (List.mem_filter.mp h).1

/-- `captures` finds the moves that some way of at most `fuel` squares leads to. -/
theorem mem_captures_iff (b : Board) (c : Color) (src : Square) (m : Move) : ∀ fuel king taken s,
    m ∈ captures b c src fuel king taken s ↔ ∃ path, path.length < fuel ∧ Leads b c src path king taken s m := by
  intro fuel
  induction fuel with
  | zero => intro king taken s; simp [captures]
  | succ n ih =>
    intro king taken s
    rw [captures]
    by_cases hc : canJump b c king taken s = true
    · simp only [hc, ite_true, List.mem_flatMap]
      constructor
      · rintro ⟨d, -, h⟩
        split at h
        · simp at h
        · next v ls hj =>
          obtain ⟨t, ht, h⟩ := List.mem_flatMap.mp h
          obtain ⟨path, hl, hp⟩ := (ih _ _ _).mp h
          exact ⟨t :: path, by simp only [List.length_cons]; omega, d, v, ls, hj, ht, hp⟩
      · rintro ⟨path, hl, hp⟩
        cases path with
        | nil => simp [Leads, hc] at hp
        | cons t path =>
          obtain ⟨d, v, ls, hj, ht, hp⟩ := hp
          refine ⟨d, Lines.mem_all d, ?_⟩
          rw [hj]
          exact List.mem_flatMap.mpr ⟨t, ht, (ih _ _ _).mpr ⟨path, by simp only [List.length_cons] at hl; omega, hp⟩⟩
    · simp only [hc, Bool.false_eq_true, ite_false]
      constructor
      · intro h
        split at h
        · simp at h
        · next hn => exact ⟨[], by simp, by simpa using hc, hn, by simpa using h⟩
      · rintro ⟨path, -, hp⟩
        cases path with
        | nil => obtain ⟨-, hn, rfl⟩ := hp; simp [hn]
        | cons t path => obtain ⟨d, v, ls, hj, -⟩ := hp; exact absurd (canJump_of_jump hj) hc

/-- Each jump takes one more piece. -/
theorem leads_length {b c src} : ∀ {path king taken s m}, Leads b c src path king taken s m →
    m.taken.length = taken.length + path.length := by
  intro path
  induction path with
  | nil => rintro king taken s m ⟨-, -, rfl⟩; rfl
  | cons t path ih =>
    rintro king taken s m ⟨d, v, ls, -, -, h⟩
    rw [ih h]; simp only [List.length_cons]; omega

theorem leads_src {b c src} : ∀ {path king taken s m}, Leads b c src path king taken s m → m.src = src := by
  intro path
  induction path with
  | nil => rintro _ _ _ _ ⟨-, -, rfl⟩; rfl
  | cons t path ih => rintro _ _ _ _ ⟨_, _, _, -, -, h⟩; exact ih h

/-- The moves of a piece: the origin is the square of the piece, and a capture takes something. -/
theorem captureMoves_facts {b : Board} {s : Square} {p : Piece} {m : Move} (h : m ∈ captureMoves b s p) :
    m.src = s ∧ m.taken ≠ [] ∧ ∃ path, Leads (lift b s) p.color s path p.king [] s m := by
  obtain ⟨path, -, hp⟩ := (mem_captures_iff _ _ _ _ _ _ _ _).mp h
  exact ⟨leads_src hp, (capture_is_complete _ _ _ _ _ _ _ _ h).2, path, hp⟩

theorem quietMoves_facts {b : Board} {s : Square} {p : Piece} {m : Move} (h : m ∈ quietMoves b s p) :
    m.src = s ∧ m.taken = [] ∧ m.king = (p.king || m.dst.2 = lastRank p.color : Bool) := by
  simp only [quietMoves] at h
  split at h <;> simp only [List.mem_flatMap, List.mem_map] at h <;> obtain ⟨_, -, _, -, rfl⟩ := h <;> simp_all

/-- A legal move belongs to a piece on its first square. -/
theorem legal_cases {b : Board} {c : Color} {m : Move} (h : m ∈ legalMoves b c) :
    ∃ p, b m.src = some p ∧ p.color = c ∧ (m ∈ captureMoves b m.src p ∨ m ∈ quietMoves b m.src p) := by
  unfold legalMoves at h
  split at h
  · obtain ⟨s, -, p, hp, hc, hm⟩ := Link.mem_ownMoves.mp h
    obtain ⟨rfl, -⟩ := quietMoves_facts hm
    exact ⟨p, hp, hc, .inr hm⟩
  · next e =>
    rw [← e] at h
    obtain ⟨s, -, p, hp, hc, hm⟩ := Link.mem_ownMoves.mp h
    obtain ⟨rfl, -⟩ := captureMoves_facts hm
    exact ⟨p, hp, hc, .inl hm⟩

/-- **Every legal move has a text.** -/
theorem every_move_has_a_path {b : Board} {c : Color} {m : Move} (h : m ∈ legalMoves b c) : ∃ path, Names b c m path := by
  obtain ⟨p, hp, rfl, hm | hm⟩ := legal_cases h
  · obtain ⟨-, hn, path, hl⟩ := captureMoves_facts hm
    exact ⟨path, by rw [Names, ite_eq_right hn]; exact ⟨p, hp, hl⟩⟩
  · exact ⟨[m.dst], by rw [Names, ite_eq_left (quietMoves_facts hm).2.1]⟩

/-- **And what a way leads to is a legal move**: nothing else can be written down as a capture. -/
theorem a_path_is_a_capture {b : Board} {s : Square} {p : Piece} {m : Move} {path : List Square} (hs : s ∈ darkSquares)
    (few : (targets (lift b s) p.color []).length ≤ 12) (h : Leads (lift b s) p.color s path p.king [] s m) :
    m ∈ captureMoves b s p := by
  rw [captureMoves, ← thirteen_is_enough _ _ _ _ _ hs few (path.length + 1), mem_captures_iff]
  exact ⟨path, by omega, h⟩

/-! ## A way belongs to one move only -/

/-- `t` lies from `s` in direction `d`. -/
def Toward : Dir → Square → Square → Prop
  | .upLeft, s, t => t.1 < s.1 ∧ s.2 < t.2
  | .upRight, s, t => s.1 < t.1 ∧ s.2 < t.2
  | .downRight, s, t => s.1 < t.1 ∧ t.2 < s.2
  | .downLeft, s, t => t.1 < s.1 ∧ t.2 < s.2

theorem toward_step {d s t} (h : step d s = some t) : Toward d s t := by
  obtain ⟨f, r⟩ := s
  cases d <;> simp only [step] at h <;> split at h <;> simp only [Option.some.injEq, reduceCtorEq] at h <;> subst h <;>
    simp only [Toward] <;> omega

theorem toward_trans {d s t u} (h : Toward d s t) (h' : Toward d t u) : Toward d s u := by
  cases d <;> simp only [Toward] at * <;> omega

theorem toward_one {d d' s t} (h : Toward d s t) (h' : Toward d' s t) : d = d' := by
  cases d <;> cases d' <;> simp only [Toward] at * <;> first | rfl | omega

theorem toward_slide {b d} : ∀ {n s t}, t ∈ slide b d n s → Toward d s t := by
  intro n
  induction n with
  | zero => intro s t h; simp [slide] at h
  | succ n ih =>
    intro s t h
    simp only [slide] at h
    split at h
    · next u hu =>
      split at h
      · rcases List.mem_cons.mp h with rfl | h
        · exact toward_step hu
        · exact toward_trans (toward_step hu) (ih h)
      · simp at h
    · simp at h

theorem toward_jump {b c king taken s d v ls} (h : jump b c king taken s d = some (v, ls)) : ∀ t ∈ ls, Toward d s t := by
  simp only [jump] at h
  split at h
  · simp at h
  · next w hw =>
    -- The victim lies in direction `d`: behind the last empty square, or next to `s`.
    have hv : Toward d s w := by
      generalize hb : (if king = true then slide b d 7 s else []) = before at hw
      cases hg : before.getLast? with
      | none => simp only [hg, Option.getD_none] at hw; exact toward_step hw
      | some u =>
        simp only [hg, Option.getD_some] at hw
        have hu : u ∈ before := List.mem_of_getLast? hg
        rw [← hb] at hu
        split at hu
        · exact toward_trans (toward_slide hu) (toward_step hw)
        · simp at hu
    split at h
    · simp at h
    · split at h
      · simp at h
      · split at h
        · simp at h
        · next l rest hl =>
          simp only [Option.some.injEq, Prod.mk.injEq] at h
          obtain ⟨rfl, rfl⟩ := h
          intro t ht
          rw [← hl] at ht
          exact toward_trans hv (toward_slide ht)

/-- The landing squares tell the captured pieces, so they tell the move. -/
theorem leads_to_one {b c src} : ∀ {path king taken s m m'}, Leads b c src path king taken s m →
    Leads b c src path king taken s m' → m = m' := by
  intro path
  induction path with
  | nil => rintro king taken s m m' ⟨-, -, rfl⟩ ⟨-, -, rfl⟩; rfl
  | cons t path ih =>
    rintro king taken s m m' ⟨d, v, ls, hj, ht, h⟩ ⟨d', v', ls', hj', ht', h'⟩
    obtain rfl := toward_one (toward_jump hj t (allowed_mem ht)) (toward_jump hj' t (allowed_mem ht'))
    rw [hj] at hj'
    simp only [Option.some.injEq, Prod.mk.injEq] at hj'
    obtain ⟨rfl, rfl⟩ := hj'
    exact ih h h'

/-- Captures are compulsory, so of two legal moves both take something or neither does. -/
theorem both_take_or_neither {b : Board} {c : Color} {m m' : Move} (h : m ∈ legalMoves b c) (h' : m' ∈ legalMoves b c) :
    m.taken = [] ↔ m'.taken = [] := by
  have quiet {n : Move} (hn : n ∈ legalMoves b c) (e : n.taken = []) : ownMoves captureMoves b c = [] := by
    by_cases k : ownMoves captureMoves b c = []
    · exact k
    · rw [capture_is_mandatory b c k] at hn
      obtain ⟨s, -, q, -, -, hq⟩ := Link.mem_ownMoves.mp hn
      exact absurd e (captureMoves_facts hq).2.1
  have none {n : Move} (hn : n ∈ legalMoves b c) (k : ownMoves captureMoves b c = []) : n.taken = [] := by
    rw [legalMoves, k] at hn
    obtain ⟨s, -, q, -, -, hq⟩ := Link.mem_ownMoves.mp hn
    exact (quietMoves_facts hq).2.1
  exact ⟨fun e => none h' (quiet h e), fun e => none h (quiet h' e)⟩

/-- **A complete text names one move only.** -/
theorem a_path_names_one_move {b : Board} {c : Color} {m m' : Move} {path : List Square} (h : m ∈ legalMoves b c)
    (h' : m' ∈ legalMoves b c) (hs : m.src = m'.src) (hp : Names b c m path) (hp' : Names b c m' path) : m = m' := by
  obtain ⟨p, hb, hc, hm⟩ := legal_cases h
  obtain ⟨p', hb', hc', hm'⟩ := legal_cases h'
  obtain rfl : p = p' := by rw [hs, hb'] at hb; exact (Option.some.inj hb).symm
  have both := both_take_or_neither h h'
  by_cases e : m.taken = []
  · have e' := both.mp e
    rw [Names, ite_eq_left e] at hp
    rw [Names, ite_eq_left e'] at hp'
    have hd : m.dst = m'.dst := by rw [hp] at hp'; simpa using hp'
    have king {n : Move} (hn : n ∈ captureMoves b n.src p ∨ n ∈ quietMoves b n.src p) (e : n.taken = []) :
        n.king = (p.king || n.dst.2 = lastRank p.color : Bool) := by
      rcases hn with hn | hn
      · exact absurd e (captureMoves_facts hn).2.1
      · exact (quietMoves_facts hn).2.2
    have hk := king hm e
    have hk' := king hm' e'
    rw [hd, ← hk'] at hk
    cases m; cases m'; simp_all
  · have e' := mt both.mpr e
    rw [Names, ite_eq_right e] at hp
    rw [Names, ite_eq_right e'] at hp'
    obtain ⟨q, hq, hl⟩ := hp
    obtain ⟨q', hq', hl'⟩ := hp'
    rw [hb] at hq; rw [hb'] at hq'
    cases hq; cases hq'
    rw [← hs] at hl'
    exact leads_to_one hl hl'

/-! ## The last jump counts -/

/-- The move that a way leads to, calculated. -/
def follow (b : Board) (c : Color) (src : Square) : List Square → Bool → List Square → Square → Option Move
  | [], king, taken, s => if canJump b c king taken s = true ∨ taken = [] then none else some ⟨src, s, taken, king⟩
  | t :: path, king, taken, s => Dir.all.findSome? fun d =>
    match jump b c king taken s d with
    | some (v, ls) =>
      if t ∈ allowed b c king (v :: taken) ls then follow b c src path (king || t.2 = lastRank c) (v :: taken) t else none
    | none => none

theorem follow_iff {b c src} : ∀ {path king taken s m}, follow b c src path king taken s = some m ↔
    Leads b c src path king taken s m := by
  intro path
  induction path with
  | nil =>
    intro king taken s m
    by_cases h : canJump b c king taken s = true <;> by_cases h' : taken = [] <;> simp [follow, Leads, h, h']
    exact eq_comm
  | cons t path ih =>
    intro king taken s m
    have sound {m} (h : follow b c src (t :: path) king taken s = some m) : Leads b c src (t :: path) king taken s m := by
      obtain ⟨d, -, h⟩ := List.exists_of_findSome?_eq_some h
      split at h
      · next v ls hj =>
        split at h
        · next ht => exact ⟨d, v, ls, hj, ht, ih.mp h⟩
        · simp at h
      · simp at h
    refine ⟨sound, fun h => ?_⟩
    cases hf : follow b c src (t :: path) king taken s with
    | some m' => rw [leads_to_one h (sound hf)]
    | none =>
      obtain ⟨d, v, ls, hj, ht, hl⟩ := h
      have := List.findSome?_eq_none_iff.mp hf d (Lines.mem_all d)
      simp [hj, ht, ih.mpr hl] at this

/-- Without the white king on d2: black men on b4, f4, black kings on c5, c7, e7. -/
def example₁ : Board := fun s =>
  if s ∈ [(1, 3), (5, 3)] then some ⟨.black, false⟩ else if s ∈ [(2, 4), (2, 6), (4, 6)] then some ⟨.black, true⟩ else none

/-- `d2:g5:d8:a5:d2` is a way to take b4, c7, e7 and f4. `d2:a5:d8:g5:d2`, which the engine once wrote, is none. -/
theorem the_last_jump_counts :
    Leads example₁ .white (3, 1) [(6, 4), (3, 7), (0, 4), (3, 1)] true [] (3, 1)
        ⟨(3, 1), (3, 1), [(1, 3), (2, 6), (4, 6), (5, 3)], true⟩ ∧
      ∀ m, ¬Leads example₁ .white (3, 1) [(0, 4), (3, 7), (6, 4), (3, 1)] true [] (3, 1) m := by
  constructor
  · rw [← follow_iff]; decide +kernel
  · intro m
    have : follow example₁ .white (3, 1) [(0, 4), (3, 7), (6, 4), (3, 1)] true [] (3, 1) = none := by decide +kernel
    rw [← follow_iff, this]; simp

/-! ## The same way in `rules.rs` -/

namespace Link
open VerusRules Verus

theorem setOf_cons_ne_zero (v : Square) (l : List Square) : setOf (v :: l) ≠ 0 := by
  intro h
  have : Bits.has (setOf (v :: l)) v = true := by
    rw [Bits.has, setOf, Lines.getLsbD_bitsOf _ _ (index_lt v)]; simp
  rw [h] at this
  simp [Bits.has] at this

theorem leads_ix {h : VerusRules.Hunt} {b : Board} {c : Color} (hh : Hunts h b c) (src : Square) (e : VerusRules.End) :
    ∀ (path : List Int) (king : Bool) (taken : List Square) (s : Square), (∀ t ∈ taken, t ∈ darkSquares) → s ∈ darkSquares →
      (VerusRules.leads h king (setOf taken) (ix s) path e ↔
        ∃ q m, path = q.map ix ∧ (∀ t ∈ q, t ∈ darkSquares) ∧ Leads b c src q king taken s m ∧ ending m = e) := by
  intro path
  induction path with
  | nil =>
    intro king taken s ht hs
    rw [VerusRules.leads]
    by_cases hc : canJump b c king taken s = true
    · simp only [(can_jump_ix hh king ht hs).mpr hc, ite_true]
      constructor
      · rintro ⟨hn, -⟩; simp at hn
      · rintro ⟨q, m, hq, -, hl, -⟩
        obtain rfl : q = [] := by simpa using hq.symm
        simp [Leads, hc] at hl
    · simp only [mt (can_jump_ix hh king ht hs).mp hc, ite_false]
      constructor
      · rintro ⟨⟨-, hn⟩, rfl⟩
        exact ⟨[], ⟨src, s, taken, king⟩, rfl, by simp, ⟨by simpa using hc, mt (setOf_eq_zero ht).mpr hn, rfl⟩, rfl⟩
      · rintro ⟨q, m, hq, -, hl, rfl⟩
        obtain rfl : q = [] := by simpa using hq.symm
        obtain ⟨-, hn, rfl⟩ := hl
        exact ⟨⟨rfl, mt (setOf_eq_zero ht).mp hn⟩, rfl⟩
  | cons i path ih =>
    intro king taken s ht hs
    rw [VerusRules.leads]
    simp only [first, dropFirst]
    by_cases hc : canJump b c king taken s = true
    · simp only [(can_jump_ix hh king ht hs).mpr hc, ite_true]
      constructor
      · rintro ⟨-, d, ⟨⟨hd, hv⟩, hl⟩, hr⟩
        obtain ⟨d, rfl⟩ := exists_dir d hd
        rw [victim_ix hh king ht hs d] at hv hl hr
        cases hj : jump b c king taken s d with
        | none => simp [hj] at hv
        | some j =>
          obtain ⟨v, ls⟩ := j
          simp only [hj, Option.map_some, Verus.get] at hl hr
          have hk := jump_dark hs hj
          obtain ⟨t, hm, rfl⟩ := (may_land_ix hh king ht hs hj i).mp hl
          have hdark : t ∈ darkSquares := hk.2 t (allowed_mem (taken := v :: taken) hm)
          have ht' : ∀ u ∈ v :: taken, u ∈ darkSquares := by
            intro u hu; rcases List.mem_cons.mp hu with rfl | hu
            · exact hk.1
            · exact ht u hu
          rw [crowned_ix hh king hdark, setOf_cons, ih _ _ t ht' hdark] at hr
          obtain ⟨q, m, rfl, hq, hl, he⟩ := hr
          refine ⟨t :: q, m, rfl, ?_, ⟨d, v, ls, hj, hm, hl⟩, he⟩
          intro u hu; rcases List.mem_cons.mp hu with rfl | hu
          · exact hdark
          · exact hq u hu
      · rintro ⟨q, m, hq, hall, hl, he⟩
        cases q with
        | nil => simp at hq
        | cons t q =>
          simp only [List.map_cons, List.cons.injEq] at hq
          obtain ⟨rfl, rfl⟩ := hq
          obtain ⟨d, v, ls, hj, hm, hl⟩ := hl
          have hk := jump_dark hs hj
          have hdark := hall t (by simp)
          have ht' : ∀ u ∈ v :: taken, u ∈ darkSquares := by
            intro u hu; rcases List.mem_cons.mp hu with rfl | hu
            · exact hk.1
            · exact ht u hu
          have hv := victim_ix hh king ht hs d
          rw [hj] at hv
          simp only [Option.map_some] at hv
          refine ⟨by simp, dn d, ⟨⟨dn_range d, by rw [hv]; simp⟩, ?_⟩, ?_⟩
          · rw [hv]; exact (may_land_ix hh king ht hs hj _).mpr ⟨t, hm, rfl⟩
          · rw [hv]
            simp only [Verus.get]
            rw [crowned_ix hh king hdark, setOf_cons, ih _ _ t ht' hdark]
            exact ⟨q, m, rfl, fun u hu => hall u (by simp [hu]), hl, he⟩
    · simp only [mt (can_jump_ix hh king ht hs).mp hc, ite_false]
      constructor
      · rintro ⟨⟨hn, -⟩, -⟩; simp at hn
      · rintro ⟨q, m, hq, -, hl, -⟩
        cases q with
        | nil => simp at hq
        | cons t q =>
          obtain ⟨d, v, ls, hj, -⟩ := hl
          exact absurd (canJump_of_jump hj) hc

section
variable {b : VerusRules.Pieces} (hb : b.white &&& b.black = 0)
include hb

/-- **The ways are the same**: what Verus proves the engine to write is what `Names` says. -/
theorem names_agree (c : Color) {m : Move} (hm : m ∈ legalMoves (board b) c) (path : List Int) :
    VerusRules.names b (c = .white) (act m) path ↔
      ∃ q m', path = q.map ix ∧ (∀ t ∈ q, t ∈ darkSquares) ∧ Names (board b) c m' q ∧ act m' = act m := by
  obtain ⟨hs, hd, ⟨p, hp, hc⟩, -, ht⟩ := legal_squares c hm
  by_cases e : m.taken = []
  · have zero : (act m).end.taken = 0 := (setOf_eq_zero ht).mpr e
    simp only [VerusRules.names, zero, ite_true]
    constructor
    · rintro ⟨hl, hf⟩
      cases path with
      | nil => simp at hl
      | cons i path =>
        obtain rfl : path = [] := by simpa using hl
        exact ⟨[m.dst], m, by simpa [first, act, ending] using hf, by simpa using hd, by rw [Names, ite_eq_left e], rfl⟩
    · rintro ⟨q, m', rfl, hq, hn, ha⟩
      have ht' : setOf m'.taken = 0 := (congrArg (fun a => a.end.taken) ha).trans zero
      have hd' : ix m'.dst = ix m.dst := congrArg (fun a => a.end.to) ha
      have e' : m'.taken = [] := by
        cases h : m'.taken with
        | nil => rfl
        | cons v l =>
          -- A move that takes something does not have the empty set as what it takes.
          exact absurd ht' (h ▸ setOf_cons_ne_zero v l)
      rw [Names, ite_eq_left e'] at hn
      subst hn
      simp [first, act, ending, hd']
  · have some' : (act m).end.taken ≠ 0 := mt (setOf_eq_zero ht).mp e
    have king : VerusRules.contains b.kings (ix m.src) = (p.king = true) := propext (king_ix hp)
    simp only [VerusRules.names, some', ite_false]
    rw [show (act m).from = ix m.src from rfl, king, show (0 : Bits.Set32) = setOf [] from rfl,
      leads_ix (hunts hb c hs hp hc) m.src (act m).end path p.king [] m.src (by simp) hs]
    constructor
    · rintro ⟨q, m', rfl, hq, hl, he⟩
      have hsrc := leads_src hl
      have hn : m'.taken ≠ [] := by
        intro h
        apply some'
        rw [← he]
        simp [ending, h, setOf, Lines.bitsOf]
      refine ⟨q, m', rfl, hq, ?_, by rw [act, hsrc, he]; rfl⟩
      rw [Names, ite_eq_right hn, hsrc]
      exact ⟨p, hp, hl⟩
    · rintro ⟨q, m', rfl, hq, hn, ha⟩
      have hne : m'.taken ≠ [] := by
        intro h
        apply some'
        rw [← ha]
        simp [act, ending, h, setOf, Lines.bitsOf]
      rw [Names, ite_eq_right hne] at hn
      obtain ⟨p', hp', hl⟩ := hn
      have hsrc : m'.src = m.src := by
        have hi : ix m'.src = ix m.src := congrArg (fun a => a.from) ha
        by_cases k : m'.src ∈ darkSquares
        · exact (ix_inj k hs).mp hi
        · simp [board, k] at hp'
      rw [hsrc] at hp' hl
      rw [hp] at hp'
      cases hp'
      exact ⟨q, m', rfl, hq, hl, congrArg (fun a => a.end) ha⟩

/-- **A complete text names one move only**, in the words of `rules.rs`. -/
theorem a_text_names_one_move (c : Color) {m m' : Move} (hm : m ∈ legalMoves (board b) c) (hm' : m' ∈ legalMoves (board b) c)
    (hs : m.src = m'.src) {path : List Int} (h : VerusRules.names b (c = .white) (act m) path)
    (h' : VerusRules.names b (c = .white) (act m') path) : act m = act m' := by
  obtain ⟨q, n, rfl, hq, hn, ha⟩ := (names_agree hb c hm path).mp h
  obtain ⟨q', n', he, hq', hn', ha'⟩ := (names_agree hb c hm' _).mp h'
  have same : ∀ (l l' : List Square), (∀ t ∈ l, t ∈ darkSquares) → (∀ t ∈ l', t ∈ darkSquares) → l.map ix = l'.map ix → l = l' := by
    intro l
    induction l with
    | nil => intro l' _ _ e; simpa using e.symm
    | cons t l ih =>
      intro l' hl hl' e
      cases l' with
      | nil => simp at e
      | cons t' l' =>
        simp only [List.map_cons, List.cons.injEq] at e
        rw [(ix_inj (hl t (by simp)) (hl' t' (by simp))).mp e.1,
          ih l' (fun u hu => hl u (by simp [hu])) (fun u hu => hl' u (by simp [hu])) e.2]
  obtain rfl := same q q' hq hq' he
  have taken {k n : Move} (hk : k ∈ legalMoves (board b) c) (ha : act n = act k) : n.taken = [] ↔ k.taken = [] := by
    have e : setOf n.taken = setOf k.taken := congrArg (fun a => a.end.taken) ha
    rw [← setOf_eq_zero (legal_squares c hk).2.2.2.2, ← e]
    cases h : n.taken with
    | nil => simp [setOf, Lines.bitsOf]
    | cons v l => exact iff_of_false (by simp) (setOf_cons_ne_zero v l)
  have both := both_take_or_neither hm hm'
  by_cases e : m.taken = []
  · have e' := both.mp e
    rw [Names, ite_eq_left ((taken hm ha).mpr e)] at hn
    rw [Names, ite_eq_left ((taken hm' ha').mpr e')] at hn'
    have hd : n.dst = n'.dst := by rw [hn] at hn'; simpa using hn'
    have h₁ : ix n.dst = ix m.dst := congrArg (fun a => a.end.to) ha
    have h₂ : ix n'.dst = ix m'.dst := congrArg (fun a => a.end.to) ha'
    have hd' : m.dst = m'.dst := (ix_inj (legal_squares c hm).2.1 (legal_squares c hm').2.1).mp (by rw [← h₁, ← h₂, hd])
    rw [a_path_names_one_move hm hm' hs (path := [m.dst]) (by rw [Names, ite_eq_left e]) (by rw [Names, ite_eq_left e', hd'])]
  · have e' := mt both.mpr e
    rw [Names, ite_eq_right (mt (taken hm ha).mp e)] at hn
    rw [Names, ite_eq_right (mt (taken hm' ha').mp e')] at hn'
    obtain ⟨p, hp, hl⟩ := hn
    obtain ⟨p', hp', hl'⟩ := hn'
    have dark {n : Move} {p : Piece} (h : board b n.src = some p) : n.src ∈ darkSquares := by
      by_cases k : n.src ∈ darkSquares
      · exact k
      · simp [board, k] at h
    have h₁ : ix n.src = ix m.src := congrArg (fun a => a.from) ha
    have h₂ : ix n'.src = ix m'.src := congrArg (fun a => a.from) ha'
    have hsrc : n.src = n'.src := (ix_inj (dark hp) (dark hp')).mp (by rw [h₁, h₂, hs])
    rw [← hsrc] at hp' hl'
    rw [hp] at hp'
    cases hp'
    rw [← ha, ← ha', leads_to_one hl hl']

end
end Link

end Shashki
