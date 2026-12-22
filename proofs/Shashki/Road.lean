import Shashki.Rules
/-!
# The main road

Why a lone king on the main road a1-h8 draws. A king on a1 or h8 can never be taken. As long as White
puts nothing on the road the lone king walks from corner to corner for ever, whatever White has
(`road_holds`); and a white piece that steps onto the road can be taken at once (`entry_can_be_taken`).
All of it holds for every board and any number of white pieces: nothing is enumerated. The rule that
ends a game as a draw after a number of moves is left aside; it can only help the defence.
-/
namespace Shashki.Road
open Shashki

abbrev OnBoard (s : Square) : Prop := s.1 < 8 ∧ s.2 < 8

theorem step_on {d : Dir} {s t : Square} (hs : OnBoard s) (h : step d s = some t) : OnBoard t := by
  obtain ⟨f, r⟩ := s
  obtain ⟨g, q⟩ := t
  have hf : f < 8 := hs.1
  have hr : r < 8 := hs.2
  have key : g < 8 ∧ q < 8 := by
    cases d <;> simp only [step] at h <;> split at h <;> cases h <;> omega
  exact key

theorem slide_on {b : Board} {d : Dir} : ∀ {n : Nat} {s t : Square}, OnBoard s → t ∈ slide b d n s → OnBoard t
  | 0, s, t, _, h => by simp [slide] at h
  | n + 1, s, t, hs, h => by
    cases hstep : step d s with
    | none => simp [slide, hstep] at h
    | some u =>
      have hu := step_on hs hstep
      simp only [slide, hstep] at h
      split at h
      · rcases List.mem_cons.mp h with h | h
        · exact h ▸ hu
        · exact slide_on hu h
      · simp at h

theorem step_of_slide {b : Board} {d : Dir} {n : Nat} {v l : Square} {ls : List Square}
    (h : slide b d n v = l :: ls) : ∃ w, step d v = some w := by
  cases n with
  | zero => simp [slide] at h
  | succ n =>
    cases hs : step d v with
    | none => simp [slide, hs] at h
    | some w => exact ⟨w, rfl⟩

/-- A square that a diagonal enters and leaves again is not a1 and not h8. -/
theorem not_corner {d : Dir} {u v w : Square} (hu : OnBoard u) (h1 : step d u = some v) (h2 : step d v = some w) :
    v ≠ (0, 0) ∧ v ≠ (7, 7) := by
  obtain ⟨f, r⟩ := u
  obtain ⟨g, q⟩ := v
  have hf : f < 8 := hu.1
  have hr : r < 8 := hu.2
  have key : ¬ (g = 0 ∧ q = 0) ∧ ¬ (g = 7 ∧ q = 7) := by
    cases d <;> simp only [step] at h1 h2 <;> split at h1 <;> cases h1 <;> split at h2 <;>
      (first | (cases h2; done) | skip) <;> omega
  constructor
  · intro h; exact key.1 ⟨congrArg Prod.fst h, congrArg Prod.snd h⟩
  · intro h; exact key.2 ⟨congrArg Prod.fst h, congrArg Prod.snd h⟩

/-- No jump of any piece on any board takes a piece on a1 or h8. -/
theorem corner_never_taken {b : Board} {c : Color} {king : Bool} {taken : List Square} {s : Square} {d : Dir}
    {v : Square} {ls : List Square} (hs : OnBoard s) (h : jump b c king taken s d = some (v, ls)) :
    v ≠ (0, 0) ∧ v ≠ (7, 7) := by
  have hu : OnBoard ((if king then slide b d 7 s else []).getLast?.getD s) := by
    cases hl : (if king then slide b d 7 s else []).getLast? with
    | none => exact hs
    | some u =>
      have hm := List.mem_of_getLast? hl
      cases king with
      | false => simp at hm
      | true => exact slide_on (b := b) (d := d) (n := 7) hs (by simpa using hm)
  simp only [jump] at h
  split at h
  · cases h
  · rename_i v' hstep
    split at h
    · cases h
    · split at h
      · cases h
      · split at h
        · cases h
        · rename_i l ls' hslide
          obtain ⟨w, hw⟩ := step_of_slide hslide
          cases h
          exact not_corner hu hstep hw

