import Std

/-! Operation-preserving word IR for the experimental chiplet backend.

Every register denotes one logical 64-bit word. Physical carriers may contain
packed fields; their total decoder is part of a lowering witness. A smaller
logical width is a checked property, not a trusted witness annotation. The
chiplet signature is a parameter: this file does not choose protocol families
or assume their soundness. It also does not turn an integer shift into
multiplication by a field coefficient.
-/
set_option autoImplicit false

namespace ZkEvm.Experimental.WordIR

abbrev Word := BitVec 64

/-- Width zero denotes the unique zero carrier. Width 64 permits every word. -/
abbrev Width := Fin 65

def Fits (width : Width) (value : Word) : Prop := value.toNat < 2 ^ width.val

/-- Public register widths for one prefix of a component's straight-line body. -/
structure Context where
  size : Nat
  widths : Fin size → Width

abbrev Values (context : Context) := Fin context.size → Word

def WellTyped (context : Context) (values : Values context) : Prop :=
  ∀ index, Fits (context.widths index) (values index)

private def appendFunction {firstSize secondSize : Nat} {Value : Type}
    (first : Fin firstSize → Value) (second : Fin secondSize → Value)
    (index : Fin (firstSize + secondSize)) : Value :=
  if before : index.val < firstSize then first ⟨index.val, before⟩
  else second ⟨index.val - firstSize, by have := index.isLt; omega⟩

def Context.append (context : Context) (extra : Context) : Context where
  size := context.size + extra.size
  widths := appendFunction context.widths extra.widths

def appendValues {context extra : Context} (first : Values context)
    (second : Values extra) : Values (context.append extra) := appendFunction first second

/-- The concrete F64 multiplication is supplied by the field implementation.
This parameter is not an assertion that arbitrary word multiplication is a field. -/
structure FieldOperations where
  multiply : Word → Word → Word
  multiply_one_left : ∀ value, multiply 1 value = value
  multiply_zero_left : ∀ value, multiply 0 value = 0

/-- A universal-map image is affine over F64. XOR is addition in its fixed
binary word encoding. Partial-word extraction needs an explicit chiplet. -/
structure Affine (context : Context) where
  constant : Word := 0
  terms : List (Word × Fin context.size) := []

def Affine.eval {context : Context} (operations : FieldOperations)
    (expression : Affine context) (values : Values context) : Word :=
  expression.terms.foldl
    (fun sum term => sum ^^^ operations.multiply term.1 (values term.2))
    expression.constant

def Affine.register {context : Context} (index : Fin context.size) : Affine context :=
  ⟨0, [(1, index)]⟩

/-- A chiplet specifies all input/output width checks and its word relation.
Protocol implementation and soundness are separate obligations. -/
structure Signature where
  Operation : Type
  inputs : Operation → Context
  outputs : Operation → Context
  relation : (operation : Operation) →
    Values (inputs operation) → Values (outputs operation) → Prop

/-- References can only use existing registers. Results are new logical words
appended to the register context; no hidden Boolean shadow frame exists. -/
structure Instruction (signature : Signature) (context : Context) where
  operation : signature.Operation
  arguments : Fin (signature.inputs operation).size → Affine context

def Instruction.next {signature : Signature} {context : Context}
    (instruction : Instruction signature context) : Context :=
  context.append (signature.outputs instruction.operation)

def Instruction.inputs {signature : Signature} {context : Context}
    (operations : FieldOperations) (instruction : Instruction signature context)
    (values : Values context) : Values (signature.inputs instruction.operation) :=
  fun index => (instruction.arguments index).eval operations values

def Instruction.Valid {signature : Signature} {context : Context}
    (operations : FieldOperations) (instruction : Instruction signature context)
    (before : Values context) (result : Values (signature.outputs instruction.operation)) : Prop :=
  WellTyped context before ∧
  WellTyped (signature.inputs instruction.operation) (instruction.inputs operations before) ∧
  WellTyped (signature.outputs instruction.operation) result ∧
  signature.relation instruction.operation (instruction.inputs operations before) result

/-- A component is a straight-line sequence of local chiplet instructions.
This construction does not introduce execution calls or component IDs. -/
inductive Body (signature : Signature) : Context → Type where
  | finish {context : Context} (results : List (Affine context)) : Body signature context
  | step {context : Context} (instruction : Instruction signature context)
      (continuation : Body signature instruction.next) : Body signature context

