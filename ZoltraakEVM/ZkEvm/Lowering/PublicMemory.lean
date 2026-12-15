import ZkEvm.Lowering.InlineMemory

/-! One public declaration per key. Worker checks have no access to a
key list. Coverage follows from the strictly decreasing predecessor chain. -/
set_option autoImplicit false
namespace ZkEvm.Lowering.PublicMemory
open MemoryBus
open InlineMemory (Boundary covered)
variable {Key Value : Type}

abbrev Declaration (Key Value : Type) := Key × Value × Value
def entries (boundary : Boundary Key Value) :=
  boundary.keys.map (fun key => (key, boundary.initial key, boundary.finalMap key))

abbrev Message (Key Value : Type) := Declaration Key Value ⊕ (KV.Op Key Value × Nat)
abbrev Site (Key Value : Type) := (Declaration Key Value × Nat) ⊕ MemoryBus.Row Key Value

def message : Site Key Value → Message Key Value
  | .inl (key, _) => .inl key
  | .inr row => .inr (row.op, row.time)

def check : Site Key Value → Prop
  | .inl _ => True
  | .inr row => row.prev < row.time ∧ MemoryBus.valid row.op row.old

def send : Site Key Value → Token Key Value
  | .inl ((key, initial, _), _) => (key, 0, initial)
  | .inr row => giveCell row

def receive : Site Key Value → Token Key Value
  | .inl ((key, _, finalValue), time) => (key, time, finalValue)
  | .inr row => takeCell row

def rule : Inline (Message Key Value) (Token Key Value) where
  Site := Site Key Value
  message := message
  check := check
  send site := [send site]
  receive site := [receive site]
  Auxiliary := Empty
  count := 0
  tag := Empty.elim
  sends := Fin.elim0
  receives := Fin.elim0
  auxiliaryCheck := Empty.elim
  auxiliaryPorts := Empty.elim

variable (boundary : Boundary Key Value)

def canonical (operations : List (KV.Op Key Value)) : List (Message Key Value) :=
  (entries boundary).map Sum.inl ++ (operations.zipIdx 1).map Sum.inr

variable [DecidableEq Key]

private def declarations (keys : List Key) (initial finalMap : KV.Map Key Value) (clock : Key → Nat) :
    List (Site Key Value) :=
  keys.map fun key => .inl ((key, initial key, finalMap key), clock key)

private theorem decodeDeclarations {keys : List Key} (unique : keys.Nodup)
    (initial finalMap : KV.Map Key Value)
    {sites : List (Site Key Value)} (order : sites.map message =
      keys.map fun k => Sum.inl (k, initial k, finalMap k)) :
    ∃ clock, sites = declarations keys initial finalMap clock := by
  induction keys generalizing sites with
  | nil => exact ⟨fun _ => 0, by simpa [declarations] using order⟩
  | cons key keys smaller =>
    rcases sites with _ | ⟨⟨⟨key', start, last⟩, time⟩ | row, rest⟩
    · contradiction
    · simp only [List.map_cons, message, List.cons.injEq, Sum.inl.injEq] at order
      obtain ⟨rfl, rfl, rfl, tail⟩ := by simpa [and_assoc] using order
      obtain ⟨fresh, uniqueTail⟩ := List.nodup_cons.mp unique
      obtain ⟨clock, rfl⟩ := smaller uniqueTail tail
      refine ⟨KV.put clock key' time, ?_⟩
      simp only [declarations, List.map_cons, KV.same, List.cons.injEq, true_and]
      apply List.map_inj_left.mpr
      intro other member
      rw [KV.other _ _ _ _ (by intro equal; exact fresh (equal ▸ member))]
    · simp [message] at order

