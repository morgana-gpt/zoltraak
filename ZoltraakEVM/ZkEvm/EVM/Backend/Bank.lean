import ZkEvm.EVM
import ZkEvm.Lowering.ScalarClient

/-! Typed resource banks. A component can only depend on a bank by issuing
a read. The interpreter is used to prove the expansion, never in its local check. -/
set_option autoImplicit false
namespace ZkEvm.EVM.Backend

inductive Bank where
  | environment | original | root | journal | codes
  | context | image | calldata | stack | memory | returnData
  | parents | trail | mode
  deriving DecidableEq

def keys : List Bank :=
  [.environment, .original, .root, .journal, .codes, .context, .image,
   .calldata, .stack, .memory, .returnData, .parents, .trail, .mode]

theorem present (bank : Bank) : bank ∈ keys := by cases bank <;> decide

abbrev Value : Bank → Type
  | .environment => Environment
  | .original => World
  | .root | .journal => Journal
  | .codes => CodeBook
  | .context => Context
  | .image => LoadedCode
  | .calldata | .returnData => View
  | .stack => Array Word
  | .memory => Memory
  | .parents => Array Parent
  | .trail => Trail
  | .mode => EntryMode

def field (store : Store) : (bank : Bank) → Value bank
  | .environment => store.environment
  | .original => store.original
  | .root => store.root
  | .journal => store.journal
  | .codes => store.codes
  | .context => store.frame.context
  | .image => store.frame.image
  | .calldata => store.frame.calldata
  | .stack => store.frame.stack
  | .memory => store.frame.memory
  | .returnData => store.frame.returnData
  | .parents => store.parents
  | .trail => store.trail
  | .mode => store.mode

def put (store : Store) : (bank : Bank) → Value bank → Store
  | .environment, value => {store with environment := value}
  | .original, value => {store with original := value}
  | .root, value => {store with root := value}
  | .journal, value => {store with journal := value}
  | .codes, value => {store with codes := value}
  | .context, value => {store with frame := {store.frame with context := value}}
  | .image, value => {store with frame := {store.frame with image := value}}
  | .calldata, value => {store with frame := {store.frame with calldata := value}}
  | .stack, value => {store with frame := {store.frame with stack := value}}
  | .memory, value => {store with frame := {store.frame with memory := value}}
  | .returnData, value => {store with frame := {store.frame with returnData := value}}
  | .parents, value => {store with parents := value}
  | .trail, value => {store with trail := value}
  | .mode, value => {store with mode := value}

abbrev Payload := Sigma Value
abbrev Access := KV.Op Bank Payload

def encodeStore (store : Store) : KV.Map Bank Payload := fun bank => ⟨bank, field store bank⟩

theorem encode_put (store : Store) (bank : Bank) (value : Value bank) :
    encodeStore (put store bank value) = KV.put (encodeStore store) bank ⟨bank, value⟩ := by
  funext other
  by_cases equal : other = bank
  · subst other; rw [KV.same]; cases bank <;> rfl
  rw [KV.other _ _ _ _ equal]
  cases bank <;> cases other <;> first | rfl | contradiction

theorem injective : Function.Injective encodeStore := by
  intro first second same
  have every (bank : Bank) : field first bank = field second bank :=
    eq_of_heq (Sigma.mk.inj (congrFun same bank)).2
  rcases first with ⟨_, _, _, _, _, ⟨_, _, _, _, _, _⟩, _, _, _⟩
  rcases second with ⟨_, _, _, _, _, ⟨_, _, _, _, _, _⟩, _, _, _⟩
  congr 1 <;> first
    | exact every .environment
    | exact every .original
    | exact every .root
    | exact every .journal
    | exact every .codes
    | exact every .parents
    | exact every .trail
    | exact every .mode
    | congr 1 <;> first
      | exact every .context
      | exact every .image
      | exact every .calldata
      | exact every .stack
      | exact every .memory
      | exact every .returnData

inductive Action (Answer : Type) where
  | done (answer : Answer)
  | read (bank : Bank) (next : Value bank → Action Answer)
  | write (bank : Bank) (value : Value bank) (next : Action Answer)

namespace Action
variable {A B : Type}

def bind (action : Action A) (next : A → Action B) : Action B :=
  match action with
  | .done value => next value
  | .read bank rest => .read bank fun value => (rest value).bind next
  | .write bank value rest => .write bank value (rest.bind next)

instance : Monad Action where
  pure := .done
  bind := bind

def load (bank : Bank) : Action (Value bank) := .read bank .done
def save (bank : Bank) (value : Value bank) : Action Unit := .write bank value (.done ())

def eval (store : Store) : Action A → A × Store
  | .done answer => (answer, store)
  | .read bank next => eval store (next (field store bank))
  | .write bank value next => eval (put store bank value) next

inductive Emits : Action A → A → List Access → Prop
  | done (answer) : Emits (.done answer) answer []
  | read {bank : Bank} {next : Value bank → Action A} {value answer ops} :
      Emits (next value) answer ops →
      Emits (.read bank next) answer (.read bank ⟨bank, value⟩ :: ops)
  | write {bank : Bank} {value : Value bank} {next : Action A} {answer ops} :
      Emits next answer ops → Emits (.write bank value next) answer (.write bank ⟨bank, value⟩ :: ops)

theorem sound {action : Action A} {answer : A} {ops : List Access}
    (emits : Emits action answer ops) {store : Store} {last : KV.Map Bank Payload}
    (memory : Run KV.step (encodeStore store) ops last) :
    (eval store action).1 = answer ∧ encodeStore (eval store action).2 = last := by
  induction emits generalizing store with
  | done => cases memory; exact ⟨rfl, rfl⟩
  | @read bank next value answer ops _ smaller =>
    cases memory with
    | cons first tail =>
      obtain ⟨same, rfl⟩ := first
      have equal : field store bank = value := eq_of_heq (Sigma.mk.inj same).2
      rw [eval, equal]
      exact smaller tail
  | write _ smaller =>
    cases memory with
    | cons first tail =>
      rw [eval]
      apply smaller
      rw [encode_put, ← show _ = KV.put _ _ _ from first]
      exact tail

theorem complete (action : Action A) (store : Store) :
    ∃ ops, Emits action (eval store action).1 ops ∧
      Run KV.step (encodeStore store) ops (encodeStore (eval store action).2) := by
  induction action generalizing store with
  | done => exact ⟨[], .done _, .nil _⟩
  | read bank next smaller =>
    obtain ⟨ops, emitted, ran⟩ := smaller (field store bank) store
    exact ⟨_, .read emitted, .cons ⟨rfl, rfl⟩ ran⟩
  | write bank value next smaller =>
    obtain ⟨ops, emitted, ran⟩ := smaller (put store bank value)
    rw [encode_put] at ran
    exact ⟨_, .write emitted, .cons rfl ran⟩

end Action
end ZkEvm.EVM.Backend
