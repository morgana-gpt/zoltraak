import ZkEvm.EVM.Memory

/-! Ethereum Keccak-256. One feed consumes at most 32 bytes, so at most
one rate boundary occurs per word. Finalization always uses one extra
permutation, including for an exact multiple of 136 bytes. -/
set_option autoImplicit false
namespace ZkEvm.EVM.Keccak

abbrev Lanes := Vector UInt64 25

private def lane (x y : Nat) : Fin 25 := ⟨x % 5 + 5 * (y % 5), by omega⟩

private def rotate (v : UInt64) (n : Nat) :=
  (v <<< n.toUInt64) ||| (v >>> (64 - n).toUInt64)

private def rotations : Vector Nat 25 :=
  #v[0,1,62,28,27, 36,44,6,55,20, 3,10,43,25,39, 41,45,15,21,8, 18,2,61,56,14]

private def constants : Vector UInt64 24 :=
  #v[0x0000000000000001, 0x0000000000008082, 0x800000000000808a, 0x8000000080008000,
     0x000000000000808b, 0x0000000080000001, 0x8000000080008081, 0x8000000000008009,
     0x000000000000008a, 0x0000000000000088, 0x0000000080008009, 0x000000008000000a,
     0x000000008000808b, 0x800000000000008b, 0x8000000000008089, 0x8000000000008003,
     0x8000000000008002, 0x8000000000000080, 0x000000000000800a, 0x800000008000000a,
     0x8000000080008081, 0x8000000000008080, 0x0000000080000001, 0x8000000080008008]

def round (a : Lanes) (constant : UInt64) : Lanes :=
  let c : Vector UInt64 5 := Vector.ofFn fun x =>
    a[lane x 0] ^^^ a[lane x 1] ^^^ a[lane x 2] ^^^ a[lane x 3] ^^^ a[lane x 4]
  let d : Vector UInt64 5 := Vector.ofFn fun x =>
    c[(x.val + 4) % 5] ^^^ rotate c[(x.val + 1) % 5] 1
  let b : Lanes := Vector.ofFn fun dest =>
    let x := dest.val % 5
    let y := dest.val / 5
    let source := lane (x + 3 * y) x
    rotate (a[source] ^^^ d[source.val % 5]) rotations[source]
  Vector.ofFn fun index =>
    let x := index.val % 5
    let y := index.val / 5
    b[index] ^^^ (~~~b[lane (x+1) y] &&& b[lane (x+2) y]) ^^^
      (if index.val == 0 then constant else 0)

def permute (a : Lanes) := constants.foldl round a

structure State where
  lanes : Lanes := Vector.replicate 25 0
  offset : Fin 136 := 0

private def mix (a : Lanes) (offset : Fin 136) (byte : UInt8) : Lanes :=
  let i : Fin 25 := ⟨offset.val / 8, by omega⟩
  a.set i.val (a[i] ^^^ (byte.toUInt64 <<< (8 * (offset.val % 8)).toUInt64)) i.isLt

def feed (s : State) (byte : UInt8) : State :=
  let a := mix s.lanes s.offset byte
  if room : s.offset.val + 1 < 136 then ⟨a, ⟨_, room⟩⟩ else ⟨permute a, 0⟩

def finish (s : State) : Word :=
  let a := permute (mix (mix s.lanes s.offset 1) 135 0x80)
  decode ((List.range 32).map fun offset =>
    (a[lane (offset / 8) 0] >>> (8 * (offset % 8)).toUInt64).toUInt8)

def hash (data : Bytes) : Word := finish (data.foldl feed {})

def absorb (s : State) (data : Word) (remaining : Nat) : State :=
  ((encode 32 data.toNat).take remaining).foldl feed s

def chunk (input : View) (s : State) (index : Nat) :=
  absorb s (input.window (32 * index)) (input.size - 32 * index)

theorem chunks (input : View) (indices : List Nat) (s : State) :
    indices.foldl (chunk input) s =
      (indices.flatMap fun index =>
        (encode 32 (input.window (32 * index)).toNat).take (input.size - 32 * index)).foldl feed s := by
  induction indices generalizing s with
  | nil => rfl
  | cons _ _ shorter =>
    rw [List.foldl_cons, List.flatMap_cons, List.foldl_append, shorter]; rfl

theorem stream (input : View) :
    finish ((List.range (wordsFor input.size)).foldl (chunk input) {}) = hash input.bytes := by
  rw [chunks]; rfl

end ZkEvm.EVM.Keccak
