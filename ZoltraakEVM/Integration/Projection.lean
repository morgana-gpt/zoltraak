import Integration.PermCS
import Integration.Visits

/-! Separate the four disjoint message constructors by their multiplicities.
    The entry projection forces exactly one boot, including in hostile traces. -/
set_option autoImplicit false
namespace ZkEvm.Integration
open RCSModel.AbstractPermCS Dispatch Bus
namespace Projection

variable {S E R L : Type} {n : Nat}
abbrev Item (S E R L : Type) (n : Nat) :=
  (Claim S R × Fin n) ⊕ Row S E R L (Fin n)

def index : Item S E R L n → Fin (n+1)
  | .inl _ => 0
  | .inr w => w.visit.tag.succ

def input : Item S E R L n → List (Msg S E R L n)
  | .inl (q,_) => [.entry q]
  | .inr w => [.control (receipt w)]

variable (p : Plan S E R L n)

def output : Item S E R L n → List (Msg S E R L n)
  | .inl (q,t) => [.start q, .control ⟨q.input,p.layout,t,0,0⟩]
  | .inr w => sends w

def good : Item S E R L n → Prop
  | .inl _ => True
  | .inr w => p.variants.check w.visit

private theorem list_ports (xs : List (Msg S E R L n)) (k : Nat) (h : xs.length = k) :
    ∃ f : Fin k → Msg S E R L n, List.ofFn f = xs := by
  subst k
  exact ⟨fun i => xs[i.val], List.ofFn_getElem⟩

private theorem send_count (w : Row S E R L (Fin n)) (ok : p.variants.check w.visit) :
    (sends w).length = 1 + (p.component w.visit.tag).count := by
  cases h : w.visit.edge.dst <;>
    simp [sends, payload, following, h, trailer, Spine.outs, p.arity w.visit ok, Nat.add_comm]

def view : Presentation (front p) (Item S E R L n) where
  id := index
  valid := good p
  inp := input
  out := output p
  read := by
    intro i
    cases i using Fin.cases with
    | zero =>
      simp only [front, Fin.cases_zero]
      rintro a ⟨q, t, recv, start, jump⟩
      refine ⟨.inl (q,t), rfl, trivial, ?_, ?_⟩
      · change [a.send (0 : Fin 2), a.send (1 : Fin 2)] = _
        rw [start,jump]; rfl
      · change [a.receive (0 : Fin 1)] = _
        rw [recv]; rfl
    | succ i =>
      simp only [front, Fin.cases_succ]
      rintro a ⟨w, tag, ok, recv, sent⟩
      refine ⟨.inr w, congrArg Fin.succ tag, ok, sent, ?_⟩
      change [a.receive (0 : Fin 1)] = _
      rw [recv]; rfl
  make := by
    rintro _ x rfl ok
    cases x with
    | inl qt =>
      obtain ⟨q,t⟩ := qt
      simp only [index, front, Fin.cases_zero]
      let f : Fin 2 → Msg S E R L n :=
        Fin.cons (.start q) (fun _ => .control ⟨q.input, p.layout, t, 0, 0⟩)
      refine ⟨⟨f, fun _ => .entry q⟩, ⟨q, t, rfl, rfl, rfl⟩, ?_, ?_⟩
      · change List.ofFn f = _
        simp [f, List.ofFn_succ, output]
      · rfl
    | inr w =>
      simp only [index, front, Fin.cases_succ]
      obtain ⟨f, hf⟩ := list_ports _ _ (send_count p w ok)
      refine ⟨⟨f, fun _ => .control (receipt w)⟩, ⟨w, rfl, ok, rfl, hf⟩, hf, ?_⟩
      rfl

variable {q : Claim S R} {ps : List (Packet E R)} {bound : Nat}

private theorem permute {xs ys : List (Item S E R L n)} (perm : xs.Perm ys)
    (h : (view p).feasible (cut q ps) bound xs) :
    (view p).feasible (cut q ps) bound ys := by
  refine ⟨fun w mem => h.1 w (perm.mem_iff.mpr mem), ?_, ?_⟩
  · intro i
    rw [← (perm.map (view p).id).count_eq i]
    exact h.2.1 i
  · rw [← Multiset.coe_eq_coe.mpr (Spine.perm_flat perm (view p).out),
        ← Multiset.coe_eq_coe.mpr (Spine.perm_flat perm (view p).inp)]
    exact h.2.2