theorem jump_victim {b : Board} {c : Color} {king : Bool} {taken : List Square} {s : Square} {d : Dir}
    {v : Square} {ls : List Square} (h : jump b c king taken s d = some (v, ls)) :
    ∃ q, b v = some q ∧ q.color ≠ c := by
  simp only [jump] at h
  split at h
  · cases h
  · split at h
    · cases h
    · rename_i q hq
      split at h
      · cases h
      · rename_i hn
        split at h
        · cases h
        · cases h
          exact ⟨q, hq, fun e => hn (Or.inl e)⟩

theorem captures_nil {b : Board} {c : Color} {src s : Square} {king : Bool} {fuel : Nat}
    (h : canJump b c king [] s = false) : captures b c src fuel king [] s = [] := by
  cases fuel <;> simp [captures, h]

theorem dark_on : ∀ s ∈ darkSquares, OnBoard s := by decide

/-- If every black piece stands on a1 or h8, White has no capture, whatever White has and wherever it stands. -/
theorem white_cannot_take {b : Board}
    (only : ∀ s p, b s = some p → p.color = .black → s = (0, 0) ∨ s = (7, 7)) :
    ownMoves captureMoves b .white = [] := by
  unfold ownMoves ownMovesOn
  rw [List.flatMap_eq_nil_iff]
  intro s hs
  have hon : OnBoard s := dark_on s hs
  split
  · rename_i p hp
    split
    · rename_i hpc
      refine captures_nil ?_
      unfold canJump
      rw [List.any_eq_false]
      intro d _ hsome
      obtain ⟨⟨v, ls⟩, hj⟩ := Option.isSome_iff_exists.mp hsome
      obtain ⟨q, hq, hc⟩ := jump_victim hj
      have hb : b v = some q := by
        unfold lift at hq
        split at hq
        · cases hq
        · exact hq
      have hblack : q.color = .black := by
        cases hcol : q.color with
        | white => exact absurd (hcol.trans hpc.symm) hc
        | black => rfl
      rcases only v q hb hblack with e | e
      · exact (corner_never_taken hon hj).1 e
      · exact (corner_never_taken hon hj).2 e
    · rfl
  · rfl

/-- From a1 along an empty main road there is nothing to take ... -/
theorem corner_free {b : Board} (h : ∀ i, 1 ≤ i → i ≤ 7 → b (i, i) = none) (c : Color) (taken : List Square) :
    canJump b c true taken (0, 0) = false := by
  have h1 := h 1 (by decide) (by decide)
  have h2 := h 2 (by decide) (by decide)
  have h3 := h 3 (by decide) (by decide)
  have h4 := h 4 (by decide) (by decide)
  have h5 := h 5 (by decide) (by decide)
  have h6 := h 6 (by decide) (by decide)
  have h7 := h 7 (by decide) (by decide)
  simp [canJump, Dir.all, jump, slide, step, h1, h2, h3, h4, h5, h6, h7]

/-- ... and h8 can be reached. -/
theorem corner_to_corner {b : Board} (h : ∀ i, 1 ≤ i → i ≤ 7 → b (i, i) = none) :
    (⟨(0, 0), (7, 7), [], true⟩ : Move) ∈ quietMoves b (0, 0) ⟨.black, true⟩ := by
  have h1 := h 1 (by decide) (by decide)
  have h2 := h 2 (by decide) (by decide)
  have h3 := h 3 (by decide) (by decide)
  have h4 := h 4 (by decide) (by decide)
  have h5 := h 5 (by decide) (by decide)
  have h6 := h 6 (by decide) (by decide)
  have h7 := h 7 (by decide) (by decide)
  simp [quietMoves, Dir.all, slide, step, h1, h2, h3, h4, h5, h6, h7]

/-- The shuttle: a lone king on a1 with the rest of the main road empty may go to h8 (nothing forces him to take). -/
theorem shuttle {b : Board} (hk : b (0, 0) = some ⟨.black, true⟩)
    (h : ∀ i, 1 ≤ i → i ≤ 7 → b (i, i) = none)
    (only : ∀ s p, b s = some p → p.color = .black → s = (0, 0)) :
    (⟨(0, 0), (7, 7), [], true⟩ : Move) ∈ legalMoves b .black := by
  have hc : ownMoves captureMoves b .black = [] := by
    unfold ownMoves ownMovesOn
    rw [List.flatMap_eq_nil_iff]
    intro s _
    split
    · rename_i p hp
      split
      · rename_i hcol
        have hs := only s p hp hcol
        subst hs
        rw [hk] at hp
        cases hp
        refine captures_nil (corner_free ?_ _ _)
        intro i h1 h7
        have hne : ((i, i) : Square) ≠ (0, 0) := by
          intro e
          have e1 : i = 0 := congrArg Prod.fst e
          omega
        simp only [lift, hne, ite_false]
        exact h i h1 h7
      · rfl
    · rfl
  unfold legalMoves
  rw [hc]
  show _ ∈ ownMoves quietMoves b .black
  unfold ownMoves ownMovesOn
  rw [List.mem_flatMap]
  refine ⟨(0, 0), by decide, ?_⟩
  rw [hk]
  show _ ∈ quietMoves b (0, 0) ⟨.black, true⟩
  exact corner_to_corner h

