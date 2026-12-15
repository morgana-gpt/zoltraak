import ZkEvm.EVM.Scalar.Commands
import ZkEvm.Lowering.ScalarClient
import ZkEvm.Lowering.DeclaredMemory

/-! One deterministic transition executes a command, a loop iteration or
a dispatch boundary. Adjacent transitions can share a component visit. -/
set_option autoImplicit false
namespace ZkEvm.EVM.Scalar

abbrev BodyCode := ScriptBody (Hot ⊕ Result)

def resume : List Atom → BodyCode → BodyCode
  | [], code => code
  | reply :: replies, .ask command next =>
    match answer command reply with
    | some value => resume replies (next value)
    | none => .reject
  | _ :: _, _ => .reject

structure Work where
  hot : Hot
  replies : List Atom := []
  job : Option Job := none

/-- Public message fields after transaction admission. The scalar engine
performs all reversible entry effects on the same memory bus as the body. -/
structure Message where
  sender : Address
  target : Address
  amount : Word
  gas : Nat
  size : Nat
  creation : Bool

def initCodeId : Nat := 2 ^ 256 + 1

inductive Phase where
  | busy (work : Work)
  | halted (result : Result)
  | boot (message : Message)

abbrev Control := Phase × Cursor

def advance (work : Work) (progress : Progress) : Phase :=
  match progress with
  | .done reply => .busy {work with replies := work.replies ++ [reply], job := none}
  | .more job => .busy {work with job := some job}

def perform (devices : Devices) (work : Work) : M Phase := do
  match work.job with
  | some job => return advance work (← tick devices job)
  | none =>
    let code := unitBody devices.crypto work.hot.dispatch work.hot.registers
    match resume work.replies code with
    | .reject => reject
    | .pure (.inl hot) => return .busy {hot}
    | .pure (.inr result) => return .halted result
    | .ask command _ => return advance work (← start devices command)

def bootImage (msg : Message) (id : Nat) : M (Dispatch × Image) := do
  if msg.creation then return (.entry, ⟨initCodeId, msg.size⟩)
  if nativeAddress msg.target then return (.native msg.target, {})
  let image ← info id
  let some delegate := image.delegate | return (.entry, ⟨id, image.size⟩)
  let code := (header (← lookup (.account delegate))).code
  return (.entry, ⟨code, (← info code).size⟩)

def pay (msg : Message) (account : Header) : M Unit := do
  if msg.amount == 0 then return
  let sender := header (← lookup (.account msg.sender))
  if msg.amount > sender.balance then return ← reject
  if msg.sender == msg.target then return
  if account.balance.toNat + msg.amount.toNat ≥ 2^256 then return ← reject
  write (.state (.account msg.sender))
    (.state (.header {sender with balance := sender.balance - msg.amount}))

def credit (msg : Message) (account : Header) : M Unit := do
  let balance := if msg.sender == msg.target then account.balance else account.balance + msg.amount
  if msg.creation then
    if account.nonce != 0 || account.code != 0 || account.occupiedSlots != 0 then return ← reject
    write (.state (.created msg.target)) (.state (.word 1))
    write (.state (.account msg.target)) (.state (.header {nonce := 1, balance, generation := initCodeId}))
    return
  if msg.sender != msg.target && msg.amount != 0 then
    write (.state (.account msg.target)) (.state (.header {account with balance}))

/-- Root effects need no undo entries. The root choice is settled after execution. -/
def prepare (msg : Message) : M Hot := do
  let account := header (← lookup (.account msg.target))
  let (dispatch, image) ← bootImage msg account.code
  pay msg account
  credit msg account
  write (.context 0) (.context ⟨msg.target, msg.sender, msg.amount, false,
    if msg.creation then 0 else image.id⟩)
  write (.calldata 0) (.slice ⟨.input 0, 0, if msg.creation then 0 else msg.size⟩)
  modify fun cursor => {cursor with active := {image}}
  return ⟨dispatch, {gas := msg.gas}⟩

def boot (msg : Message) : M Phase := do
  let hot ← prepare msg
  return .busy {hot}

def root (msg : Message) : Control :=
  (.boot msg, {fresh := initCodeId + 1, creation := msg.creation})

def script (devices : Devices) : Control → Code Control
  | (.halted _, _) => .reject
  | (.boot msg, cursor) => boot msg cursor
  | (.busy work, cursor) =>
    if work.replies.length ≤ 19 then perform devices work cursor else .reject

def handler : Script.Handler Response Store
  | .read key, store => some (store key, store)
  | .write key value, store => some ((), KV.put store key value)

def operation : Sigma Response → Access
  | ⟨.read key, value⟩ => .read key value
  | ⟨.write key value, _⟩ => .write key value

theorem access_iff (store : Store) (event : Sigma Response) (next : Store) :
    Script.step handler store event next ↔ KV.step store (operation event) next := by
  rcases event with ⟨key | ⟨key, data⟩, reply⟩
  · change Value at reply
    change some (store key, store) = some ((reply : Value), next) ↔ store key = reply ∧ next = store
    simp [eq_comm]
  · change Unit at reply
    cases reply
    change some ((), KV.put store key data) = some ((), next) ↔ next = KV.put store key data
    simp [eq_comm]

theorem trace_iff (store finalMap : Store) (events : List (Sigma Response)) :
    Run (Script.step handler) store events finalMap ↔ Run KV.step store (events.map operation) finalMap := by
  induction events generalizing store with
  | nil =>
    constructor <;> intro chain <;> cases chain <;> exact .nil _
  | cons first rest smaller =>
    constructor
    · intro chain
      cases chain with
      | cons head tail => exact .cons ((access_iff ..).mp head) ((smaller _).mp tail)
    · intro chain
      cases chain with
      | cons head tail => exact .cons ((access_iff ..).mpr head) ((smaller _).mpr tail)

variable (devices : Devices)

/-- The command-level relation sees replies and scalar ports only. -/
def localStep : Step Control (List Access) := fun before ops after =>
  ∃ events, Script.Local (script devices before) after events ∧ ops = events.map operation

def execute (before : Control) (store : Store) : Option (Control × Store × List Access) := do
  let (after, finalMap, events) ← Script.run handler store (script devices before)
  return (after, finalMap, events.map operation)

theorem execute_iff (before after : Control) (store finalMap : Store) (ops : List Access) :
    execute devices before store = some (after, finalMap, ops) ↔
      localStep devices before ops after ∧ Run KV.step store ops finalMap := by
  constructor
  · intro ran
    unfold execute at ran
    cases actual : Script.run handler store (script devices before) with
    | none => simp [actual] at ran
    | some triple =>
      obtain ⟨next, last, events⟩ := triple
      simp [actual] at ran
      obtain ⟨rfl, rfl, rfl⟩ := ran
      obtain ⟨checked, effects⟩ := (Script.coupled ..).mp actual
      exact ⟨⟨_, checked, rfl⟩, (trace_iff ..).mp effects⟩
  · rintro ⟨⟨events, checked, rfl⟩, memory⟩
    have ran := (Script.coupled ..).mpr ⟨checked, (trace_iff ..).mpr memory⟩
    simp [execute, ran]

end ZkEvm.EVM.Scalar
