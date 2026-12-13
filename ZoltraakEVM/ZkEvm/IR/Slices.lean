import ZkEvm.IR.Rollback

/-! IR4 with immutable call input and return buffers. The source materializes
lists. The target reads the original RAMlets via authenticated descriptors. -/
set_option autoImplicit false
namespace ZkEvm.IR.Slices

structure Region where
  name : Nat
  offset : Nat
  length : Nat
  deriving DecidableEq

/-- The caller supplies both the child input and the destination for the
mandatory prefix copy. The child chooses its own return region. -/
inductive Command (HotState Continuation ColdValue Key Value : Type) where
  | act (request : Request ColdValue Key Value)
  | enter (saved : Saved HotState Continuation) (input destination : Region)
  | leave (saved : Saved HotState Continuation) (outcome : Exit) (output : Region)
  | inputSize (length : Nat)
  | returnSize (length : Nat)
  | inputRead (index : Nat) (reply : Value)
  | returnRead (index : Nat) (reply : Value)
  | clearReturn

variable {HotState Continuation ColdValue Key Value : Type}

structure Trace (HotState Continuation ColdValue Key Value : Type) where
  boundary : Boundary ColdValue Key Value
  rootInput : List Value
  commands : List (Command HotState Continuation ColdValue Key Value)

/-- The original IR4 checks control, cold fields, stacks and both shared maps.
Only RAM travels through the slice semantics below. -/
def residual : Command HotState Continuation ColdValue Key Value →
    Option (Cmd HotState Continuation ColdValue Key Value)
  | .act (.ram ..) => none
  | .act request => some (.act request)
  | .enter saved .. => some (.enter saved)
  | .leave saved outcome _ => some (.leave saved outcome)
  | _ => none

structure Frame (Value : Type) where
  memory : Nat → Nat → Value
  input : List Value
  returned : List Value := []

def Frame.snapshot (frame : Frame Value) (region : Region) : List Value :=
  (List.range region.length).map fun index => frame.memory region.name (region.offset + index)

def Frame.resume (parent : Frame Value) (destination : Region) (output : List Value) : Frame Value :=
  let copied := output.take destination.length
  let updated := copied.zipIdx.foldl (fun memory entry =>
    KV.put memory (destination.offset + entry.2) entry.1) (parent.memory destination.name)
  {parent with memory := KV.put parent.memory destination.name updated, returned := output}

structure State (Value : Type) where
  current : Frame Value
  callers : List (Frame Value × Region) := []

def initial (zero : Value) (input : List Value) : State Value :=
  ⟨⟨fun _ _ => zero, input, []⟩, []⟩

def step (zero : Value) : Step (State Value) (Command HotState Continuation ColdValue Key Value)
  | before, .act (.ram name operation), after =>
    ∃ memory, KV.step (before.current.memory name) operation memory ∧
      after = {before with current := {before.current with
        memory := KV.put before.current.memory name memory}}
  | before, .act _, after => after = before
  | before, .enter _ input destination, after =>
    after = ⟨(initial zero (before.current.snapshot input)).current,
      (before.current, destination) :: before.callers⟩
  | before, .leave _ outcome output, after =>
    ∃ parent destination callers, before.callers = (parent, destination) :: callers ∧
      (outcome = .fault → output.length = 0) ∧
      after = ⟨parent.resume destination (before.current.snapshot output), callers⟩
  | before, .inputSize length, after => length = before.current.input.length ∧ after = before
  | before, .returnSize length, after => length = before.current.returned.length ∧ after = before
  | before, .inputRead index reply, after =>
    reply = before.current.input[index]?.getD zero ∧ after = before
  | before, .returnRead index reply, after =>
    before.current.returned[index]? = some reply ∧ after = before
  | before, .clearReturn, after => after = {before with current := {before.current with returned := []}}

def accepts [DecidableEq HotState] [DecidableEq Continuation] [DecidableEq Key]
    (trace : Trace HotState Continuation ColdValue Key Value) : Prop :=
  (IR4.mk trace.boundary (trace.commands.filterMap residual)).accepts ∧
  ∃ finalState, Run (step trace.boundary.zero) (initial trace.boundary.zero trace.rootInput)
    trace.commands finalState ∧ finalState.callers = []

/-- Only the root sees external input. Empty return data never emits a read. -/
inductive Descriptor where
  | external
  | localSlice (owner : Nat) (region : Region)
  | empty
  deriving DecidableEq

def Descriptor.size (rootLength : Nat) : Descriptor → Nat
  | .external => rootLength
  | .localSlice _ region => region.length
  | .empty => 0

structure Cursor where
  active : Nat := 0
  fresh : Nat := 1
  input : Descriptor := .external
  returned : Descriptor := .empty

/-- The existing continuation Stacklet also authenticates the suspended input
and the destination chosen at entry. Old returndata is replaced on return. -/
abbrev Suspended (Continuation : Type) := Continuation × Descriptor × Region
abbrev Cell (Value : Type) := LocalId × KV.Op Nat Value
abbrev Event (HotState Continuation ColdValue Key Value : Type) :=
  Wire HotState (Suspended Continuation) ColdValue Key Value ⊕ Cell Value

