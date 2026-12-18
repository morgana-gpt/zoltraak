import ZkEvm.WordDsl.BytePrefix

/-! Inline 32-byte code scanner. The only scan state is a PUSH-data countdown
in 0..32. Four advice words contain the countdown before each code byte,
packed into six low bits of each byte lane. Every lane is checked against
the preceding transition; advice is not an unchecked validity predicate.

Code words use EVM big-endian byte order. Bitmap bit i records whether byte i
is a live JUMPDEST instruction. Inactive final-word bytes preserve the
countdown, so a truncated PUSH may finish with a nonzero countdown.
-/
set_option autoImplicit false
namespace ZkEvm.WordDsl.CodeScanner
open StackStep

private def bytePattern (value : Nat) : Nat :=
  (List.range 8).foldl (fun result index => result + value * 2 ^ (8 * index)) 0

structure Fragment where
  adviceInputs : Array NamedWord
  instructions : Array Instruction
  assertions : Array Assertion
  bitmap : Expr
  nextSkip : Expr

/-- The optional live count is checked in 1..31. Without it, all 32 bytes
are live. Partial inputs are required to have literal zero padding, which
lets the loader share their physical words with the execution-ROM view.
-/
def fragment (registerPrefix : String) (code : Word256) (initialSkip : Expr)
    (liveCount : Option Expr := none) : Fragment := Id.run do
  let localWord := fun suffix => word s!"{registerPrefix}_{suffix}"
  let localName := fun suffix role => named s!"{registerPrefix}_{suffix}" role
  let localInstruction := fun suffix role operation =>
    instruction s!"{registerPrefix}_{suffix}" role operation
  let counter := fun limb => localWord s!"countdown_{limb}"
  let beforeNextWord := fun limb =>
    if limb = 3 then initialSkip else localWord s!"boundary_{limb}"
  let mut instructions := #[localInstruction "initial_bound"
    "Difference checking that the initial PUSH countdown is at most 32"
    (.sub64 (literal 32) initialSkip (some false))]
  let mut assertions := #[]
  let mut liveWords := Array.replicate 4 (literal (2 ^ 64 - 1))
  if let some count := liveCount then
    let prefixMask := BytePrefix.boundedFragment s!"{registerPrefix}_live" count
    instructions := instructions ++ prefixMask.instructions ++ #[localInstruction "live_nonempty"
      "Difference checking a nonempty partial code block"
      (.sub64 count (literal 1) (some false))]
    -- The prefix already checks count in 0..32; clearing its fifth bit
    -- excludes 32 while the subtraction excludes zero.
    assertions := assertions ++ prefixMask.assertions ++ #[.and64 count (literal 32) (literal 0)]
    liveWords := prefixMask.result.toArray
  for limb in [:3] do
    instructions := instructions.push (localInstruction s!"boundary_{limb}"
      s!"PUSH countdown at the first byte of code limb {limb}"
      (.slice (counter limb) 56 8))
  for limb in [:4] do
    let limbWord := fun suffix => localWord s!"limb_{limb}_{suffix}"
    let emit := fun suffix role operation =>
      localInstruction s!"limb_{limb}_{suffix}" role operation
    let raw := code.toArray[limb]?.getD (literal 0)
    let live := liveWords[limb]?.getD (literal 0)
    let state := counter limb
    instructions := instructions ++ #[
      emit "countdown_sum" "Bytewise nonzero test of the packed countdowns"
        (.add64 state (literal (bytePattern 0x7f)) (some false)),
      emit "countdown_zero" "High-bit flags for countdown-zero byte lanes"
        (.and64 ((limbWord "countdown_sum").xor (literal (2 ^ 64 - 1)))
          (literal (bytePattern 0x80)))]
    let nonzero := ((limbWord "countdown_zero").xor (literal (bytePattern 0x80))).scale (inverseBasisPower 7)
    let mut decrement := nonzero
    let mut instructionFlags := limbWord "countdown_zero"
    if liveCount.isSome then
      instructions := instructions ++ #[
        emit "active_decrement" "Low-bit flags for live PUSH-data byte lanes"
          (.and64 live nonzero),
        emit "active_instruction" "High-bit flags for live instruction byte lanes"
          (.and64 live (limbWord "countdown_zero"))]
      decrement := limbWord "active_decrement"
      instructionFlags := limbWord "active_instruction"
    instructions := instructions ++ #[
      emit "decremented" "Countdown minus one exactly on live data bytes"
        (.sub64 state decrement (some false)),
      emit "push_class" "Bits five and six of each code byte"
        (.and64 raw (literal (bytePattern 0x60))),
      emit "push_sum" "Bytewise zero test for the PUSH high-bit pattern"
        (.add64 ((limbWord "push_class").xor (literal (bytePattern 0x60)))
          (literal (bytePattern 0x7f)) (some false)),
      emit "push_zero" "High-bit flags for code-byte bits six and five both set"
        (.and64 ((limbWord "push_sum").xor (literal (2 ^ 64 - 1)))
          (literal (bytePattern 0x80))),
      emit "is_push" "High-bit flags for PUSH1 through PUSH32 bytes"
        (.and64 (limbWord "push_zero") (raw.xor (literal (2 ^ 64 - 1)))),
      emit "jump_low" "Low seven bits of each code byte XOR JUMPDEST"
        (.and64 (raw.xor (literal (bytePattern 0x5b)))
          (literal (bytePattern 0x7f))),
      emit "jump_sum" "Bytewise zero test for JUMPDEST's low seven bits"
        (.add64 (limbWord "jump_low") (literal (bytePattern 0x7f)) (some false)),
      emit "jump_zero" "High-bit flags for the JUMPDEST low-seven-bit pattern"
        (.and64 ((limbWord "jump_sum").xor (literal (2 ^ 64 - 1)))
          (literal (bytePattern 0x80))),
      emit "is_jump" "High-bit flags for bytes equal to JUMPDEST"
        (.and64 (limbWord "jump_zero")
          ((raw.xor (literal (bytePattern 0x5b))).xor (literal (2 ^ 64 - 1)))),
      emit "push_low_width" "Five low width bits in every code-byte lane"
        (.and64 raw (literal (bytePattern 0x1f))),
      emit "push_width" "PUSH widths one through 32 in separate byte lanes"
        (.add64 (limbWord "push_low_width") (literal (bytePattern 1)) (some false)),
      emit "starts_push" "High-bit flags for actual live PUSH instructions"
        (.and64 instructionFlags (limbWord "is_push")),
      emit "new_countdown" "New PUSH width exactly at a live PUSH instruction"
        (.and64 (limbWord "push_width")
          ((limbWord "starts_push").scale (coefficientMultiply (inverseBasisPower 7) 0xff))),
      emit "valid_jump" "Sparse high-bit flags for live JUMPDEST instructions"
        (.and64 instructionFlags (limbWord "is_jump"))]
    let sparse := (limbWord "valid_jump").scale (inverseBasisPower 7)
    instructions := instructions ++ #[
      emit "gather_correction" "Top sparse bit correcting the field-product reduction"
        (.and64 sparse (literal (2 ^ 56))),
      emit "bitmap" "Eight JUMPDEST bits in increasing code-byte order"
        (.slice ((sparse.scale 0x8040201008040201).xor
          ((limbWord "gather_correction").scale 0x0d)) 56 8)]
    assertions := assertions.push (.and64 state
      (literal (Nat.xor (2 ^ 64 - 1) (bytePattern 0x3f))) (literal 0))
    if liveCount.isSome then
      assertions := assertions.push (.and64 raw live raw)
  let transition := fun limb =>
    (localWord s!"limb_{limb}_decremented").xor (localWord s!"limb_{limb}_new_countdown")
  instructions := instructions.push (localInstruction "next_skip"
    "PUSH countdown after the final live byte, held across zero padding"
    (.slice (transition 0) 0 6))
  assertions := assertions.push (.and64 (counter 3) (literal (0xff * 2 ^ 56))
    (initialSkip.scale (2 ^ 56)))
  for limb in [:4] do
    let boundary := if limb = 0 then localWord "next_skip" else beforeNextWord (limb - 1)
    let shifted := ((counter limb).xor ((beforeNextWord limb).scale (2 ^ 56))).scale 256
    assertions := assertions.push (.equal (transition limb) (shifted.xor boundary))
  let bitmap := (Array.range 4).foldl (fun result limb =>
    result.xor ((localWord s!"limb_{limb}_bitmap").scale (2 ^ (8 * (3 - limb))))) (literal 0)
  return {
    adviceInputs := (Array.range 4).map fun limb => localName s!"countdown_{limb}"
      s!"Checked PUSH-countdown trace, packed into the low six bits of each byte of code limb {limb}"
    instructions, assertions, bitmap, nextSkip := localWord "next_skip" }

/-- A pure producer for the four checked advice words. This function does
not establish admission: the emitted source constrains every trace entry.
Words are little-endian limbs, with each limb read from its high byte.
-/
def countdownAdvice (code : Array Nat) (initialSkip liveCount : Nat) : Array Nat := Id.run do
  let mut result := Array.replicate 4 0
  let mut skip := initialSkip
  for index in [:32] do
    let limb := 3 - index / 8
    let shift := 8 * (7 - index % 8)
    result := result.set! limb (result[limb]! + skip * 2 ^ shift)
    if index < liveCount then
      let byte := (code[limb]! / 2 ^ shift) % 256
      if skip != 0 then skip := skip - 1
      else if 0x60 ≤ byte && byte ≤ 0x7f then skip := byte - 0x5f
  return result

end ZkEvm.WordDsl.CodeScanner
