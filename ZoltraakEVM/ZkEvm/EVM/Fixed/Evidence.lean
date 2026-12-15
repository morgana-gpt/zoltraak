import ZkEvm.EVM.Fixed.Controller

/-! Extract all preimages from a finite run. A clash only needs to
mention bytes from the two actual executions. -/
set_option autoImplicit false
namespace ZkEvm.EVM.Fixed
open Scalar Roots

def preimage : List Action → Bytes
  | .feed _ chunk :: tail => chunk.bytes ++ preimage tail
  | _ => []

def images : List Action → List Bytes
  | [] => []
  | action :: tail =>
    action.segment.nodes ++ (match action with
      | .beginImage .. => [preimage tail]
      | _ => []) ++ images tail

def Opened (tx : Input) (evidence : List Bytes) (row : Row) : Prop :=
  (∀ source, sourceOf row.1 = some source → ImageRead tx evidence source row) ∧
  (∀ owner, countOf row.1 = some owner → CountRead tx evidence owner row.2.1) ∧
  (sourceOf row.1 = none → countOf row.1 = none → contextDefault row.1 = none →
    Checked K evidence (opening tx.initialRoot row.1) row.2.1)

def Openings (tx : Input) (evidence : List Bytes) (rows : List Row) : Prop :=
  ∀ row ∈ rows, Opened tx evidence row

private def Suffix (tx : Input) (evidence : List Bytes) (events : List Action) : Mode → Prop
  | .idle => Openings tx evidence (allRows events)
  | .scan s => ∃ front tail, allRows events = front ++ tail ∧
      Scanned tx s (preimage events) front ∧ Openings tx evidence tail
  | .counting owner s => ∃ n tail, allRows events = countRow owner n :: tail ∧
      Counted evidence s.val n ∧ Openings tx evidence tail

variable {tx : Input} {evidence : List Bytes}

private theorem suffix {start events last} (ran : Run (Read tx) start events last)
    (ends : last = .idle) (sorted : Sorted (allRows events))
    (included : ∀ bytes ∈ images events, bytes ∈ evidence) :
    Suffix tx evidence events start := by
  induction ran with
  | nil => subst ends; exact fun _ mem => (List.not_mem_nil mem).elim
  | @cons start action next events last head tail shorter =>
    have nodes : ∀ bytes ∈ action.segment.nodes, bytes ∈ evidence :=
      fun bytes mem => included bytes (by simp [images, mem])
    rw [show allRows (action :: events) = action.rows ++ allRows events from rfl] at sorted
    have more := shorter ends (List.pairwise_append.mp sorted).2.1
      (fun bytes mem => included bytes (by simp [images, mem]))
    cases head with
    | @plain row segment src count checked =>
      change Openings tx evidence (row :: allRows events)
      intro r present
      rcases List.mem_cons.mp present with rfl | has
      · exact ⟨by simp [src], by simp [count],
          fun _ _ plain => widen (Segment.valid (checked plain)) nodes⟩
      · exact more r has
    | @beginImage source size allowed =>
      obtain ⟨front, rest, eq, scanned, later⟩ := more
      change Openings tx evidence (allRows events)
      change Sorted (allRows events) at sorted
      rw [eq] at sorted ⊢
      unfold Openings
      refine List.forall_mem_append.mpr ⟨?_, later⟩
      intro row mem
      obtain ⟨src, _, count, _⟩ := scanned.classified allowed row mem
      refine ⟨?_, by simp [count], by simp [src]⟩
      intro other key
      obtain rfl := Option.some.inj (src.symm.trans key)
      exact ⟨size, preimage events, front, allowed, included _ (by simp [images]),
        scanned, (List.pairwise_append.mp sorted).1, mem⟩
    | @feed s chunk accepted =>
      obtain ⟨front, rest, eq, scanned, later⟩ := more
      refine ⟨s.words chunk ++ front, rest, ?_, .step accepted scanned, later⟩
      change s.words chunk ++ allRows events = _
      rw [eq, List.append_assoc]
    | @finishImage s done bound =>
      exact ⟨s.metadata, allRows events, rfl, .finish done bound, more⟩
    | @beginCount owner segment s checked =>
      obtain ⟨n, rest, eq, counted, later⟩ := more
      change Openings tx evidence (allRows events)
      rw [eq]
      intro row mem
      rcases List.mem_cons.mp mem with rfl | has
      · refine ⟨by simp [countRow, immutable, sourceOf], ?_, by simp [countRow, immutable, countOf]⟩
        intro other key
        obtain rfl := Option.some.inj (show some owner = some other from key)
        exact ⟨_, n, widen (Segment.valid checked) nodes, counted, rfl⟩
      · exact later row has
    | walk pending checked =>
      obtain ⟨n, rest, eq, counted, later⟩ := more
      exact ⟨n, rest, eq, .step pending (widen (Segment.valid checked) nodes) counted, later⟩
    | endCount done => exact ⟨_, _, rfl, .finish done, more⟩

theorem openings {events} (ran : Run (Read tx) .idle events .idle)
    (sorted : Sorted (allRows events)) (included : ∀ bytes ∈ images events, bytes ∈ evidence) :
    Openings tx evidence (allRows events) := suffix ran rfl sorted included

theorem agree {left right a b} (one : Sorted left) (two : Sorted right)
    (same : (left.flatMap packets).Perm (right.flatMap packets))
    (opened : Openings tx a left) (opened' : Openings tx b right) (clean : ¬Clash K a b) :
    ∀ key ∈ (boundary left one).keys, key ∈ (boundary right two).keys →
      (boundary left one).initial key = (boundary right two).initial key := by
  intro key first second
  obtain ⟨row, mem, rfl⟩ := List.mem_map.mp first
  obtain ⟨other, has, eq⟩ := List.mem_map.mp second
  change (readPair row.1 left).1 = (readPair row.1 right).1
  rw [fields one mem, ← eq, fields two has]
  obtain ⟨image, count, plain⟩ := opened row mem
  obtain ⟨image', count', plain'⟩ := opened' other has
  cases src : sourceOf row.1 with
  | some source =>
    exact (image _ src).agree (image' _ (by rw [eq, src])) eq.symm clean
  | none =>
    cases owner : countOf row.1 with
    | some key => exact CountRead.agree (count _ owner) (count' _ (by rw [eq, owner])) clean
    | none =>
      by_cases publicKey : contextDefault row.1 = none
      · have checked := plain' (by rw [eq, src]) (by rw [eq, owner]) (by rw [eq, publicKey])
        rw [eq] at checked
        exact Checked.agree (plain src owner publicKey) checked clean
      · exact public_agree one two same mem has eq.symm publicKey

end ZkEvm.EVM.Fixed
