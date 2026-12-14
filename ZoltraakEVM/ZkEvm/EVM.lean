import ZkEvm.EVM.Data
import ZkEvm.EVM.Frames

/-! Osaka message execution over an initialized transaction journal. -/
set_option autoImplicit false
namespace ZkEvm.EVM

def opcodeBody (crypto : Primitives) (opcode : Nat) : Body Next := do
  match opcode with
  | 0x00 => finish .success
  | 0x20 => hash
  | 0x31 | 0x3b | 0x3f => external opcode
  | 0x37 | 0x39 | 0x3c | 0x3e | 0x5e => copy opcode
  | 0x51 | 0x52 | 0x53 => memory opcode
  | 0x54 | 0x55 | 0x5c | 0x5d => storage opcode
  | 0xf0 | 0xf5 => prepareCreate crypto (opcode == 0xf5)
  | 0xf1 | 0xf2 | 0xf4 | 0xfa => prepareCall opcode
  | 0xf3 | 0xfd =>
    let offset := (← pop).toNat
    let size := (← pop).toNat
    expand offset size
    finish (if opcode == 0xf3 then .success else .revert) (.memory ⟨offset, size⟩) size
  | 0xff => destroy
  | _ =>
    if opcode ≤ 0x0b || (0x10 ≤ opcode && opcode ≤ 0x1e) then arithmetic opcode
    else if 0x30 ≤ opcode && opcode ≤ 0x4a then environment opcode
    else if 0x50 ≤ opcode && opcode ≤ 0x9f then stackControl opcode
    else if 0xa0 ≤ opcode && opcode ≤ 0xa4 then emitLog (opcode - 0xa0)
    else throw ()

structure Hot where
  dispatch : Dispatch
  registers : Registers

def dispatchBody (crypto : Primitives) : Dispatch → Body Next
  | .entry => fetch
  | .opcode byte => opcodeBody crypto byte.toNat
  | .native target => runNative target

/-- A fault unwinds the active frame within this same invocation. -/
def unitBody (crypto : Primitives) (dispatch : Dispatch) (registers : Registers) :
    ScriptBody (Hot ⊕ Result) := do
  let action : Body Next := try dispatchBody crypto dispatch catch _ => finish .fault
  match ← (action.run registers).run with
  | .ok (.inl next, after) => return .inl ⟨next, after⟩
  | .ok (.inr result, _) => return .inr result
  | .error _ => .reject

abbrev Witness (crypto : Primitives) (dispatch : Dispatch) (Private : Type) :=
  Lowering.FunctionWitness (unitBody crypto dispatch) Unit Private

def driver (crypto : Primitives) : Lowering.Driver Hot Result Command Reply where
  count := 258
  tag hot := match hot.dispatch with
    | .opcode byte => ⟨byte.toNat, Nat.lt_trans byte.toNat_lt (by decide)⟩
    | .entry => 256
    | .native _ => 257
  body hot := unitBody crypto hot.dispatch hot.registers

def program (crypto : Primitives) := (driver crypto).program (handle crypto)

/-- The caller supplies the checkpoint before root effects and the live
journal after any root value transfer. Code has already been resolved. -/
structure Input where
  environment : Environment
  original : World
  checkpoint : Journal
  live : Journal
  context : Context
  gas : Nat
  codes : CodeBook
  calldata : Array UInt8 := #[]
  mode : EntryMode := .code

def Input.store (input : Input) : Store :=
  { environment := input.environment, original := input.original, root := input.checkpoint
    journal := input.live, codes := input.codes, mode := input.mode
    frame := {context := input.context, image := (input.codes.get input.context.code).code,
              calldata := .blob input.calldata} }

def Input.entry (input : Input) : Hot :=
  let dispatch := match input.mode with
    | .precompile target => Dispatch.native target
    | _ => Dispatch.entry
  ⟨dispatch, {gas := input.gas}⟩

def run (crypto : Primitives) (fuel : Nat) (input : Input) : Option (Result × Store) :=
  (driver crypto).execute (handle crypto) fuel (.inl input.entry) input.store

def Accepts (crypto : Primitives) (input : Input) (result : Result) (finalState : Store) : Prop :=
  (program crypto).accepts ⟨input.entry, result, input.store, finalState⟩

theorem accepts_iff (crypto : Primitives) (input : Input) (result : Result) (finalState : Store) :
    Accepts crypto input result finalState ↔ ∃ fuel, run crypto fuel input = some (result, finalState) :=
  (driver crypto).program_iff (handle crypto) _

