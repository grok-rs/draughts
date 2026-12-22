import Shashki.RulesProofs
/-!
# Against a lone enemy piece a king is never worse than a man

`Crowned c b b'`: the board `b'` is `b` with some men of colour `c` turned into kings.
If the enemy has at most one piece, whatever `c` can force on `b` he can force on `b'`, at least as fast,
and whatever the enemy can force on `b'` he can force on `b`. Any number of pieces of colour `c`, any squares.
With two enemy pieces this is false: see `two_enemies_break_it`.
-/
namespace Shashki.Crown

def opp : Color → Color
  | .white => .black
  | .black => .white

/-- `us` wins within `n` plies when `t` is to move: a side without a move has lost. -/
def WinsIn (us : Color) : Nat → Board → Color → Prop
  | 0, b, t => t ≠ us ∧ legalMoves b t = []
  | n + 1, b, t =>
    if t = us then ∃ m ∈ legalMoves b t, WinsIn us n (play b t m) (opp t)
    else ∀ m ∈ legalMoves b t, WinsIn us n (play b t m) (opp t)

def Crowned (c : Color) (b b' : Board) : Prop :=
  ∀ s, b' s = b s ∨ (b s = some ⟨c, false⟩ ∧ b' s = some ⟨c, true⟩)

/-- At most one piece is not of colour `c`. -/
def Lone (c : Color) (b : Board) : Prop :=
  ∀ s t p q, b s = some p → b t = some q → p.color ≠ c → q.color ≠ c → s = t

