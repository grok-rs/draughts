import Shashki.Survival
open Survival Shashki

def parse (line : String) : Option State := do
  let [w,b,k,t] ← (line.splitOn " ").mapM String.toNat? | none
  guard (w < 2^32 && b < 2^32 && k < 2^32 && t < 2)
  guard (w &&& b == 0 && k &&& (w ||| b) == k)
  return ⟨w,b,k,if t == 0 then .white else .black⟩

def main (args : List String) : IO UInt32 := do
  let [side,root,filename] := args | return 2
  let some start := parse root | return 2
  let us : Color := if side == "W" then .white else .black
  if side != "W" && side != "B" then return 2
  if filename == "win" then
    if wins us 4 start then
      IO.println "verified win"
      return 0
    return 1
  let mut states : Std.HashSet State := {}
  for line in ← IO.FS.lines filename do
    let some p := parse line | return 2
    states := states.insert p
  if !states.contains start then return 1
  for p in states do
    if !closed us states.contains p then return 1
  IO.println "verified survival"
  return 0
