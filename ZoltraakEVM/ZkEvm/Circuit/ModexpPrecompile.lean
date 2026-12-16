import ZkEvm.Circuit.RootHashPrecompiles

/-! Osaka MODEXP header, operand-cap and exact gas admission. Flags120–122
are private continuations. Modular exponentiation is implemented separately. -/
set_option autoImplicit false
namespace ZkEvm.Circuit
open Std.Tactic.BVDecide

def modexpSelect {width : Nat} (condition : BVExpr 1) (yes no : BVExpr width) : BVExpr width :=
  .bin no .xor (.bin (.bin yes .xor no) .and (.replicate width condition (by omega)))

def modexpNativeControl (gas : PortWord) : Array PortWord :=
  #[constantWord 30,inputWord 0,inputWord 1,inputWord 2,constantWord 5,
    constantWord 0,constantWord 0,gas,constantWord 0,constantWord 0,constantWord 0]

def modexpFailure (clock : PortWord) : Array PortWord :=
  #[constantWord 16,inputWord 0,inputWord 1,clock,constantWord 2,
    constantWord 0,constantWord 0,constantWord 0,constantWord 0]

def modexpComponent (name : String) (inputs : Nat) (ordinary guards : List (BVExpr 64))
    (receives sends : Array (Array PortWord)) (calls : Array CircuitCall := #[]) :
    Except String NamedCircuit := do
  let ⟨_,expression⟩ := packWords (ordinary ++ guards)
  return {
    name := name
    circuit := ← lower (Array.replicate inputs 64) expression,
    receives := receives
    sends := sends
    calls := calls
    zeroOutputs := (Array.range (64*guards.length)).map (· + 64*ordinary.length) }

def modexpMinGasFailure : Except String NamedCircuit := do
  let gas := zeroExtend (.extract 0 32 (scalarInput 3)) 32
  modexpComponent "native_modexp_min_gas_failure" 4
    [add64 (scalarInput 2) (.const 1),gas]
    [carry (scalarInput 2),zeroExtend (.un .not (unsignedLess (.extract 0 32 gas) (.const 500))) 63]
    #[modexpNativeControl (outputWord 1)] #[modexpFailure (outputWord 0)]

/-- Physical29: run,frame,clock,gas,sourceOwner,offset,length,descriptorTS;
four EVM words8…23; timestamps24…27; namespace selector28 (bit0→0/2). -/
def modexpHeader (alignment : Option (Fin 32)) : Except String NamedCircuit := do
  let short := alignment.isNone
  let gas := zeroExtend (.extract 0 32 (scalarInput 3)) 32
  let length := if short then zeroExtend (.extract 0 7 (scalarInput 6)) 57 else scalarInput 6
  let space := .shiftLeft (zeroExtend (.extract 0 1 (scalarInput 28)) 63) (.const (1 : BitVec 8))
  let offset : BVExpr 5 := .extract 0 5 (scalarInput 5)
  let shift : BVExpr 8 := match alignment with
    | some fixed => .const (.ofNat 8 (8*fixed.val))
    | none => .append offset (.const (0 : BitVec 3)) rfl
  let words : BVExpr 1024 := .append (keccakSliceInputWord 8)
    (.append (keccakSliceInputWord 12) (.append (keccakSliceInputWord 16)
      (keccakSliceInputWord 20) rfl) rfl) rfl
  let aligned : BVExpr 768 := .extract 256 768 (.shiftLeft words shift)
  let header : List (BVExpr 256) := (List.range 3).map (fun chunk =>
    if !short then .extract (256*(2-chunk)) 256 aligned
    else (List.range 32).foldl (fun result byte =>
      let position := 32*chunk+byte
      let live := unsignedLess (.const (.ofNat 7 position)) (.extract 0 7 length)
      let data : BVExpr 8 := .bin (.extract (760-8*position) 8 aligned) .and (.replicate 8 live rfl)
      .bin result .xor (.un (.rotateLeft (8*(31-byte))) (zeroExtend data 248))) (.const 0))
  let base := BVExpr.shiftRight (scalarInput 5) (.const (5 : BitVec 8))
  let span : BVExpr 8 := .bin (zeroExtend offset 3) .add (zeroExtend (.extract 0 7 length) 1)
  let active : List (BVExpr 1) := (List.range 4).map (fun index =>
    if short then .bin (anyBit (.extract 0 7 length)) .and
      (unsignedLess (.const (.ofNat 8 (32*index))) span)
    else if index < 3 || (alignment.getD ⟨0,by decide⟩).val != 0 then .const 1 else .const 0)
  let endpoint : BVExpr 65 := .bin (zeroExtend (scalarInput 5) 1) .add (zeroExtend length 1)
  let ordinary := [add64 (scalarInput 2) (.const 1),gas,space,length] ++
    (List.range 4).map (fun index => add64 base (scalarConstant index)) ++
    header.flatMap wordLimbs ++ active.map (fun bit => zeroExtend bit 63)
  let guards := [carry (scalarInput 2),timestampGuard (scalarInput 7) (scalarInput 2),
    zeroExtend (unsignedLess (.extract 0 32 gas) (.const 500)) 63,
    gated (anyBit length) (zeroExtend (.extract 64 1 endpoint) 63),
    gated (.bin (anyBit length) .and (.un .not (anyBit space))) (zeroExtend (.un .not (anyBit
      (.bin (scalarInput 4) .xor (scalarInput 1)))) 63)] ++
    (match alignment with
      | none => [zeroExtend (unsignedLess (.const 95) (.extract 0 7 length)) 63]
      | some fixed => [zeroExtend (scalarLess length (.const 96)) 63,
        .bin (.bin (scalarInput 5) .and (.const 31)) .xor (.const (.ofNat 64 fixed.val))]) ++
    (List.range 4).map (fun index => gated (active.getD index (.const 0))
      (timestampGuard (scalarInput (24+index)) (scalarInput 2)))
  let descriptor := #[inputWord 4,inputWord 5,outputWord 3,outputWord 2]
  let mut receives := #[modexpNativeControl (outputWord 1),
    memory 4 (inputWord 1) (constantWord 0x100) (inputWord 7) descriptor]
  let mut sends := #[memory 4 (inputWord 1) (constantWord 0x100) (inputWord 2) descriptor,
    #[constantWord 120,inputWord 0,inputWord 1,outputWord 0,outputWord 1,outputWord 2,
      inputWord 4,inputWord 5,outputWord 3] ++ laneOutputs 8 12]
  for index in [:4] do
    if short || index < 3 || (alignment.getD ⟨0,by decide⟩).val != 0 then
      let record := fun time => copyMemory (outputWord 2) (inputWord 4)
        (outputWord (4+index)) time (laneInputs (8+4*index) 4)
      receives := receives.push (record (inputWord (24+index)))
      sends := sends.push (record (.select (20+index) (inputWord 2) (inputWord (24+index))))
  let componentName := match alignment with
    | none => "native_modexp_header_short"
    | some fixed => s!"native_modexp_header_full_{fixed.val}"
  modexpComponent componentName 29 ordinary guards receives sends

