import Lean
/-!
Checks what the proofs rest on. `lake build` is content with a `sorry`, with an `axiom` of one's own and with proofs
that trust Lean's compiler; to Lean each of them is an axiom, so here they are looked for in every declaration.

    lake env lean --run Axioms.lean Shashki             after `lake build`
    lake env lean --run Axioms.lean Shashki Endings     after `lake build Endings`
-/
open Lean

/-- Lean's own axioms, which nearly every proof uses. -/
def usual : List Name := [``propext, ``Classical.choice, ``Quot.sound]

/-- The theorems that trust the compiler besides the kernel. Anything new has to be added here by hand. -/
def compiled : List Name := [
  `Shashki.Arithmetic.entry_fields._native.bv_decide,
  `Shashki.Arithmetic.key_test._native.bv_decide,
  `Shashki.Arithmetic.move_fields._native.bv_decide,
  `Shashki.Arithmetic.product_fits._native.bv_decide,
  `Shashki.Bits.blackLeft_is_right._native.bv_decide,
  `Shashki.Bits.blackRight_is_right._native.bv_decide,
  `Shashki.Bits.whiteLeft_is_right._native.bv_decide,
  `Shashki.Bits.whiteRight_is_right._native.bv_decide,
  `Shashki.Bits.first_jump_needs_no_update._native.bv_decide,
  `Shashki.Lines.mem_subsets_and._native.bv_decide,
  `Shashki.Solve.verdict_true._native.native_decide]

unsafe def main (libraries : List String) : IO UInt32 := do
  initSearchPath (← findSysroot)
  enableInitializersExecution
  let roots := libraries.map String.toName
  let env ← importModules (roots.toArray.map fun r => { module := r }) {} (loadExts := true)
  let check : CoreM (Nat × NameMap Name) := do
    let mut count := 0
    let mut bad : NameMap Name := {}
    for module in env.header.moduleNames, data in env.header.moduleData do
      if roots.any (·.isPrefixOf module) then
        for c in data.constNames do
          count := count + 1
          for a in ← collectAxioms c do
            -- The axiom of a compiled proof is named after its theorem: `theorem._native.tactic.ax_1_5`.
            unless usual.contains a || compiled.contains a.getPrefix do
              -- The first declaration that uses it, rather than the axiom itself.
              if (bad.find? a).getD a == a then bad := bad.insert a c
    return (count, bad)
  let ((count, bad), _) ← check.toIO { fileName := "", fileMap := default } { env }
  for (a, c) in bad do
    IO.eprintln s!"{c} rests on {a}, which is not in the lists of Axioms.lean"
  unless bad.isEmpty do return 1
  IO.println s!"{count} declarations rest on Lean's axioms and {compiled.length} listed proofs by the compiler"
  return 0
