import Shashki.Rules
/-!
# What follows from the rules
-/
namespace Shashki

/-- Captures are compulsory: if one exists, every legal move captures (has come from `captureMoves`). -/
theorem capture_is_mandatory (b : Board) (c : Color) (h : ownMoves captureMoves b c ≠ []) :
    legalMoves b c = ownMoves captureMoves b c := by
  unfold legalMoves
  split <;> simp_all

/-- What a jump captures is an enemy piece that was not captured before. -/
theorem jump_victim {b c king taken s d v ls} (h : jump b c king taken s d = some (v, ls)) :
    v ∉ taken ∧ ∃ q, b v = some q ∧ q.color ≠ c := by
  simp only [jump] at h
  generalize (if king = true then slide b d 7 s else []) = before at h
  split at h
  · simp at h
  · split at h
    · simp at h
    · next q hq =>
      split at h
      · simp at h
      · next hn =>
        split at h
        · simp at h
        · simp only [Option.some.injEq, Prod.mk.injEq] at h
          obtain ⟨rfl, -⟩ := h
          exact ⟨fun hm => hn (.inr hm), q, hq, fun hc => hn (.inl hc)⟩

theorem mem_captures_step {b c src fuel king taken s m}
    (h : m ∈ captures b c src (fuel + 1) king taken s) :
    (m = ⟨src, s, taken, king⟩ ∧ taken ≠ [] ∧ canJump b c king taken s = false) ∨
    ∃ d v ls t king', jump b c king taken s d = some (v, ls) ∧
      m ∈ captures b c src fuel king' (v :: taken) t := by
  unfold captures at h
  split at h
  · right
    simp only [List.mem_flatMap] at h
    obtain ⟨d, -, h⟩ := h
    split at h
    · simp at h
    · next v ls hj =>
      simp only [List.mem_flatMap] at h
      obtain ⟨t, -, h⟩ := h
      exact ⟨d, v, ls, t, _, hj, h⟩
  · left
    split at h <;> simp_all

/-- «за один ход шашку противника можно побить только один раз» -/
theorem taken_once (b : Board) (c : Color) (src : Square) (fuel : Nat) :
    ∀ king taken s m, taken.Nodup → m ∈ captures b c src fuel king taken s → m.taken.Nodup := by
  induction fuel with
  | zero => intro _ _ _ _ _ h; simp [captures] at h
  | succ n ih =>
    intro king taken s m hn h
    rcases mem_captures_step h with ⟨rfl, -, -⟩ | ⟨d, v, ls, t, k, hj, h⟩
    · exact hn
    · exact ih k (v :: taken) t m (List.nodup_cons.mpr ⟨(jump_victim hj).1, hn⟩) h

/-- Only enemy pieces are captured. -/
theorem taken_enemies (b : Board) (c : Color) (src : Square) (fuel : Nat) :
    ∀ king taken s m, (∀ v ∈ taken, ∃ q, b v = some q ∧ q.color ≠ c) →
      m ∈ captures b c src fuel king taken s → ∀ v ∈ m.taken, ∃ q, b v = some q ∧ q.color ≠ c := by
  induction fuel with
  | zero => intro _ _ _ _ _ h; simp [captures] at h
  | succ n ih =>
    intro king taken s m hn h
    rcases mem_captures_step h with ⟨rfl, -, -⟩ | ⟨d, v, ls, t, k, hj, h⟩
    · exact hn
    · refine ih k (v :: taken) t m ?_ h
      intro w hw
      rcases List.mem_cons.mp hw with rfl | hw
      · exact (jump_victim hj).2
      · exact hn w hw

/-- A capture goes on «пока это возможно»: where a move ends, nothing more can be taken. -/
theorem capture_is_complete (b : Board) (c : Color) (src : Square) (fuel : Nat) :
    ∀ king taken s m, m ∈ captures b c src fuel king taken s →
      canJump b c m.king m.taken m.dst = false ∧ m.taken ≠ [] := by
  induction fuel with
  | zero => intro _ _ _ _ h; simp [captures] at h
  | succ n ih =>
    intro king taken s m h
    rcases mem_captures_step h with ⟨rfl, hne, hc⟩ | ⟨d, v, ls, t, k, hj, h⟩
    · exact ⟨hc, hne⟩
    · exact ih _ _ _ _ h

