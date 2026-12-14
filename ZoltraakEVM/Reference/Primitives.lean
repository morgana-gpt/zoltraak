import Jaune.PrecompileInput
import ZkEvm.EVM

/-! Optional executable primitives for the Osaka frame interpreter. -/
namespace ZkEvm.EVM

def osaka : Primitives where
  keccak bytes := word (Jaune.Bytes.keccak bytes).toNat
  precompile target data gas :=
    match Jaune.Precompile.run ⟨data, gas, .osaka⟩ (Jaune.Nat.toAddress target.toNat) with
    | .ok cost output => some (cost, output)
    | .error .. => none

end ZkEvm.EVM