/-! ### The same for both corners, and the invariant of the defence -/

theorem corner_free_k {b : Board} {k : Nat} (hk : k = 0 ∨ k = 7) (h : ∀ i, i ≤ 7 → i ≠ k → b (i, i) = none)
    (c : Color) (taken : List Square) : canJump b c true taken (k, k) = false := by
  rcases hk with rfl | rfl
  · exact corner_free (fun i h1 h7 => h i h7 (by omega)) c taken
  · have h0 := h 0 (by decide) (by decide)
    have h1 := h 1 (by decide) (by decide)
    have h2 := h 2 (by decide) (by decide)
    have h3 := h 3 (by decide) (by decide)
    have h4 := h 4 (by decide) (by decide)
    have h5 := h 5 (by decide) (by decide)
    have h6 := h 6 (by decide) (by decide)
    simp [canJump, Dir.all, jump, slide, step, h0, h1, h2, h3, h4, h5, h6]

theorem corner_to_corner_k {b : Board} {k : Nat} (hk : k = 0 ∨ k = 7) (h : ∀ i, i ≤ 7 → i ≠ k → b (i, i) = none) :
    (⟨(k, k), (7 - k, 7 - k), [], true⟩ : Move) ∈ quietMoves b (k, k) ⟨.black, true⟩ := by
  rcases hk with rfl | rfl
  · exact corner_to_corner (fun i h1 h7 => h i h7 (by omega))
  · have h0 := h 0 (by decide) (by decide)
    have h1 := h 1 (by decide) (by decide)
    have h2 := h 2 (by decide) (by decide)
    have h3 := h 3 (by decide) (by decide)
    have h4 := h 4 (by decide) (by decide)
    have h5 := h 5 (by decide) (by decide)
    have h6 := h 6 (by decide) (by decide)
    simp [quietMoves, Dir.all, slide, step, h0, h1, h2, h3, h4, h5, h6]

/-- Black's lone king stands on a1 or h8 and nothing else stands on the main road. White may have any men and
kings anywhere else. -/
def Held (b : Board) : Prop :=
  ∃ k, (k = 0 ∨ k = 7) ∧ b (k, k) = some ⟨.black, true⟩ ∧ (∀ i, i ≤ 7 → i ≠ k → b (i, i) = none) ∧
    ∀ s p, b s = some p → p.color = .black → s = (k, k)

theorem held_black {b : Board} (hb : Held b) : ∃ m, m ∈ legalMoves b .black ∧ Held (play b .black m) := by
  obtain ⟨k, hk, hking, hroad, only⟩ := hb
  have hc : ownMoves captureMoves b .black = [] := by
    unfold ownMoves ownMovesOn
    rw [List.flatMap_eq_nil_iff]
    intro s _
    split
    · rename_i p hp
      split
      · rename_i hcol
        have hs := only s p hp hcol
        subst hs
        rw [hking] at hp
        cases hp
        refine captures_nil (corner_free_k hk ?_ _ _)
        intro i h7 hne
        unfold lift
        split
        · rfl
        · exact hroad i h7 hne
      · rfl
    · rfl
  refine ⟨⟨(k, k), (7 - k, 7 - k), [], true⟩, ?_, 7 - k, by omega, ?_, ?_, ?_⟩
  · unfold legalMoves
    rw [hc]
    show _ ∈ ownMoves quietMoves b .black
    unfold ownMoves ownMovesOn
    rw [List.mem_flatMap]
    refine ⟨(k, k), by rcases hk with rfl | rfl <;> decide, ?_⟩
    rw [hking]
    show _ ∈ quietMoves b (k, k) ⟨.black, true⟩
    exact corner_to_corner_k hk hroad
  · simp [play]
  · intro i h7 hne
    simp only [play]
    split
    · rename_i e
      exact absurd (congrArg Prod.fst e) hne
    · split
      · rfl
      · rename_i e
        exact hroad i h7 (fun e' => e (Or.inl (by rw [e'])))
  · intro s q h1 h2
    simp only [play] at h1
    split at h1
    · rename_i e
      exact e
    · split at h1
      · cases h1
      · rename_i e
        exact absurd (Or.inl (only s q h1 h2)) e