def readAt (rootInput : List Value) (descriptor : Descriptor) (index : Nat)
    (reply : Value) (cells : List (Cell Value)) : Prop :=
  match descriptor with
  | .external => rootInput[index]? = some reply ∧ cells = []
  | .empty => False
  | .localSlice owner region =>
    index < region.length ∧ cells = [((owner, region.name), .read (region.offset + index) reply)]

def copyCells (child parent : Nat) (output destination : Region)
    (values : List Value) : List (Cell Value) :=
  values.zipIdx.flatMap fun (value, index) =>
    [((child, output.name), .read (output.offset + index) value),
     ((parent, destination.name), .write (destination.offset + index) value)]

def emit (zero : Value) (rootInput : List Value) :
    History.Emit Cursor (Command HotState Continuation ColdValue Key Value)
      (Event HotState Continuation ColdValue Key Value)
  | before, .act (.ram name operation), events, after =>
    events = [.inr ((before.active, name), operation)] ∧ after = before
  | before, .act request, events, after =>
    events = [.inl (.act before.active request)] ∧ after = before
  | before, .enter saved input destination, events, after =>
    events = [.inl (.enter before.active before.fresh
      (saved.1, saved.2, before.input, destination))] ∧
    after = ⟨before.fresh, before.fresh + 1, .localSlice before.active input, .empty⟩
  | before, .leave saved outcome output, events, after =>
    ∃ parent parentInput destination values,
      (outcome = .fault → output.length = 0) ∧
      values.length = min output.length destination.length ∧
      events = [.inl (.leave before.active parent
        (saved.1, saved.2, parentInput, destination) outcome)] ++
        (copyCells before.active parent output destination values).map Sum.inr ∧
      after = ⟨parent, before.fresh, parentInput, .localSlice before.active output⟩
  | before, .inputSize length, events, after =>
    length = before.input.size rootInput.length ∧ events = [] ∧ after = before
  | before, .returnSize length, events, after =>
    length = before.returned.size rootInput.length ∧ events = [] ∧ after = before
  | before, .inputRead index reply, events, after =>
    after = before ∧
    if index < before.input.size rootInput.length then
      ∃ cells, readAt rootInput before.input index reply cells ∧ events = cells.map Sum.inr
    else reply = zero ∧ events = []
  | before, .returnRead index reply, events, after =>
    after = before ∧ ∃ cells, readAt rootInput before.returned index reply cells ∧
      events = cells.map Sum.inr
  | before, .clearReturn, events, after =>
    events = [] ∧ after = {before with returned := .empty}

def lower43 [DecidableEq Key] (trace : Trace HotState Continuation ColdValue Key Value)
    (events : List (Event HotState Continuation ColdValue Key Value)) : Bundle :=
  let control := events.filterMap Sum.getLeft?
  let remaining := IR.lower43 ⟨trace.boundary, control.map erase⟩ control
  let memory := family (Code.ram trace.boundary.zero) (events.filterMap Sum.getRight?)
  let combined := remaining.pair memory
  ⟨_, .choose (fun finalCursor =>
    History.Emits (emit trace.boundary.zero trace.rootInput) {} trace.commands events finalCursor)
    fun _ => combined.body⟩

/-- Open theorem statement. The same trace fixes root input, all replies,
saved continuations, outcomes and both shared store endpoints. -/
def LoweringCorrect (HotState Continuation ColdValue Key Value : Type)
    [DecidableEq HotState] [DecidableEq Continuation] [DecidableEq Key] : Prop :=
  ∀ trace : Trace HotState Continuation ColdValue Key Value,
    accepts trace ↔ ∃ events, (lower43 trace events).ok

/-- Ghost observation of a descriptor at a command boundary. -/
def observe (rootInput : List Value) (memory : LocalId → Nat → Value) :
    Descriptor → List Value
  | .empty => []
  | .external => rootInput
  | .localSlice owner region => (List.range region.length).map fun index =>
    memory (owner, region.name) (region.offset + index)

/-- Open invariant at every cut of a checked execution. The lower RAMlets
must still realize both of the current frame's immutable source lists. -/
def Lifetime (HotState Continuation ColdValue Key Value : Type) [DecidableEq Key] : Prop :=
  ∀ (trace : Trace HotState Continuation ColdValue Key Value)
    earlier later priorEvents laterEvents cursor finalCursor state memory,
    trace.commands = earlier ++ later →
    (lower43 trace (priorEvents ++ laterEvents)).ok →
    History.Emits (emit trace.boundary.zero trace.rootInput) {} earlier priorEvents cursor →
    History.Emits (emit trace.boundary.zero trace.rootInput) cursor later laterEvents finalCursor →
    Run (step trace.boundary.zero) (initial trace.boundary.zero trace.rootInput) earlier state →
    (∀ resource, Run KV.step (fun _ => trace.boundary.zero)
      (project resource (priorEvents.filterMap Sum.getRight?)) (memory resource)) →
    observe trace.rootInput memory cursor.input = state.current.input ∧
    observe trace.rootInput memory cursor.returned = state.current.returned

end ZkEvm.IR.Slices
