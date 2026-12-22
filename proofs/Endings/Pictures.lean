import Endings.Solve
/-!
# Proofs of a win that a person can read

A list of boards with Black to move, each with a number of plies. To every reply of Black White has a move
that ends the game or leads to a board of the list with a smaller number. Lean's kernel checks such a list
alone, without the compiler.
-/
namespace Shashki.Pictures
open Shashki Survival Solve

theorem WinIn.le {n m : Nat} {p : State} (h : WinIn n p) (l : n ≤ m) : WinIn m p := by
  induction l with
  | refl => exact h
  | step _ ih => exact WinIn.step _ _ ih

def same (p q : State) : Bool := p.w == q.w && p.b == q.b && p.k == q.k && decide (p.turn = q.turn)
theorem same_eq {p q : State} (h : same p q = true) : p = q := by
  obtain ⟨a, b, c, d⟩ := p; obtain ⟨a', b', c', d'⟩ := q
  simp [same] at h; obtain ⟨⟨⟨h1, h2⟩, h3⟩, h4⟩ := h; subst h1; subst h2; subst h3; subst h4; rfl

def over (r : State) : Bool := decide (r.turn = .black) && r.b == 0 && (children r).isEmpty
/-- White has a move that ends the game or leads to a board of the list with a smaller number. -/
def answered (done : List (Nat × State)) (n : Nat) (q : State) : Bool :=
  decide (q.turn = .white) && (children q).any fun r => over r || done.any fun d => decide (d.1 ≤ n) && same r d.2
def check : List (Nat × State) → List (Nat × State) → Bool
  | _, [] => true
  | done, (n, p) :: l => decide (2 ≤ n) && decide (p.turn = .black) && (children p).all (answered done (n - 2)) &&
      check ((n, p) :: done) l

theorem check_sound : ∀ (l done : List (Nat × State)), check done l = true → (∀ d ∈ done, WinIn d.1 d.2) →
    ∀ d ∈ l, WinIn d.1 d.2
  | [], _, _, _ => by simp
  | (n, p) :: l, done, h, hd => by
    simp only [check, Bool.and_eq_true, decide_eq_true_eq, List.all_eq_true] at h
    obtain ⟨⟨⟨h2, ht⟩, ha⟩, hc⟩ := h
    have hp : WinIn n p := by
      obtain ⟨k, rfl⟩ : ∃ k, n = k + 2 := ⟨n - 2, by omega⟩
      rw [WinIn, ite_eq_right (by rw [ht]; decide)]
      intro q hq
      have hq := ha q hq
      simp only [answered, Bool.and_eq_true, decide_eq_true_eq, List.any_eq_true, Bool.or_eq_true] at hq
      obtain ⟨hw, r, hr, ho | ⟨d, hdm, hle, hs⟩⟩ := hq
      · rw [WinIn, ite_eq_left hw]
        simp only [over, Bool.and_eq_true, decide_eq_true_eq, List.isEmpty_iff] at ho
        exact ⟨r, hr, WinIn.le (n := 0) ⟨ho.1.1, ho.2⟩ (Nat.zero_le _)⟩
      · rw [WinIn, ite_eq_left hw]
        exact ⟨r, hr, same_eq hs ▸ WinIn.le (hd d hdm) (by omega)⟩
    intro d hdl
    rcases List.mem_cons.mp hdl with rfl | hdl
    · exact hp
    · exact check_sound l ((n, p) :: done) hc (fun e he => by
        rcases List.mem_cons.mp he with rfl | he
        · exact hp
        · exact hd e he) d hdl

def three (x : Nat × Nat × Nat) : Nat × State := (x.1, ⟨x.2.1, x.2.2, x.2.1 ||| x.2.2, .black⟩)
end Shashki.Pictures
