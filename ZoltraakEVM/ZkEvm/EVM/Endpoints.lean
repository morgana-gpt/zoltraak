import ZkEvm.EVM
import ZkEvm.ReadAgreement

/-! Compact public claims. A storage implementation supplies the authenticated
opening relation and the digest of the observable output, including return data. -/
set_option autoImplicit false
namespace ZkEvm.EVM
open Lowering

/-- A valid code pool binds each id to its digest and each reverse lookup
to the actual bytes. Hash collisions do not imply byte equality. -/
structure CodeBook.Valid (book : CodeBook) (crypto : Primitives) : Prop where
  empty : book.empty = ⟨.load [], crypto.keccak [], none⟩
  zero : book.images[0]? = none
  cached : ∀ id, (book.get id).digest = crypto.keccak (book.get id).code.bytes ∧
    (book.get id).delegate = delegation (book.get id).code.bytes
  reverse : ∀ bytes id, book.ids[bytes]? = some id →
    id ≤ book.images.size ∧ (book.get id).code.bytes.toArray = bytes
  bounded : ∀ id, book.images.contains id → id ≤ book.images.size

theorem CodeBook.init_valid (crypto : Primitives) : (CodeBook.init crypto).Valid crypto := by
  constructor
  · rfl
  · rfl
  · intro id; exact ⟨rfl, rfl⟩
  · simp [init]
  · simp [init]

theorem CodeBook.intern_valid {book : CodeBook} {crypto : Primitives}
    (valid : book.Valid crypto) (bytes : Bytes) :
    let (id, next) := book.intern crypto bytes
    next.Valid crypto ∧ (next.get id).code.bytes = bytes := by
  unfold intern
  simp only [Id.run, pure, Pure.pure]
  split
  next empty =>
    have noBytes := List.isEmpty_iff.mp empty
    exact ⟨valid, by simp [get, Std.TreeMap.getD_eq_getD_getElem?, valid.zero, valid.empty, noBytes, LoadedCode.load]⟩
  split
  next id found =>
    have equal := (valid.reverse _ _ found).2
    exact ⟨valid, by simpa using congrArg Array.toList equal⟩
  next missing =>
    let fresh := book.images.size + 1
    let image : CodeImage := ⟨.load bytes, crypto.keccak bytes, delegation bytes⟩
    let next : CodeBook :=
      {book with images := book.images.insert fresh image, ids := book.ids.insert bytes.toArray fresh}
    change next.Valid crypto ∧ (next.get fresh).code.bytes = bytes
    have absent : ¬book.images.contains fresh := fun present =>
      Nat.not_succ_le_self _ (valid.bounded fresh present)
    have size : next.images.size = fresh := by
      simp only [next, Std.TreeMap.size_insert, ite_eq_right absent]
      rfl
    have lookup (id : CodeId) : next.get id = if fresh = id then image else book.get id := by
      simp [next, get, Std.TreeMap.getD_eq_getD_getElem?, Std.TreeMap.getElem?_insert]
      split <;> rfl
    refine ⟨⟨valid.empty, ?_, ?_, ?_, ?_⟩, by rw [lookup, ite_eq_left rfl]; rfl⟩
    · simp [next, Std.TreeMap.getElem?_insert, fresh, valid.zero]
    · intro id
      rw [lookup]
      split
      · exact ⟨rfl, rfl⟩
      · exact valid.cached id
    · intro key id hit
      simp only [next, Std.HashMap.getElem?_insert, beq_iff_eq] at hit
      rw [size, lookup]
      split at hit
      · simp_all [image, LoadedCode.load]
      · obtain ⟨bound, same⟩ := valid.reverse _ _ hit
        have diff : fresh ≠ id := Nat.ne_of_gt (Nat.lt_succ_of_le bound)
        rw [ite_eq_right diff]
        exact ⟨Nat.le_succ_of_le bound, same⟩
    · intro id present
      rw [size]
      simp [next, Std.TreeMap.contains_insert] at present
      rcases present with rfl | old
      · exact Nat.le_refl _
      · exact Nat.le_succ_of_le (valid.bounded _ old)

def Input.Indexed (input : Input) (crypto : Primitives) : Prop :=
  let existsId := fun id => id = 0 ∨ input.codes.images.contains id
  input.codes.Valid crypto ∧ existsId input.context.code ∧
    ∀ world ∈ [input.original, input.checkpoint.world, input.live.world],
      ∀ account ∈ world.values, existsId account.code

