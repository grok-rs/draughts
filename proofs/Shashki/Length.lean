import Shashki.RulesProofs
/-! # How long a game can be
A man's way to the crown is a lattice path with 7, 6 or 5 steps, 144 in all from the start.
`phi` counts the steps still to go, and 3 for every piece. A king's quiet move keeps it, every
other move lowers it, so a game holds at most 213 of those other moves. -/
namespace Shashki

/-- Rows a man still has to go; a king has none. -/
def toGo (p : Piece) (s : Square) : Nat :=
  if p.king then 0 else match p.color with | .white => 7 - s.2 | .black => s.2

def cost (o : Option Piece) (s : Square) : Nat :=
  match o with | none => 0 | some p => toGo p s + 3

def total (g : Square → Nat) (l : List Square) : Nat := (l.map g).sum

def phi (b : Board) : Nat := total (fun s => cost (b s) s) darkSquares

theorem phi_start : phi start = 216 := by decide +kernel

theorem dark_nodup : darkSquares.Nodup := by decide +kernel

theorem total_mono {g h : Square → Nat} : ∀ l : List Square, (∀ s ∈ l, g s ≤ h s) → total g l ≤ total h l
  | [], _ => by simp [total]
  | a :: l, hh => by
    have h1 := hh a (by simp)
    have h2 := total_mono l (fun s hs => hh s (by simp [hs]))
    simp only [total, List.map_cons, List.sum_cons] at *
    omega

/-- Emptying one square takes away what stood on it. -/
theorem total_remove (g : Square → Nat) (x : Square) : ∀ l : List Square, l.Nodup → x ∈ l →
    total (fun t => if t = x then 0 else g t) l + g x = total g l
  | [], _, hx => by simp at hx
  | a :: l, hn, hx => by
    have ⟨ha, hl⟩ := List.nodup_cons.mp hn
    by_cases e : a = x
    · subst e
      have same : l.map (fun t => if t = a then 0 else g t) = l.map g :=
        List.map_congr_left fun t ht => by
          have : t ≠ a := fun h => ha (h ▸ ht)
          simp [this]
      simp only [total, List.map_cons, List.sum_cons, same, ite_true]
      omega
    · have hx' : x ∈ l := by
        rcases List.mem_cons.mp hx with h | h
        · exact absurd h.symm e
        · exact h
      have ih := total_remove g x l hl hx'
      simp only [total, List.map_cons, List.sum_cons, e, ite_false] at *
      omega

/-- Emptying `src` and all of `taken`. -/
theorem total_removes (g : Square → Nat) (src : Square) (l : List Square) (hl : l.Nodup) (hs : src ∈ l) :
    ∀ taken : List Square, taken.Nodup → (∀ v ∈ taken, v ∈ l ∧ v ≠ src) →
      total (fun t => if t = src ∨ t ∈ taken then 0 else g t) l + g src + total g taken = total g l
  | [], _, _ => by simpa [total] using total_remove g src l hl hs
  | v :: taken, hn, hv => by
    have ⟨h1, h2⟩ := List.nodup_cons.mp hn
    have ih := total_removes g src l hl hs taken h2 (fun w hw => hv w (by simp [hw]))
    have hr := total_remove (fun t => if t = src ∨ t ∈ taken then 0 else g t) v l hl (hv v (by simp)).1
    have e1 : (if v = src ∨ v ∈ taken then 0 else g v) = g v := by simp [(hv v (by simp)).2, h1]
    have e2 : (fun t => if t = v then 0 else if t = src ∨ t ∈ taken then 0 else g t)
        = (fun t => if t = src ∨ t ∈ v :: taken then 0 else g t) := by
      funext t
      by_cases a : t = v <;> by_cases c : t = src <;> by_cases d : t ∈ taken <;> simp [a, c, d]
    simp only [e1, e2] at hr
    have e3 : total g (v :: taken) = g v + total g taken := by simp [total]
    omega

