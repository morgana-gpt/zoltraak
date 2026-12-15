import ZkEvm.EVM.Roots.Cache

/-! The executable authenticated boundary realizes the relational one
for every collision-free finite dictionary. -/
set_option autoImplicit false
namespace ZkEvm.EVM.Roots
open Scalar

variable {hash : Hash} {evidence : List Bytes} {A B : Type} {tx : Transaction}

private theorem Checked.split {first : Proof A} {next : A → Proof B} {result}
    (checked : Checked hash evidence (first >>= next) result) :
    ∃ value, Checked hash evidence first value ∧ Checked hash evidence (next value) result := by
  obtain ⟨events, ran, valid⟩ := checked
  obtain ⟨value, left, right, rfl, head, tail⟩ := (Script.local_bind ..).mp ran
  obtain ⟨a, b⟩ := List.forall_mem_append.mp valid
  exact ⟨value, ⟨left, head, a⟩, ⟨right, tail, b⟩⟩

private theorem single (unique : ¬Collision hash evidence) : ¬Clash hash evidence evidence :=
  fun clash => unique clash

private theorem Database.complete {program : Proof A} {output}
    (db : Database hash evidence) (run : Checked hash evidence program output)
    (unique : ¬Collision hash evidence) :
    db.run program = some ⟨output, run⟩ := by
  have success := verify_complete run unique
  unfold verify at success
  rw [← db.correct] at success
  unfold Database.run
  split
  · rename_i failed; rw [failed] at success; contradiction
  · rename_i found; rw [found] at success; cases success; rfl

private theorem Memo.complete {K : Type} [BEq K] [Hashable K] [LawfulBEq K]
    {read : K → Proof A} {key value} (db : Database hash evidence)
    (memo : Memo hash evidence read) (run : Checked hash evidence (read key) value)
    (unique : ¬Collision hash evidence) :
    ∃ updated, memo.get db key = some (⟨value, run⟩, updated) := by
  unfold Memo.get
  split
  · rename_i found
    have equal := Checked.agree (memo.sound _ _ found) run (single unique)
    cases equal
    exact ⟨_, rfl⟩
  · simp only [db.complete run unique]
    exact ⟨_, rfl⟩

private theorem Cache.complete (db : Database hash evidence) (cache : Cache hash tx evidence)
    {request : Demand} {value} (run : Checked hash evidence (request.read hash tx) value)
    (unique : ¬Collision hash evidence) :
    ∃ updated, cache.resolve db request = some (⟨value, run⟩, updated) := by
  cases request with
  | immediate =>
    cases run.pure_eq
    exact ⟨_, rfl⟩
  | cardinality =>
    unfold Cache.resolve
    simp only [db.complete run unique]
    exact ⟨_, rfl⟩
  | image id project =>
    obtain ⟨code, found, equal⟩ := Checked.split (first := openImage hash tx id)
      (next := fun image => pure (project image)) run
    obtain ⟨_, hit⟩ := cache.images.complete db found unique
    cases equal.pure_eq
    simp only [Cache.resolve, hit]
    exact ⟨_, rfl⟩
  | account owner project =>
    obtain ⟨account, found, equal⟩ := Checked.split (first := openAccount hash tx.initialRoot owner)
      (next := fun data => pure (project data)) run
    obtain ⟨_, hit⟩ := cache.accounts.complete db found unique
    cases equal.pure_eq
    simp only [Cache.resolve, hit]
    exact ⟨_, rfl⟩
  | slot owner key project =>
    obtain ⟨account, found, more⟩ := Checked.split (first := openAccount hash tx.initialRoot owner)
      (next := fun data => do return project (← openSlot hash (baseRoot hash data) key)) run
    obtain ⟨slot, opened, equal⟩ := Checked.split (first := openSlot hash (baseRoot hash account) key)
      (next := fun data => pure (project data)) more
    obtain ⟨_, accountHit⟩ := cache.accounts.complete db found unique
    obtain ⟨_, slotHit⟩ := cache.slots.complete (key := (baseRoot hash account, key)) db opened unique
    cases equal.pure_eq
    simp only [Cache.resolve, accountHit, Option.bind_eq_bind, Option.bind, slotHit]
    exact ⟨_, rfl⟩

private theorem initial_complete (db : Database hash evidence) (cache : Cache hash tx evidence)
    {setup initial keys}
    (valid : ∀ key ∈ keys, Checked hash evidence (openCell hash tx setup key) (initial key))
    (unique : ¬Collision hash evidence) :
    checkInitial db setup initial cache keys = some ⟨valid⟩ := by
  induction keys generalizing cache with
  | nil => rfl
  | cons key rest shorter =>
    obtain ⟨head, tail⟩ := List.forall_mem_cons.mp valid
    obtain ⟨updated, hit⟩ := cache.complete db (request := demand hash tx setup key) head unique
    rw [checkInitial, hit]
    simp [shorter updated tail]

theorem authenticate_complete {claim : Claim} {witness : Witness} (valid : Links hash tx claim witness)
    (unique : ¬Collision hash witness.evidence) :
    ∃ checked, authenticate hash tx witness.evidence witness.boundary claim.result witness.cursor =
      some checked ∧ checked.setup = witness.setup ∧ checked.finalRoot = claim.finalRoot := by
  let db : Database hash witness.evidence := ⟨oracle hash witness.evidence, rfl⟩
  unfold authenticate
  dsimp only
  rw [db.complete valid.entry unique]
  simp only [Option.bind_eq_bind, Option.bind]
  rw [initial_complete db _ valid.cells unique, db.complete valid.exit unique]
  exact ⟨_, rfl, rfl, rfl⟩

end ZkEvm.EVM.Roots
