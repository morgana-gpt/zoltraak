import ZkEvm.Lowering.Inline

/-! Scalar RAM or KV, with no per-access visits. An access and a declaration
each replace one logical message by exactly one sent and one received token. -/
set_option autoImplicit false
namespace ZkEvm.Lowering.InlineMemory
open MemoryBus
variable {Key Value : Type}

structure Boundary (Key Value : Type) where
  keys : List Key
  unique : keys.Nodup
  initial : KV.Map Key Value
  finalMap : KV.Map Key Value
  unchanged : ∀ key, key ∉ keys → finalMap key = initial key

abbrev Message (Key Value : Type) := Key ⊕ (KV.Op Key Value × Nat)
abbrev Site (Key Value : Type) := (Key × Nat) ⊕ MemoryBus.Row Key Value

def message : Site Key Value → Message Key Value
  | .inl (key, _) => .inl key
  | .inr row => .inr (row.op, row.time)

def check : Site Key Value → Prop
  | .inl _ => True
  | .inr row => row.prev < row.time ∧ MemoryBus.valid row.op row.old

variable (boundary : Boundary Key Value)

def send : Site Key Value → Token Key Value
  | .inl (key, _) => (key, 0, boundary.initial key)
  | .inr row => giveCell row

def receive : Site Key Value → Token Key Value
  | .inl (key, time) => (key, time, boundary.finalMap key)
  | .inr row => takeCell row

def rule : Inline (Message Key Value) (Token Key Value) where
  Site := Site Key Value
  message := message
  check := check
  send site := [send boundary site]
  receive site := [receive boundary site]
  Auxiliary := Empty
  count := 0
  tag := Empty.elim
  sends := Fin.elim0
  receives := Fin.elim0
  auxiliaryCheck := Empty.elim
  auxiliaryPorts := Empty.elim

def canonical (operations : List (KV.Op Key Value)) : List (Message Key Value) :=
  boundary.keys.map Sum.inl ++ (operations.zipIdx 1).map Sum.inr

def covered (operations : List (KV.Op Key Value)) :=
  ∀ operation ∈ operations, key operation ∈ boundary.keys

variable [DecidableEq Key]

def protocol : Protocol (Message Key Value) where
  domain messages := ∃ operations, messages.Perm (canonical boundary operations) ∧ covered boundary operations
  accepts messages := ∃ operations, messages.Perm (canonical boundary operations) ∧
    covered boundary operations ∧ Run KV.step boundary.initial operations boundary.finalMap

private def declarations (keys : List Key) (clock : Key → Nat) : List (Site Key Value) :=
  keys.map fun key => .inl (key, clock key)

private theorem decodeDeclarations {keys : List Key} (unique : keys.Nodup)
    {sites : List (Site Key Value)} (order : sites.map message = keys.map Sum.inl) :
    ∃ clock, sites = declarations keys clock := by
  induction keys generalizing sites with
  | nil => exact ⟨fun _ => 0, by simpa [declarations] using order⟩
  | cons key keys smaller =>
    rcases sites with _ | ⟨⟨key', time⟩ | row, rest⟩
    · contradiction
    · simp only [List.map_cons, message, List.cons.injEq, Sum.inl.injEq] at order
      obtain ⟨rfl, tail⟩ := order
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
    (rule boundary).balanced (declarations boundary.keys clock ++ rows.map Sum.inr) [] ↔
    (cells boundary.keys (fun _ => 0) boundary.initial ++ rows.map giveCell).Perm
      (rows.map takeCell ++ cells boundary.keys clock boundary.finalMap) := by
  simp [Inline.balanced, rule, declarations, cells, List.flatMap_map, send, receive,
    singletonMap]
  exact ⟨fun perm => perm.trans List.perm_append_comm, fun perm => perm.trans List.perm_append_comm⟩

