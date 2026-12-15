import ZkEvm.EVM.Backend.Trace

/-! Forward values between commands of one dispatch. Only an initial
read before the first write and the final write use memory ports. -/
set_option autoImplicit false
namespace ZkEvm.EVM.Backend.Cache

abbrev Cells := KV.Map Bank Payload

def needs (bank : Bank) : List Access → Bool
  | [] => false
  | .read key _ :: rest | .exchange key _ _ :: rest => if bank = key then true else needs bank rest
  | .write key _ :: rest => if bank = key then false else needs bank rest

def dirty (bank : Bank) : List Access → Bool
  | [] => false
  | .read _ _ :: rest => dirty bank rest
  | .write key _ :: rest | .exchange key _ _ :: rest => if bank = key then true else dirty bank rest

def overlay (base updated : Cells) (changed : Bank → Bool) : Cells :=
  fun bank => if changed bank then updated bank else base bank

theorem unchanged (key : Bank) {initial finalMap : Cells} {ops : List Access} :
    Run KV.step initial ops finalMap → dirty key ops ≠ true → finalMap key = initial key := by
  intro run
  induction run with
  | nil => intros; rfl
  | @cons initial op middle rest finalMap head _ ih =>
    cases op with
    | read => obtain ⟨_, rfl⟩ := head; exact ih
    | write target data | exchange target _ data =>
      rw [KV.step] at head
      first | obtain ⟨_, rfl⟩ := head | subst middle
      by_cases equal : key = target
      · simp [dirty, equal]
      · simp only [dirty, ite_eq_right equal]
        exact fun h => (ih h).trans (KV.other _ _ _ _ equal)

theorem replay {before after : Cells} {ops : List Access} (localRun : Run KV.step before ops after)
    (actual : Cells) (agree : ∀ bank, needs bank ops → actual bank = before bank) :
    Run KV.step actual ops (overlay actual after (fun bank => dirty bank ops)) := by
  induction localRun generalizing actual with
  | nil =>
    simp [dirty]
    exact .nil _
  | @cons before access middle rest after first tail smaller =>
    cases access with
    | read key value =>
      obtain ⟨reply, rfl⟩ := first
      refine .cons ⟨(agree key (by simp [needs])).trans reply, rfl⟩ (smaller actual ?_)
      intro bank used
      exact agree bank (by simp [needs, used])
    | write key value | exchange key _ value =>
      rw [KV.step] at first
      first | obtain ⟨reply, rfl⟩ := first | subst middle
      have same : overlay actual after (fun bank => if bank = key then true else dirty bank rest) =
          overlay (KV.put actual key value) after (fun bank => dirty bank rest) := by
        funext bank
        by_cases eq : bank = key
        · subst bank
          by_cases written : dirty key rest = true
          · simp [overlay, written]
          · simp [overlay, written, unchanged key tail written]
        · simp [overlay, eq, KV.other _ _ _ _ eq]
      simp only [dirty]
      rw [same]
      refine .cons (t := KV.put actual key value) ?_ (smaller _ ?_)
      · first | rfl | exact ⟨(agree key (by simp [needs])).trans reply, rfl⟩
      intro bank used
      by_cases eq : bank = key
      · simp [eq]
      · simp [KV.other _ _ _ _ eq, agree bank (by simp [needs, eq, used])]

def reads (before : Cells) (banks : List Bank) : List Access :=
  banks.map fun bank => .read bank (before bank)

def writes (after : Cells) (banks : List Bank) : List Access :=
  banks.map fun bank => .write bank (after bank)

theorem read_iff (before actual middle : Cells) (banks : List Bank) :
    Run KV.step actual (reads before banks) middle ↔
    (∀ bank ∈ banks, actual bank = before bank) ∧ middle = actual := by
  induction banks with
  | nil =>
    constructor
    · intro run; cases run; simp
    · rintro ⟨_, rfl⟩; exact .nil _
  | cons bank rest smaller =>
    constructor
    · intro run
      cases run with
      | cons first tail =>
        obtain ⟨reply, rfl⟩ := first
        obtain ⟨agree, rfl⟩ := smaller.mp tail
        exact ⟨by simp [reply]; exact agree, rfl⟩
    · rintro ⟨agree, rfl⟩
      exact .cons ⟨agree bank (by simp), rfl⟩ (smaller.mpr ⟨fun b h => agree b (by simp [h]), rfl⟩)

theorem write_iff (after actual finalMap : Cells) (banks : List Bank) :
    Run KV.step actual (writes after banks) finalMap ↔
    finalMap = overlay actual after (fun bank => decide (bank ∈ banks)) := by
  induction banks generalizing actual with
  | nil =>
    simp
    constructor
    · intro run; cases run; rfl
    · rintro rfl; exact .nil _
  | cons bank rest smaller =>
    have eq : overlay actual after (fun b => decide (b ∈ bank :: rest)) =
        overlay (KV.put actual bank (after bank)) after (fun b => decide (b ∈ rest)) := by
      funext b
      by_cases same : b = bank
      · simp [same, overlay]
      · simp [overlay, same, KV.other _ _ _ _ same]
    rw [eq, ← smaller]
    constructor
    · intro run
      cases run with
      | cons head tail =>
        change _ = KV.put actual bank (after bank) at head
        rw [← head]; exact tail
    · exact fun run => .cons rfl run

def inputs (ops : List Access) := keys.filter (fun bank => needs bank ops)
def outputs (ops : List Access) := keys.filter (fun bank => dirty bank ops)

def Pack (ops ports : List Access) : Prop :=
  ∃ before after, Run KV.step before ops after ∧
    ports = reads before (inputs ops) ++ writes after (outputs ops)

theorem width {ops ports} (packed : Pack ops ports) : ports.length ≤ 2 * keys.length := by
  obtain ⟨before, after, _, rfl⟩ := packed
  simp only [reads, writes, List.length_append, List.length_map, Nat.two_mul]
  exact Nat.add_le_add (List.length_filter_le ..) (List.length_filter_le ..)

private theorem updated (ops : List Access) :
    (fun bank => decide (bank ∈ outputs ops)) = (fun bank => dirty bank ops) := by
  funext bank
  simp [outputs, present]

theorem sound {ops ports} (packed : Pack ops ports) {actual finalMap : Cells}
    (accesses : Run KV.step actual ports finalMap) : Run KV.step actual ops finalMap := by
  obtain ⟨before, after, localRun, rfl⟩ := packed
  obtain ⟨middle, head, tail⟩ := Run.splitAt (reads before (inputs ops))
    (writes after (outputs ops)) accesses
  obtain ⟨agree, rfl⟩ := (read_iff ..).mp head
  rw [write_iff, updated] at tail
  rw [tail]
  exact replay localRun _ fun bank used => agree bank (by simp [inputs, present, used])

theorem complete {ops} {before after : Cells} (accesses : Run KV.step before ops after) :
    ∃ ports, Pack ops ports ∧ Run KV.step before ports after := by
  refine ⟨_, ⟨before, after, accesses, rfl⟩,
    ((read_iff before before before (inputs ops)).mpr ⟨fun _ _ => rfl, rfl⟩).append ?_⟩
  rw [write_iff, updated]
  funext bank
  unfold overlay
  split
  · rfl
  · exact unchanged bank accesses (by assumption)

end ZkEvm.EVM.Backend.Cache
