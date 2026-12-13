import ZkEvm.IR.Resolve
import ZkEvm.Bus
import ZkEvm.Components

/-! Lift the resource equivalence to arbitrary hot-state programs. Each
conformation has a fixed number of requests. The resource projection is
bound to the numbered packets of exactly this execution. -/
set_option autoImplicit false
namespace ZkEvm.IR
open Dispatch

variable {HotState Continuation ColdValue Key Value Result : Type}

/-- One application step, labelled by the commands it completes in order. -/
abbrev Edge4 (HotState Continuation ColdValue Key Value Result : Type) :=
  Edge HotState (Cmd HotState Continuation ColdValue Key Value) Result

structure Program (HotState Continuation ColdValue Key Value Result : Type) where
  boundary : Claim HotState Result → Boundary ColdValue Key Value
  legal : Edge4 HotState Continuation ColdValue Key Value Result → Prop
  ports : Nat
  fits : ∀ edge, legal edge → edge.events.length ≤ ports

namespace Program
variable (program : Program HotState Continuation ColdValue Key Value Result)

/-- Hot state travels between components. The local relation binds any
saved data, cold reads and branch conditions to these transitions. -/
def components : Abstract.Program HotState (Cmd HotState Continuation ColdValue Key Value) Result Unit (Fin (program.ports+1)) where
  family _ := 0
  layout := ()
  component tag := ⟨0, tag.val, fun assignment => program.legal ⟨assignment.input, List.ofFn assignment.effects, assignment.output⟩⟩

def planner : Planner HotState (Cmd HotState Continuation ColdValue Key Value) Result Unit (Fin (program.ports+1)) where
  ok _ _ := True
  pick _ edge := (⟨min edge.events.length program.ports, by omega⟩,())

theorem each (tag) : program.components.soundAt program.legal tag := fun _ _ legalEdge => legalEdge

theorem coverage : Covers program.legal program.components.variants program.planner := by
  intro layout edge _ legal
  refine ⟨⟨rfl, ?_⟩, trivial⟩
  let portCount := (program.components.component (program.planner.pick layout edge).1).count
  have countMatches : edge.events.length = portCount := (Nat.min_eq_left (program.fits edge legal)).symm
  have enumerate (commands : List (Cmd HotState Continuation ColdValue Key Value))
      (count : Nat) (lengthMatches : commands.length = count) :
      ∃ effects : Fin count → Cmd HotState Continuation ColdValue Key Value, commands = List.ofFn effects := by
    subst count
    exact ⟨fun index => commands[index.val], List.ofFn_getElem.symm⟩
  obtain ⟨effects, enumerated⟩ := enumerate _ _ countMatches
  refine ⟨effects, enumerated, ?_⟩
  change program.legal ⟨edge.src, List.ofFn effects, edge.dst⟩
  rw [← enumerated]
  exact legal

variable [DecidableEq Key]

def service : Service HotState (Cmd HotState Continuation ColdValue Key Value) Result :=
  fun claim commands => lowered (IR4.mk (program.boundary claim) commands)

variable [DecidableEq HotState] [DecidableEq Continuation]

def policy : Policy HotState (Cmd HotState Continuation ColdValue Key Value) Result :=
  ⟨program.legal, fun claim commands => (IR4.mk (program.boundary claim) commands).accepts⟩

theorem service_iff (claim commands) : program.policy.service claim commands ↔ program.service claim commands := hierarchy _

theorem flat_iff (claim : Claim HotState Result) :
    source program.policy claim ↔ Bus.flat program.components.variants () program.service claim := by
  have equivalence := Exact.trans
    (selectExact program.policy program.components.variants () program.planner
      (program.components.safe program.legal program.each) program.coverage (fun _ => trivial))
    (Exact.trans (swapService _ _ program.service_iff) (Bus.exactBus _ _ _))
  exact ⟨equivalence.complete claim, equivalence.sound claim⟩

end Program

/-! One exact permutation for control tickets, ordered service packets and
all resource channels. The sum constructors are the separation tags. -/
namespace Program
variable (program : Program HotState Continuation ColdValue Key Value Result) [DecidableEq Key]

abbrev VisitRow := Bus.Row HotState (Cmd HotState Continuation ColdValue Key Value) Result Unit (Fin (program.ports+1))

def tickets (claim : Claim HotState Result) (firstTag : Fin (program.ports+1)) (rows : List program.VisitRow) :
    Tagged.Bags (Bus.Ticket HotState Unit (Fin (program.ports+1))) :=
  ⟨⟨claim.input,(), firstTag,0,0⟩ :: rows.flatMap (fun row => Spine.outs (Bus.following row)),
   rows.map Bus.receipt⟩

def packets (claim : Claim HotState Result) (rows : List program.VisitRow)
    (commands : List (Cmd HotState Continuation ColdValue Key Value)) :
    Tagged.Bags (Bus.Packet (Cmd HotState Continuation ColdValue Key Value) Result) :=
  ⟨rows.flatMap Bus.payload, Bus.canonical commands claim.output⟩

def target (claim : Claim HotState Result) : Prop :=
  ∃ (firstTag : Fin (program.ports+1)) (rows : List program.VisitRow), (∀ row ∈ rows, program.components.variants.check row.visit) ∧
    ∃ (commands : List (Cmd HotState Continuation ColdValue Key Value)), ∃ annotatedEvents resourceBags,
      compile (lower43 ⟨program.boundary claim, commands⟩ annotatedEvents).body resourceBags ∧
      (Tagged.merge (program.tickets claim firstTag rows)
        (Tagged.merge (program.packets claim rows commands) resourceBags)).balanced

theorem target_iff (claim : Claim HotState Result) :
    program.target claim ↔ Bus.flat program.components.variants () program.service claim := by
  constructor
  · rintro ⟨firstTag, rows, checks, commands, annotatedEvents, resourceBags, resourcesValid, balance⟩
    rw [Tagged.merge_iff, Tagged.merge_iff] at balance
    exact ⟨firstTag, rows, checks, balance.1, commands, ⟨annotatedEvents, resourceBags, resourcesValid, balance.2.2⟩, balance.2.1⟩
  · rintro ⟨firstTag, rows, checks, control, commands, ⟨annotatedEvents, resourceBags, resourcesValid, resourceBalance⟩, packetBalance⟩
    refine ⟨firstTag, rows, checks, commands, annotatedEvents, resourceBags, resourcesValid, ?_⟩
    rw [Tagged.merge_iff, Tagged.merge_iff]
    exact ⟨control, packetBalance, resourceBalance⟩

/-- Exact, unbounded IR4 to IR0 equivalence at the public claim. -/
theorem correct [DecidableEq HotState] [DecidableEq Continuation] (claim : Claim HotState Result) :
    source program.policy claim ↔ program.target claim := (program.flat_iff claim).trans (program.target_iff claim).symm

end Program
end ZkEvm.IR
