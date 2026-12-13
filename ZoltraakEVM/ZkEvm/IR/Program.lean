import ZkEvm.IR.Resolve
import ZkEvm.Bus
import ZkEvm.Components

/-! Lift the resource equivalence to arbitrary hot-state programs. Each
conformation has a fixed number of requests. The resource projection is
bound to the numbered packets of exactly this execution. -/
set_option autoImplicit false
namespace ZkEvm.IR
open Dispatch

variable {H D C K V R : Type}

abbrev Edge4 (H D C K V R : Type) := Edge H (Cmd H D C K V) R

structure Program (H D C K V R : Type) where
  boundary : Claim H R → Boundary C K V
  legal : Edge4 H D C K V R → Prop
  ports : Nat
  fits : ∀ e, legal e → e.events.length ≤ ports

namespace Program
variable (p : Program H D C K V R)

/-- Hot state travels between components. The local relation binds any
saved data, cold reads and branch conditions to these transitions. -/
def components : Abstract.Program H (Cmd H D C K V) R Unit (Fin (p.ports+1)) where
  family _ := 0
  layout := ()
  component tag := ⟨0,tag.val,fun a => p.legal ⟨a.input,List.ofFn a.effects,a.output⟩⟩

def planner : Planner H (Cmd H D C K V) R Unit (Fin (p.ports+1)) where
  ok _ _ := True
  pick _ e := (⟨min e.events.length p.ports,by omega⟩,())

theorem each (tag) : p.components.soundAt p.legal tag := fun _ _ h => h

theorem coverage : Covers p.legal p.components.variants p.planner := by
  intro l e _ legal
  refine ⟨⟨rfl,?_⟩,trivial⟩
  let n := (p.components.component (p.planner.pick l e).1).count
  have eq : e.events.length = n := (Nat.min_eq_left (p.fits e legal)).symm
  have enumerate (xs : List (Cmd H D C K V)) (k : Nat) (h : xs.length = k) :
      ∃ f : Fin k → Cmd H D C K V, xs = List.ofFn f := by
    subst k
    exact ⟨fun i => xs[i.val],List.ofFn_getElem.symm⟩
  obtain ⟨f,h⟩ := enumerate _ _ eq
  refine ⟨f,h,?_⟩
  change p.legal ⟨e.src,List.ofFn f,e.dst⟩
  rw [← h]
  exact legal

variable [DecidableEq K]

def service : Service H (Cmd H D C K V) R :=
  fun q cmds => lowered (IR4.mk (p.boundary q) cmds)

variable [DecidableEq H] [DecidableEq D]

def policy : Policy H (Cmd H D C K V) R :=
  ⟨p.legal,fun q cmds => (IR4.mk (p.boundary q) cmds).accepts⟩

theorem service_iff (q es) : p.policy.service q es ↔ p.service q es := hierarchy _

theorem flat_iff (q : Claim H R) :
    source p.policy q ↔ Bus.flat p.components.variants () p.service q := by
  have h := Exact.trans
    (selectExact p.policy p.components.variants () p.planner
      (p.components.safe p.legal p.each) p.coverage (fun _ => trivial))
    (Exact.trans (swapService _ _ p.service_iff) (Bus.exactBus _ _ _))
  exact ⟨h.complete q,h.sound q⟩

end Program

/-! One exact permutation for control tickets, ordered service packets and
all resource channels. The sum constructors are the separation tags. -/
namespace Program
variable (p : Program H D C K V R) [DecidableEq K]

abbrev VisitRow := Bus.Row H (Cmd H D C K V) R Unit (Fin (p.ports+1))

def tickets (q : Claim H R) (first : Fin (p.ports+1)) (ws : List p.VisitRow) :
    Tagged.Bags (Bus.Ticket H Unit (Fin (p.ports+1))) :=
  ⟨⟨q.input,(),first,0,0⟩ :: ws.flatMap (fun w => Spine.outs (Bus.following w)),
   ws.map Bus.receipt⟩

def packets (q : Claim H R) (ws : List p.VisitRow) (cmds : List (Cmd H D C K V)) :
    Tagged.Bags (Bus.Packet (Cmd H D C K V) R) :=
  ⟨ws.flatMap Bus.payload,Bus.canonical cmds q.output⟩

def target (q : Claim H R) : Prop :=
  ∃ (first : Fin (p.ports+1)) (ws : List p.VisitRow), (∀ w ∈ ws, p.components.variants.check w.visit) ∧
    ∃ (cmds : List (Cmd H D C K V)), ∃ es bags,
      compile (lower43 ⟨p.boundary q,cmds⟩ es).body bags ∧
      (Tagged.merge (p.tickets q first ws)
        (Tagged.merge (p.packets q ws cmds) bags)).balanced

theorem target_iff (q : Claim H R) :
    p.target q ↔ Bus.flat p.components.variants () p.service q := by
  constructor
  · rintro ⟨first,ws,checks,cmds,es,bags,ok,h⟩
    rw [Tagged.merge_iff,Tagged.merge_iff] at h
    exact ⟨first,ws,checks,h.1,cmds,⟨es,bags,ok,h.2.2⟩,h.2.1⟩
  · rintro ⟨first,ws,checks,control,cmds,⟨es,bags,ok,bal⟩,pack⟩
    refine ⟨first,ws,checks,cmds,es,bags,ok,?_⟩
    rw [Tagged.merge_iff,Tagged.merge_iff]
    exact ⟨control,pack,bal⟩

/-- Exact, unbounded IR4 to IR0 equivalence at the public claim. -/
theorem correct [DecidableEq H] [DecidableEq D] (q : Claim H R) :
    source p.policy q ↔ p.target q := (p.flat_iff q).trans (p.target_iff q).symm

end Program
end ZkEvm.IR