/-- A side without pieces has lost. -/
theorem no_pieces_is_lost (b : Board) (c : Color) (h : ∀ s p, b s = some p → p.color ≠ c) :
    hasLost b c = true := by
  have none (gen) : ownMoves gen b c = [] := by
    unfold ownMoves ownMovesOn
    rw [List.flatMap_eq_nil_iff]
    intro s _
    split
    · next p hp => simp [h s p hp]
    · rfl
  simp [hasLost, legalMoves, none]

/-! ## The recursion is never cut short -/

theorem step_dark : ∀ s ∈ darkSquares, ∀ d t, step d s = some t → t ∈ darkSquares := by
  have h : ∀ s ∈ darkSquares, ∀ d ∈ Dir.all, (step d s).all (fun t => t ∈ darkSquares) = true := by
    decide +kernel
  intro s hs d t ht
  simpa [ht] using h s hs d (by cases d <;> decide)

theorem slide_dark (b : Board) (d : Dir) :
    ∀ n, ∀ s ∈ darkSquares, ∀ t ∈ slide b d n s, t ∈ darkSquares := by
  intro n
  induction n with
  | zero => intro s _ t ht; simp [slide] at ht
  | succ n ih =>
    intro s hs t ht
    simp only [slide] at ht
    split at ht
    · next u hu =>
      have hd := step_dark s hs d u hu
      split at ht
      · rcases List.mem_cons.mp ht with rfl | ht
        · exact hd
        · exact ih u hd t ht
      · simp at ht
    · simp at ht

theorem jump_dark {b c king taken s d v ls} (hs : s ∈ darkSquares)
    (h : jump b c king taken s d = some (v, ls)) : v ∈ darkSquares ∧ ∀ t ∈ ls, t ∈ darkSquares := by
  simp only [jump] at h
  have hb : ∀ t ∈ (if king = true then slide b d 7 s else []), t ∈ darkSquares := by
    split
    · exact slide_dark b d 7 s hs
    · simp
  generalize (if king = true then slide b d 7 s else []) = before at h hb
  have hl : before.getLast?.getD s ∈ darkSquares := by
    cases hg : before.getLast? with
    | none => simpa using hs
    | some t => simpa using hb t (List.mem_of_getLast? hg)
  split at h
  · simp at h
  · next w hw =>
    have hd := step_dark _ hl d w hw
    split at h
    · simp at h
    · split at h
      · simp at h
      · split at h
        · simp at h
        · next l rest hr =>
          simp only [Option.some.injEq, Prod.mk.injEq] at h
          obtain ⟨rfl, rfl⟩ := h
          exact ⟨hd, hr ▸ slide_dark b d _ w hd⟩

/-- Enemy pieces that can still be taken. -/
def targets (b : Board) (c : Color) (taken : List Square) : List Square :=
  darkSquares.filter fun v => (b v).any (·.color ≠ c) && v ∉ taken

theorem targets_shrink {b c king taken s d v ls} (hs : s ∈ darkSquares)
    (h : jump b c king taken s d = some (v, ls)) :
    (targets b c (v :: taken)).length < (targets b c taken).length := by
  have ⟨hn, q, hq, hc⟩ := jump_victim h
  have : targets b c (v :: taken) = (targets b c taken).filter (· ≠ v) := by
    simp only [targets, List.filter_filter]
    apply List.filter_congr
    intro t _
    by_cases e : t = v <;> simp [e]
  rw [this, List.length_filter_lt_length_iff_exists]
  refine ⟨v, ?_, by simp⟩
  simp [targets, (jump_dark hs h).1, hq, hc, hn]