theorem total_one (d : Square) (k : Nat) : ∀ l : List Square, l.Nodup →
    total (fun t => if t = d then k else 0) l ≤ k
  | [], _ => by simp [total]
  | a :: l, hn => by
    have ⟨ha, hl⟩ := List.nodup_cons.mp hn
    have ih := total_one d k l hl
    by_cases e : a = d
    · subst e
      have zero : l.map (fun t => if t = a then k else 0) = l.map (fun _ => 0) :=
        List.map_congr_left fun t ht => by
          have : t ≠ a := fun h => ha (h ▸ ht)
          simp [this]
      have z : (l.map (fun _ => 0)).sum = 0 := by
        clear ih hn ha hl zero
        induction l with
        | nil => rfl
        | cons _ _ ih => simpa using ih
      simp only [total, List.map_cons, List.sum_cons, zero, z, ite_true]
      omega
    · simp only [total, List.map_cons, List.sum_cons, e, ite_false] at *
      omega

theorem total_add (g h : Square → Nat) : ∀ l : List Square, total (fun t => g t + h t) l = total g l + total h l
  | [] => by simp [total]
  | a :: l => by
    have ih := total_add g h l
    simp only [total, List.map_cons, List.sum_cons] at *
    omega

/-- The balance of a move: what is put down against what is taken up. -/
theorem phi_play (b : Board) (c : Color) (m : Move) (hs : m.src ∈ darkSquares) (hn : m.taken.Nodup)
    (hv : ∀ v ∈ m.taken, v ∈ darkSquares ∧ v ≠ m.src) :
    phi (play b c m) + cost (b m.src) m.src + total (fun s => cost (b s) s) m.taken
      ≤ phi b + (toGo ⟨c, m.king⟩ m.dst + 3) := by
  have h1 := total_removes (fun s => cost (b s) s) m.src darkSquares dark_nodup hs m.taken hn hv
  have h2 := total_one m.dst (toGo ⟨c, m.king⟩ m.dst + 3) darkSquares dark_nodup
  have h3 : phi (play b c m) ≤ total (fun t => (if t = m.dst then toGo ⟨c, m.king⟩ m.dst + 3 else 0) +
      (if t = m.src ∨ t ∈ m.taken then 0 else cost (b t) t)) darkSquares := by
    apply total_mono
    intro t _
    simp only [play]
    by_cases e : t = m.dst
    · subst e; simp [cost]
    · by_cases f : t = m.src ∨ t ∈ m.taken <;> simp [e, f, cost]
  rw [total_add] at h3
  simp only [phi] at *
  omega

theorem step_row {d s t} (h : step d s = some t) : t.2 ≤ s.2 + 1 ∧ s.2 ≤ t.2 + 1 := by
  obtain ⟨f, r⟩ := s
  cases d <;> simp only [step] at h <;> split at h <;> simp at h <;> subst h <;> simp <;> omega

theorem slide_one {b d s t} (h : t ∈ slide b d 1 s) : step d s = some t := by
  simp only [slide] at h
  split at h
  · next u hu =>
    split at h <;> simp at h
    exact h ▸ hu
  · simp at h

theorem captures_step {b c src fuel king taken s m}
    (h : m ∈ captures b c src (fuel + 1) king taken s) :
    m = ⟨src, s, taken, king⟩ ∨
    ∃ d v ls t, jump b c king taken s d = some (v, ls) ∧ t ∈ ls ∧
      m ∈ captures b c src fuel (king || t.2 = lastRank c) (v :: taken) t := by
  unfold captures at h
  split at h
  · right
    simp only [List.mem_flatMap] at h
    obtain ⟨d, -, h⟩ := h
    split at h
    · simp at h
    · next v ls hj =>
      simp only [List.mem_flatMap] at h
      obtain ⟨t, ht, h⟩ := h
      refine ⟨d, v, ls, t, hj, ?_, h⟩
      split at ht
      · exact ht
      · exact (List.mem_filter.mp ht).1
  · left
    split at h <;> simp_all

/-- A man's jump goes over two rows. -/
theorem jump_row {b c taken s d v ls t} (h : jump b c false taken s d = some (v, ls)) (ht : t ∈ ls) :
    t.2 ≤ s.2 + 2 ∧ s.2 ≤ t.2 + 2 := by
  simp only [jump, Bool.false_eq_true, ite_false, List.getLast?_nil, Option.getD_none] at h
  split at h
  · simp at h
  · next w hw =>
    split at h
    · simp at h
    · split at h
      · simp at h
      · split at h
        · simp at h
        · next l rest hr =>
          simp only [Option.some.injEq, Prod.mk.injEq] at h
          obtain ⟨rfl, rfl⟩ := h
          have h1 := step_row hw
          have h2 := step_row (slide_one (hr ▸ ht))
          omega