private theorem partition {A B : Type} (xs : List (A ⊕ B)) :
    ∃ as_ : List A, ∃ bs : List B, xs.Perm (as_.map Sum.inl ++ bs.map Sum.inr) := by
  induction xs with
  | nil => exact ⟨[], [], .nil⟩
  | cons x xs ih =>
    obtain ⟨ls, rs, perm⟩ := ih
    cases x with
    | inl a => exact ⟨a :: ls, rs, perm.cons _⟩
    | inr b => exact ⟨ls, b :: rs, (perm.cons _).trans List.perm_middle.symm⟩

private def entry : Msg S E R L n → Option (Claim S R)
  | .entry x => some x
  | _ => none

private theorem boot_count (bs : List (Claim S R × Fin n)) (ws : List (Row S E R L (Fin n)))
    (h : (view p).feasible (cut q ps) bound (bs.map Sum.inl ++ ws.map Sum.inr)) :
    ∃ t, bs = [(q,t)] := by
  have bal : ([Msg.entry q] ++ (bs.map Sum.inl ++ ws.map Sum.inr).flatMap (output p)).Perm
      ((Msg.start q :: ps.map Msg.service) ++ (bs.map Sum.inl ++ ws.map Sum.inr).flatMap input) :=
    Multiset.coe_eq_coe.mp h.2.2
  have select := bal.filterMap entry
  have no_entry (ws : List (Row S E R L (Fin n))) :
      (ws.flatMap sends).filterMap entry = [] := by
    induction ws with
    | nil => rfl
    | cons w ws ih =>
      simp [List.filterMap_append, ih, sends, List.filterMap_map, Function.comp_def, entry]
  have inputs (ws : List (Row S E R L (Fin n))) :
      ((ws.map Sum.inr).flatMap input).filterMap entry = [] := by
    induction ws with
    | nil => rfl
    | cons w ws ih => simp only [List.map_cons, List.flatMap_cons, input, List.cons_append, List.nil_append, List.filterMap_cons, entry, ih]
  have both (bs : List (Claim S R × Fin n)) :
      ((bs.map Sum.inl).flatMap (output p)).filterMap entry = [] ∧
      ((bs.map Sum.inl).flatMap (input (E := E) (L := L))).filterMap entry = bs.map Prod.fst := by
    induction bs with
    | nil => exact ⟨rfl,rfl⟩
    | cons x xs ih => simp only [List.map_cons, List.flatMap_cons, input, output, List.cons_append, List.nil_append, List.filterMap_cons, entry, ih]; trivial
  have sent : ((ws.map Sum.inr).flatMap (output p)).filterMap entry = [] := by
    rw [List.flatMap_map]
    exact no_entry ws
  simp only [List.flatMap_append, List.filterMap_append, both, sent, inputs,
    List.filterMap_cons, List.filterMap_nil, entry,
    List.append_nil] at select
  have rest : (ps.map Msg.service).filterMap (entry (S := S) (L := L) (n := n)) = [] := by
    simp [List.filterMap_map, Function.comp_def, entry]
  rw [rest] at select
  have eq : bs.map Prod.fst = [q] := List.perm_singleton.mp select.symm
  cases bs with
  | nil => contradiction
  | cons x xs =>
    obtain ⟨a,b⟩ := x
    simp at eq
    exact ⟨b, by simp [eq]⟩

private theorem channels (a b : List (Ticket S L (Fin n))) (r s : List (Packet E R)) :
    (↑(a.map Msg.control : List (Msg S E R L n)) + ↑(r.map Msg.service : List (Msg S E R L n)) : Multiset (Msg S E R L n)) =
      ↑(b.map Msg.control : List (Msg S E R L n)) + ↑(s.map Msg.service : List (Msg S E R L n)) ↔ a.Perm b ∧ r.Perm s := by
  rw [Multiset.coe_add, Multiset.coe_add, Multiset.coe_eq_coe]
  constructor
  · intro h
    let ctl : Msg S E R L n → Option (Ticket S L (Fin n))
      | .control x => some x
      | _ => none
    let pkt : Msg S E R L n → Option (Packet E R)
      | .service x => some x
      | _ => none
    constructor
    · simpa [List.filterMap_append, List.filterMap_map, Function.comp_def, ctl]
        using h.filterMap ctl
    · simpa [List.filterMap_append, List.filterMap_map, Function.comp_def, pkt]
        using h.filterMap pkt
  · rintro ⟨hab, hrs⟩
    exact (hab.map _).append (hrs.map _)

private theorem separate (ws : List (Row S E R L (Fin n))) :
    (↑(ws.flatMap sends) : Multiset (Msg S E R L n)) =
      ↑((ws.flatMap fun w => Spine.outs (following w)).map Msg.control : List (Msg S E R L n)) +
      ↑((ws.flatMap payload).map Msg.service : List (Msg S E R L n)) := by
  induction ws with
  | nil => simp
  | cons w ws ih =>
    simp only [List.flatMap_cons, sends, List.map_append, ← Multiset.coe_add, ih]
    ac_rfl

