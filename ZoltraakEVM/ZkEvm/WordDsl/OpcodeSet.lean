import ZkEvm.WordDsl.StackStep

/-! Small shared opcode families through explicit field operations.
For distinct public bytes a_i, P(x)=product(x+a_i) vanishes exactly on that
set in F64. Lagrange polynomials give selector expressions that are zero or
one on the admitted set. Powers are ordinary FieldMul instructions; public
coefficient computation is source construction, not a witness predicate.
-/
set_option autoImplicit false
namespace ZkEvm.WordDsl.OpcodeSet
open StackStep

private def inverseCoefficient (value : Nat) : Nat := Id.run do
  let mut result := 1
  let mut factor := value
  let mut exponent := 2 ^ 64 - 2
  for _ in [:64] do
    if exponent % 2 = 1 then result := coefficientMultiply result factor
    factor := coefficientMultiply factor factor
    exponent := exponent / 2
  return result

private def multiplyLinear (coefficients : Array Nat) (root : Nat) : Array Nat := Id.run do
  let mut next := Array.replicate (coefficients.size + 1) 0
  for index in [:coefficients.size] do
    let coefficient := (coefficients[index]?).getD 0
    next := next.set! index (Nat.xor ((next[index]?).getD 0) (coefficientMultiply coefficient root))
    next := next.set! (index + 1) (Nat.xor ((next[index + 1]?).getD 0) coefficient)
  return next

private def polynomial (roots : Array Nat) : Array Nat :=
  roots.foldl multiplyLinear #[1]

private def evaluateView (coefficients : Array Nat) (powers : Array Expr) : Expr :=
  (Array.range coefficients.size).foldl (fun expression index =>
    expression.xor (((powers[index]?).getD (literal 0)).scale ((coefficients[index]?).getD 0))) (literal 0)

structure Fragment where
  instructions : Array Instruction
  assertions : Array Assertion
  selectors : Array (Nat × Expr)

def Fragment.selector (fragment : Fragment) (opcode : Nat) : Expr :=
  ((fragment.selectors.find? (fun entry => entry.1 == opcode)).map (·.2)).getD (literal 0)

/-- A finite public set, deliberately limited to small pooled families.
Large opcode-defined tables should use a byte/bitmap lookup instead.
-/
def fragment (registerPrefix : String) (value : Expr) (allowed : Array Nat) : Except String Fragment := do
  if allowed.isEmpty || allowed.size > 32 then
    throw "OpcodeSet requires between one and 32 public bytes"
  let mut seen : Array Nat := #[]
  for opcode in allowed do
    if opcode ≥ 256 || seen.contains opcode then
      throw "OpcodeSet public bytes must be distinct and below 256"
    seen := seen.push opcode
  let mut powers := #[literal 1, value]
  let mut instructions := #[]
  for exponent in [2:allowed.size + 1] do
    let lower := exponent / 2
    let upper := exponent - lower
    let name := s!"{registerPrefix}_power_{exponent}"
    instructions := instructions.push (instruction name s!"Opcode field power {exponent}"
      (.fieldMul ((powers[lower]?).getD (literal 0)) ((powers[upper]?).getD (literal 0))))
    powers := powers.push (word name)
  let mut selectors := #[]
  for index in [:allowed.size] do
    let opcode := (allowed[index]?).getD 0
    let mut denominator := 1
    let mut otherRoots := #[]
    for otherIndex in [:allowed.size] do
      if otherIndex != index then
        let other := (allowed[otherIndex]?).getD 0
        denominator := coefficientMultiply denominator (Nat.xor opcode other)
        otherRoots := otherRoots.push other
    if denominator = 0 then throw "OpcodeSet interpolation denominator is zero"
    let inverse := inverseCoefficient denominator
    let coefficients := (polynomial otherRoots).map (fun coefficient => coefficientMultiply coefficient inverse)
    selectors := selectors.push (opcode, evaluateView coefficients powers)
  return {
    instructions
    assertions := #[.equal (evaluateView (polynomial allowed) powers) (literal 0)]
    selectors }

end ZkEvm.WordDsl.OpcodeSet