/-- Two rows at most are lost for every piece taken, and pieces are taken on dark squares. -/
theorem captures_row (b : Board) (c : Color) (src : Square) (fuel : Nat) :
    ∀ king taken s m, s ∈ darkSquares → (∀ v ∈ taken, v ∈ darkSquares) →
      m ∈ captures b c src fuel king taken s →
      toGo ⟨c, m.king⟩ m.dst + 2 * taken.length ≤ toGo ⟨c, king⟩ s + 2 * m.taken.length ∧
      (∀ v ∈ m.taken, v ∈ darkSquares) ∧ m.src = src ∧ m.dst ∈ darkSquares := by
  induction fuel with
  | zero => intro _ _ _ _ _ _ h; simp [captures] at h
  | succ n ih =>
    intro king taken s m hs hd h
    rcases captures_step h with rfl | ⟨d, v, ls, t, hj, ht, h⟩
    · exact ⟨Nat.le_refl _, hd, rfl, hs⟩
    · have hk := jump_dark hs hj
      have h1 := ih _ (v :: taken) t m (hk.2 t ht) (by
        intro w hw
        rcases List.mem_cons.mp hw with rfl | hw
        · exact hk.1
        · exact hd w hw) h
      refine ⟨?_, h1.2⟩
      have h2 : toGo ⟨c, king || decide (t.2 = lastRank c)⟩ t ≤ toGo ⟨c, king⟩ s + 2 := by
        cases king with
        | true => simp [toGo]
        | false =>
          have := jump_row hj ht
          by_cases e : t.2 = lastRank c
          · simp [toGo, e]
          · cases c <;> simp only [toGo, Bool.false_or, e, decide_false, Bool.false_eq_true, ite_false] <;> omega
      have h3 := h1.1
      simp only [List.length_cons] at h3
      omega

theorem total_taken {b : Board} : ∀ l : List Square, (∀ v ∈ l, ∃ q, b v = some q) →
    3 * l.length ≤ total (fun s => cost (b s) s) l
  | [], _ => by simp [total]
  | v :: l, h => by
    have ih := total_taken l (fun w hw => h w (by simp [hw]))
    obtain ⟨q, hq⟩ := h v (by simp)
    have : 3 ≤ cost (b v) v := by simp [hq, cost]
    simp only [total, List.map_cons, List.sum_cons, List.length_cons] at *
    omega

theorem mem_own {gen b c m} (h : m ∈ ownMoves gen b c) :
    ∃ s ∈ darkSquares, ∃ p, b s = some p ∧ p.color = c ∧ m ∈ gen b s p := by
  simp only [ownMoves, ownMovesOn, List.mem_flatMap] at h
  obtain ⟨s, hs, h⟩ := h
  split at h
  · next p hp =>
    split at h
    · next hc => exact ⟨s, hs, p, hp, hc, h⟩
    · simp at h
  · simp at h

/-- A move that cannot be taken back: a capture, or a quiet move of a man. -/
def lasting (b : Board) (m : Move) : Bool := m.taken ≠ [] || (b m.src).any (!·.king)

theorem toGo_le {c : Color} {k : Bool} {s : Square} : toGo ⟨c, k⟩ s ≤ toGo ⟨c, false⟩ s := by
  cases k <;> cases c <;> simp [toGo]

theorem capture_costs {b c m} (h : m ∈ ownMoves captureMoves b c) : phi (play b c m) + 1 ≤ phi b := by
  obtain ⟨s, hs, p, hp, rfl, hm⟩ := mem_own h
  unfold captureMoves at hm
  have hr := captures_row _ _ _ _ _ [] s m hs (by simp) hm
  have hn := taken_once _ _ _ _ _ [] s m (by simp) hm
  have he := taken_enemies _ _ _ _ _ [] s m (by simp) hm
  have hne := (capture_is_complete _ _ _ _ _ _ _ _ hm).2
  have off : ∀ v ∈ m.taken, v ≠ s := by
    intro v hv e
    obtain ⟨q, hq, -⟩ := he v hv
    simp [lift, e] at hq
  have ht := total_taken (b := b) m.taken (fun v hv => by
    obtain ⟨q, hq, -⟩ := he v hv
    simp only [lift, off v hv, ite_false] at hq
    exact ⟨q, hq⟩)
  have hb := phi_play b p.color m (hr.2.2.1 ▸ hs) hn (fun v hv => ⟨hr.2.1 v hv, hr.2.2.1 ▸ off v hv⟩)
  have hl : 0 < m.taken.length := List.length_pos_iff.mpr hne
  have h1 := hr.1
  have hc : cost (b m.src) m.src = toGo ⟨p.color, p.king⟩ s + 3 := by simp [hr.2.2.1, hp, cost]
  simp only [List.length_nil] at h1
  omega

