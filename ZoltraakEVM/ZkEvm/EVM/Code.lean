import Std

/-! Code is indexed by its original byte offsets. Only loading traverses
the whole byte string. The instruction relation is used solely in proofs. -/
set_option autoImplicit false
namespace ZkEvm.EVM

abbrev Bytes := List UInt8

def pushWidth (opcode : Nat) : Nat := if opcode ≤ 0x7f then opcode - 0x5f else 0

/-- An instruction starts at the head, or after skipping a complete
instruction including its immediate. STOP and invalid bytes have width one. -/
inductive InstructionAt : Bytes → Nat → UInt8 → Prop where
  | first {opcode rest} : InstructionAt (opcode :: rest) 0 opcode
  | later {head : UInt8} {rest offset opcode} :
      InstructionAt (rest.drop (pushWidth head.toNat)) offset opcode →
      InstructionAt (head :: rest) (offset + pushWidth head.toNat + 1) opcode

structure CodeByte where
  byte : UInt8
  start : Bool

namespace CodeByte

/-- The countdown is the number of immediate bytes still to consume. -/
def build : Bytes → Nat → Array CodeByte → Array CodeByte
  | [], _, entries => entries
  | byte :: rest, 0, entries =>
    build rest (pushWidth byte.toNat) (entries.push ⟨byte, true⟩)
  | byte :: rest, remaining + 1, entries =>
    build rest remaining (entries.push ⟨byte, false⟩)

private theorem later_iff (head : UInt8) (rest : Bytes) (offset : Nat) (opcode : UInt8) :
    InstructionAt (head :: rest) (offset + 1) opcode ↔
      pushWidth head.toNat ≤ offset ∧
      InstructionAt (rest.drop (pushWidth head.toNat)) (offset - pushWidth head.toNat) opcode := by
  constructor
  · intro instruction
    cases instruction with
    | later suffix => exact ⟨by omega, by simpa using suffix⟩
  · rintro ⟨enough, suffix⟩
    simpa only [Nat.sub_add_cancel enough] using (InstructionAt.later (head := head) suffix)

private theorem prefix_unchanged (bytes : Bytes) (remaining : Nat) (entries : Array CodeByte)
    (offset : Nat) (inside : offset < entries.size) :
    (build bytes remaining entries)[offset]? = entries[offset]? := by
  induction bytes generalizing remaining entries with
  | nil => rfl
  | cons byte rest smaller =>
    cases remaining <;> rw [build, smaller _ _ (by simp; omega), Array.getElem?_push_lt inside, Array.getElem?_eq_some_iff.mpr ⟨inside, rfl⟩]

private theorem start_iff (bytes : Bytes) (remaining : Nat) (entries : Array CodeByte)
    (offset : Nat) (opcode : UInt8) :
    (build bytes remaining entries)[entries.size + offset]? = some ⟨opcode, true⟩ ↔
      remaining ≤ offset ∧ InstructionAt (bytes.drop remaining) (offset - remaining) opcode := by
  induction bytes generalizing remaining entries offset with
  | nil =>
    rw [build, Array.getElem?_eq_none (by omega)]
    simp only [List.drop_nil, reduceCtorEq, false_iff]
    rintro ⟨_, impossible⟩
    cases impossible
  | cons byte rest smaller =>
    cases offset with
    | zero =>
      cases remaining <;>
        rw [build, Nat.add_zero, prefix_unchanged _ _ _ _ (by simp), Array.getElem?_push_size]
      · simp only [Option.some.injEq, CodeByte.mk.injEq, and_true, List.drop_zero,
          Nat.sub_zero, Nat.le_refl, true_and]
        constructor
        · rintro rfl; exact .first
        · intro instruction; cases instruction; rfl
      · simp
    | succ offset =>
      cases remaining <;> rw [build, show entries.size + (offset + 1) = entries.size + 1 + offset by omega,
        ← Array.size_push, smaller]
      · simp [later_iff]
      · simp [List.drop_succ_cons]

private theorem raw (bytes : Bytes) (remaining : Nat) (entries : Array CodeByte) :
    (build bytes remaining entries).toList.map CodeByte.byte =
      entries.toList.map CodeByte.byte ++ bytes := by
  induction bytes generalizing remaining entries with
  | nil => simp [build]
  | cons head rest smaller => cases remaining <;> rw [build, smaller] <;> simp

end CodeByte

/-- A table is stored with the byte string and cannot be supplied independently. -/
structure LoadedCode where
  bytes : Bytes
  entries : Array CodeByte
  indexed : entries = CodeByte.build bytes 0 #[]

namespace LoadedCode

def load (bytes : Bytes) : LoadedCode := ⟨bytes, CodeByte.build bytes 0 #[], rfl⟩
instance : Inhabited LoadedCode := ⟨load []⟩

def instruction (code : LoadedCode) (offset : Nat) : Option UInt8 :=
  match code.entries[offset]? with
  | some ⟨opcode, true⟩ => some opcode
  | _ => none

def fetch (code : LoadedCode) (offset : Nat) : UInt8 :=
  (code.instruction offset).getD 0

def read (code : LoadedCode) (offset : Nat) : UInt8 :=
  (code.entries[offset]?.map CodeByte.byte).getD 0

def slice (code : LoadedCode) (offset size : Nat) : Bytes :=
  (List.range size).map fun index => code.read (offset + index)

theorem instruction_iff (code : LoadedCode) (offset : Nat) (opcode : UInt8) :
    code.instruction offset = some opcode ↔ InstructionAt code.bytes offset opcode := by
  have correct : code.entries[offset]? = some ⟨opcode, true⟩ ↔
      InstructionAt code.bytes offset opcode := by
    rw [code.indexed]
    simpa using CodeByte.start_iff code.bytes 0 #[] offset opcode
  rw [← correct, instruction]
  cases code.entries[offset]? with
  | none => simp
  | some entry => rcases entry with ⟨_, _ | _⟩ <;> simp

theorem jumpdest_iff (code : LoadedCode) (offset : Nat) :
    code.fetch offset = 0x5b ↔ InstructionAt code.bytes offset 0x5b := by
  rw [← instruction_iff, fetch]
  cases code.instruction offset <;> simp

theorem bytes_eq (code : LoadedCode) : code.entries.toList.map CodeByte.byte = code.bytes := by
  rw [code.indexed]
  simpa using CodeByte.raw code.bytes 0 #[]

theorem size_eq (code : LoadedCode) : code.entries.size = code.bytes.length := by
  simpa using congrArg List.length code.bytes_eq

theorem read_eq (code : LoadedCode) (offset : Nat) :
    code.read offset = code.bytes[offset]?.getD 0 := by
  rw [read, ← code.bytes_eq, List.getElem?_map, Array.getElem?_toList]


theorem slice_get (code : LoadedCode) (offset size index : Nat) :
    (code.slice offset size)[index]? =
      if index < size then some (code.bytes[offset + index]?.getD 0) else none := by
  simp [slice, read_eq]
  split <;> simp_all

end LoadedCode
end ZkEvm.EVM
