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

inductive Phase where
  | busy (work : Work)
  | halted (result : Result)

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

def script (devices : Devices) : Control → Code Control
  | (.halted _, _) => .reject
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
