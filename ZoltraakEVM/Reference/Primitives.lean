import Jaune.PrecompileInput
import ZkEvm.EVM

/-! Optional Osaka primitives. Bound the input view before passing bytes to
the byte-list backend. The identity precompile can share its input directly. -/
namespace ZkEvm.EVM

private def inputSize (target size gas : Nat) : Option Nat :=
  let exactSize := fun width => if size == width then some size else none
  match target with
  | 1 | 6 => some (min size 128)
  | 2 => if gas < 60 + 12 * wordsFor size then none else some size
  | 3 => if gas < 600 + 120 * wordsFor size then none else some size
  | 5 => some (min size (96 + 3 * 1024))
  | 7 => some (min size 96)
  | 8 =>
    let schedule := (Jaune.Fork.ruleSet .osaka).altBn128
    if size % 192 != 0 || gas < schedule.pairingBase + schedule.pairingPerPair * (size / 192)
      then none else some size
  | 9 => exactSize 213
  | 10 => exactSize 192
  | 11 => exactSize 256
  | 12 | 14 | 15 =>
    let width := if target == 12 then 160 else if target == 14 then 288 else 384
    if size == 0 || size % width != 0 then none else
    let count := size / width
    let cost := match target with
      | 12 => count * Jaune.gasBlsG1Mul *
          (Jaune.g1KDiscount.getD (count - 1) Jaune.g1MaxDiscount) / 1000
      | 14 => count * Jaune.gasBlsG2Mul *
          (Jaune.g2KDiscount.getD (count - 1) Jaune.g2MaxDiscount) / 1000
      | _ => 32600 * count + 37700
    if gas < cost then none else some size
  | 13 => exactSize 512
  | 16 => exactSize 64
  | 17 => exactSize 128
  | 256 => some (if size == 160 then size else 0)
  | _ => none

def osaka : Primitives where
  keccak bytes := word (Jaune.Bytes.keccak bytes).toNat
  precompile target data gas := do
    if target == 4 then
      let cost := 15 + 3 * wordsFor data.size
      if gas < cost then none else return (cost, data)
    let size ← inputSize target.toNat data.size gas
    let input := {data with size}
    match Jaune.Precompile.run ⟨input.bytes, gas, .osaka⟩ (Jaune.Nat.toAddress target.toNat) with
    | .ok cost output => return (cost, .blob output.toArray)
    | .error .. => none

end ZkEvm.EVM
