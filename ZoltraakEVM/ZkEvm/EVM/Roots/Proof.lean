import ZkEvm.EVM.Roots.Codec
import ZkEvm.ReadAgreement

/-! Every nondeterministic answer in the authenticated state algorithm is
a byte string with a specified digest. The two proofs may share no cache. -/
set_option autoImplicit false
namespace ZkEvm.EVM.Roots

abbrev Reply (_digest : Word) := Bytes
abbrev Proof := Script.Code Reply
abbrev Collision := @ReadAgreement.Collision Bytes Word

/-- The differing replies must come from opposite witnesses. -/
def Clash (hash : Hash) (left right : List Bytes) : Prop :=
  ∃ a ∈ left, ∃ b ∈ right, a ≠ b ∧ hash a = hash b

theorem Clash.collision {hash left right} (clash : Clash hash left right) :
    Collision hash (left ++ right) := by
  obtain ⟨a, first, b, second, different, equal⟩ := clash
  exact ⟨a, List.mem_append_left _ first, b, List.mem_append_right _ second, different, equal⟩

def request (digest : Word) : Proof Bytes := Script.request digest

def requireSome {A : Type} : Option A → Proof A
  | some value => pure value
  | none => .reject

def check (ok : Bool) : Proof Unit := if ok then pure () else .reject

def Checked {A : Type} (hash : Hash) (evidence : List Bytes) (program : Proof A) (output : A) : Prop :=
  ∃ events, Script.Local program output events ∧
    ∀ event ∈ events, event.2 ∈ evidence ∧ hash event.2 = event.1

theorem Checked.agree {A : Type} {hash : Hash} {left right : List Bytes}
    {program : Proof A} {first second : A}
    (one : Checked hash left program first) (two : Checked hash right program second)
    (clean : ¬Clash hash left right) : first = second := by
  obtain ⟨events, ran, checked⟩ := one
  obtain ⟨other, ran', checked'⟩ := two
  apply (ReadAgreement.given_reads ran ran' ?_).1
  intro digest a b ha hb
  obtain ⟨member, hashed⟩ := checked ⟨digest, a⟩ ha
  obtain ⟨member', hashed'⟩ := checked' ⟨digest, b⟩ hb
  exact Classical.byContradiction fun distinct => clean
    ⟨a, member, b, member',
      distinct, hashed.trans hashed'.symm⟩

/-- An executable witness can index the distinct supplied preimages once
and reuse them for any number of account, code and slot requests. -/
def index (hash : Hash) (evidence : List Bytes) : Std.HashMap Word Bytes :=
  evidence.foldr (fun data table => table.insert (hash data) data) {}

theorem indexed {hash : Hash} {evidence : List Bytes} {query : Word} {data : Bytes}
    (found : (index hash evidence)[query]? = some data) :
    data ∈ evidence ∧ hash data = query := by
  induction evidence with
  | nil => simp [index] at found
  | cons item rest shorter =>
    rw [show index hash (item :: rest) = (index hash rest).insert (hash item) item from rfl,
      Std.HashMap.getElem?_insert] at found
    split at found
    · rename_i eq
      cases found
      exact ⟨.head _, eq_of_beq eq⟩
    · exact ⟨.tail _ (shorter found).1, (shorter found).2⟩

def oracle (hash : Hash) (evidence : List Bytes) : Script.Handler Reply Unit :=
  let db := index hash evidence
  fun query _ => db[query]?.map (·, ())

def verify {A : Type} (hash : Hash) (evidence : List Bytes) (program : Proof A) : Option A :=
  (Script.run (oracle hash evidence) () program).map Prod.fst

theorem verify_sound {A : Type} {hash : Hash} {evidence : List Bytes} {program : Proof A} {output}
    (accepted : verify hash evidence program = some output) : Checked hash evidence program output := by
  obtain ⟨⟨_, state, events⟩, ran, rfl⟩ := Option.map_eq_some_iff.mp accepted
  obtain ⟨checked, trace⟩ := (Script.coupled ..).mp ran
  refine ⟨events, checked, ?_⟩
  clear checked ran accepted
  generalize initial : () = start at trace
  clear initial
  induction trace with
  | nil => simp
  | @cons _ first _ rest _ head _ shorter =>
    refine List.forall_mem_cons.mpr ⟨?_, shorter⟩
    obtain ⟨data, found, equal⟩ := Option.map_eq_some_iff.mp head
    have same : data = first.2 := congrArg Prod.fst equal
    rw [← same]
    exact indexed found

private theorem lookup_index {hash : Hash} {data : Bytes} {evidence : List Bytes}
    (member : data ∈ evidence) (unique : ¬ Collision hash evidence) :
    (index hash evidence)[hash data]? = some data := by
  induction evidence with
  | nil => contradiction
  | cons item rest shorter =>
    rw [show index hash (item :: rest) = (index hash rest).insert (hash item) item from rfl,
      Std.HashMap.getElem?_insert]
    split
    · rename_i same
      have equal : item = data := Classical.byContradiction fun different =>
        unique ⟨item, .head _, data, member, different, eq_of_beq same⟩
      rw [equal]
    · rename_i different
      rcases List.mem_cons.mp member with rfl | later
      · simp at different
      apply shorter later
      rintro ⟨x, hx, y, hy, ne, eq⟩
      exact unique ⟨x, .tail _ hx, y, .tail _ hy, ne, eq⟩

/-- The dictionary implements every checked opening unless it contains
a concrete collision. No such premise is needed for soundness. -/
theorem verify_complete {A : Type} {hash : Hash} {evidence : List Bytes} {program : Proof A} {output}
    (checked : Checked hash evidence program output) (unique : ¬ Collision hash evidence) :
    verify hash evidence program = some output := by
  obtain ⟨events, localRun, valid⟩ := checked
  suffices Script.run (oracle hash evidence) () program = some (output, (), events) by
    simp [verify, this]
  induction localRun with
  | pure => rfl
  | @ask digest next answer result rest _ smaller =>
    obtain ⟨⟨member, equal⟩, later⟩ := List.forall_mem_cons.mp valid
    have request : oracle hash evidence digest () = some (answer, ()) := by
      change hash answer = digest at equal
      unfold oracle
      rw [← equal]
      simp [lookup_index member unique]
    simp [Script.run, request, smaller later]

end ZkEvm.EVM.Roots
