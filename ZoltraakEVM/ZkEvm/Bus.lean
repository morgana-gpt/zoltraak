import ZkEvm.Spine
import ZkEvm.Pipeline

/-! A reference lowering to two projections of the single permutation.
    An implementation may fuse service requests into physical ports if it
    proves the same projected trace contract. -/
set_option autoImplicit false
namespace ZkEvm.Bus
open Dispatch

structure Ticket (S L Tag : Type) where
  state : S
  layout : L
  tag : Tag
  clock : Nat
  cursor : Nat
  deriving Repr, DecidableEq

structure Row (S E R L Tag : Type) where
  visit : Visit S E R L Tag
  clock : Nat
  cursor : Nat
  nextTag : Tag              -- ignored at halt
  deriving Repr, DecidableEq

abbrev Packet (E R : Type) := Sum E R × Nat
abbrev Point (S R L Tag : Type) := Next (Ticket S L Tag) (R × L × Nat)
variable {S E R L Tag : Type}

def receipt (w : Row S E R L Tag) : Ticket S L Tag :=
  ⟨w.visit.edge.src, w.visit.before, w.visit.tag, w.clock, w.cursor⟩

def following (w : Row S E R L Tag) : Point S R L Tag :=
  let c := w.cursor + w.visit.edge.events.length
  match w.visit.edge.dst with
  | .go s => .go ⟨s, w.visit.after, w.nextTag, w.clock+1, c⟩
  | .halt r => .halt (r, w.visit.after, c)

def ports : Spine.Ports (Row S E R L Tag) (Ticket S L Tag) (R × L × Nat) where
  src := receipt
  dst := following
  rank := Ticket.clock
  progress := by
    intro w a h
    cases d : w.visit.edge.dst <;> simp [following, d] at h
    subst a
    exact Nat.lt_succ_self _

def project : Point S R L Tag → Next S R × L
  | .go t => (.go t.state, t.layout)
  | .halt (r, l, _) => (.halt r, l)

def offset : Point S R L Tag → Nat
  | .go t => t.cursor
  | .halt (_, _, n) => n

def trailer : Point S R L Tag → List (Sum E R)
  | .go _ => []
  | .halt (r, _, _) => [.inr r]

def payload (w : Row S E R L Tag) : List (Packet E R) :=
  (w.visit.edge.events.map Sum.inl ++ trailer (following w)).zipIdx w.cursor

def canonical (es : List E) (out : R) : List (Packet E R) :=
  (es.map Sum.inl ++ [Sum.inr out]).zipIdx

def events (ws : List (Row S E R L Tag)) : List E :=
  ((ws.map Row.visit).map Visit.edge).flatMap Edge.events

/-- Exact multiset specification of a replaceable service subprogram.
    Input authentication and the terminal check belong to the public wrapper. -/
def served (svc : Service S E R) (q : Claim S R) (ps : List (Packet E R)) : Prop :=
  ∃ es, svc q es ∧ ps.Perm (canonical es q.output)

def flat (v : Variants S E R L Tag) (l : L) (svc : Service S E R) (q : Claim S R) : Prop :=
  ∃ first ws, (∀ w ∈ ws, v.check w.visit) ∧
    Spine.balanced ports ⟨q.input, l, first, 0, 0⟩ ws ∧ served svc q (ws.flatMap payload)

private theorem zip_unique {U : Type} {xs ys : List U}
    (p : xs.zipIdx.Perm ys.zipIdx) : xs = ys := by
  apply List.ext_getElem
  · simpa using p.length_eq
  · intro i hi hj
    have h : (xs[i], i) ∈ xs.zipIdx :=
      List.mem_zipIdx_iff_getElem?.mpr (by simp [hi])
    have eq := List.mem_zipIdx_iff_getElem?.mp (p.mem_iff.mp h)
    simpa [hj] using eq.symm

theorem packet_unique {es fs : List E} {r t : R}
    (p : (canonical es r).Perm (canonical fs t)) : es = fs ∧ r = t := by
  have eq := zip_unique p
  clear p
  induction es generalizing fs with
  | nil => cases fs <;> simp at eq <;> simp [eq]
  | cons e es ih =>
    cases fs with
    | nil => simp at eq
    | cons f fs =>
      simp only [List.map_cons, List.cons_append, List.cons.injEq, Sum.inl.injEq] at eq
      obtain ⟨rfl, rfl⟩ := ih eq.2
      exact ⟨by rw [eq.1], rfl⟩

theorem decode {v : Variants S E R L Tag} {ws : List (Row S E R L Tag)} {a b}
    (h : Run (Spine.edge ports) a ws b) (ok : ∀ w ∈ ws, v.check w.visit) :
    Run (selected v) (project a) (ws.map Row.visit) (project b) ∧
    (trailer a).zipIdx (offset a) ++ ws.flatMap payload =
       ((events ws).map Sum.inl ++ trailer b).zipIdx (offset a) := by
  induction h with
  | nil => exact ⟨.nil _, by simp [events]⟩
  | @cons a w mid rest b first _ ih =>
    change a = .go (receipt w) ∧ mid = following w at first
    obtain ⟨rfl, rfl⟩ := first
    obtain ⟨path, stream⟩ := ih (fun x hx => ok x (by simp [hx]))
    constructor
    · apply Run.cons _ path
      refine ⟨rfl, ok _ (by simp), ?_⟩
      cases d : w.visit.edge.dst <;> simp [following, project, d]
    · have cursor : offset (following w) = w.cursor + w.visit.edge.events.length := by
        cases d : w.visit.edge.dst <;> simp [offset, following, d]
      have split : events (w :: rest) = w.visit.edge.events ++ events rest := rfl
      rw [cursor] at stream
      rw [split, List.map_append, List.append_assoc, List.zipIdx_append]
      simp only [offset, receipt, trailer, List.zipIdx_nil, List.nil_append, List.flatMap_cons,
        payload, List.zipIdx_append, List.length_map, List.append_assoc]
      simp only [trailer, List.zipIdx_append, List.length_map] at stream
      rw [stream]