/-- An input root covers the complete initialized message, including its code
pool and environment. An opening lists the preimages used by its proof. -/
structure Endpoints (crypto : Primitives) where
  opens : Word → List Bytes → Input → Prop
  indexed : ∀ root evidence input, opens root evidence input → input.Indexed crypto
  binding : ∀ root left right first second,
    opens root left first → opens root right second →
    first = second ∨ ReadAgreement.Collision crypto.keccak (left ++ right)
  output : Store → Word

namespace Endpoints
variable {crypto : Primitives} (scheme : Endpoints crypto)

abbrev Claim := Judgment Hot Result Word

def protocol (entry : Hot) : Protocol (Driver.Message Command Reply Word) where
  domain messages := ∃ history roots, messages.Perm (Bus.canonical history roots)
  accepts messages := ∃ history roots, messages.Perm (Bus.canonical history roots) ∧
    ∃ evidence input finalState, scheme.opens roots.1 evidence input ∧ input.entry = entry ∧
      scheme.output finalState = roots.2 ∧
      Run (Run (Script.step (Driver.handler (handle crypto)))) input.store history finalState

def program (entry : Hot) :
    IR4 Claim (scheme.protocol entry) (Driver.Ticket Hot Result) where
  table := (driver crypto).table Word
  shape claim messages accepts := by
    obtain ⟨history, _, order⟩ := ((driver crypto).table_iff claim messages).mp accepts
    exact ⟨history, _, order⟩

def accepts (claim : Claim) : Prop := (scheme.program claim.argument).accepts claim

theorem accepts_iff (claim : Claim) :
    scheme.accepts claim ↔
      ∃ evidence input finalState, scheme.opens claim.initial evidence input ∧
        input.entry = claim.argument ∧ scheme.output finalState = claim.finalState ∧
        Accepts crypto input claim.result finalState := by
  constructor
  · rintro ⟨messages, emits, _, _, order, evidence, input, finalState, opened, entry, digest, run⟩
    obtain ⟨history, localRun, numbering⟩ := ((driver crypto).table_iff claim messages).mp emits
    obtain ⟨rfl, rfl⟩ := Bus.packet_unique (numbering.symm.trans order)
    rw [← entry] at localRun
    exact ⟨evidence, input, finalState, opened, entry, digest, _,
      ((driver crypto).table_iff _ _).mpr ⟨_, localRun, .refl _⟩,
      history, (input.store, finalState), .refl _, run⟩
  · rintro ⟨evidence, input, finalState, opened, entry, digest,
      messages, emits, _, _, order, run⟩
    obtain ⟨history, localRun, numbering⟩ := ((driver crypto).table_iff _ messages).mp emits
    obtain ⟨rfl, rfl⟩ := Bus.packet_unique (numbering.symm.trans order)
    change (driver crypto).Local (.inl input.entry) history claim.result at localRun
    rw [entry] at localRun
    exact ⟨_, ((driver crypto).table_iff claim _).mpr ⟨_, localRun, .refl _⟩,
      history, (claim.initial, claim.finalState), .refl _, evidence, input, finalState,
      opened, entry, digest, run⟩

theorem collision_or_determinism {first second : Claim}
    (same : first.initial = second.initial)
    (left : scheme.accepts first) (right : scheme.accepts second) :
    (first.result = second.result ∧ first.finalState = second.finalState) ∨
    ∃ leftProof rightProof firstInput secondInput,
      scheme.opens first.initial leftProof firstInput ∧
      scheme.opens first.initial rightProof secondInput ∧
      ReadAgreement.Collision crypto.keccak (leftProof ++ rightProof) := by
  obtain ⟨leftProof, firstInput, _, leftOpen, _, leftDigest, leftRun⟩ :=
    (scheme.accepts_iff _).mp left
  obtain ⟨rightProof, secondInput, _, rightOpen, _, rightDigest, rightRun⟩ :=
    (scheme.accepts_iff _).mp right
  rw [← same] at rightOpen
  rcases scheme.binding _ _ _ _ _ leftOpen rightOpen with rfl | collision
  · obtain ⟨result, rfl⟩ := deterministic leftRun rightRun
    exact .inl ⟨result, leftDigest.symm.trans rightDigest⟩
  · exact .inr ⟨_, _, _, _, leftOpen, rightOpen, collision⟩

end Endpoints
end ZkEvm.EVM
