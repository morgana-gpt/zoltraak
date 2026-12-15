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
  hash : ∀ input : View, Keccak.finish ((List.range (wordsFor input.size)).foldl
    (Keccak.chunk input) {}) = devices.crypto.keccak input.bytes
  precompile : ∀ target input gas, nativeAddress target → target ≠ 4 →
    devices.agrees (devices.native (devices.handle input) target gas)
      (devices.crypto.precompile target input gas)

end ZkEvm.EVM.Scalar.Devices

namespace ZkEvm.EVM.Scalar

/-- Only cryptographic precompiles have external handles. The hash used
in CREATE and in trie verification is the same concrete sponge. -/
structure Precompiles where
  reference : Address → View → Nat → Option (Nat × View)
  start : Nat → Nat
  absorb : Nat → Word → Nat
  finish : Nat → Address → Nat → Option (Nat × Nat × Nat)
  output : Nat → Nat → Word

def Precompiles.devices (service : Precompiles) : Devices where
  crypto := ⟨Keccak.hash, service.reference⟩
  start := service.start
  absorb := service.absorb
  native handle target gas :=
    if nativeAddress target && target != 4 then service.finish handle target gas else none
  output := service.output

theorem Precompiles.faithful (service : Precompiles)
    (native : ∀ target input gas, nativeAddress target → target ≠ 4 →
      service.devices.agrees (service.finish (service.devices.handle input) target gas)
        (service.reference target input gas)) : service.devices.Faithful := by
  refine ⟨Keccak.stream, ?_⟩
  intro target input gas supported different
  simpa only [devices, supported, bne_iff_ne.mpr different, Bool.and_self, ite_true] using
    native target input gas supported different

end ZkEvm.EVM.Scalar
