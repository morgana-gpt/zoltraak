import ZkEvm.MemoryBus

/-! A visit needs exactly one pair of memory ports per distinct key.
Intermediate values never leave the visit. -/
set_option autoImplicit false
namespace ZkEvm.MemoryBus
open KV
variable {K V : Type} [DecidableEq K] {ops ports : List (Op K V)}
  {before after actual last : Map K V}

theorem preserve (left : Run KV.step before ops after) (right : Run KV.step actual ops last)
    (cell : K) (agree : before cell = actual cell) : after cell = last cell := by
  induction left generalizing actual with
  | nil => cases right; exact agree
  | cons first _ smaller =>
    cases right with
    | cons head tail =>
      apply smaller tail
      rw [((kvStep ..).mp first).2, ((kvStep ..).mp head).2]
      simp [put, agree]

theorem transplant (ran : Run KV.step before ops after) (other : Map K V)
    (agree : ∀ op ∈ ops, other (key op) = before (key op)) :
    ∃ updated, Run KV.step other ops updated := by
  induction ran generalizing other with
  | nil => exact ⟨_, .nil _⟩
  | @cons start op next rest finish head _ shorter =>
    obtain ⟨valid, rfl⟩ := (kvStep ..).mp head
    obtain ⟨same, later⟩ := List.forall_mem_cons.mp agree
    obtain ⟨_, tail⟩ := shorter (put other (key op) (value op))
      (fun access present => by simp [put, later access present])
    exact ⟨_, .cons ((kvStep ..).mpr ⟨same.symm ▸ valid, rfl⟩) tail⟩

def exchanges (start finish : Map K V) (keys : List K) : List (Op K V) :=
  keys.map fun k => .exchange k (start k) (finish k)

theorem exchanges_iff (start finish : Map K V) {keys : List K} (unique : keys.Nodup) :
    Run KV.step actual (exchanges start finish keys) last ↔
    (∀ k ∈ keys, actual k = start k ∧ last k = finish k) ∧
      ∀ k ∉ keys, last k = actual k := by
  induction keys generalizing actual with
  | nil =>
    constructor
    · intro run; cases run; simp
    · rintro ⟨_, same⟩
      rw [show last = actual from funext fun k => same k (by simp)]
      exact .nil _
  | cons k rest smaller =>
    obtain ⟨fresh, nodup⟩ := List.nodup_cons.mp unique
    constructor
    · intro run
      cases run with
      | cons first tail =>
        obtain ⟨eq, rfl⟩ := first
        obtain ⟨agree, stable⟩ := (smaller nodup).mp tail
        refine ⟨List.forall_mem_cons.mpr ⟨⟨eq, by simpa using stable k fresh⟩, ?_⟩, ?_⟩
        · intro other mem
          have diff : other ≠ k := by intro same; exact fresh (same ▸ mem)
          simpa [put, diff] using agree other mem
        · intro other absent
          simp only [List.mem_cons, not_or] at absent
          simpa [put, absent.1] using stable other absent.2
    · rintro ⟨agree, stable⟩
      obtain ⟨⟨first, finalValue⟩, later⟩ := List.forall_mem_cons.mp agree
      refine .cons (t := put actual k (finish k)) ⟨first, rfl⟩ ((smaller nodup).mpr ⟨?_, ?_⟩)
      · intro other mem
        have diff : other ≠ k := by intro same; exact fresh (same ▸ mem)
        simpa [put, diff] using later other mem
      · intro other absent
        by_cases same : other = k
        · simp [same, finalValue]
        · simpa [put, same] using stable other (by simp [same, absent])

/-- The two maps only witness the local execution. Their restrictions
to the touched keys are entirely determined by the ports. -/
def Pack (ops ports : List (Op K V)) : Prop :=
  ∃ start finish, Run KV.step start ops finish ∧
    ports = exchanges start finish (touched ops)

theorem Pack.exact_width (compact : Pack ops ports) : ports.length = (touched ops).length := by
  obtain ⟨_, _, _, rfl⟩ := compact
  simp [exchanges]

theorem Pack.width (compact : Pack ops ports) : ports.length ≤ ops.length := by
  rw [compact.exact_width]
  clear compact
  induction ops with
  | nil => exact Nat.le_refl _
  | cons op ops shorter =>
    simp only [touched]
    split <;> simp only [List.length_cons] <;> omega

theorem Pack.coverage (compact : Pack ops ports) (allowed : K → Prop) :
    (∀ op ∈ ports, allowed (key op)) ↔ ∀ op ∈ ops, allowed (key op) := by
  obtain ⟨_, _, _, rfl⟩ := compact
  simp [exchanges, key, touched_exact]

theorem Pack.sound (compact : Pack ops ports) (run : Run KV.step actual ports last) :
    Run KV.step actual ops last := by
  obtain ⟨start, finish, localRun, rfl⟩ := compact
  obtain ⟨agree, stable⟩ := (exchanges_iff _ _ (touched_unique ops)).mp run
  obtain ⟨updated, replay⟩ := transplant localRun actual
    (fun op present => (agree _ ((touched_exact ..).mpr ⟨op, present, rfl⟩)).1)
  have equal : last = updated := by
    funext k
    by_cases mem : k ∈ touched ops
    · exact (agree k mem).2.trans (preserve replay localRun k (agree k mem).1).symm
    · exact (stable k mem).trans (((sparse ..).mp replay).1 k mem).symm
  exact equal.symm ▸ replay

theorem Pack.complete (run : Run KV.step before ops after) :
    ∃ ports, Pack ops ports ∧ Run KV.step before ports after :=
  ⟨_, ⟨before, after, run, rfl⟩, (exchanges_iff before after (touched_unique ops)).mpr
    ⟨fun _ _ => ⟨rfl, rfl⟩, ((sparse ..).mp run).1⟩⟩

end ZkEvm.MemoryBus
