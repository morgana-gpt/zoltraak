import ZkEvm.EVM.Code

set_option autoImplicit false
namespace ZkEvm.EVM

abbrev Word := BitVec 256
abbrev Address := BitVec 160

def word (value : Nat) : Word := .ofNat 256 value
def address (value : Word) : Address := value.truncate 160
def encode (width value : Nat) : Bytes :=
  (List.range width).reverse.map fun index => UInt8.ofNat (value >>> (8 * index))
def decode (bytes : Bytes) : Word :=
  bytes.foldl (fun value byte => value <<< 8 ||| word byte.toNat) 0

def wordsFor (size : Nat) : Nat := (size + 31) / 32
abbrev Memory := Std.TreeMap Nat Word

/-- Keep the leading bytes of a big-endian word. -/
def leading (value : Word) (size : Nat) : Word :=
  let bits := 8 * (32 - size)
  (value >>> bits) <<< bits

namespace Memory

def window (memory : Memory) (offset : Nat) : Word :=
  let index := offset / 32
  let shift := 8 * (offset % 32)
  let first := memory.getD index 0
  if shift == 0 then first
  else (first <<< shift) ||| (memory.getD (index + 1) 0 >>> (256 - shift))

/-- Write the first min(size, 32) bytes. At most two aligned cells change. -/
def write (memory : Memory) (offset : Nat) (value : Word) (size : Nat := 32) : Memory :=
  let index := offset / 32
  let shift := 8 * (offset % 32)
  let put := fun (cells : Memory) (position : Nat) (mask data : Word) =>
    cells.insert position ((cells.getD position 0 &&& ~~~mask) ||| (data &&& mask))
  let mask := leading (~~~0) size
  let first := put memory index (mask >>> shift) (value >>> shift)
  if offset % 32 + min 32 size ≤ 32 then first
  else put first (index + 1) (mask <<< (256 - shift)) (value <<< (256 - shift))

end Memory

/-- Backings are private to the resource manager. A persistent memory root
keeps exactly the version that was visible on creating the view. -/
inductive Backing where
  | ram (cells : Memory)
  | blob (bytes : Array UInt8)
  | code (image : LoadedCode)

structure View where
  backing : Backing := .blob #[]
  offset : Nat := 0
  size : Nat := 0
  deriving Inhabited

namespace View

def blob (bytes : Array UInt8) : View := ⟨.blob bytes, 0, bytes.size⟩
def code (image : LoadedCode) : View := ⟨.code image, 0, image.entries.size⟩
def freeze (memory : Memory) (offset size : Nat) : View :=
  if size == 0 then {} else ⟨.ram memory, offset, size⟩

def window (view : View) (index : Nat) : Word :=
  let count := min 32 (view.size - index)
  if count == 0 then 0 else
  let offset := view.offset + index
  match view.backing with
  | .ram cells => leading (Memory.window cells offset) count
  | .blob bytes =>
    decode ((List.range count).map fun i => bytes[offset + i]?.getD 0) <<< (8 * (32 - count))
  | .code image => decode (image.slice offset count) <<< (8 * (32 - count))

def copy (source : View) (index : Nat) (memory : Memory) (destination size : Nat) : Memory := Id.run do
  let mut cells := memory
  for chunk in [:wordsFor size] do
    let pos := 32 * chunk
    cells := Memory.write cells (destination + pos) (source.window (index + pos)) (size - pos)
  return cells

/-- Only byte-oriented backends and external consumers need a byte list. -/
def bytes (view : View) : Bytes :=
  (List.range (wordsFor view.size)).flatMap fun chunk =>
    (encode 32 (view.window (32 * chunk)).toNat).take (view.size - 32 * chunk)

theorem frozen_window (memory : Memory) (offset size index : Nat) :
    (freeze memory offset size).window index =
      leading (Memory.window memory (offset + index)) (min 32 (size - index)) := by
  by_cases outside : size ≤ index
  · have zero : size - index = 0 := by omega
    have cleared : ∀ value, leading value 0 = 0 := by
      intro value
      unfold leading
      bv_decide
    by_cases empty : size = 0 <;> simp [window, freeze, empty, zero, cleared]
  · have positive : min 32 (size - index) ≠ 0 := by omega
    simp [freeze, window, show size ≠ 0 by omega, positive]

end View
end ZkEvm.EVM