theorem quiet_facts {b : Board} {c : Color} {m : Move} (hm : m ∈ ownMoves quietMoves b c) :
    m.taken = [] ∧ ∃ p, b m.src = some p ∧ p.color = c := by
  unfold ownMoves ownMovesOn at hm
  rw [List.mem_flatMap] at hm
  obtain ⟨s, _, hm⟩ := hm
  split at hm
  · rename_i p hp
    split at hm
    · rename_i hc
      have h2 : m.src = s ∧ m.taken = [] := by
        unfold quietMoves at hm
        split at hm
        · simp only [List.mem_flatMap, List.mem_map] at hm
          obtain ⟨d, _, t, _, rfl⟩ := hm
          exact ⟨rfl, rfl⟩
        · simp only [List.mem_flatMap, List.mem_map] at hm
          obtain ⟨d, _, t, _, rfl⟩ := hm
          exact ⟨rfl, rfl⟩
      exact ⟨h2.2, p, by rw [h2.1]; exact hp, hc⟩
    · simp at hm
  · simp at hm

/-- THE SHUTTLE HOLDS. Whatever White has: as long as White puts nothing on the main road, White cannot take, and
the lone king goes from corner to corner; one move of each side leads from `Held` to `Held`. -/
theorem hold_step {b : Board} (hb : Held b) {m : Move} (hm : m ∈ legalMoves b .white) (off : ∀ i, m.dst ≠ (i, i)) :
    m.taken = [] ∧ ∃ m', m' ∈ legalMoves (play b .white m) .black ∧ Held (play (play b .white m) .black m') := by
  obtain ⟨k, hk, hking, hroad, only⟩ := hb
  have hc : ownMoves captureMoves b .white = [] := white_cannot_take (fun s p h1 h2 => by
    rcases hk with rfl | rfl
    · exact Or.inl (only s p h1 h2)
    · exact Or.inr (only s p h1 h2))
  have hq : m ∈ ownMoves quietMoves b .white := by
    unfold legalMoves at hm
    rw [hc] at hm
    exact hm
  obtain ⟨ht, p, hp, hpc⟩ := quiet_facts hq
  refine ⟨ht, held_black ⟨k, hk, ?_, ?_, ?_⟩⟩
  · unfold play
    rw [ite_eq_right (fun e => off k e.symm), ite_eq_right]
    · exact hking
    · rintro (e | e)
      · rw [← e, hking] at hp
        cases hp
        cases hpc
      · rw [ht] at e
        cases e
  · intro i h7 hne
    unfold play
    rw [ite_eq_right (fun e => off i e.symm)]
    split
    · rfl
    · exact hroad i h7 hne
  · intro s q h1 h2
    unfold play at h1
    split at h1
    · cases h1
      cases h2
    · split at h1
      · cases h1
      · exact only s q h1 h2


/-- For `n` moves of each side: White has nothing to take, and to every move of White's that stays off the
main road Black has an answer after which the same is true again. -/
def Holds : Nat → Board → Prop
  | 0, _ => True
  | n + 1, b => ownMoves captureMoves b .white = [] ∧ ∀ m ∈ legalMoves b .white, (∀ i, m.dst ≠ (i, i)) →
      ∃ m', m' ∈ legalMoves (play b .white m) .black ∧ Holds n (play (play b .white m) .black m')

theorem held_no_capture {b : Board} (hb : Held b) : ownMoves captureMoves b .white = [] := by
  obtain ⟨k, hk, _, _, only⟩ := hb
  refine white_cannot_take fun s p h1 h2 => ?_
  rcases hk with rfl | rfl
  · exact Or.inl (only s p h1 h2)
  · exact Or.inr (only s p h1 h2)

/-- **The road holds for ever.** -/
theorem road_holds (n : Nat) : ∀ b, Held b → Holds n b := by
  induction n with
  | zero => intro b _; trivial
  | succ n ih =>
    intro b hb
    refine ⟨held_no_capture hb, fun m hm off => ?_⟩
    obtain ⟨_, m', h1, h2⟩ := hold_step hb hm off
    exact ⟨m', h1, ih _ h2⟩

/-! ## Stepping onto the road -/

/-- The line of a slide: what lies on it is reached by repeated steps in one direction. -/
def walk (d : Dir) : Nat → Square → List Square
  | 0, _ => []
  | n + 1, s => match step d s with
    | some t => t :: walk d n t
    | none => []

theorem slide_walk {b : Board} {d : Dir} : ∀ {n : Nat} {s t : Square}, t ∈ slide b d n s → t ∈ walk d n s := by
  intro n
  induction n with
  | zero => intro s t h; simp [slide] at h
  | succ n ih =>
    intro s t h
    unfold slide at h
    unfold walk
    split at h
    · rename_i u hu
      rw [hu]
      split at h
      · rcases List.mem_cons.mp h with e | e
        · exact List.mem_cons.mpr (Or.inl e)
        · exact List.mem_cons.mpr (Or.inr (ih e))
      · simp at h
    · simp at h

theorem walk_corner : ∀ s ∈ darkSquares, ∀ d ∈ Dir.all, ∀ n ∈ [1, 7], ∀ t ∈ walk d n s,
    t = (0, 0) ∨ t = (7, 7) → s.1 = s.2 := by decide

/-- A quiet move of White's from off the main road never ends on a1 or h8. -/
theorem quiet_corner {b : Board} {m : Move} (hm : m ∈ ownMoves quietMoves b .white)
    (road : ∀ i p, i ≤ 7 → b (i, i) = some p → p.color = .black) : m.dst ≠ (0, 0) ∧ m.dst ≠ (7, 7) := by
  unfold ownMoves ownMovesOn at hm
  rw [List.mem_flatMap] at hm
  obtain ⟨s, hs, hm⟩ := hm
  split at hm
  · rename_i p hp
    split at hm
    · rename_i hc
      have reach : ∃ d ∈ Dir.all, ∃ n ∈ [1, 7], m.dst ∈ walk d n s := by
        unfold quietMoves at hm
        split at hm
        · simp only [List.mem_flatMap, List.mem_map] at hm
          obtain ⟨d, hd, t, ht, rfl⟩ := hm
          exact ⟨d, hd, 7, by decide, slide_walk ht⟩
        · simp only [List.mem_flatMap, List.mem_map] at hm
          obtain ⟨d, _, t, ht, rfl⟩ := hm
          exact ⟨d, by cases d <;> decide, 1, by decide, slide_walk ht⟩
      obtain ⟨d, hd, n, hn, hw⟩ := reach
      have off : ¬ s.1 = s.2 := by
        intro e
        have : b (s.1, s.1) = some p := by
          have hs' : (s.1, s.1) = s := Prod.ext rfl e
          rw [hs']; exact hp
        have := road _ _ (Nat.le_of_lt_succ (dark_on s hs).1) this
        rw [hc] at this
        cases this
      exact ⟨fun e => off (walk_corner s hs d hd n hn _ hw (Or.inl e)),
        fun e => off (walk_corner s hs d hd n hn _ hw (Or.inr e))⟩
    · simp at hm
  · simp at hm

/-- The lone king in a corner, one white piece inside the road and nothing else on it: he can take it. -/
theorem corner_takes {b : Board} {k j : Nat} (hk : k = 0 ∨ k = 7) (h1 : 1 ≤ j) (h6 : j ≤ 6) {q : Piece}
    (hq : b (j, j) = some q) (hw : q.color = .white) (h : ∀ i, i ≤ 7 → i ≠ j → b (i, i) = none) :
    canJump b .black true [] (k, k) = true := by
  have e : ∀ i, i ≤ 7 → b (i, i) = if i = j then some q else none := by
    intro i hi
    split
    · rename_i e; rw [e]; exact hq
    · rename_i e; exact h i hi e
  have h0 := e 0 (by decide)
  have h1' := e 1 (by decide)
  have h2 := e 2 (by decide)
  have h3 := e 3 (by decide)
  have h4 := e 4 (by decide)
  have h5 := e 5 (by decide)
  have h6' := e 6 (by decide)
  have h7 := e 7 (by decide)
  clear e h hq
  have hj : j = 1 ∨ j = 2 ∨ j = 3 ∨ j = 4 ∨ j = 5 ∨ j = 6 := by omega
  rcases hk with rfl | rfl <;> rcases hj with rfl | rfl | rfl | rfl | rfl | rfl <;>
    simp [canJump, Dir.all, jump, slide, step, h0, h1', h2, h3, h4, h5, h6', h7, hw]

/-- **A white piece that steps onto the road can be taken.** The lone king stands in a corner with the road
empty; whatever White's move to the road was, the king can take along the road at once. -/
theorem entry_can_be_taken {b : Board} (hb : Held b) {m : Move} (hm : m ∈ legalMoves b .white) {j : Nat}
    (on : m.dst = (j, j)) (hj : j ≤ 7) :
    ∃ k, (play b .white m) (k, k) = some ⟨.black, true⟩ ∧
      canJump (lift (play b .white m) (k, k)) .black true [] (k, k) = true := by
  have hc := held_no_capture hb
  obtain ⟨k, hk, hking, hroad, only⟩ := hb
  have hq : m ∈ ownMoves quietMoves b .white := by
    unfold legalMoves at hm
    rw [hc] at hm
    exact hm
  obtain ⟨ht, p, hp, hpc⟩ := quiet_facts hq
  have hcorner := quiet_corner hq (fun i p hi h => by
    by_cases e : i = k
    · rw [e, hking] at h; cases h; rfl
    · rw [hroad i hi e] at h; cases h)
  rw [on] at hcorner
  have h0 : j ≠ 0 := fun e => hcorner.1 (by rw [e])
  have h7 : j ≠ 7 := fun e => hcorner.2 (by rw [e])
  have hjk : j ≠ k := fun e => hk.elim (fun r => h0 (e.trans r)) (fun r => h7 (e.trans r))
  have hsrc : m.src ≠ (k, k) := fun e => by
    rw [e, hking] at hp; cases hp; cases hpc
  refine ⟨k, ?_, corner_takes (j := j) hk (by omega) (by omega) (q := ⟨.white, m.king⟩) ?_ rfl ?_⟩
  · simp only [play, on, ht]
    rw [ite_eq_right (fun e => hjk (congrArg Prod.fst e).symm), ite_eq_right]
    · exact hking
    · rintro (e | e)
      · exact hsrc e.symm
      · cases e
  · simp only [lift, play, on]
    rw [ite_eq_right (fun e => hjk (congrArg Prod.fst e))]
    simp
  · intro i hi hne
    simp only [lift, play, on]
    split
    · rfl
    · rename_i e
      have hik : i ≠ k := fun e' => e (by rw [e'])
      rw [ite_eq_right (fun e' => hne (congrArg Prod.fst e'))]
      split
      · rfl
      · exact hroad i hi hik