theorem deterministic {crypto : Primitives} {input : Input} {first second : Result}
    {firstStore secondStore : Store}
    (left : Accepts crypto input first firstStore) (right : Accepts crypto input second secondStore) :
    first = second ∧ firstStore = secondStore :=
  (driver crypto).deterministic (handle crypto) left right

/- An implementation can choose its own private channels for each dispatch. -/
variable {crypto : Primitives} {Private : Dispatch → Type}
  (implementation : ∀ dispatch, Witness crypto dispatch (Private dispatch))

abbrev Point := (Hot ⊕ Result) × Store

/-- One accepted network invocation. Only the selected unit may run. -/
def splitStep : Step Point Dispatch := fun before dispatch after =>
  ∃ registers, before.1 = .inl ⟨dispatch, registers⟩ ∧
    ∃ history, (implementation dispatch).table.accepts [⟨registers, after.1, (), ()⟩]
      (Bus.canonical history ((), ())) ∧
      Run (Script.step (Lowering.Driver.handler (handle crypto))) before.2 history after.2

private theorem splitStep_iff (hot : Hot) (initial : Store) (dispatch : Dispatch)
    (after : Point) :
    splitStep implementation (.inl hot, initial) dispatch after ↔
      dispatch = hot.dispatch ∧ ∃ history,
        Script.run (Lowering.Driver.handler (handle crypto)) initial ((driver crypto).body hot) =
          some (after.1, after.2, history) := by
  rcases hot with ⟨selected, registers⟩
  constructor
  · rintro ⟨input, equal, history, accepted, effects⟩
    cases equal
    obtain ⟨_, localRun, packets⟩ := ((implementation _).correct _ _).mp accepted
    obtain ⟨rfl, _⟩ := Bus.packet_unique packets
    exact ⟨rfl, history, (Script.coupled ..).mpr ⟨localRun, effects⟩⟩
  · rintro ⟨rfl, history, run⟩
    obtain ⟨localRun, effects⟩ := (Script.coupled ..).mp run
    exact ⟨registers, rfl, history, ((implementation _).correct _ _).mpr
      ⟨history, localRun, .refl _⟩, effects⟩

private theorem splitRun_iff (start : Hot ⊕ Result) (initial : Store)
    (result : Result) (finalState : Store) :
    (∃ fuel, (driver crypto).execute (handle crypto) fuel start initial = some (result, finalState)) ↔
      ∃ units, Run (splitStep implementation) (start, initial) units (.inr result, finalState) := by
  constructor
  · rintro ⟨fuel, execution⟩
    induction fuel generalizing start initial <;> cases start
    case zero.inl => contradiction
    case zero.inr | succ.inr =>
      simp only [Lowering.Driver.execute, Option.some.injEq, Prod.mk.injEq] at execution
      rcases execution with ⟨rfl, rfl⟩
      exact ⟨[], .nil _⟩
    case succ.inl remaining shorter hot =>
      rw [Lowering.Driver.execute] at execution
      split at execution
      · contradiction
      next next after history ran =>
        obtain ⟨units, tail⟩ := shorter next after execution
        exact ⟨_, .cons ((splitStep_iff implementation hot initial hot.dispatch (next, after)).mpr
          ⟨rfl, history, ran⟩) tail⟩
  · rintro ⟨units, run⟩
    induction units generalizing start initial with
    | nil =>
      cases run
      exact ⟨0, rfl⟩
    | cons dispatch units shorter =>
      cases run with
      | @cons _ _ after _ _ step tail =>
        rcases after with ⟨next, store⟩
        cases start with
        | inr _ => obtain ⟨_, impossible, _⟩ := step; contradiction
        | inl hot =>
          obtain ⟨_, history, ran⟩ := (splitStep_iff implementation hot initial dispatch _).mp step
          obtain ⟨fuel, execution⟩ := shorter next store tail
          exact ⟨fuel + 1, by rw [Lowering.Driver.execute, ran]; exact execution⟩

/-- A separate witness for each whole unit suffices, irrespective of how
many visits that witness needs or which conformations it chooses. -/
theorem split_iff (input : Input) (result : Result) (finalState : Store) :
    Accepts crypto input result finalState ↔
      ∃ units, Run (splitStep implementation) (.inl input.entry, input.store) units
        (.inr result, finalState) :=
  (accepts_iff ..).trans (splitRun_iff implementation ..)

end ZkEvm.EVM
