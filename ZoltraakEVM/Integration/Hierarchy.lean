import Integration.Projection
import ZkEvm.IR.Program

/-! Connect the compiled context language to upstream AbstractPermCS. The
capacity parameter counts control visits per component, including boot.
Resource certificates are checked at the private service boundary. -/
set_option autoImplicit false
namespace ZkEvm.Integration
open IR Dispatch Bus

variable {H D C K V R : Type} [DecidableEq K] (p : IR.Program H D C K V R)

theorem boundedIR [DecidableEq H] [DecidableEq D] (n : Nat) :
    Bounded (source p.policy) (linked p.components p.service n)
      (sourceBound p.components p.policy p.planner n) :=
  toPermCS p.components (Projection.project _) p.policy p.planner p.each p.coverage
    (fun _ => trivial) p.service p.service_iff n

/-- The same control, packet and resource balance as the exact IR0 target,
with the additional upstream multiplicity check on the very same rows. -/
def fused (n : Nat) (q : Claim H R) : Prop :=
  ∃ (first : Fin (p.ports+1)) (ws : List p.VisitRow),
    within n ws ∧ (∀ w ∈ ws, p.components.variants.check w.visit) ∧
    ∃ cmds es bags, compile (lower43 ⟨p.boundary q,cmds⟩ es).body bags ∧
      (Tagged.merge (p.tickets q first ws)
        (Tagged.merge (p.packets q ws cmds) bags)).balanced

theorem linked_iff_fused (n : Nat) (q : Claim H R) :
    linked p.components p.service n q ↔ fused p n q := by
  constructor
  · rintro ⟨ps,frontOk,cmds,⟨es,bags,ok,bal⟩,packet⟩
    obtain ⟨first,ws,cap,checked,control,sent⟩ :=
      (Projection.project p.components q ps n).mp frontOk
    refine ⟨first,ws,cap,checked,cmds,es,bags,ok,?_⟩
    rw [Tagged.merge_iff,Tagged.merge_iff]
    exact ⟨control,sent.trans packet,bal⟩
  · rintro ⟨first,ws,cap,checked,cmds,es,bags,ok,eq⟩
    rw [Tagged.merge_iff,Tagged.merge_iff] at eq
    exact ⟨_,(Projection.project p.components q _ n).mpr
      ⟨first,ws,cap,checked,eq.1,List.Perm.refl _⟩,
      cmds,⟨es,bags,ok,eq.2.2⟩,eq.2.1⟩

/-- Exact equivalence when the bound is existentially quantified. Only
one finite execution needs to fit, even for nondeterministic programs. -/
theorem hierarchy_iff [DecidableEq H] [DecidableEq D] (q : Claim H R) :
    source p.policy q ↔ ∃ n, linked p.components p.service n q := by
  rw [p.correct]
  constructor
  · rintro ⟨first,ws,checked,proof⟩
    refine ⟨ws.length + 1,(linked_iff_fused p _ q).mpr
      ⟨first,ws,⟨by omega,?_⟩,checked,proof⟩⟩
    intro tag
    exact Nat.le_trans List.count_le_length (by simp)
  · rintro ⟨n,ok⟩
    obtain ⟨first,ws,_,checked,proof⟩ := (linked_iff_fused p n q).mp ok
    exact ⟨first,ws,checked,proof⟩

end ZkEvm.Integration
