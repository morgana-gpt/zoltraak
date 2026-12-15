import ZkEvm.EVM.Fixed.Public

/-! A code stream emits raw and masked words in pairs. The only retained
data are the push countdown, the sponge and the first word for delegation.
Calldata uses the same machine with one emitted word per step. -/
set_option autoImplicit false
namespace ZkEvm.EVM.Fixed
open Scalar Roots

def Source.digest (tx : Input) : Source → Word
  | .calldata => tx.dataHash
  | .code id =>
    if id == initCodeId then tx.dataHash else if id == 0 then K [] else word (id - 1)

def Source.allowed (tx : Input) (size : Nat) : Source → Prop
  | .calldata => tx.message.creation = false ∧ size = tx.message.size
  | .code id => id ≤ initCodeId ∧
      (if id = initCodeId then tx.message.creation = true ∧ size = tx.message.size
       else if id = 0 then size = 0
       else 0 < size ∧ word (id - 1) ≠ K [])

structure Chunk where
  bytes : Bytes
  bound : bytes.length ≤ 32

structure Scan where
  source : Source
  size : Nat
  offset : Nat := 0
  skip : Nat := 0
  first : Word := 0
  sponge : Keccak.State := {}

def Scan.start (source : Source) (size : Nat) : Scan := {source, size}

def Scan.accepts (s : Scan) (chunk : Chunk) : Prop :=
  s.offset < s.size ∧ chunk.bytes.length = min 32 (s.size - s.offset)

def Chunk.word (chunk : Chunk) :=
  decode chunk.bytes <<< (8 * (32 - chunk.bytes.length))

def immutable (key : Cell) (value : Value) : Row := (key, value, value)

def Scan.words (s : Scan) (chunk : Chunk) : List Row :=
  let index := s.offset / 32
  match s.source with
  | .calldata => [immutable (.block (.input 0) index) (.word chunk.word)]
  | .code id => [immutable (.block (.code id) index) (.word chunk.word),
      immutable (.starts id index) (.word (Scalar.scan chunk.word s.skip).1)]

def Scan.next (s : Scan) (chunk : Chunk) : Scan :=
  {s with offset := s.offset + chunk.bytes.length
          first := if s.offset == 0 then chunk.word else s.first
          skip := match s.source with
            | .calldata => 0
            | .code _ => (Scalar.scan chunk.word s.skip).2
          sponge := chunk.bytes.foldl Keccak.feed s.sponge}

def Scan.metadata (s : Scan) : List Row :=
  match s.source with
  | .calldata => []
  | .code id =>
    let delegate := if s.size == 23 && s.first >>> 232 == 0xef0100
      then some (address (s.first >>> 72)) else none
    [immutable (.metadata id) (.code ⟨s.size, Keccak.finish s.sponge, delegate⟩)]

/-- The preimage and row list are observations of a run, never tickets. -/
inductive Scanned (tx : Input) : Scan → Bytes → List Row → Prop
  | finish {s} : s.offset = s.size → Keccak.finish s.sponge = s.source.digest tx →
      Scanned tx s [] s.metadata
  | step {s chunk rest rows} : s.accepts chunk → Scanned tx (s.next chunk) rest rows →
      Scanned tx s (chunk.bytes ++ rest) (s.words chunk ++ rows)

namespace Scanned
variable {tx : Input} {s : Scan} {bytes : Bytes} {rows : List Row}

theorem digest (ran : Scanned tx s bytes rows) :
    s.offset + bytes.length = s.size ∧
    Keccak.finish (bytes.foldl Keccak.feed s.sponge) = s.source.digest tx := by
  induction ran with
  | finish done bound => exact ⟨by simpa, bound⟩
  | @step s chunk rest rows valid _ shorter =>
    rw [List.length_append, List.foldl_append, ← Nat.add_assoc]
    exact shorter

theorem unique (ran : Scanned tx s bytes rows) {other} (also : Scanned tx s bytes other) :
    rows = other := by
  induction ran generalizing other with
  | @finish s done bound =>
    generalize eq : ([] : Bytes) = bs at also
    cases also with
    | finish => rfl
    | step accepted _ => exact (Nat.ne_of_lt accepted.1 done).elim
  | @step s chunk rest rows accepted _ smaller =>
    generalize eq : (chunk.bytes ++ rest) = bs at also
    cases also with
    | finish done _ => exact (Nat.ne_of_lt accepted.1 done).elim
    | @step _ next tail more fits later =>
      have sizes : chunk.bytes.length = next.bytes.length := accepted.2.trans fits.2.symm
      obtain ⟨front, rfl⟩ := List.append_inj eq sizes
      have equal : chunk = next := by cases chunk; cases next; cases front; rfl
      subst next
      rw [smaller later]

theorem classified (ran : Scanned tx s bytes rows)
    (allowed : s.source.allowed tx s.size) :
    ∀ row ∈ rows, sourceOf row.1 = some s.source ∧ contextDefault row.1 = none ∧
      countOf row.1 = none ∧ row.2.1 = row.2.2 := by
  induction ran with
  | @finish s _ _ =>
    cases src : s.source with
    | calldata => simp [Scan.metadata, src]
    | code id =>
      rw [src] at allowed
      simp [Scan.metadata, src, immutable, sourceOf, contextDefault, countOf, allowed.1]
  | @step s chunk rest rows valid _ shorter =>
    refine List.forall_mem_append.mpr ⟨?_, shorter allowed⟩
    cases src : s.source with
    | calldata => simp [Scan.words, src, immutable, sourceOf, contextDefault, countOf]
    | code id =>
      rw [src] at allowed
      simp [Scan.words, src, immutable, sourceOf, contextDefault, countOf, allowed.1]

end Scanned

def ImageRead (tx : Input) (evidence : List Bytes) (source : Source) (row : Row) : Prop :=
  ∃ size data rows, source.allowed tx size ∧ data ∈ evidence ∧
    Scanned tx (Scan.start source size) data rows ∧ Sorted rows ∧ row ∈ rows

theorem ImageRead.agree {tx source row other left right}
    (first : ImageRead tx left source row) (second : ImageRead tx right source other)
    (key : row.1 = other.1) (clean : ¬ Clash K left right) : row.2.1 = other.2.1 := by
  obtain ⟨size, data, rows, _, present, scanned, sorted, mem⟩ := first
  obtain ⟨size', data', rows', _, present', scanned', _, mem'⟩ := second
  obtain ⟨len, digest⟩ := scanned.digest
  obtain ⟨len', digest'⟩ := scanned'.digest
  have same : data = data' := Classical.byContradiction fun neq =>
    clean ⟨_, present, _, present', neq, digest.trans digest'.symm⟩
  subst data'
  have eq : size = size' := len.symm.trans len'
  subst size'
  obtain rfl := scanned.unique scanned'
  have found := fields sorted mem
  rw [key, fields sorted mem'] at found
  exact congrArg Prod.fst found.symm

end ZkEvm.EVM.Fixed