private theorem singleton {A : Type} (x : A) (xs : List A) :
    (↑(x :: xs) : Multiset A) = {x} + ↑xs := (Multiset.coe_add [x] xs).symm

private theorem connection (t : Fin n) (ws : List (Row S E R L (Fin n))) :
    let xs := Sum.inl (q,t) :: ws.map Sum.inr
    ({Msg.entry q} + ↑(xs.flatMap (output p)) : Multiset (Msg S E R L n)) =
      ↑(Msg.start q :: ps.map Msg.service : List (Msg S E R L n)) + ↑(xs.flatMap input) ↔
      Spine.balanced ports ⟨q.input,p.layout,t,0,0⟩ ws ∧ (ws.flatMap payload).Perm ps := by
  let root : Ticket S L (Fin n) := ⟨q.input,p.layout,t,0,0⟩
  have outputs : (ws.map Sum.inr).flatMap (output p) = ws.flatMap sends := by
    rw [List.flatMap_map]; rfl
  have inputs (zs : List (Row S E R L (Fin n))) :
      (zs.map Sum.inr).flatMap input = (zs.map receipt).map Msg.control := by
    induction zs with
    | nil => rfl
    | cons w zs ih => simp only [List.map_cons, List.flatMap_cons, input, List.cons_append,
        List.nil_append, ih]
  change _ ↔ (root :: ws.flatMap (fun w => Spine.outs (following w))).Perm
    (ws.map receipt) ∧ (ws.flatMap payload).Perm ps
  rw [← channels]
  simp only [List.flatMap_cons, outputs, inputs, output, input, List.cons_append,
    List.nil_append, List.map_cons, singleton, separate]
  let u : Msg S E R L n := .entry q
  let v : Msg S E R L n := .start q
  conv => rhs; rw [← add_right_inj ({u} + {v} : Multiset (Msg S E R L n))]
  simp only [u, v, root]
  constructor
  · intro eq
    convert eq using 1 <;> ac_rfl
  · intro eq
    convert eq using 1 <;> ac_rfl

private theorem capacity (first : Fin n) (ws : List (Row S E R L (Fin n))) :
    (∀ i, ((Sum.inl (q,first) :: ws.map Sum.inr).map index).count i ≤ bound) ↔
      within bound ws := by
  let keys := ws.map fun w => w.visit.tag
  have eq : ((Sum.inl (q,first) :: ws.map Sum.inr).map index) = 0 :: keys.map Fin.succ := by
    simp [keys, Function.comp_def, index]
  have zero : (0 :: keys.map Fin.succ).count 0 = 1 := by
    have absent : (0 : Fin (n+1)) ∉ keys.map Fin.succ := by simp
    simp [List.count_eq_zero_of_not_mem absent]
  have succ (i : Fin n) : (0 :: keys.map Fin.succ).count i.succ = keys.count i := by
    rw [List.count_cons, List.count_map_of_injective _ _ (Fin.succ_injective n)]
    simp [Ne.symm (Fin.succ_ne_zero i)]
  rw [eq]
  constructor
  · intro h
    exact ⟨zero ▸ h 0, fun tag => (succ tag).symm.le.trans (h tag.succ)⟩
  · rintro ⟨h, k⟩ i
    cases i using Fin.cases with
    | zero => exact zero.le.trans h
    | succ i => exact (succ i).le.trans (k i)

theorem project : ProjectionLaw p := by
  intro q ps bound
  rw [(view p).flatten]
  constructor
  · rintro ⟨xs, ok⟩
    obtain ⟨bs, ws, perm⟩ := partition xs
    have h := permute p perm ok
    obtain ⟨t, rfl⟩ := boot_count p _ _ h
    obtain ⟨valid, counts, bal⟩ := h
    refine ⟨t, ws, (capacity (q := q) _ _).mp counts, ?_,
      (connection p (q := q) (ps := ps) t ws).mp bal⟩
    intro w hw
    exact valid (.inr w) (by simp [hw])
  · rintro ⟨t, ws, counts, valid, ctl, pkts⟩
    refine ⟨Sum.inl (q,t) :: ws.map Sum.inr, ?_,
      (capacity (q := q) t ws).mpr counts, (connection p (q := q) t ws).mpr ⟨ctl, pkts⟩⟩
    intro x hx
    rcases List.mem_cons.mp hx with rfl | hx
    · exact True.intro
    · obtain ⟨w, hw, rfl⟩ := List.mem_map.mp hx
      exact valid _ hw

end Projection
end ZkEvm.Integration
