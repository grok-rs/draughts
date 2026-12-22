import Endings.Pictures
/-! Petrov's triangle: White kings c3, f4, c5. Twelve boards are the whole proof. -/
namespace Shashki.Triangle
open Shashki Survival Solve Pictures

def cert : List (Nat × State) := [(2, 20480, 32768), (4, 6400, 524288), (4, 33558784, 524288), (4, 33558784, 2), (6, 6208, 65536), (6, 33558592, 65536), (6, 33558592, 32768), (6, 33558656, 32768), (8, 33620032, 4096), (8, 1107296320, 524288), (8, 33558592, 524288), (10, 1107296320, 32768)].map three

theorem cert_ok : check [] cert = true := by decide +kernel

/-- White kings on three squares, the lone king on `s`, Black to move. -/
def with3 (a b c s : Square) : State :=
  let w := 1 <<< Bits.index a ||| 1 <<< Bits.index b ||| 1 <<< Bits.index c
  ⟨w, 1 <<< Bits.index s, w ||| 1 <<< Bits.index s, .black⟩
def free (p : State) : Bool := (ownMoves captureMoves (Survival.board p) .black).isEmpty

theorem starts : ∀ s ∈ darkSquares, s ∉ [((2,2) : Square), (5,3), (2,4)] → free (with3 (2,2) (5,3) (2,4) s) = true →
    cert.any (fun d => decide (d.1 ≤ 10) && same (with3 (2,2) (5,3) (2,4) s) d.2) = true := by decide +kernel

/-- **Petrov's triangle wins within ten plies**, wherever the lone king stands with nothing to take. -/
theorem triangle_wins : ∀ s ∈ darkSquares, s ∉ [((2,2) : Square), (5,3), (2,4)] →
    free (with3 (2,2) (5,3) (2,4) s) = true → WinIn 10 (with3 (2,2) (5,3) (2,4) s) := by
  intro s hs hn hf
  obtain ⟨d, hd, h⟩ := List.any_eq_true.mp (starts s hs hn hf)
  simp only [Bool.and_eq_true, decide_eq_true_eq] at h
  exact same_eq h.2 ▸ WinIn.le (check_sound _ _ cert_ok (by simp) d hd) h.1

end Shashki.Triangle
