import ZkEvm.EVM.Scalar.Cells

set_option autoImplicit false
namespace ZkEvm.EVM.Scalar

def imageSlice (image : Image) : Slice := ⟨.code image.id, 0, image.size⟩

def view (source : Source) : M Slice := do
  let frame := (← get).active
  match source with
  | .memory range => return ⟨.ram frame.id, range.offset, range.size⟩
  | .calldata => readSlice (.calldata frame.id)
  | .returnData => readSlice (.output frame.id)
  | .activeCode => return imageSlice frame.image
  | .code id => return imageSlice ⟨id, (← info id).size⟩
  | .empty => return {}

def block (devices : Devices) (region : Region) (index : Nat) : M Word := do
  match region with
  | .native id => return devices.output id index
  | _ => readWord (.block region index)

def window (devices : Devices) (source : Slice) (index : Nat) (size := 32) : M Word := do
  let count := min (min 32 size) (source.size - index)
  if count == 0 then return 0
  let offset := source.offset + index
  let pos := offset / 32
  let shift := 8 * (offset % 32)
  let first ← block devices source.region pos
  if offset % 32 + count ≤ 32 then return leading (first <<< shift) count
  let second ← block devices source.region (pos + 1)
  return leading ((first <<< shift) ||| (second >>> (256 - shift))) count

def merge (cell : Cell) (mask value : Word) : M Unit := do
  if mask == ~~~(0 : Word) then write cell (.word value)
  else write cell (.word (((← readWord cell) &&& ~~~mask) ||| (value &&& mask)))

def storeWord (offset : Nat) (value : Word) (single : Bool) : M Unit := do
  let ram := Region.ram (← get).active.id
  let index := offset / 32
  let shift := 8 * (offset % 32)
  let data := if single then value <<< 248 else value
  let mask := leading (~~~0) (if single then 1 else 32)
  merge (.block ram index) (mask >>> shift) (data >>> shift)
  if !single && shift != 0 then
    merge (.block ram (index + 1)) (mask <<< (256 - shift)) (data <<< (256 - shift))

structure Copy where
  source : Slice
  index : Nat
  target : Region
  destination : Nat
  size : Nat
  remaining : Nat
  backwards : Bool

def copyPlan (source : Slice) (index : Nat) (target : Region) (destination size : Nat) : Copy :=
  let start := source.offset + index
  let reverse := source.region == target && start < destination && destination < start + size
  let blocks := if size == 0 then 0 else wordsFor (destination % 32 + size)
  ⟨source, index, target, destination, size, blocks, reverse⟩

/-- One destination word per iteration. Partial endpoints preserve untouched bytes. -/
def copyOne (devices : Devices) (plan : Copy) : M Unit := do
  let first := plan.destination / 32
  let stop := wordsFor (plan.destination + plan.size)
  let position := if plan.backwards then first + plan.remaining - 1 else stop - plan.remaining
  let start := max (32 * position) plan.destination
  let count := min (32 * (position + 1)) (plan.destination + plan.size) - start
  let shift := 8 * (start % 32)
  let value ← window devices plan.source (plan.index + (start - plan.destination)) count
  merge (.block plan.target position) (leading (~~~0) count >>> shift) (value >>> shift)

def fetch (offset : Nat) : M UInt8 := do
  let image := (← get).active.image
  if offset ≥ image.size then return 0
  let opcodes ← readWord (.starts image.id (offset / 32))
  return UInt8.ofNat (opcodes >>> (8 * (31 - offset % 32))).toNat

/-- The PUSH countdown crosses word boundaries. Immediate bytes become
STOP in the instruction index and remain intact in the data word. -/
def scan (value : Word) (skip : Nat) : Word × Nat := Id.run do
  let mut remaining := skip
  let mut indexed : Word := 0
  for index in [:32] do
    let shift := 8 * (31 - index)
    if remaining == 0 then
      let opcode := value >>> shift &&& 255
      indexed := indexed ||| (opcode <<< shift)
      remaining := pushWidth opcode.toNat
    else remaining := remaining - 1
  return (indexed, remaining)

structure Stream where
  source : Slice
  offset : Nat
  sponge : Keccak.State := {}
  handle : Nat := 0

def stream (source : Slice) : Stream := {source, offset := 0}

def absorb (state : Stream) (value : Word) : Stream :=
  {state with offset := state.offset + 32
              sponge := Keccak.absorb state.sponge value (state.source.size - state.offset)}

def nativeAbsorb (devices : Devices) (state : Stream) (value : Word) : Stream :=
  {state with offset := state.offset + 32, handle := devices.absorb state.handle value}

def scanOne (devices : Devices) (id skip : Nat) (state : Stream) : M (Nat × Stream) := do
  let value ← window devices state.source state.offset
  let (indexed, remaining) := scan value skip
  write (.block (.code id) (state.offset / 32)) (.word value)
  write (.starts id (state.offset / 32)) (.word indexed)
  return (remaining, absorb state value)

def finishImage (id : Nat) (state : Stream) : M Unit := do
  let mut delegate := none
  if state.source.size == 23 then
    let first ← readWord (.block (.code id) 0)
    if first >>> 232 == 0xef0100 then delegate := some (address (first >>> 72))
  write (.metadata id) (.code ⟨state.source.size, Keccak.finish state.sponge, delegate⟩)

end ZkEvm.EVM.Scalar