/-- More fuel than targets is enough: still more fuel changes nothing. -/
theorem fuel_is_enough (b : Board) (c : Color) (src : Square) :
    ∀ fuel king taken s, s ∈ darkSquares → (targets b c taken).length < fuel →
      captures b c src (fuel + 1) king taken s = captures b c src fuel king taken s := by
  intro fuel
  induction fuel with
  | zero => intro _ _ _ _ h; omega
  | succ n ih =>
    intro king taken s hs h
    rw [captures, captures]
    split
    · congr 1
      funext d
      cases hj : jump b c king taken s d with
      | none => rfl
      | some r =>
        obtain ⟨v, ls⟩ := r
        dsimp only
        have hd := (jump_dark hs hj).2
        have hlt := targets_shrink hs hj
        simp only [List.flatMap_def]
        congr 1
        apply List.map_congr_left
        intro t ht
        apply ih
        · split at ht
          · exact hd t ht
          · exact hd t (List.mem_filter.mp ht).1
        · omega
    · rfl

/-- `captureMoves` uses 13, and a side has at most twelve pieces. -/
theorem thirteen_is_enough (b : Board) (c : Color) (src : Square) (king : Bool) (s : Square)
    (hs : s ∈ darkSquares) (h : (targets b c []).length ≤ 12) (more : Nat) :
    captures b c src (13 + more) king [] s = captures b c src 13 king [] s := by
  induction more with
  | zero => rfl
  | succ n ih => rw [← ih]; exact fuel_is_enough b c src (13 + n) king [] s hs (by omega)

/-! ## A move list of 256 is long enough for quiet moves -/

theorem slide_length (b : Board) (d : Dir) :
    ∀ n s, (slide b d n s).length ≤ (slide (fun _ => none) d n s).length := by
  intro n
  induction n with
  | zero => intro s; simp [slide]
  | succ n ih =>
    intro s
    simp only [slide]
    cases step d s with
    | none => simp
    | some t => by_cases h : b t = none <;> simp [h, ih t]

theorem quietMoves_length (b : Board) (p : Piece) :
    ∀ s ∈ darkSquares, (quietMoves b s p).length ≤ 13 := by
  have free : ∀ s ∈ darkSquares,
      (Dir.all.map fun d => (slide (fun _ => none) d 7 s).length).sum ≤ 13 ∧
      ∀ c ∈ [Color.white, .black],
        ((forward c).map fun d => (slide (fun _ => none) d 1 s).length).sum ≤ 13 := by decide +kernel
  intro s hs
  have ⟨h₁, h₂⟩ := free s hs
  have le (n : Nat) (ds : List Dir) : (ds.map fun d => (slide b d n s).length).sum ≤
      (ds.map fun d => (slide (fun _ => none) d n s).length).sum := by
    induction ds with
    | nil => simp
    | cons d ds ih => have := slide_length b d n s; simp only [List.map_cons, List.sum_cons]; omega
  unfold quietMoves
  split
  · simp only [List.length_flatMap, List.length_map]
    exact Nat.le_trans (le 7 _) h₁
  · simp only [List.length_flatMap, List.length_map]
    exact Nat.le_trans (le 1 _) (h₂ p.color (by cases p.color <;> simp))

def pieces (b : Board) (c : Color) : List Square := darkSquares.filter fun s => (b s).any (·.color = c)

/-- Twelve pieces have at most 156 quiet moves. -/
theorem quiet_moves_fit (b : Board) (c : Color) (h : (pieces b c).length ≤ 12) :
    (ownMoves quietMoves b c).length ≤ 156 := by
  have key (l : List Square) (hl : ∀ s ∈ l, s ∈ darkSquares) :
      (ownMovesOn quietMoves b c l).length ≤ 13 * (l.filter fun s => (b s).any (·.color = c)).length := by
    unfold ownMovesOn
    induction l with
    | nil => simp
    | cons s l ih =>
      have ih := ih fun t ht => hl t (List.mem_cons_of_mem _ ht)
      simp only [List.flatMap_cons, List.length_append, List.filter_cons]
      cases hp : b s with
      | none => simpa [hp] using ih
      | some p =>
        by_cases e : p.color = c
        · have := quietMoves_length b p s (hl s (by simp))
          simp only [e, ite_true, Option.any_some, decide_true, List.length_cons]
          omega
        · simpa [e] using ih
  have := key darkSquares fun _ h => h
  have h' : 13 * (pieces b c).length ≤ 13 * 12 := Nat.mul_le_mul_left _ h
  exact Nat.le_trans this h'

end Shashki