theorem canonical_iff (operations : List (KV.Op Key Value)) (cover : covered boundary operations) :
    (rule boundary).supports (canonical boundary operations) ↔
      Run KV.step boundary.initial operations boundary.finalMap := by
  rw [MemoryBus.correct _ boundary.unique _ _ _ cover]
  constructor
  · rintro ⟨sites, helpers, order, checks, _, perm⟩
    have empty : helpers = [] := by cases helpers with
      | nil => rfl
      | cons impossible _ => exact Empty.elim impossible
    subst helpers
    obtain ⟨first, rest, rfl, head, tail⟩ := List.map_eq_append_iff.mp order
    obtain ⟨clock, rfl⟩ := decodeDeclarations boundary.unique head
    obtain ⟨rows, rfl, equal, sorted⟩ := decodeAccesses tail (List.forall_mem_append.mp checks).2
    exact ⟨boundary.unchanged, rows, clock, equal, sorted, (balance boundary ..).mp perm⟩
  · rintro ⟨_, rows, clock, rfl, sorted, perm⟩
    obtain ⟨equal, checked⟩ := encodeAccesses sorted
    refine ⟨declarations boundary.keys clock ++ rows.map Sum.inr, [], ?_, ?_, by simp,
      (balance boundary ..).mpr perm⟩
    · change List.map message ((declarations boundary.keys clock : List (Site Key Value)) ++ rows.map Sum.inr) = _
      rw [List.map_append, equal]
      simp [canonical, declarations, Function.comp_def, message]
    · change ∀ site ∈ ((declarations boundary.keys clock : List (Site Key Value)) ++ rows.map Sum.inr), check site
      intro site member
      rcases List.mem_append.mp member with declared | access
      · obtain ⟨key, _, rfl⟩ := List.mem_map.mp declared
        trivial
      · exact checked site access

theorem correct : (rule boundary).Correct (protocol boundary) := by
  intro messages ordered domain perm
  constructor
  · intro supported
    obtain ⟨operations, canonicalOrder, cover⟩ := domain
    exact ⟨operations, canonicalOrder, cover, (canonical_iff boundary _ cover).mp
      ((rule boundary).reorder (perm.trans canonicalOrder) supported)⟩
  · rintro ⟨operations, canonicalOrder, cover, ran⟩
    exact (rule boundary).reorder (perm.trans canonicalOrder).symm
      ((canonical_iff boundary _ cover).mpr ran)

variable {Input Private : Type} (client : Network Input (Message Key Value) Private)

/-- The original sends already include the logical messages. Only the
receive side gains a port per access or declared cell. -/
def layout (arity : Fin client.count → Nat)
    (fixed : ∀ visit, client.valid visit →
      (client.ports visit).produce.length = arity (client.tag visit)) :
    (rule boundary).Layout client where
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
    rw [size (send boundary), size (receive boundary)]
    omega

/-- Inline scalar accesses preserve any honest visit budget. -/
theorem fits (widths : (rule boundary).Layout client) {inputs : List Input}
    {messages : List (Message Key Value)} {budget : Nat}
    (fitsClient : client.Fits inputs messages budget)
    (accepted : (protocol boundary).accepts messages) :
    ((rule boundary).compile client widths).Fits inputs [] budget := by
  obtain ⟨visits, ⟨valid, consumed, produced, balanced⟩, bound⟩ := fitsClient
  obtain ⟨operations, order, cover, ran⟩ := accepted
  have supported := (rule boundary).reorder (produced.trans order).symm
    ((canonical_iff boundary operations cover).mpr ran)
  obtain ⟨sites, helpers, checks⟩ := supported
  have empty : helpers = [] := by cases helpers with
    | nil => rfl
    | cons impossible _ => exact Empty.elim impossible
  subst helpers
  obtain ⟨rows, original, lowered⟩ :=
    ((rule boundary).realizes_iff client widths inputs visits []).mpr
      ⟨⟨valid, consumed, .refl _, balanced⟩, sites, checks⟩
  refine ⟨_, lowered, ?_⟩
  rw [← original] at bound
  simpa [Tagged.tag] using bound

end ZkEvm.Lowering.InlineMemory