theorem quiet_costs {b c m} (h : m ∈ ownMoves quietMoves b c) :
    phi (play b c m) + (if lasting b m then 1 else 0) ≤ phi b := by
  obtain ⟨s, hs, p, hp, rfl, hm⟩ := mem_own h
  have key : m.src = s → m.taken = [] → toGo ⟨p.color, m.king⟩ m.dst + (if p.king then 0 else 1) ≤ toGo p s →
      phi (play b p.color m) + (if lasting b m then 1 else 0) ≤ phi b := by
    intro e1 e2 e3
    have hb := phi_play b p.color m (e1 ▸ hs) (by simp [e2]) (by simp [e2])
    have hc : cost (b m.src) m.src = toGo p s + 3 := by simp [e1, hp, cost]
    have hl : lasting b m = !p.king := by simp [lasting, e1, e2, hp]
    rw [hl]
    cases hk : p.king <;> simp [hk] at e3 ⊢ <;> omega
  unfold quietMoves at hm
  split at hm
  · next hk =>
    simp only [List.mem_flatMap, List.mem_map] at hm
    obtain ⟨d, -, t, -, rfl⟩ := hm
    exact key rfl rfl (by simp [toGo, hk])
  · next hk =>
    simp only [List.mem_flatMap, List.mem_map] at hm
    obtain ⟨d, hd, t, ht, rfl⟩ := hm
    have hst := slide_one ht
    have h5 := @toGo_le p.color (decide (t.2 = lastRank p.color)) t
    have h6 : toGo ⟨p.color, false⟩ t + 1 ≤ toGo p s := by
      obtain ⟨f, r⟩ := s
      obtain ⟨col, king⟩ := p
      simp only [Bool.not_eq_true] at hk
      subst hk
      cases col <;> simp only [forward, List.mem_cons, List.not_mem_nil, or_false] at hd <;>
        rcases hd with rfl | rfl <;> simp only [step] at hst <;> split at hst <;> simp at hst <;> subst hst <;>
        simp [toGo] <;> omega
    refine key rfl rfl ?_
    rw [ite_eq_right hk]
    exact Nat.le_trans (Nat.add_le_add_right h5 1) h6

/-- Every legal move keeps `phi` or lowers it, and a lasting one lowers it. -/
theorem legal_costs {b c m} (h : m ∈ legalMoves b c) :
    phi (play b c m) + (if lasting b m then 1 else 0) ≤ phi b := by
  unfold legalMoves at h
  split at h
  · exact quiet_costs h
  · next x xs hx =>
    have := capture_costs (hx ▸ h)
    split <;> omega

def Color.other : Color → Color | .white => .black | .black => .white

/-- `Played n q l b c`: a game from the start has come to board `b` with `c` to move after `l` moves of either
side, `n` of them lasting and the last `q` not. After 30 moves in a row that are not lasting it is a draw. -/
inductive Played : Nat → Nat → Nat → Board → Color → Prop
  | start : Played 0 0 0 start .white
  | lasts {n q l b c m} : Played n q l b c → q < 30 → m ∈ legalMoves b c → lasting b m = true →
      Played (n + 1) 0 (l + 1) (play b c m) c.other
  | quiet {n q l b c m} : Played n q l b c → q < 30 → m ∈ legalMoves b c → lasting b m = false →
      Played n (q + 1) (l + 1) (play b c m) c.other