variable {c : Color} {b b' : Board}

/-! ## The enemy does not see the crowns (any number of pieces on both sides) -/

theorem Crowned.free (h : Crowned c b b') (s : Square) : b' s = none ↔ b s = none := by
  rcases h s with h | ⟨h, h'⟩
  · rw [h]
  · rw [h, h']; simp

theorem slide_congr (h : ∀ s, b' s = none ↔ b s = none) (d : Dir) :
    ∀ n s, slide b' d n s = slide b d n s := by
  intro n
  induction n with
  | zero => intro s; rfl
  | succ n ih =>
    intro s
    simp only [slide]
    cases step d s with
    | none => rfl
    | some t => simp only [h t, ih t]

theorem jump_congr (h : Crowned c b b') (e : Color) (king : Bool) (taken : List Square) (s : Square) (d : Dir) :
    jump b' e king taken s d = jump b e king taken s d := by
  have hs := slide_congr h.free
  simp only [jump, hs]
  generalize (if king = true then slide b d 7 s else []) = before
  cases step d (before.getLast?.getD s) with
  | none => rfl
  | some v =>
    rcases h v with hv | ⟨hv, hv'⟩
    · simp only [hv]
    · simp only [hv, hv']

theorem captures_congr (h : Crowned c b b') (e : Color) (src : Square) :
    ∀ fuel king taken s, captures b' e src fuel king taken s = captures b e src fuel king taken s := by
  have hj : jump b' e = jump b e := by
    funext k t s d; exact jump_congr h e k t s d
  have hc : canJump b' e = canJump b e := by
    funext k t s; simp only [canJump, hj]
  intro fuel
  induction fuel with
  | zero => intros; rfl
  | succ n ih => intro king taken s; simp only [captures, hj, hc, ih]

theorem Crowned.lift (h : Crowned c b b') (s : Square) : Crowned c (lift b s) (lift b' s) := by
  intro t
  unfold Shashki.lift
  by_cases e : t = s
  · simp [e]
  · simp only [ite_eq_right e]; exact h t

theorem captureMoves_congr (h : Crowned c b b') (s : Square) (p : Piece) :
    captureMoves b' s p = captureMoves b s p := captures_congr (h.lift s) _ _ _ _ _ _

theorem quietMoves_congr (h : Crowned c b b') (s : Square) (p : Piece) :
    quietMoves b' s p = quietMoves b s p := by
  unfold quietMoves
  simp only [slide_congr h.free]

theorem theirs_congr (h : Crowned c b b') {e : Color} (he : e ≠ c) (gen : Board → Square → Piece → List Move)
    (hg : ∀ s p, gen b' s p = gen b s p) : ownMoves gen b' e = ownMoves gen b e := by
  unfold ownMoves ownMovesOn
  congr 1
  funext s
  rcases h s with hs | ⟨hs, hs'⟩
  · simp only [hs, hg]
  · simp [hs, hs', Ne.symm he]

/-- Crowning men leaves the enemy exactly the same moves. -/
theorem enemy_moves (h : Crowned c b b') {e : Color} (he : e ≠ c) : legalMoves b' e = legalMoves b e := by
  unfold legalMoves
  rw [theirs_congr h he _ (captureMoves_congr h), theirs_congr h he _ (quietMoves_congr h)]

theorem Crowned.play (h : Crowned c b b') (e : Color) (m : Move) : Crowned c (play b e m) (play b' e m) := by
  intro t
  unfold Shashki.play
  by_cases h1 : t = m.dst
  · simp [h1]
  · by_cases h2 : t = m.src ∨ t ∈ m.taken
    · simp [h1, h2]
    · simp only [ite_eq_right h1, ite_eq_right h2]; exact h t

/-! ## Where moves come from -/

theorem mem_ownMoves {gen : Board → Square → Piece → List Move} {m : Move} :
    m ∈ ownMoves gen b c ↔ ∃ s ∈ darkSquares, ∃ p, b s = some p ∧ p.color = c ∧ m ∈ gen b s p := by
  unfold ownMoves ownMovesOn
  rw [List.mem_flatMap]
  constructor
  · rintro ⟨s, hs, h⟩
    split at h
    · next p hp =>
      split at h
      · next hc => exact ⟨s, hs, p, hp, hc, h⟩
      · simp at h
    · simp at h
  · rintro ⟨s, hs, p, hp, hc, h⟩
    refine ⟨s, hs, ?_⟩
    simp only [hp, ite_eq_left hc]
    exact h

theorem captures_src (b : Board) (c : Color) (src : Square) (fuel : Nat) :
    ∀ king taken s m, m ∈ captures b c src fuel king taken s → m.src = src := by
  induction fuel with
  | zero => intro _ _ _ _ h; simp [captures] at h
  | succ n ih =>
    intro king taken s m h
    rcases mem_captures_step h with ⟨rfl, -, -⟩ | ⟨d, v, ls, t, k, -, h⟩
    · rfl
    · exact ih _ _ _ _ h

theorem quiet_src {s : Square} {p : Piece} {m : Move} (h : m ∈ quietMoves b s p) : m.src = s := by
  unfold quietMoves at h
  split at h <;>
  · simp only [List.mem_flatMap, List.mem_map] at h
    obtain ⟨d, -, t, -, rfl⟩ := h
    rfl

theorem legal_src {m : Move} (h : m ∈ legalMoves b c) : ∃ p, b m.src = some p ∧ p.color = c := by
  unfold legalMoves at h
  split at h
  · obtain ⟨s, -, p, hp, hc, h⟩ := mem_ownMoves.mp h
    exact ⟨p, quiet_src h ▸ hp, hc⟩
  · next heq =>
    rw [← heq] at h
    obtain ⟨s, -, p, hp, hc, h⟩ := mem_ownMoves.mp h
    exact ⟨p, captures_src _ _ _ _ _ _ _ _ h ▸ hp, hc⟩

/-! ## One enemy piece stays one enemy piece -/

theorem Lone.theirs (h : Lone c b) {e : Color} (he : e ≠ c) {m : Move} (hm : m ∈ legalMoves b e) :
    Lone c (play b e m) := by
  obtain ⟨p, hs, hp⟩ := legal_src hm
  have key : ∀ s q, play b e m s = some q → q.color ≠ c → s = m.dst := by
    intro s q hq hc
    unfold play at hq
    by_cases h1 : s = m.dst
    · exact h1
    · rw [ite_eq_right h1] at hq
      split at hq
      · cases hq
      · next h2 => exact absurd (.inl (h s m.src q p hq hs hc (hp ▸ he))) h2
  intro s t p q hs ht hp hq
  rw [key s p hs hp, key t q ht hq]

theorem enemy_stood {m : Move} {s : Square} {q : Piece} (hq : play b c m s = some q) (hc : q.color ≠ c) :
    b s = some q ∧ s ∉ m.taken := by
  unfold play at hq
  split at hq
  · cases hq; exact absurd rfl hc
  · split at hq
    · cases hq
    · next h2 => exact ⟨hq, fun h => h2 (.inr h)⟩

theorem Lone.ours (h : Lone c b) (m : Move) : Lone c (play b c m) := by
  intro s t p q hs ht hp hq
  exact h s t p q (enemy_stood hs hp).1 (enemy_stood ht hq).1 hp hq

theorem Lone.lift (h : Lone c b) (x : Square) : Lone c (lift b x) := by
  have key : ∀ s p, Shashki.lift b x s = some p → b s = some p := by
    intro s p hs
    unfold Shashki.lift at hs
    split at hs
    · cases hs
    · exact hs
  intro s t p q hs ht hp hq
  exact h s t p q (key s p hs) (key t q ht) hp hq

theorem Lone.crowned (h : Lone c b) (hc : Crowned c b b') : Lone c b' := by
  have key : ∀ s p, b' s = some p → p.color ≠ c → b s = some p := by
    intro s p hs hp
    rcases hc s with e | ⟨-, e⟩
    · rw [← e]; exact hs
    · rw [e] at hs; cases hs; exact absurd rfl hp
  intro s t p q hs ht hp hq
  exact h s t p q (key s p hs hp) (key t q ht hq) hp hq

theorem opp_ne (c : Color) : opp c ≠ c := by cases c <;> decide

/-- Taking the lone piece ends the game. -/
theorem capture_ends (h : Lone c b) {m : Move} (hm : m ∈ ownMoves captureMoves b c) :
    legalMoves (play b c m) (opp c) = [] := by
  obtain ⟨s, -, p, -, hp, hm⟩ := mem_ownMoves.mp hm
  unfold captureMoves at hm
  rw [hp] at hm
  have hne := (capture_is_complete _ _ _ _ _ _ _ _ hm).2
  have hen := taken_enemies _ _ _ _ _ _ _ _ (by simp) hm
  obtain ⟨v, hv⟩ := List.exists_mem_of_ne_nil _ hne
  obtain ⟨q, hq, hqc⟩ := hen v hv
  have hq' : b v = some q := by
    unfold Shashki.lift at hq
    split at hq
    · cases hq
    · exact hq
  have := no_pieces_is_lost (play b c m) (opp c) (by
    intro t r hr hrc
    have hr' : r.color ≠ c := hrc ▸ opp_ne c
    have ⟨h1, h2⟩ := enemy_stood hr hr'
    exact h2 (h t v r q h1 hq' hr' hqc ▸ hv))
  unfold hasLost at this
  exact List.isEmpty_iff.mp this

/-! ## A king can take where a man can -/

theorem slide_one {d : Dir} {s t : Square} (h : t ∈ slide b d 1 s) : t ∈ slide b d 7 s := by
  simp only [slide] at h ⊢
  cases hs : step d s with
  | none => simp [hs] at h
  | some w =>
    by_cases hw : b w = none
    · simp only [hs, hw, ite_true, List.mem_singleton] at h ⊢
      simp [h]
    · simp [hs, hw] at h

theorem jump_king {taken : List Square} {s : Square} {d : Dir}
    (h : (jump b c false taken s d).isSome) : (jump b c true taken s d).isSome := by
  simp only [jump] at h ⊢
  simp only [Bool.false_eq_true, ite_false, ite_true, List.getLast?_nil, Option.getD_none] at h ⊢
  cases hs : step d s with
  | none => simp [hs] at h
  | some v =>
    simp only [hs] at h
    cases hv : b v with
    | none => simp [hv] at h
    | some q =>
      have h0 : slide b d 7 s = [] := by simp [slide, hs, hv]
      simp only [h0, List.getLast?_nil, Option.getD_none, hs, hv] at h ⊢
      split at h
      · simp at h
      · next hn =>
        rw [ite_eq_right hn]
        cases h1 : slide b d 1 v with
        | nil => simp [h1] at h
        | cons l ls =>
          have : l ∈ slide b d 7 v := slide_one (by rw [h1]; simp)
          cases h7 : slide b d 7 v with
          | nil => rw [h7] at this; simp at this
          | cons => simp

theorem jump_lands {king : Bool} {taken : List Square} {s v : Square} {d : Dir} {ls : List Square}
    (h : jump b c king taken s d = some (v, ls)) : ls ≠ [] := by
  simp only [jump] at h
  split at h
  · simp at h
  · split at h
    · simp at h
    · split at h
      · simp at h
      · split at h
        · simp at h
        · simp only [Option.some.injEq, Prod.mk.injEq] at h
          rw [← h.2]; simp

/-- A lone enemy that can be jumped can be taken: the move list is not empty. -/
theorem captures_exist (h : Lone c b) {src s : Square} {king : Bool} (fuel : Nat)
    (hc : canJump b c king [] s = true) : captures b c src (fuel + 2) king [] s ≠ [] := by
  have hc' := hc
  unfold canJump at hc'
  obtain ⟨d, hd, hj⟩ := List.any_eq_true.mp hc'
  obtain ⟨⟨v, ls⟩, hj⟩ := Option.isSome_iff_exists.mp hj
  obtain ⟨-, q, hq, hqc⟩ := jump_victim hj
  have stop : ∀ k t, canJump b c k [v] t = false := by
    intro k t
    rw [Bool.eq_false_iff]
    intro hk
    unfold canJump at hk
    obtain ⟨d', -, hj'⟩ := List.any_eq_true.mp hk
    obtain ⟨⟨v', ls'⟩, hj'⟩ := Option.isSome_iff_exists.mp hj'
    obtain ⟨hn, q', hq', hc''⟩ := jump_victim hj'
    exact hn (by rw [h v' v q' q hq' hq hc'' hqc]; simp)
  obtain ⟨t, rest, rfl⟩ := List.exists_cons_of_ne_nil (jump_lands hj)
  intro he
  rw [captures, ite_eq_left hc, List.flatMap_eq_nil_iff] at he
  have he := he d hd
  simp [hj, stop, captures] at he

/-! ## The copy -/

theorem ours_copy (h : Crowned c b b') (lone : Lone c b) (hq : ownMoves captureMoves b' c = []) {m : Move}
    (hm : m ∈ legalMoves b c) : ∃ m' ∈ legalMoves b' c, Crowned c (play b c m) (play b' c m') := by
  have none' : ∀ x, x ∉ ownMoves captureMoves b' c := by simp [hq]
  have hq0 : ownMoves captureMoves b c = [] := by
    rw [List.eq_nil_iff_forall_not_mem]
    intro x hx
    obtain ⟨s, hs, p, hp, hpc, hx⟩ := mem_ownMoves.mp hx
    rcases h s with e | ⟨e, e'⟩
    · exact none' x (mem_ownMoves.mpr ⟨s, hs, p, e ▸ hp, hpc, captureMoves_congr h s p ▸ hx⟩)
    · rw [e] at hp
      cases hp
      have can : canJump (Shashki.lift b s) c true [] s = true := by
        rcases mem_captures_step hx with ⟨-, hne, -⟩ | ⟨d, v, ls, t, k, hj, -⟩
        · exact absurd rfl hne
        · unfold canJump
          rw [List.any_eq_true]
          exact ⟨d, by cases d <;> decide, jump_king (by rw [hj]; rfl)⟩
      have := captures_exist (lone.lift s) (src := s) 11 can
      obtain ⟨y, hy⟩ := List.exists_mem_of_ne_nil _ this
      exact none' y (mem_ownMoves.mpr ⟨s, hs, ⟨c, true⟩, e', rfl, by
        rw [captureMoves_congr h s ⟨c, true⟩]; exact hy⟩)
  have legal : legalMoves b' c = ownMoves quietMoves b' c := by unfold legalMoves; rw [hq]
  have legal0 : legalMoves b c = ownMoves quietMoves b c := by unfold legalMoves; rw [hq0]
  rw [legal0] at hm
  rw [legal]
  obtain ⟨s, hs, p, hp, hpc, hm⟩ := mem_ownMoves.mp hm
  rcases h s with e | ⟨e, e'⟩
  · exact ⟨m, mem_ownMoves.mpr ⟨s, hs, p, e ▸ hp, hpc, quietMoves_congr h s p ▸ hm⟩, h.play c m⟩
  · rw [e] at hp
    cases hp
    unfold quietMoves at hm
    simp only [Bool.false_eq_true, ite_false, List.mem_flatMap, List.mem_map] at hm
    obtain ⟨d, -, t, ht, rfl⟩ := hm
    refine ⟨⟨s, t, [], true⟩, mem_ownMoves.mpr ⟨s, hs, ⟨c, true⟩, e', rfl, ?_⟩, ?_⟩
    · unfold quietMoves
      simp only [ite_true, List.mem_flatMap, List.mem_map]
      exact ⟨d, by cases d <;> decide, t, slide_congr h.free d 7 s ▸ slide_one ht, rfl⟩
    · intro x
      unfold play
      by_cases h1 : x = t
      · subst h1
        by_cases hl : x.2 = lastRank c <;> simp [hl]
      · by_cases h2 : x = s
        · subst h2; simp [h1]
        · simp only [h1, h2, ite_false, List.not_mem_nil, or_false]
          exact h x

theorem opp_opp (c : Color) : opp (opp c) = c := by cases c <;> rfl

theorem turn (c t : Color) : t = c ∨ t = opp c := by cases c <;> cases t <;> simp [opp]

theorem blocked {n : Nat} (h : legalMoves b (opp c) = []) : WinsIn c n b (opp c) := by
  cases n with
  | zero => exact ⟨opp_ne c, h⟩
  | succ n => rw [WinsIn, ite_eq_right (opp_ne c)]; simp [h]

theorem not_blocked {n : Nat} (h : legalMoves b (opp c) = []) : ¬ WinsIn (opp c) n b (opp c) := by
  cases n with
  | zero => exact fun h' => h'.1 rfl
  | succ n => rw [WinsIn, ite_eq_left rfl]; simp [h]

/-- **What `c` wins with men he wins with kings on the same squares, in no more plies.** -/
theorem crowning_keeps_wins (n : Nat) : ∀ (b b' : Board) (t : Color), Crowned c b b' → Lone c b →
    WinsIn c n b t → WinsIn c n b' t := by
  induction n with
  | zero =>
    intro b b' t h _ hw
    exact ⟨hw.1, by rw [enemy_moves h hw.1]; exact hw.2⟩
  | succ n ih =>
    intro b b' t h lone hw
    rcases turn c t with rfl | rfl
    · rw [WinsIn, ite_eq_left rfl] at hw ⊢
      obtain ⟨m, hm, hw⟩ := hw
      by_cases hq : ownMoves captureMoves b' t = []
      · obtain ⟨m', hm', hc⟩ := ours_copy h lone hq hm
        exact ⟨m', hm', ih _ _ _ hc (lone.ours m) hw⟩
      · obtain ⟨m', hm'⟩ := List.exists_mem_of_ne_nil _ hq
        exact ⟨m', by rw [capture_is_mandatory b' t hq]; exact hm', blocked (capture_ends (lone.crowned h) hm')⟩
    · rw [WinsIn, ite_eq_right (opp_ne c)] at hw ⊢
      rw [enemy_moves h (opp_ne c)]
      intro m hm
      exact ih _ _ _ (h.play _ m) (lone.theirs (opp_ne c) hm) (hw m hm)

/-- **What the lone piece wins against the kings it wins against the men.** So crowning turns no draw into a loss. -/
theorem crowning_keeps_draws (n : Nat) : ∀ (b b' : Board) (t : Color), Crowned c b b' → Lone c b →
    WinsIn (opp c) n b' t → WinsIn (opp c) n b t := by
  induction n with
  | zero =>
    intro b b' t h lone hw
    rcases turn c t with rfl | rfl
    · refine ⟨hw.1, ?_⟩
      rw [List.eq_nil_iff_forall_not_mem]
      intro m hm
      by_cases hq : ownMoves captureMoves b' t = []
      · obtain ⟨m', hm', -⟩ := ours_copy h lone hq hm
        rw [hw.2] at hm'; simp at hm'
      · have := hw.2
        rw [capture_is_mandatory b' t hq] at this
        exact hq this
    · exact absurd rfl hw.1
  | succ n ih =>
    intro b b' t h lone hw
    rcases turn c t with rfl | rfl
    · rw [WinsIn, ite_eq_right (Ne.symm (opp_ne t))] at hw ⊢
      intro m hm
      by_cases hq : ownMoves captureMoves b' t = []
      · obtain ⟨m', hm', hc⟩ := ours_copy h lone hq hm
        exact ih _ _ _ hc (lone.ours m) (hw m' hm')
      · obtain ⟨m', hm'⟩ := List.exists_mem_of_ne_nil _ hq
        exact absurd (hw m' (by rw [capture_is_mandatory b' t hq]; exact hm'))
          (not_blocked (capture_ends (lone.crowned h) hm'))
    · rw [WinsIn, ite_eq_left rfl] at hw ⊢
      rw [enemy_moves h (opp_ne c)] at hw
      obtain ⟨m, hm, hw⟩ := hw
      rw [opp_opp] at hw ⊢
      exact ⟨m, hm, ih _ _ _ (h.play _ m) (lone.theirs (opp_ne c) hm) hw⟩

/-- What `c` can force at all he can still force after crowning. -/
theorem king_at_least_man (h : Crowned c b b') (lone : Lone c b) (t : Color) :
    ((∃ n, WinsIn c n b t) → ∃ n, WinsIn c n b' t) ∧
    ((¬ ∃ n, WinsIn (opp c) n b t) → ¬ ∃ n, WinsIn (opp c) n b' t) :=
  ⟨fun ⟨n, hn⟩ => ⟨n, crowning_keeps_wins n b b' t h lone hn⟩,
   fun hno ⟨n, hn⟩ => hno ⟨n, crowning_keeps_draws n b b' t h lone hn⟩⟩

/-! ## Two enemy pieces are enough to break it -/

theorem exclusive {us : Color} (n : Nat) : ∀ (m : Nat) (b : Board) (t : Color),
    WinsIn us n b t → ¬ WinsIn (opp us) m b t := by
  induction n with
  | zero =>
    intro m b t hw
    rcases turn us t with rfl | rfl
    · exact absurd rfl hw.1
    · exact not_blocked hw.2
  | succ n ih =>
    intro m b t hw ho
    rcases turn us t with rfl | rfl
    · rw [WinsIn, ite_eq_left rfl] at hw
      obtain ⟨x, hx, hw⟩ := hw
      cases m with
      | zero => have := ho.2; rw [this] at hx; simp at hx
      | succ m =>
        rw [WinsIn, ite_eq_right (Ne.symm (opp_ne t))] at ho
        exact ih m _ _ hw (ho x hx)
    · rw [WinsIn, ite_eq_right (opp_ne us)] at hw
      cases m with
      | zero => exact absurd rfl ho.1
      | succ m =>
        rw [WinsIn, ite_eq_left rfl] at ho
        obtain ⟨x, hx, ho⟩ := ho
        exact ih m _ _ (hw x hx) ho

/-- `WinsIn` as a calculation. -/
def wins (us : Color) : Nat → Board → Color → Bool
  | 0, b, t => decide (t ≠ us) && (legalMoves b t).isEmpty
  | n + 1, b, t =>
    if t = us then (legalMoves b t).any fun m => wins us n (play b t m) (opp t)
    else (legalMoves b t).all fun m => wins us n (play b t m) (opp t)

theorem wins_iff {us : Color} (n : Nat) : ∀ b t, wins us n b t = true ↔ WinsIn us n b t := by
  induction n with
  | zero => intro b t; simp [wins, WinsIn]
  | succ n ih =>
    intro b t
    rw [wins, WinsIn]
    split
    · simp only [List.any_eq_true, ih]
    · simp only [List.all_eq_true, ih]

def put (l : List (Square × Piece)) : Board := fun s => (l.find? fun x => x.1 = s).map (·.2)

/-- White: king b2 and a man or king on d4. Black: king h8 and man f6. -/
def four (k : Bool) : Board := put
  [((1, 1), ⟨.white, true⟩), ((3, 3), ⟨.white, k⟩), ((7, 7), ⟨.black, true⟩), ((5, 5), ⟨.black, false⟩)]

/-- White: a man or king on a1. Black: men f6 and h8. -/
def three (k : Bool) : Board := put [((0, 0), ⟨.white, k⟩), ((5, 5), ⟨.black, false⟩), ((7, 7), ⟨.black, false⟩)]

/-- With the man on d4 White, to move, wins within five plies; with a king there he loses within two. -/
theorem four_spoiled : WinsIn .white 5 (four false) .white ∧ WinsIn .black 2 (four true) .white := by
  rw [← wins_iff, ← wins_iff]
  decide +kernel

/-- The king on a1 loses within two plies, the man does not. Three pieces: no smaller board can do this. -/
theorem three_spoiled : WinsIn .black 2 (three true) .white ∧ ¬ WinsIn .black 2 (three false) .white := by
  rw [← wins_iff, ← wins_iff]
  decide +kernel

theorem four_crowned : Crowned .white (four false) (four true) := by
  intro s
  by_cases h : s = (3, 3)
  · subst h; right; decide
  · left; simp only [four, put, List.find?_cons]; simp [Ne.symm h]

/-- So a king can be worse than a man for ever, not only for some plies. -/
theorem two_enemies_break_it : ∃ b b', Crowned .white b b' ∧ (∃ n, WinsIn .white n b .white) ∧
    ∀ n, ¬ WinsIn .white n b' .white :=
  ⟨four false, four true, four_crowned, ⟨5, four_spoiled.1⟩, fun n h => exclusive n 2 _ _ h four_spoiled.2⟩

end Shashki.Crown