/-! ## Every edge square is as safe -/

theorem not_edge {d : Dir} {u v w : Square} (hu : OnBoard u) (h1 : step d u = some v) (h2 : step d v = some w) :
    0 < v.1 ∧ v.1 < 7 ∧ 0 < v.2 ∧ v.2 < 7 := by
  obtain ⟨f, r⟩ := u
  obtain ⟨g, q⟩ := v
  have hf : f < 8 := hu.1
  have hr : r < 8 := hu.2
  cases d <;> simp only [step] at h1 h2 <;> split at h1 <;> cases h1 <;> split at h2 <;>
      (first | (cases h2; done) | skip) <;> (refine ⟨?_, ?_, ?_, ?_⟩ <;> simp only <;> omega)

/-- **No piece on any of the fourteen edge squares is ever taken**, by any piece on any board: a taken piece has
a square on both sides. -/
theorem edge_never_taken {b : Board} {c : Color} {king : Bool} {taken : List Square} {s : Square} {d : Dir}
    {v : Square} {ls : List Square} (hs : OnBoard s) (h : jump b c king taken s d = some (v, ls)) :
    0 < v.1 ∧ v.1 < 7 ∧ 0 < v.2 ∧ v.2 < 7 := by
  have hu : OnBoard ((if king then slide b d 7 s else []).getLast?.getD s) := by
    cases hl : (if king then slide b d 7 s else []).getLast? with
    | none => exact hs
    | some u =>
      have hm := List.mem_of_getLast? hl
      cases king with
      | false => simp at hm
      | true => exact slide_on (b := b) (d := d) (n := 7) hs (by simpa using hm)
  simp only [jump] at h
  split at h
  · cases h
  · rename_i v' hstep
    split at h
    · cases h
    · split at h
      · cases h
      · split at h
        · cases h
        · rename_i l ls' hslide
          obtain ⟨w, hw⟩ := step_of_slide hslide
          cases h
          exact not_edge hu hstep hw

end Shashki.Road