omit [DecidableEq Key] in
private theorem decodeAccesses {sites : List (Site Key Value)} {time : Nat}
    {operations : List (KV.Op Key Value)}
    (order : sites.map message = (operations.zipIdx time).map Sum.inr)
    (checked : ∀ site ∈ sites, check site) :
    ∃ rows, sites = rows.map Sum.inr ∧ rows.map MemoryBus.Row.op = operations ∧ ordered time rows := by
  induction operations generalizing sites time with
  | nil => exact ⟨[], by simpa using order, rfl, trivial⟩
  | cons operation operations smaller =>
    rcases sites with _ | ⟨declaration | row, rest⟩
    · contradiction
    · cases declaration; simp [message] at order
    · simp only [List.zipIdx_cons, List.map_cons, message, List.cons.injEq, Sum.inr.injEq,
        Prod.mk.injEq] at order
      obtain ⟨⟨rfl, rfl⟩, tail⟩ := order
      obtain ⟨valid, remaining⟩ := List.forall_mem_cons.mp checked
      obtain ⟨rows, rfl, rfl, orderedTail⟩ := smaller tail remaining
      exact ⟨row :: rows, rfl, rfl, rfl, valid.1, valid.2, orderedTail⟩

omit [DecidableEq Key] in
private theorem encodeAccesses {rows : List (MemoryBus.Row Key Value)} {time : Nat}
    (sorted : ordered time rows) :
    (rows.map Sum.inr : List (Site Key Value)).map message =
      ((rows.map MemoryBus.Row.op).zipIdx time).map Sum.inr ∧
    ∀ site ∈ (rows.map Sum.inr : List (Site Key Value)), check site := by
  induction rows generalizing time with
  | nil => simp
  | cons row rows smaller =>
    obtain ⟨rfl, earlier, valid, tail⟩ := sorted
    obtain ⟨equal, checked⟩ := smaller tail
    exact ⟨by simp only [List.map_cons, List.zipIdx_cons, message, equal],
      List.forall_mem_cons.mpr ⟨⟨earlier, valid⟩, checked⟩⟩

private theorem singletonMap {Source Target : Type} (project : Source → Target) (items : List Source) :
    (items.flatMap fun item => [project item]) = items.map project := by
  induction items <;> simp_all

omit [DecidableEq Key] in
private theorem balance (rows : List (MemoryBus.Row Key Value)) (clock : Key → Nat) :
    (rule (Key := Key) (Value := Value)).balanced (declarations boundary.keys boundary.initial boundary.finalMap clock ++ rows.map Sum.inr) [] ↔
    (cells boundary.keys (fun _ => 0) boundary.initial ++ rows.map giveCell).Perm
      (rows.map takeCell ++ cells boundary.keys clock boundary.finalMap) := by
  simp [Inline.balanced, rule, declarations, cells, List.flatMap_map, send, receive,
    singletonMap]
  exact ⟨fun perm => perm.trans List.perm_append_comm, fun perm => perm.trans List.perm_append_comm⟩

private theorem coverage {rows : List (MemoryBus.Row Key Value)} {clock : Key → Nat}
    (prior : ∀ row ∈ rows, row.prev < row.time)
    (balanced : (cells boundary.keys (fun _ => 0) boundary.initial ++ rows.map giveCell).Perm
      (rows.map takeCell ++ cells boundary.keys clock boundary.finalMap)) :
    covered boundary (rows.map MemoryBus.Row.op) := by
  have declared : ∀ fuel : Nat, ∀ row ∈ rows, row.time < fuel → key row.op ∈ boundary.keys := by
    intro fuel
    induction fuel with
    | zero => intros; omega
    | succ fuel smaller =>
      intro row present short
      have found := balanced.mem_iff.mpr (List.mem_append_left _ (List.mem_map_of_mem
        (f := takeCell) present))
      rcases List.mem_append.mp found with initial | previous
      · obtain ⟨k, member, same⟩ := List.mem_map.mp initial
        have eq : k = key row.op := congrArg Prod.fst same
        exact eq ▸ member
      · obtain ⟨parent, member, same⟩ := List.mem_map.mp previous
        have eq : key parent.op = key row.op := congrArg Prod.fst same
        have time : parent.time = row.prev := congrArg (fun token => token.2.1) same
        have less := prior row present
        rw [← eq]
        exact smaller parent member (by omega)
  intro operation occurs
  obtain ⟨row, member, rfl⟩ := List.mem_map.mp occurs
  exact declared _ row member (Nat.lt_succ_self _)

