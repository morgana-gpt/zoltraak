import ZkEvm.Lowering.Network
import ZkEvm.Deterministic
import ZkEvm.Bus

/-! A deterministic function proposes an ordered conversation. The component
witness establishes local behavior independently of the resource handler.
Only a single completed conversation crosses the top-level interface. -/
set_option autoImplicit false
namespace ZkEvm.Lowering

/-- A protocol specifies its legal interface domain separately from its
acceptance predicate. In particular, one invocation has exactly one trailer. -/
structure Protocol (Message : Type) where
  domain : List Message → Prop
  accepts : List Message → Prop

variable {Message LowerMessage Private ServicePrivate Input Result State Request : Type}

/-- An implementation must handle every allowed interface, including false
claims and all permutations of the numbered messages. -/
structure Resource (protocol : Protocol Message) (Private : Type) where
  table : Network Message Empty Private
  correct : ∀ messages, protocol.domain messages →
    (table.accepts messages [] ↔ protocol.accepts messages)

/-- A resource can itself use a lower protocol. Domain preservation is needed
for all possible emissions, including those of a dishonest prover. -/
structure Reduction (upper : Protocol Message) (lowerProtocol : Protocol LowerMessage) (Private : Type) where
  table : Network Message LowerMessage Private
  preserves : ∀ inputs outputs, upper.domain inputs → table.accepts inputs outputs → lowerProtocol.domain outputs
  correct : ∀ inputs, upper.domain inputs →
    ((∃ outputs, table.accepts inputs outputs ∧ lowerProtocol.accepts outputs) ↔ upper.accepts inputs)

variable {upper : Protocol Message} {lowerProtocol : Protocol LowerMessage}

def Reduction.install (reduction : Reduction upper lowerProtocol Private)
    (service : Resource lowerProtocol ServicePrivate) :
    Resource upper (Private ⊕ LowerMessage ⊕ ServicePrivate) where
  table := reduction.table.link service.table
  correct := by
    intro inputs allowed
    rw [Network.link_iff, ← reduction.correct inputs allowed]
    exact exists_congr fun outputs => and_congr_right fun emits =>
      service.correct outputs (reduction.preserves inputs outputs allowed emits)

/-- IR4 is an open component table whose outputs are checked by a protocol.
The shape condition is independent of any particular implementation. -/
structure IR4 (Claim : Type) (protocol : Protocol Message) (Private : Type) where
  table : Network Claim Message Private
  shape : ∀ claim messages, table.accepts [claim] messages → protocol.domain messages

namespace IR4
variable {Claim : Type} (program : IR4 Claim upper Private)

def accepts (claim : Claim) : Prop :=
  ∃ messages, program.table.accepts [claim] messages ∧ upper.accepts messages

/-- Link a resource once. The resulting closed network has no protocol calls. -/
def link (service : Resource upper ServicePrivate) :=
  program.table.link service.table

theorem link_iff (service : Resource upper ServicePrivate) (claim : Claim) :
    (program.link service).accepts [claim] [] ↔ program.accepts claim := by
  rw [link, Network.link_iff, accepts]
  exact exists_congr fun messages => and_congr_right fun emits =>
    service.correct messages (program.shape claim messages emits)
end IR4

/-- State endpoints are explicit here. Authentication or hiding of an endpoint
is a separate wrapper and must preserve the needed uniqueness hypotheses. -/
structure Judgment (Input Result State : Type) where
  argument : Input
  result : Result
  initial : State
  finalState : State

variable {Reply : Request → Type}

abbrev FunctionIR (Reply : Request → Type) (Input Result : Type) :=
  Input → Script.Code Reply Result

abbrev Packet (Reply : Request → Type) (State : Type) :=
  Bus.Packet (Sigma Reply) (State × State)

def packets (claim : Judgment Input Result State) (history : List (Sigma Reply)) :
    List (Packet Reply State) :=
  Bus.canonical history (claim.initial, claim.finalState)

def interaction (handler : Script.Handler Reply State) : Protocol (Packet Reply State) where
  domain messages := ∃ history endpoints, messages.Perm (Bus.canonical history endpoints)
  accepts messages := ∃ history endpoints, messages.Perm (Bus.canonical history endpoints) ∧
    Run (Script.step handler) endpoints.1 history endpoints.2

/-- The function proof has no handler premise. It must describe every possible
local transcript, even those that the resource will subsequently reject. -/
structure FunctionWitness (function : FunctionIR Reply Input Result) (State Private : Type) where
  table : Network (Judgment Input Result State) (Packet Reply State) Private
  correct : ∀ claim messages, table.accepts [claim] messages ↔
    ∃ history, Script.Local (function claim.argument) claim.result history ∧
      messages.Perm (packets claim history)

namespace FunctionWitness
variable {function : FunctionIR Reply Input Result}
  (implementation : FunctionWitness function State Private) (handler : Script.Handler Reply State)

def lower : IR4 (Judgment Input Result State) (interaction handler) Private where
  table := implementation.table
  shape := by
    intro claim messages accepts
    obtain ⟨history, _, order⟩ := (implementation.correct claim messages).mp accepts
    exact ⟨history, _, order⟩

/-- Exact even when the client chooses subsequent requests using earlier replies. -/
theorem lower_iff (claim : Judgment Input Result State) :
    (implementation.lower handler).accepts claim ↔
      ∃ history, Script.run handler claim.initial (function claim.argument) =
        some (claim.result, claim.finalState, history) := by
  constructor
  · rintro ⟨messages, emits, otherHistory, endpoints, order, run⟩
    obtain ⟨history, localRun, numbering⟩ := (implementation.correct claim messages).mp emits
    obtain ⟨rfl, rfl⟩ := Bus.packet_unique (numbering.symm.trans order)
    exact ⟨_, (Script.coupled _ _ _ _ _ _).mpr ⟨localRun, run⟩⟩
  · rintro ⟨history, execution⟩
    obtain ⟨localRun, run⟩ := (Script.coupled _ _ _ _ _ _).mp execution
    exact ⟨packets claim history, (implementation.correct _ _).mpr ⟨_, localRun, .refl _⟩,
      history, (claim.initial, claim.finalState), .refl _, run⟩

variable (service : Resource (interaction handler) ServicePrivate)

theorem compile_iff (claim : Judgment Input Result State) :
    ((implementation.lower handler).link service).accepts [claim] [] ↔
      ∃ history, Script.run handler claim.initial (function claim.argument) =
        some (claim.result, claim.finalState, history) :=
  ((implementation.lower handler).link_iff service claim).trans
    (implementation.lower_iff handler claim)

/-- Two accepted witnesses may choose different tags, schedules and layouts. -/
theorem deterministic {argument : Input} {initial firstFinal secondFinal : State}
    {firstResult secondResult : Result}
    (first : ((implementation.lower handler).link service).accepts
      [⟨argument, firstResult, initial, firstFinal⟩] [])
    (second : ((implementation.lower handler).link service).accepts
      [⟨argument, secondResult, initial, secondFinal⟩] []) :
    firstResult = secondResult ∧ firstFinal = secondFinal := by
  obtain ⟨_, firstRun⟩ := (implementation.compile_iff handler service _).mp first
  obtain ⟨_, secondRun⟩ := (implementation.compile_iff handler service _).mp second
  have same := Option.some.inj (firstRun.symm.trans secondRun)
  exact ⟨congrArg Prod.fst same, congrArg (fun output => output.2.1) same⟩

end FunctionWitness
end ZkEvm.Lowering
