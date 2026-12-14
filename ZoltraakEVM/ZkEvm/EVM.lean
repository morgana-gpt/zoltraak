import ZkEvm.EVM.Data
import ZkEvm.EVM.Frames

/-! Osaka message execution over an initialized transaction journal. -/
set_option autoImplicit false
namespace ZkEvm.EVM

def opcodeBody (crypto : Primitives) (opcode : Nat) : Body Phase := do
  match opcode with
  | 0x00 => return .exit .success []
  | 0x20 => hash crypto
  | 0x31 | 0x3b | 0x3f => external crypto opcode
  | 0x37 | 0x39 | 0x3c | 0x3e | 0x5e => copy opcode
  | 0x51 | 0x52 | 0x53 => memory opcode
  | 0x54 | 0x55 | 0x5c | 0x5d => storage opcode
  | 0xf0 | 0xf5 => prepareCreate (opcode == 0xf5)
  | 0xf1 | 0xf2 | 0xf4 | 0xfa => prepareCall opcode
  | 0xf3 | 0xfd =>
    let offset := (← pop).toNat
    let size := (← pop).toNat
    return .exit (if opcode == 0xf3 then .success else .revert) (← load offset size)
  | 0xff => destroy
  | _ =>
    if opcode ≤ 0x0b || (0x10 ≤ opcode && opcode ≤ 0x1e) then arithmetic opcode
    else if 0x30 ≤ opcode && opcode ≤ 0x4a then environment opcode
    else if 0x50 ≤ opcode && opcode ≤ 0x9f then stackControl opcode
    else if 0xa0 ≤ opcode && opcode ≤ 0xa4 then emitLog (opcode - 0xa0)
    else throw ()

def body (crypto : Primitives) : Phase → Body Phase
  | .fetch => fetch
  | .opcode byte => opcodeBody crypto byte
  | .power base exponent accumulator => power base exponent accumulator
  | .jump destination cursor => jump destination cursor
  | .resolve call => resolve call
  | .invoke call code native => invoke call code native
  | .create creation => create crypto creation
  | .launch creation target => launch creation target
  | .native target => runNative crypto target
  | .exit status data => finish status data
  | .resume result => resume result
  | .halt result => pure (.halt result)

def phaseTag : Phase → Fin 267
  | .opcode byte => ⟨byte % 256, by omega⟩
  | .fetch => 256
  | .power .. => 257
  | .jump .. => 258
  | .resolve .. => 259
  | .invoke .. => 260
  | .create .. => 261
  | .launch .. => 262
  | .native .. => 263
  | .exit .. => 264
  | .resume .. => 265
  | .halt .. => 266

structure Hot where
  tag : Fin 267
  pending : ScriptBody (Except Unit (Phase × Registers))

def start (crypto : Primitives) (phase : Phase) (registers : Registers) : Hot :=
  ⟨phaseTag phase, ((body crypto phase).run registers).run⟩

def command (hot : Hot) : Command :=
  match hot.pending with
  | .ask request _ => request
  | _ => .idle

def advance (crypto : Primitives) (hot : Hot) (reply : Reply) : Hot ⊕ Result :=
  match hot.pending with
  | .ask _ next => .inl ⟨hot.tag, next reply⟩
  | .pure (.ok (.halt result, _)) => .inr result
  | .pure (.ok (phase, registers)) => .inl (start crypto phase registers)
  | .pure (.error _) | .reject => .inl (start crypto (.exit .fault []) {gas := 0})

def driver (crypto : Primitives) : Lowering.Driver Hot Result Command Reply where
  count := 267
  tag := Hot.tag
  query := command
  advance := advance crypto

def program (crypto : Primitives) := (driver crypto).program handle

/-- The caller supplies the checkpoint before root effects and the live
journal after any root value transfer. Code has already been resolved. -/
structure Input where
  environment : Environment
  original : World
  checkpoint : Journal
  live : Journal
  context : Context
  gas : Nat
  mode : EntryMode := .code

def Input.store (input : Input) : Store :=
  ⟨input.environment, input.original, input.checkpoint, input.live, {context := input.context}, [], input.mode⟩

def Input.entry (input : Input) (crypto : Primitives) : Hot :=
  let phase := match input.mode with
    | .precompile target => Phase.native target
    | _ => Phase.fetch
  start crypto phase {gas := input.gas}

def run (crypto : Primitives) (fuel : Nat) (input : Input) : Option (Result × Store) :=
  (driver crypto).execute handle fuel (.inl (input.entry crypto)) input.store

def Accepts (crypto : Primitives) (input : Input) (result : Result) (finalState : Store) : Prop :=
  (program crypto).accepts ⟨input.entry crypto, result, input.store, finalState⟩

theorem accepts_iff (crypto : Primitives) (input : Input) (result : Result) (finalState : Store) :
    Accepts crypto input result finalState ↔ ∃ fuel, run crypto fuel input = some (result, finalState) :=
  (driver crypto).program_iff handle _

theorem deterministic {crypto : Primitives} {input : Input} {first second : Result}
    {firstStore secondStore : Store}
    (left : Accepts crypto input first firstStore) (right : Accepts crypto input second secondStore) :
    first = second ∧ firstStore = secondStore :=
  (driver crypto).deterministic handle left right

end ZkEvm.EVM
