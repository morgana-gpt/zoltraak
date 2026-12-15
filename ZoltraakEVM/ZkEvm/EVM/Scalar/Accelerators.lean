import ZkEvm.EVM.Scalar.Cells

/-! Specification for a future accelerator implementation. Only the
specification uses entire byte strings. The scalar engine streams words. -/
set_option autoImplicit false
namespace ZkEvm.EVM.Scalar.Devices

def handle (devices : Devices) (input : View) : Nat :=
  (List.range (wordsFor input.size)).foldl
    (fun state index => devices.absorb state (input.window (32 * index)))
    (devices.start input.size)

def agrees (devices : Devices) (response : Option (Nat × Nat × Nat)) :
    Option (Nat × View) → Prop
  | none => response = none
  | some (cost, data) => ∃ id, response = some (cost, id, data.size) ∧
      ∀ index < wordsFor data.size, devices.output id index = data.window (32 * index)

/-- Instantiate these obligations when choosing RCS extensions. A native
output handle must bind every output word, including its zero-padded tail. -/
structure Faithful (devices : Devices) : Prop where
  hash : ∀ input, devices.digest (devices.handle input) = devices.crypto.keccak input.bytes
  precompile : ∀ target input gas,
    devices.agrees (devices.native (devices.handle input) target gas)
      (devices.crypto.precompile target input gas)

end ZkEvm.EVM.Scalar.Devices
