import ZkEvm.EVM.Fixed.Execution

/-! The only wires between the two tables are a control endpoint pair
and declarations. All proof obligations are inside the linked network. -/
set_option autoImplicit false
namespace ZkEvm.EVM.Fixed
open Scalar Roots Lowering

private theorem inputs {events : List Action} :
    events.flatMap controller.consume = (allRows events).flatMap packets := by
  simp only [controller, allRows, List.flatMap_assoc]
  rfl

private theorem outputs (events : List Action) (sorted : Sorted (allRows events))
    (stmt : Statement) (cursor : Cursor) :
    (Sum.inr (endpoints stmt cursor) :: events.flatMap controller.produce).Perm
      (OpenClient.inputs (boundary _ sorted) (endpoints stmt cursor)) := by
  rw [OpenClient.inputs, entries, Tagged.tag]
  simp only [allRows, List.map_flatMap, controller, List.map_cons, List.map_nil]
  exact (List.perm_append_singleton _ _).symm

private theorem permute {pre : Precompiles} {left right}
    (perm : List.Perm left right) (accepted : (client pre).accepts left []) :
    (client pre).accepts right [] := by
  obtain ⟨visits, valid, consumed, produced, balanced⟩ := accepted
  exact ⟨visits, valid, consumed.trans perm, produced, balanced⟩

private theorem scalar_iff (pre : Precompiles) (stmt : Statement)
    (boundary : Boundary) (cursor : Cursor) :
    (client pre).accepts (OpenClient.inputs boundary (endpoints stmt cursor)) [] ↔
      ∃ steps, Trace pre.devices boundary (Scalar.root stmt.input.message)
        stmt.claim.result cursor steps := by
  rw [endpoints, client_iff]
  exact ⟨fun ⟨steps, ran, covered, _⟩ => ⟨steps, ran, covered⟩,
    fun ⟨steps, ran, covered⟩ => ⟨steps, ran, covered, allFit pre.devices ran⟩⟩

theorem linked_iff (pre : Precompiles) (stmt : Statement) (data : List Fact) :
    (compiled pre).accepts (Tagged.tag [stmt] data) [] ↔
      ∃ witness, Execution pre stmt data witness := by
  rw [compiled, Network.link_iff]
  simp only [Chain.correct]
  constructor
  · rintro ⟨wires, ⟨initial, last, endpoint, events, bound, ran, consumed, produced⟩, accepted⟩
    obtain ⟨rfl, finished, ⟨segment, finalRoot⟩, cursor, rfl⟩ := bound
    obtain ⟨_, next, reads, updates⟩ := project ran
    have sorted := next.1
    rw [finished] at reads
    have ports := produced.symm.trans (outputs events sorted stmt cursor)
    obtain ⟨steps, trace⟩ := (scalar_iff pre stmt _ cursor).mp (permute ports accepted)
    rw [inputs] at consumed
    exact ⟨⟨events, last.ledger, cursor, segment, steps⟩,
      reads, updates, finalRoot, consumed, sorted, trace⟩
  · rintro ⟨witness, checked⟩
    obtain ⟨key, ran⟩ := schedule checked.reads checked.updates checked.sorted
      (cursor := none) (by simp)
    refine ⟨_, ⟨first stmt, ⟨stmt, key, .idle, witness.last⟩, _, witness.events,
      ⟨rfl, rfl, ⟨_, checked.finalRoot⟩, witness.cursor, rfl⟩,
      ran, ?_, outputs _ checked.sorted stmt witness.cursor⟩, ?_⟩
    · rw [inputs]; exact checked.publicFields
    · exact (scalar_iff ..).mpr ⟨_, checked.trace⟩

theorem ports (pre : Precompiles) :
    (compiled pre).count = 25 ∧ ∀ tag, (compiled pre).sends tag ≤ 16 ∧
      (compiled pre).receives tag ≤ 16 := by
  refine ⟨rfl, ?_⟩
  dsimp [compiled, client, writer, Network.link, OpenClient.compile, Inline.compile,
    PublicMemory.layout, OpenClient.table, OpenClient.arity, Chain.table]
  decide

theorem rollback {pre stmt data witness}
    (ran : Execution pre stmt data witness) (failed : stmt.claim.result.status ≠ .success) :
    stmt.claim.finalRoot = stmt.input.initialRoot := by
  have checked := ran.committed
  have skipped : commit stmt.input.initialRoot stmt.claim.result witness.rows =
      pure stmt.input.initialRoot := by
    generalize eq : stmt.claim.result = result at failed ⊢
    rcases result with ⟨_ | _ | _, _, _⟩ <;> first | rfl | exact (failed rfl).elim
  rw [skipped] at checked
  exact checked.pure_eq

end ZkEvm.EVM.Fixed