theorem sound (v : Variants S E R L Tag) (l : L) (svc : Service S E R)
    (q : Claim S R) : flat v l svc q → rcs v l svc q := by
  rintro ⟨first, ws, ok, balance, es, valid, packets⟩
  obtain ⟨ys, ⟨r, u, n⟩, perm, path⟩ := Spine.linearize _ _ _ balance
  obtain ⟨run, stream⟩ := decode (v := v) path (fun w hw => ok w (perm.mem_iff.mpr hw))
  have eq : ys.flatMap payload = canonical (events ys) r := stream
  have same := (Spine.perm_flat perm.symm payload).trans packets
  rw [eq] at same
  obtain ⟨rfl, rfl⟩ := packet_unique same
  exact ⟨ys.map Row.visit, u, run, valid⟩

/-- Write a row with one lookahead. The fallback is unused on a valid halt. -/
def firstTag (rs : List (Visit S E R L Tag)) : Option Tag := rs.head?.map Visit.tag

def stamp (t c : Nat) : List (Visit S E R L Tag) → List (Row S E R L Tag)
  | [] => []
  | r :: rs =>
    ⟨r, t, c, (firstTag rs).getD r.tag⟩ :: stamp (t+1) (c+r.edge.events.length) rs

@[simp] theorem unstamp (rs : List (Visit S E R L Tag)) (t c : Nat) :
    (stamp t c rs).map Row.visit = rs := by
  induction rs generalizing t c with
  | nil => rfl
  | cons v vs ih => simp [stamp, ih]

theorem stitch {v : Variants S E R L Tag} {rs : List (Visit S E R L Tag)}
    {s l r u} (h : Run (selected v) (.go s,l) rs (.halt r,u)) (t c : Nat) :
    ∃ first n, firstTag rs = some first ∧
      Run (Spine.edge ports) (.go ⟨s,l,first,t,c⟩) (stamp t c rs) (.halt (r,u,n)) := by
  induction rs generalizing s l t c with
  | nil => cases h
  | cons w rs ih =>
    cases h with
    | @cons _ _ mid _ _ head tail =>
      obtain ⟨start, _, endpt⟩ := head
      simp only [Prod.mk.injEq, Next.go.injEq] at start
      obtain ⟨rfl, rfl⟩ := start
      subst mid
      cases d : w.edge.dst with
      | go s' =>
        rw [d] at tail
        obtain ⟨tag, n, ht, chain⟩ := ih tail (t+1) (c+w.edge.events.length)
        refine ⟨w.tag, n, rfl, Run.cons ?_ chain⟩
        exact ⟨rfl, by simp [ports, following, ht, d]⟩
      | halt out =>
        rw [d] at tail
        cases tail with
        | nil =>
          refine ⟨w.tag, c+w.edge.events.length, rfl, Run.cons ?_ (.nil _)⟩
          exact ⟨rfl, by simp [ports, following, d]⟩
        | cons bad _ => have := bad.1; cases this

theorem balances {A B W : Type} (p : Spine.Ports W A B) {ws a b}
    (h : Run (Spine.edge p) a ws b) :
    Spine.outs a ++ ws.flatMap (fun w => Spine.outs (p.dst w)) =
      ws.map p.src ++ Spine.outs b := by
  induction h with
  | nil => simp
  | cons first _ ih =>
    obtain ⟨rfl, rfl⟩ := first
    simp only [Spine.outs, List.flatMap_cons, List.map_cons, List.cons_append, List.nil_append]
    exact congrArg (List.cons _) ih

theorem checked {v : Variants S E R L Tag} {a b rs}
    (h : Run (selected v) a rs b) : ∀ x ∈ rs, v.check x := by
  induction h with
  | nil => simp
  | cons head _ ih =>
    intro x hx
    rcases List.mem_cons.mp hx with rfl | tail
    · exact head.2.1
    · exact ih x tail

theorem complete (v : Variants S E R L Tag) (l : L) (svc : Service S E R)
    (q : Claim S R) : rcs v l svc q → flat v l svc q := by
  rintro ⟨rs, u, path, ok⟩
  obtain ⟨first, n, _, chain⟩ := stitch path 0 0
  have checks : ∀ w ∈ stamp 0 0 rs, v.check w.visit := by
    intro w hw
    apply checked path
    have mem : w.visit ∈ (stamp 0 0 rs).map Row.visit := List.mem_map.mpr ⟨w, hw, rfl⟩
    rwa [unstamp] at mem
  refine ⟨first, stamp 0 0 rs, checks, ?_, events (stamp 0 0 rs), ?_, ?_⟩
  · have balance := balances ports chain
    simp only [Spine.outs, List.cons_append, List.nil_append, List.append_nil] at balance
    exact List.Perm.of_eq balance
  · simpa only [events, unstamp] using ok
  · exact List.Perm.of_eq (decode chain checks).2

theorem exactBus (v : Variants S E R L Tag) (l : L) (svc : Service S E R) :
    Exact (rcs v l svc) (flat v l svc) := ⟨sound v l svc, complete v l svc⟩

end ZkEvm.Bus
