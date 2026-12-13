import RCSModel.AbstractPermCS
import ZkEvm.Bus
import ZkEvm.Components

/-! Integration with the actual typed PermCS of Zoltraak's lean branch.
    This is an internal cut. Service packets are not exposed as public inputs. -/
set_option autoImplicit false
namespace ZkEvm.Integration
open RCSModel.AbstractPermCS Dispatch Bus

inductive Msg (S E R L : Type) (n : Nat) where
  | entry (q : Claim S R)
  | start (q : Claim S R)
  | control (c : Ticket S L (Fin n))
  | service (p : Packet E R)

variable {S E R L : Type} {n : Nat}
abbrev Plan (S E R L : Type) (n : Nat) := Abstract.Program S E R L (Fin n)

variable (p : Plan S E R L n)

def boot : Component (Msg S E R L n) where
  n_send := 2
  n_receive := 1
  relation a := ∃ q first, a.receive 0 = .entry q ∧ a.send 0 = .start q ∧
    a.send 1 = .control ⟨q.input, p.layout, first, 0, 0⟩

def sends (w : Row S E R L (Fin n)) : List (Msg S E R L n) :=
  (Spine.outs (following w)).map Msg.control ++ (payload w).map Msg.service

def body (tag : Fin n) : Component (Msg S E R L n) where
  n_send := 1 + (p.component tag).count
  n_receive := 1
  relation a := ∃ w, w.visit.tag = tag ∧ p.variants.check w.visit ∧
    a.receive 0 = .control (receipt w) ∧ List.ofFn a.send = sends w

def front : Program (Msg S E R L n) (n+1) := Fin.cases (boot p) (body p)

/-- The receiving service consumes the start and all packets, and discharges
    checked state and output bindings internally. -/
def cut (q : Claim S R) (ps : List (Packet E R)) : Statement (Msg S E R L n) where
  publicSend := {Msg.entry q}
  publicReceive := (Msg.start q :: ps.map Msg.service : List (Msg S E R L n))

def within (bound : Nat) (ws : List (Row S E R L (Fin n))) : Prop :=
  1 ≤ bound ∧ ∀ tag : Fin n, (ws.map (fun w => w.visit.tag)).count tag ≤ bound

def projected (q : Claim S R) (ps : List (Packet E R)) (bound : Nat) : Prop :=
  ∃ first ws, within bound ws ∧ (∀ w ∈ ws, p.variants.check w.visit) ∧
    Spine.balanced ports ⟨q.input, p.layout, first, 0, 0⟩ ws ∧ (ws.flatMap payload).Perm ps

/-- Generic statement proved in Projection by separating the four
    constructors, followed by grouping the reverse direction by physical ID. -/
def ProjectionLaw : Prop :=
  ∀ q ps bound, AcceptsWithin (front p) bound (cut q ps) ↔ projected p q ps bound

def linked (svc : Service S E R) (bound : Nat) (q : Claim S R) : Prop :=
  ∃ ps, AcceptsWithin (front p) bound (cut q ps) ∧ served svc q ps

/-- Counts for an honest execution can be computed before building any ports. -/
def fits (svc : Service S E R) (bound : Nat) (q : Claim S R) : Prop :=
  ∃ rs u, Run (selected p.variants) (.go q.input, p.layout) rs (.halt q.output, u) ∧
    svc q ((rs.map Visit.edge).flatMap Edge.events) ∧ within bound (stamp 0 0 rs)

theorem lower (proj : ProjectionLaw p) (svc : Service S E R) (bound : Nat) :
    Bounded (rcs p.variants p.layout svc) (linked p svc bound) (fits p svc bound) := by
  constructor
  · rintro q ⟨ps, frontOk, es, serviceOk, eq⟩
    obtain ⟨first, ws, _, ok, balanced, sent⟩ := (proj q ps bound).mp frontOk
    exact Bus.sound _ _ _ q ⟨first, ws, ok, balanced, es, serviceOk, sent.trans eq⟩
  · rintro q _ ⟨rs, u, path, serviceOk, cap⟩
    obtain ⟨first, last, _, chain⟩ := stitch path 0 0
    have checks : ∀ w ∈ stamp 0 0 rs, p.variants.check w.visit := by
      intro w hw
      apply checked path
      have mem : w.visit ∈ (stamp 0 0 rs).map Row.visit := List.mem_map.mpr ⟨w, hw, rfl⟩
      rwa [unstamp] at mem
    refine ⟨_, (proj _ _ _).mpr ⟨first, stamp 0 0 rs, cap, checks, ?_, List.Perm.refl _⟩,
      events (stamp 0 0 rs), ?_, ?_⟩
    · have bal := balances ports chain
      simp only [Spine.outs, List.cons_append, List.nil_append, List.append_nil] at bal
      exact List.Perm.of_eq bal
    · simpa only [events, unstamp] using serviceOk
    · exact List.Perm.of_eq (decode chain checks).2

/-- A source-only sufficient bound. One may also prove 'fits' for a single
    honest path, even if other valid paths exceed the capacity. -/
def sourceBound (a : Policy S E R) (planner : Planner S E R L (Fin n))
    (bound : Nat) (q : Claim S R) : Prop :=
  ∀ xs, Run (flow a.legal) (.go q.input) xs (.halt q.output) →
    a.service q (xs.flatMap Edge.events) →
    within bound (stamp 0 0 (paint planner p.layout xs))

theorem toPermCS (proj : ProjectionLaw p) (a : Policy S E R)
    (planner : Planner S E R L (Fin n))
    (each : ∀ tag, p.soundAt a.legal tag)
    (cover : Covers a.legal p.variants planner)
    (init : ∀ s, planner.ok p.layout (.go s))
    (svc : Service S E R) (services : ∀ q es, a.service q es ↔ svc q es)
    (bound : Nat) :
    Bounded (source a) (linked p svc bound) (sourceBound p a planner bound) := by
  have layers := Exact.trans (selectExact a p.variants p.layout planner (p.safe _ each) cover init)
    (swapService p.variants p.layout services)
  have back := lower p proj svc bound
  constructor
  · exact fun q ok => layers.sound q (back.sound q ok)
  · intro q h limits
    apply back.complete q (layers.complete q h)
    obtain ⟨xs, path, valid⟩ := h
    obtain ⟨u, visits, _⟩ := decorate cover path (init q.input)
    refine ⟨paint planner p.layout xs, u, visits, ?_, limits xs path valid⟩
    rw [erase_paint]
    exact (services _ _).mp valid

end ZkEvm.Integration