/-- Raw header payload20. Success binds structural11-bit length words in
its incoming packet, avoiding upper-zero pins on discarded private hints. -/
def modexpCheckCap (fails : Bool) : Except String NamedCircuit := do
  let lengths := [8,12,16].map (fun index => zeroExtend (.extract 0 11 (scalarInput index)) 53)
  let overflow := ([8,12,16].map (fun index =>
    .bin (scalarLess (.const 1024) (scalarInput index)) .or
      (anyBit (.append (scalarInput (index+3)) (.append (scalarInput (index+2))
        (scalarInput (index+1)) rfl) rfl : BVExpr 192)))).foldl
      (fun result bit => BVExpr.bin result .or bit) (.const 0)
  let ordinary := [add64 (scalarInput 2) (.const 1)] ++ lengths
  let guards := if fails then [carry (scalarInput 2),zeroExtend (.un .not overflow) 63]
    else lengths.map (fun length => zeroExtend (unsignedLess (.const 1024) (.extract 0 11 length)) 63)
  let incoming := if fails then laneInputs 8 12 else
    (#[outputWord 1,constantWord 0,constantWord 0,constantWord 0,
       outputWord 2,constantWord 0,constantWord 0,constantWord 0,
       outputWord 3,constantWord 0,constantWord 0,constantWord 0])
  modexpComponent (if fails then "native_modexp_cap_failure" else "native_modexp_check_cap") 20 ordinary guards
    #[#[constantWord 120] ++ laneInputs 0 8 ++ incoming]
    (if fails then #[modexpFailure (outputWord 0)] else
      #[#[constantWord 121] ++ laneInputs 0 8 ++ laneOutputs 1 3])

/-- Quote physical24: bounded cursor payload11; two source EVM words11…18;
old timestamps19…20; private square21,cross22,rawQuote23. -/
def modexpQuote (fails : Bool) : Except String NamedCircuit := do
  let baseLength : BVExpr 11 := .extract 0 11 (scalarInput 8)
  let exponentLength : BVExpr 11 := .extract 0 11 (scalarInput 9)
  let modulusLength : BVExpr 11 := .extract 0 11 (scalarInput 10)
  let maximum : BVExpr 11 := modexpSelect (unsignedLess baseLength modulusLength) modulusLength baseLength
  let rounded : BVExpr 12 := .bin (zeroExtend maximum 1) .add (.const 7)
  let words : BVExpr 8 := .extract 3 8 rounded
  let square := zeroExtend (.extract 0 15 (scalarInput 21)) 49
  let cross := zeroExtend (.extract 0 23 (scalarInput 22)) 41
  let rawPrice := zeroExtend (.extract 0 29 (scalarInput 23)) 35
  let complexity : BVExpr 16 := modexpSelect (unsignedLess (.const 32) maximum)
    (.shiftLeft (.extract 0 16 square) (.const (1 : BitVec 8))) (.const 16)
  let exponentHeadSize : BVExpr 6 := modexpSelect (unsignedLess (.const 32) exponentLength)
    (.const 32) (.extract 0 6 exponentLength)
  let relative := add64 (.const 96) (zeroExtend baseLength 53)
  let available := scalarChoice (scalarLess relative (scalarInput 7))
    (scalarSubtract (scalarInput 7) relative) (.const 0)
  let count : BVExpr 6 := .extract 0 6 (scalarChoice
    (scalarLess available (zeroExtend exponentHeadSize 58)) available (zeroExtend exponentHeadSize 58))
  let nonempty := anyBit count
  let actualAddress := scalarChoice nonempty (add64 (scalarInput 6) relative) (.const 0)
  let offset : BVExpr 5 := .extract 0 5 actualAddress
  let aligned := copyWordWindow (keccakSliceInputWord 11) (keccakSliceInputWord 15) offset
  let head : BVExpr 256 := (List.range 32).foldl (fun result byte =>
    let live := unsignedLess (.const (.ofNat 6 byte)) count
    let value : BVExpr 8 := .bin (.extract (248-8*byte) 8 aligned) .and (.replicate 8 live rfl)
    .bin result .xor (.un (.rotateLeft (8*(31-byte))) (zeroExtend value 248))) (.const 0)
  let bitLength : BVExpr 9 := rippleSubtract (.const 256) (.extract 0 9 (.un .clz head))
  let trailingBits : BVExpr 9 := .shiftLeft (rippleSubtract (.const 32) (zeroExtend exponentHeadSize 3)) (.const (3 : BitVec 8))
  let headIterations : BVExpr 9 := modexpSelect (anyBit head)
    (rippleSubtract (rippleSubtract bitLength trailingBits) (.const 1)) (.const 0)
  let extraBytes : BVExpr 11 := modexpSelect (unsignedLess (.const 32) exponentLength)
    (rippleSubtract exponentLength (.const 32)) (.const 0)
  let adjusted : BVExpr 14 := .bin (.shiftLeft (zeroExtend extraBytes 3) (.const (4 : BitVec 8)))
    .add (zeroExtend headIterations 5)
  let iterations : BVExpr 14 := modexpSelect (anyBit adjusted) adjusted (.const 1)
  let price := scalarChoice (scalarLess rawPrice (.const 500)) (.const 500) rawPrice
  let gas := zeroExtend (.extract 0 32 (scalarInput 3)) 32
  let base := BVExpr.shiftRight actualAddress (.const (5 : BitVec 8))
  let span : BVExpr 7 := .bin (zeroExtend offset 2) .add (zeroExtend count 1)
  let secondActive := BVExpr.bin nonempty .and (unsignedLess (.const 32) span)
  let endpoint : BVExpr 65 := .bin (zeroExtend (scalarInput 6) 1) .add (zeroExtend relative 1)
  let ordinary := [add64 (scalarInput 2) (.const 1),gas,scalarSubtract gas price,
    zeroExtend words 56,zeroExtend complexity 48,zeroExtend iterations 50,square,cross,rawPrice,
    base,add64 base (.const 1),zeroExtend nonempty 63,zeroExtend secondActive 63,
    zeroExtend baseLength 53,zeroExtend exponentLength 53,zeroExtend modulusLength 53,price]
  let guards := [carry (scalarInput 2),gated nonempty (zeroExtend (.extract 64 1 endpoint) 63),
    gated nonempty (timestampGuard (scalarInput 19) (scalarInput 2)),
    gated secondActive (timestampGuard (scalarInput 20) (scalarInput 2)),
    zeroExtend (if fails then .un .not (scalarLess gas price) else scalarLess gas price) 63,
    zeroExtend (unsignedLess (.const 128) words) 63,
    zeroExtend (unsignedLess (.const 32768) complexity) 63,
    zeroExtend (unsignedLess (.const 16127) iterations) 63,
    zeroExtend (unsignedLess (.const 16384) (.extract 0 15 square)) 63,
    zeroExtend (unsignedLess (.const 6258560) (.extract 0 23 cross)) 63,
    zeroExtend (unsignedLess (.const 528449536) (.extract 0 29 rawPrice)) 63] ++
    [baseLength,exponentLength,modulusLength].map (fun length =>
      zeroExtend (unsignedLess (.const 1024) length) 63)
  let cursor := #[constantWord 121] ++ laneInputs 0 3 ++ #[outputWord 1] ++ laneInputs 4 4 ++ laneOutputs 13 3
  let sourceRecord := fun word index time => copyMemory (inputWord 4) (inputWord 5)
    (outputWord index) time (laneInputs word 4)
  modexpComponent (if fails then "native_modexp_quote_out_of_gas" else "native_modexp_quote") 24 ordinary guards
    #[cursor,sourceRecord 11 9 (inputWord 19),sourceRecord 15 10 (inputWord 20)]
    (#[sourceRecord 11 9 (.select 11 (inputWord 2) (inputWord 19)),
      sourceRecord 15 10 (.select 12 (inputWord 2) (inputWord 20))] ++
      (if fails then #[modexpFailure (outputWord 0)] else
        #[#[constantWord 122,inputWord 0,inputWord 1,outputWord 0,outputWord 2] ++ laneInputs 4 4 ++ laneOutputs 13 3]))
    #[⟨"integer_mul256_wide",#[outputWord 3,constantWord 0,outputWord 4,constantWord 0,
      outputWord 3,constantWord 0,outputWord 5,constantWord 0],
      #[outputWord 6,constantWord 0,outputWord 7,constantWord 0,outputWord 8,
        constantWord 0,constantWord 0,constantWord 0]⟩]

def modexpAdmissionComponents : Except String (Array NamedCircuit) := do
  let mut components := #[← modexpMinGasFailure,← modexpHeader none,
    ← modexpCheckCap false,← modexpCheckCap true,← modexpQuote false,← modexpQuote true]
  for alignment in List.finRange 32 do components := components.push (← modexpHeader (some alignment))
  return components

end ZkEvm.Circuit
