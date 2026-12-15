import ZkEvm.EVM.Fixed.Commit

/-! The public multiset has one header plus one packet for each nonzero
context word and initially warm key. Missing public fields have a
type-specific default. No controller carries a transaction, array or set. -/
set_option autoImplicit false
namespace ZkEvm.EVM.Fixed
open Scalar Roots

structure Input where
  initialRoot : Word
  message : Scalar.Message
  dataHash : Word

structure Statement where
  input : Input
  claim : Roots.Claim

abbrev Fact := Cell × Value

def input (tx : Transaction) : Input :=
  ⟨tx.initialRoot, ⟨tx.sender, tx.target, tx.amount, tx.gas, tx.data.size, tx.creation⟩,
    K tx.data.toList⟩

def contextDefault : Cell → Option Value
  | .environment .. => some (.word 0)
  | .state (.warm _) | .state (.warmSlot ..) => some .zero
  | _ => none

def packets (row : Row) : List Fact :=
  if contextDefault row.1 = none ∨ contextDefault row.1 = some row.2.1 then []
  else [(row.1, row.2.1)]

def envPacket (env : Environment) (opcode index : Nat) : List Fact :=
  let value := environmentWord env opcode (word index)
  if value == 0 then [] else [(.environment opcode index, .word value)]

def facts (tx : Transaction) : List Fact :=
  let env := tx.environment
  let constants := [0x32, 0x3a, 0x41, 0x42, 0x43, 0x44, 0x45, 0x46, 0x48, 0x4a]
  constants.flatMap (fun op => envPacket env op 0) ++
    env.blockHashes.toList.flatMap (fun pair => envPacket env 0x40 pair.1) ++
    (List.range env.blobs.size).flatMap (envPacket env 0x49) ++
    tx.warmAccounts.toList.map (fun owner => (.state (.warm owner), .state (.word 1))) ++
    tx.warmSlots.toList.map (fun key => (.state (.warmSlot key.owner key.slot), .state (.word 1)))

def publicInputs (tx : Transaction) (claim : Roots.Claim) : List (Statement ⊕ Fact) :=
  Tagged.tag [⟨input tx, claim⟩] (facts tx)

private theorem packetValue {rows} (sorted : Sorted rows) {row : Row} {value}
    (present : row ∈ rows) (issued : (row.1, value) ∈ rows.flatMap packets) :
    row.2.1 = value := by
  obtain ⟨other, declared, matching⟩ := List.mem_flatMap.mp issued
  unfold packets at matching
  split at matching
  · contradiction
  obtain ⟨key, same⟩ := Prod.mk.inj (List.mem_singleton.mp matching)
  have read := fields sorted present
  rw [key, fields sorted declared] at read
  exact (congrArg Prod.fst read.symm).trans same.symm

theorem public_agree {left right} (a : Sorted left) (b : Sorted right)
    (same : (left.flatMap packets).Perm (right.flatMap packets))
    {row other : Row} (present : row ∈ left) (declared : other ∈ right) (key : row.1 = other.1)
    (exposed : contextDefault row.1 ≠ none) : row.2.1 = other.2.1 := by
  by_cases initial : contextDefault row.1 = some row.2.1
  · rw [key] at initial exposed
    by_cases zero : contextDefault other.1 = some other.2.1
    · exact Option.some.inj (initial.symm.trans zero)
    apply packetValue a present
    rw [key]
    exact same.mem_iff.mpr (List.mem_flatMap.mpr ⟨other, declared, by simp [packets, exposed, zero]⟩)
  · symm
    apply packetValue b declared
    rw [← key]
    exact same.mem_iff.mp (List.mem_flatMap.mpr ⟨row, present, by simp [packets, exposed, initial]⟩)

inductive Source where
  | calldata
  | code (id : Nat)
  deriving DecidableEq

def sourceOf : Cell → Option Source
  | .block (.input 0) _ => some .calldata
  | .block (.code id) _ | .starts id _ | .metadata id =>
    if id ≤ initCodeId then some (.code id) else none
  | _ => none

def countOf : Cell → Option Address
  | .cardinality owner => some owner
  | _ => none

def slot (root : Word) (owner : Address) (key : Word) : Proof (Option Word) := do
  let account ← openAccount K root owner
  openSlot K (baseRoot K account) key

/-- Public defaults, immutable images and the leaf-count job have their
own checks. Here the only path queries are account and slot lookups. -/
def opening (root : Word) : Cell → Proof Value
  | .state (.account owner) => do
    return headerValue ((← openAccount K root owner).map (toHeader K))
  | .state (.slot owner 0 key) => do
    return encodeDatum (((← slot root owner key).map Datum.word).getD .empty)
  | .original owner key => do return .word ((← slot root owner key).getD 0)
  | .state (.transient ..) => pure (.state (.word 0))
  | .state .logs | .state .refund => pure (.state (.count 0))
  | _ => pure .zero

end ZkEvm.EVM.Fixed