omit [DecidableEq Key] in
private theorem previous {rows : List (MemoryBus.Row Key Value)} {clock : Nat}
    (sorted : ordered clock rows) : ∀ row ∈ rows, row.prev < row.time := by
  induction rows generalizing clock with
  | nil => simp
  | cons first rest smaller =>
    intro row member
    rcases List.mem_cons.mp member with rfl | tail
    · rw [sorted.1]; exact sorted.2.1
    · exact smaller sorted.2.2.2 row tail

theorem canonical_iff (operations : List (KV.Op Key Value)) :
    (rule (Key := Key) (Value := Value)).supports (canonical boundary operations) ↔
      covered boundary operations ∧ Run KV.step boundary.initial operations boundary.finalMap := by
  constructor
  · rintro ⟨sites, helpers, order, checks, _, perm⟩
    have empty : helpers = [] := by cases helpers with
      | nil => rfl
      | cons impossible _ => exact Empty.elim impossible
    subst helpers
    obtain ⟨first, rest, rfl, head, tail⟩ := List.map_eq_append_iff.mp order
    obtain ⟨clock, rfl⟩ := decodeDeclarations boundary.unique boundary.initial boundary.finalMap (by simpa [rule, entries, Function.comp_def] using head)
    obtain ⟨rows, rfl, equal, sorted⟩ := decodeAccesses tail (List.forall_mem_append.mp checks).2
    have matched := (balance boundary ..).mp perm
    have cover := coverage boundary (previous sorted) matched
    rw [equal] at cover
    exact ⟨cover, (MemoryBus.correct _ boundary.unique _ _ _ cover).mpr
      ⟨boundary.unchanged, rows, clock, equal, sorted, matched⟩⟩
  · rintro ⟨cover, ran⟩
    obtain ⟨_, rows, clock, rfl, sorted, perm⟩ :=
      (MemoryBus.correct _ boundary.unique _ _ _ cover).mp ran
    obtain ⟨equal, checked⟩ := encodeAccesses sorted
    refine ⟨declarations boundary.keys boundary.initial boundary.finalMap clock ++ rows.map Sum.inr, [], ?_, ?_, by simp,
      (balance boundary ..).mpr perm⟩
    · change List.map message ((declarations boundary.keys boundary.initial boundary.finalMap clock : List (Site Key Value)) ++ rows.map Sum.inr) = _
      rw [List.map_append, equal]
      simp [canonical, entries, declarations, Function.comp_def, message]
    · change ∀ site ∈ ((declarations boundary.keys boundary.initial boundary.finalMap clock : List (Site Key Value)) ++ rows.map Sum.inr), check site
      intro site member
      rcases List.mem_append.mp member with declared | access
      · obtain ⟨key, _, rfl⟩ := List.mem_map.mp declared
        trivial
      · exact checked site access

variable {Input Private : Type} (client : Network Input (Message Key Value) Private)

/-- The original sends already include the logical messages. Only the
receive side gains a port per access or declared cell. -/
def layout (arity : Fin client.count → Nat)
    (fixed : ∀ visit, client.valid visit →
      (client.ports visit).produce.length = arity (client.tag visit)) :
    (rule (Key := Key) (Value := Value)).Layout client where
  sends := client.sends
  receives tag := client.receives tag + arity tag
  fits := by
    rintro ⟨visit, sites⟩ ⟨valid, order, _⟩
    change List (Site Key Value) at sites
    change client.valid visit at valid
    change sites.map message = (client.ports visit).produce at order
    have arityEq := fixed visit valid
    have sent := valid.2.1
    have received := valid.2.2
    have same := congrArg List.length order
    simp only [List.length_map] at same
    have size (project : Site Key Value → Token Key Value) :
        (sites.flatMap fun site => [project site]).length = sites.length := by rw [singletonMap, List.length_map]
    simp only [rule]
    rw [size send, size receive]
    omega

end ZkEvm.Lowering.PublicMemory
