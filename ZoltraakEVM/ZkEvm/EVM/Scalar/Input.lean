import ZkEvm.EVM.Scalar.Run
import ZkEvm.EVM.Endpoints

/-! Boundary construction. Initial state lookups occur only when opening
a public declaration. Stack, RAM and fresh namespaces start at zero. -/
set_option autoImplicit false
namespace ZkEvm.EVM.Scalar

def packed (readByte : Nat → UInt8) (index : Nat) : Word :=
  decode ((List.range 32).map fun offset => readByte (32 * index + offset))

def originalSlot (world : World) (owner : Address) (slot : Word) :=
  (world.getD owner default).storage.getD slot 0

def marker (present : Bool) : Datum := if present then .word 1 else .empty

def journalCell (journal : Journal) : Location → Datum
  | .account owner =>
    match journal.world.get? owner with
    | some account => .header ⟨account.nonce, account.balance, account.code, 0, account.storage.size, false, 0⟩
    | none => .empty
  | .slot owner 0 key =>
    match (journal.world.getD owner default).storage.get? key with
    | some value => .word value
    | none => .empty
  | .slot .. => .empty
  | .warm owner => marker (journal.warmAccounts.contains owner)
  | .warmSlot owner key => marker (journal.warmSlots.contains ⟨owner, key⟩)
  | .transient owner key => .word (journal.transient.getD ⟨owner, key⟩ 0)
  | .created owner => marker (journal.created.contains owner)
  | .destroyed owner => marker (journal.destroyed.contains owner)
  | .refund => .count journal.refund
  | .logs => .count journal.logs.size

def logCell (journal : Journal) (id : Nat) (project : Log → Value) : Value :=
  match journal.logs[id]? with
  | some entry => project entry
  | none => .zero

def initialCells (input : Input) : Store
  | .environment opcode index => .word (environmentWord input.environment opcode (word index))
  | .cardinality owner => .state (.count (input.live.world.getD owner default).storage.size)
  | .original owner key => .word (originalSlot input.original owner key)
  | .context 0 => .context input.context
  | .calldata 0 => .slice ⟨.input 0, 0, input.calldata.size⟩
  | .block (.input 0) index => .word (packed (fun i => input.calldata[i]?.getD 0) index)
  | .block (.code id) index => .word (packed (input.codes.get id).code.read index)
  | .starts id index => .word (packed (input.codes.get id).code.fetch index)
  | .metadata id =>
    let image := input.codes.get id
    .code ⟨image.code.entries.size, image.digest, image.delegate⟩
  | .state key => encodeDatum (journalCell input.live key)
  | .logOwner id => logCell input.live id fun entry => .word (word entry.owner.toNat)
  | .logTopic id position => logCell input.live id fun entry => .word (entry.topics[position]?.getD 0)
  | .logSize id => logCell input.live id fun entry => .logSize entry.topics.length entry.data.size
  | .block (.log id) index => logCell input.live id fun entry => .word (entry.data.window (32 * index))
  | _ => .zero

def entry (input : Input) : Control :=
  let id := input.context.code
  let image : Image := ⟨id, (input.codes.get id).code.entries.size⟩
  let creation := match input.mode with | .initcode => true | _ => false
  initial input.entry {active := {image}, fresh := input.codes.images.size + 1, creation}

/-- The caller supplied a pre-transfer checkpoint. An unsuccessful root
selects that checkpoint, including keys changed before message execution. -/
def finalJournal (input : Input) (result : Result) (last : Store) (key : Location) : Value :=
  if result.status == .success then last (.state key)
  else encodeDatum (journalCell input.checkpoint key)

def evaluate (devices : Devices) (fuel : Nat) (input : Input) :=
  run devices fuel (entry input) (initialCells input)

theorem evaluate_iff (devices : Devices) (input : Input) (result : Result) (cursor : Cursor)
    (last : Store) :
    accepts devices (entry input) (initialCells input) result cursor last ↔
    ∃ fuel, evaluate devices fuel input = some (result, cursor, last) :=
  accepts_iff ..

end ZkEvm.EVM.Scalar
