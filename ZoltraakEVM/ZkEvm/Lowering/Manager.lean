import ZkEvm.Lowering.Reference
import ZkEvm.IR.Slices

/-! A concrete deterministic protocol for the IR4 resource interface.
The saved continuation comes back as a reply. The application chooses its
type, including any hot state needed when the parent resumes. -/
set_option autoImplicit false
namespace ZkEvm.Lowering.Manager
open IR.Slices

structure Config (Cold Value : Type) where
  depthLimit : Nat
  coldDefault : Cold
  zero : Value

inductive Request (Saved Cold Key Value : Type) where
  | coldRead (field : Nat)
  | coldWrite (field : Nat) (value : Cold)
  | ramRead (name address : Nat)
  | ramWrite (name address : Nat) (value : Value)
  | replace (name removeCount : Nat) (insert : List Value)
  | peek (name depth : Nat)
  | height (name : Nat)
  | reset (name : Nat)
  | ordinaryRead (key : Key)
  | ordinaryWrite (key : Key) (value : Value)
  | transactionalRead (key : Key)
  | transactionalWrite (key : Key) (value : Value)
  | enter (saved : Saved) (input destination : Region)
  | leave (outcome : Exit) (output : Region)
  | inputRead (index : Nat)
  | returnRead (index : Nat)
  | inputSize
  | returnSize
  | clearReturn
  | finish (outcome : Exit)

variable {Saved Cold Key Value : Type}

def Reply : Request Saved Cold Key Value → Type
  | .coldRead .. => Cold
  | .ramRead .. | .peek .. | .ordinaryRead .. | .transactionalRead ..
  | .inputRead .. | .returnRead .. => Value
  | .replace .. => List Value
  | .height .. | .inputSize | .returnSize => Nat
  | .leave .. => Saved
  | _ => Unit

structure Local (Cold Value : Type) where
  frame : Frame Value
  fields : Nat → Cold
  stacks : Nat → List Value

structure Parent (Saved Cold Key Value : Type) where
  saved : Saved
  suspended : Local Cold Value
  destination : Region
  snapshot : KV.Map Key Value

structure Resources (Saved Cold Key Value : Type) where
  active : Local Cold Value
  parents : List (Parent Saved Cold Key Value) := []
  ordinary : KV.Map Key Value
  transactional : KV.Map Key Value
  rootSnapshot : KV.Map Key Value
  finished : Option Exit := none

variable (config : Config Cold Value)

def fresh (input : List Value) : Local Cold Value :=
  ⟨(initial config.zero input).current, fun _ => config.coldDefault, fun _ => []⟩

def start (input : List Value) (ordinary transactional : KV.Map Key Value) :
    Resources Saved Cold Key Value :=
  {active := fresh config input, ordinary, transactional, rootSnapshot := transactional}

def settle (outcome : Exit) (snapshot current : KV.Map Key Value) :=
  if outcome = .success then current else snapshot

def handle [DecidableEq Key] : Script.Handler Reply (Resources Saved Cold Key Value)
    (Q := Request Saved Cold Key Value) :=
  fun request resources =>
    if resources.finished.isSome then none else
    let active := resources.active
    let frame := active.frame
    let withFrame := fun updated => {resources with active := {active with frame := updated}}
    let withStack := fun name stack =>
      {resources with active := {active with stacks := KV.put active.stacks name stack}}
    match request with
    | .coldRead field => some (active.fields field, resources)
    | .coldWrite field value =>
      some ((), {resources with active := {active with fields := KV.put active.fields field value}})
    | .ramRead name address => some (frame.memory name address, resources)
    | .ramWrite name address value =>
      let updated := KV.put (frame.memory name) address value
      some ((), withFrame {frame with memory := KV.put frame.memory name updated})
    | .replace name removeCount insert =>
      let stack := active.stacks name
      if removeCount ≤ stack.length then
        some (stack.take removeCount, withStack name (insert ++ stack.drop removeCount))
      else none
    | .peek name depth => (active.stacks name)[depth]?.map fun value => (value, resources)
    | .height name => some ((active.stacks name).length, resources)
    | .reset name => some ((), withStack name [])
    | .ordinaryRead key => some (resources.ordinary key, resources)
    | .ordinaryWrite key value =>
      some ((), {resources with ordinary := KV.put resources.ordinary key value})
    | .transactionalRead key => some (resources.transactional key, resources)
    | .transactionalWrite key value =>
      some ((), {resources with transactional := KV.put resources.transactional key value})
    | .enter saved input destination =>
      if resources.parents.length < config.depthLimit then
        let parent := Parent.mk saved active destination resources.transactional
        some ((), {resources with active := fresh config (frame.snapshot input),
                                  parents := parent :: resources.parents})
      else none
    | .leave outcome output => do
      let parent :: parents := resources.parents | none
      if outcome = .fault ∧ output.length ≠ 0 then none else
      let resumed := parent.suspended.frame.resume parent.destination (frame.snapshot output)
      some (parent.saved, {resources with
        active := {parent.suspended with frame := resumed}, parents,
        transactional := settle outcome parent.snapshot resources.transactional})
    | .inputRead index => some (frame.input[index]?.getD config.zero, resources)
    | .returnRead index => frame.returned[index]?.map fun value => (value, resources)
    | .inputSize => some (frame.input.length, resources)
    | .returnSize => some (frame.returned.length, resources)
    | .clearReturn => some ((), withFrame {frame with returned := []})
    | .finish outcome =>
      if resources.parents.isEmpty then
        some ((), {resources with
          finished := some outcome,
          transactional := settle outcome resources.rootSnapshot resources.transactional})
      else none

/-- A complete invocation starts at a fresh root and explicitly closes it.
Intermediate functions may use the same protocol without closing the root. -/
def Complete {Argument Result : Type}
    (input : List Value) (ordinary transactional : KV.Map Key Value) (outcome : Exit)
    (claim : Judgment Argument Result (Resources Saved Cold Key Value)) : Prop :=
  claim.initial = start config input ordinary transactional ∧ claim.finalState.finished = some outcome

abbrev service [DecidableEq Key] :=
  Reference.implementation (handle (Saved := Saved) (Key := Key) config)

end ZkEvm.Lowering.Manager