/-- All intermediate results are explicit in the logical trace and must be
decoded from the primary frame by a compiler correctness theorem. -/
inductive Trace {signature : Signature} : {context : Context} → Body signature context → Type where
  | finish {context : Context} {results : List (Affine context)} : Trace (.finish results)
  | step {context : Context} {instruction : Instruction signature context}
      {continuation : Body signature instruction.next}
      (results : Values (signature.outputs instruction.operation))
      (tail : Trace continuation) : Trace (.step instruction continuation)

def Trace.Valid {signature : Signature} (operations : FieldOperations) :
    {context : Context} → {body : Body signature context} → Trace body →
      Values context → List Word → Prop
  | context, .finish expressions, .finish, values, answer =>
    WellTyped context values ∧ answer = expressions.map (fun expression => expression.eval operations values)
  | _, .step instruction _, .step results tail, values, answer =>
    instruction.Valid operations values results ∧
      tail.Valid operations (appendValues values results) answer

def Body.Accepts {signature : Signature} {context : Context}
    (operations : FieldOperations) (body : Body signature context)
    (input : Values context) (answer : List Word) : Prop :=
  ∃ trace : Trace body, trace.Valid operations input answer

/-- The additional logical words, excluding component inputs. This is not a
requirement that every source register receive its own physical carrier. -/
def Trace.auxiliaryWords {signature : Signature} :
    {context : Context} → {body : Body signature context} → Trace body → List Word
  | _, .finish _, .finish => []
  | _, .step _ _, .step results tail => List.ofFn results ++ tail.auxiliaryWords

def Body.auxiliaryWordCount {signature : Signature} :
    {context : Context} → Body signature context → Nat
  | _, .finish _ => 0
  | _, .step instruction continuation =>
    (signature.outputs instruction.operation).size + continuation.auxiliaryWordCount

/-- Resource and callee observations at a component boundary. Each message
includes its public channel/component tag in its word tuple. -/
structure PortObservations where
  sends : List (List Word)
  receives : List (List Word)
  calls : List (List Word)
  returns : List Word

/-- The admissible input domain and input boundary are explicit: a packed
control codec must not silently claim completeness for noncanonical raw words.
Both decoders are total functions of the actual physical committed carriers.
The source trace, widths and encoded resource/call observations must all be
bound; a host witness computation alone is insufficient. -/
structure LoweringWitness {signature : Signature} {context : Context}
    (operations : FieldOperations) (body : Body signature context)
    (admissibleInput : Values context → Prop)
    (InputBoundary : Values context → Values context → Prop)
    (sourcePorts : Values context → Trace body → List Word → PortObservations)
    (TargetWitness : Type) (targetAccepts : Values context → List Word → TargetWitness → Prop) where
  physicalWordCount : Nat
  committedFrame : TargetWitness → Fin physicalWordCount → Word
  decodeInputs : (Fin physicalWordCount → Word) → Values context
  decodeTrace : (Fin physicalWordCount → Word) → Trace body
  /-- Rejecting noncanonical source tuples is allowed; successful encodings
  must be injective, including the existing11word-to9word hot-control codec. -/
  encodePorts : PortObservations → Option PortObservations
  physicalPorts : (Fin physicalWordCount → Word) → PortObservations
  encoding_injective : ∀ first second encoded,
    encodePorts first = some encoded → encodePorts second = some encoded → first = second
  admits : ∀ input answer witness, targetAccepts input answer witness → admissibleInput input
  binds_inputs : ∀ input answer witness, targetAccepts input answer witness →
    InputBoundary input (decodeInputs (committedFrame witness))
  binds_ports : ∀ input answer witness, targetAccepts input answer witness →
    encodePorts (sourcePorts input (decodeTrace (committedFrame witness)) answer) =
      some (physicalPorts (committedFrame witness))
  decoded_valid : ∀ input answer witness, targetAccepts input answer witness →
    (decodeTrace (committedFrame witness)).Valid operations
      (decodeInputs (committedFrame witness)) answer
  sound : ∀ input answer witness, targetAccepts input answer witness →
    (decodeTrace (committedFrame witness)).Valid operations input answer
  complete : ∀ input answer, admissibleInput input → body.Accepts operations input answer →
    ∃ witness, targetAccepts input answer witness

end ZkEvm.Experimental.WordIR
