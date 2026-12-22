import Endings.Solve
/-! # Three kings against one: every position, and the rule of the main road -/
namespace Shashki.Solve
open Shashki Survival Std

/-- Three white kings, the lone king still there, White to move and nobody able to take. -/
def calm (p : State) : Bool :=
  decide (p.turn = .white) && ((List.range 32).filter p.w.testBit).length == 3 && p.b != 0 && quiet p

/-- One run answers everything: what is left after 26 rounds Black can keep, each board is won or left,
a calm board is won unless the lone king has the main road for himself, and if he has it, it is won
within nine plies or not at all. -/
def verdict (l : List Row) : Bool :=
  let (rest, won) := solve 26 l
  let kept := addAll ∅ rest
  let soon := (solve 9 l).2
  stays kept rest && boards.all (fun p => won.contains p || kept.contains p) &&
    boards.all fun p => !calm p || if open' p then soon.contains p || kept.contains p else won.contains p

theorem verdict_true : verdict rows = true := by native_decide

theorem rest_rows : ∀ (n : Nat) (l : List Row) (s : HashSet State), ∀ r ∈ (rounds n l s).1, r ∈ l := by
  intro n
  induction n with
  | zero => intro l s r h; exact h
  | succ n ih => intro l s r h; exact (List.mem_filter.mp (ih _ _ r h)).1

theorem kept_safe (h : stays (addAll ∅ (solve 26 rows).1) (solve 26 rows).1 = true) {p : State}
    (hp : p ∈ addAll ∅ (solve 26 rows).1) : ∀ n, Safe .black n p := by
  rcases mem_addAll _ _ hp with h' | ⟨r, hr, e⟩
  · exact absurd h' HashSet.not_mem_empty
  · exact e ▸ stays_sound _ (fun r hr => rows_ok r (List.mem_filter.mp (rest_rows _ _ _ r hr)).1) h r hr

/-- **Solved.** With three white kings or fewer against a lone king, either White forces the end within
26 plies, or Black is safe for ever. -/
theorem solved : ∀ p ∈ boards, WinIn 26 p ∨ ∀ n, Safe .black n p := by
  intro p hp
  have v := verdict_true
  simp only [verdict, Bool.and_eq_true, List.all_eq_true, Bool.or_eq_true] at v
  rcases v.1.2 p hp with h | h
  · exact Or.inl (solve_sound 26 rows rows_ok p (HashSet.mem_iff_contains.mpr h))
  · exact Or.inr (kept_safe v.1.1 (HashSet.mem_iff_contains.mpr h))

/-- **The rule of the main road.** Three kings against one, White to move, nobody able to take. If the lone
king does not have the main road for himself, White wins. If he has it, White wins within nine plies or
never. -/
theorem road_rule : ∀ p ∈ boards, calm p = true →
    (open' p = false → WinIn 26 p) ∧ (open' p = true → WinIn 9 p ∨ ∀ n, Safe .black n p) := by
  intro p hp hc
  have v := verdict_true
  simp only [verdict, Bool.and_eq_true, List.all_eq_true] at v
  have h := v.2 p hp
  rw [hc] at h
  refine ⟨fun o => ?_, fun o => ?_⟩
  · simp only [o, Bool.not_true, Bool.false_or, Bool.false_eq_true, ite_false] at h
    exact solve_sound 26 rows rows_ok p (HashSet.mem_iff_contains.mpr h)
  · simp only [o, Bool.not_true, Bool.false_or, ite_true, Bool.or_eq_true] at h
    rcases h with h | h
    · exact Or.inl (solve_sound 9 rows rows_ok p (HashSet.mem_iff_contains.mpr h))
    · exact Or.inr (kept_safe v.1.1 (HashSet.mem_iff_contains.mpr h))

end Shashki.Solve