theorem played_phi {n q l b c} (h : Played n q l b c) : n + phi b ≤ 216 ∧ l ≤ 30 * n + q ∧ q ≤ 30 := by
  induction h with
  | start => simp [phi_start]
  | lasts _ hq hm hl ih => have := legal_costs hm; simp [hl] at this; omega
  | quiet _ hq hm hl ih => have := legal_costs hm; simp [hl] at this; omega

theorem total_mem (g : Square → Nat) (x : Square) : ∀ l : List Square, x ∈ l → g x ≤ total g l
  | [], h => by simp at h
  | a :: l, h => by
    simp only [total, List.map_cons, List.sum_cons]
    rcases List.mem_cons.mp h with rfl | h
    · omega
    · have := total_mem g x l h
      simp only [total] at this
      omega

def Has (b : Board) (c : Color) : Prop := ∃ s ∈ darkSquares, ∃ p, b s = some p ∧ p.color = c

/-- With a piece on either side `phi` is at least 6. -/
theorem phi_both {b : Board} {c : Color} (h : Has b c) (h' : Has b c.other) : 6 ≤ phi b := by
  obtain ⟨x, hx, p, hp, ec⟩ := h
  obtain ⟨y, hy, r, hr, eo⟩ := h'
  have ne : y ≠ x := by
    intro e
    subst e
    rw [hp] at hr
    cases hr
    rw [ec] at eo
    cases c <;> simp [Color.other] at eo
  have h1 := total_remove (fun s => cost (b s) s) x darkSquares dark_nodup hx
  have h2 := total_mem (fun t => if t = x then 0 else cost (b t) t) y darkSquares hy
  have h3 : 3 ≤ cost (b x) x := by simp [hp, cost]
  have h4 : 3 ≤ cost (b y) y := by simp [hr, cost]
  simp only [ne, ite_false] at h2
  simp only [phi]
  omega

theorem legal_has {b c m} (h : m ∈ legalMoves b c) : Has b c := by
  unfold legalMoves at h
  split at h
  · obtain ⟨s, hs, p, hp, hc, -⟩ := mem_own h
    exact ⟨s, hs, p, hp, hc⟩
  · next x xs hx =>
    obtain ⟨s, hs, p, hp, hc, -⟩ := mem_own (hx ▸ h)
    exact ⟨s, hs, p, hp, hc⟩

/-- The piece that moved stands on a dark square of the new board. -/
theorem legal_lands {b c m} (h : m ∈ legalMoves b c) : Has (play b c m) c := by
  have dark : m.dst ∈ darkSquares := by
    unfold legalMoves at h
    split at h
    · obtain ⟨s, hs, p, hp, -, hm⟩ := mem_own h
      unfold quietMoves at hm
      split at hm <;> simp only [List.mem_flatMap, List.mem_map] at hm <;>
        obtain ⟨d, -, t, ht, rfl⟩ := hm <;> exact slide_dark b d _ s hs t ht
    · next x xs hx =>
      obtain ⟨s, hs, p, hp, -, hm⟩ := mem_own (hx ▸ h)
      unfold captureMoves at hm
      exact (captures_row _ _ _ _ _ [] s m hs (by simp) hm).2.2.2
  exact ⟨m.dst, dark, ⟨c, m.king⟩, by simp [play], rfl⟩

theorem other_other (c : Color) : c.other.other = c := by cases c <;> rfl

/-- The side that is not to move always has a piece: it has just moved one. -/
theorem played_has {n q l b c} (h : Played n q l b c) : Has b c.other := by
  cases h with
  | start => exact ⟨(1, 7), by decide +kernel, ⟨.black, false⟩, by decide, rfl⟩
  | lasts _ _ hm _ => rw [other_other]; exact legal_lands hm
  | quiet _ _ hm _ => rw [other_other]; exact legal_lands hm

/-- **At most 211 moves of a game are captures or moves of men**, and no game is longer than 6,330 moves,
both sides counted. -/
theorem game_length {n q l b c} (h : Played n q l b c) : n ≤ 211 ∧ l ≤ 6330 := by
  have h2 := played_phi h
  cases h with
  | start => omega
  | lasts h hq hm hl =>
    have h1 := played_phi h
    have h3 := phi_both (legal_has hm) (played_has h)
    omega
  | quiet h hq hm hl =>
    have h1 := played_phi h
    have h3 := phi_both (legal_has hm) (played_has h)
    omega

end Shashki
