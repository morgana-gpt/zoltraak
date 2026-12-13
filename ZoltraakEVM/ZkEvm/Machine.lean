import ZkEvm.Lifetime
import ZkEvm.FrameLocal
import ZkEvm.Resources

/-! One message execution after the transaction prelude and before settlement.
    The action sum is the wire format between local components and services.
    Storage, stack, memory and immutable bytes have distinct semantics.
    X lets the fork add another reversible state machine, e.g. warm sets. -/
set_option autoImplicit false
namespace ZkEvm.Evm.Machine
open Reference Context Lifetime

abbrev Slots := KV.Map Key Word
abbrev SlotOp := KV.Op Key Word

inductive Act (X : Type) where
  | stack (op : Stack.Op)
  | memory (op : Memory.Op)
  | storage (op : SlotOp)
  | object (op : Objects.Op)
  | extra (op : X)
  deriving Repr, DecidableEq

abbrev Wire (K X : Type) := Event K (Act X)

variable {S R K X B : Type}

def stack? : Act X → Option Stack.Op | .stack x => some x | _ => none
def memory? : Act X → Option Memory.Op | .memory x => some x | _ => none
def storage? : Act X → Option SlotOp | .storage x => some x | _ => none
def object? : Act X → Option Objects.Op | .object x => some x | _ => none
def extra? : Act X → Option X | .extra x => some x | _ => none

/-- The claim must bind all externally observable endpoints. Private object
    allocations can be hidden. The limit counts suspended callers. -/
structure Boundary (S R B : Type) where
  limit : Nat
  why : R → Exit
  slots : Claim S R → Slots
  slotsEnd : Claim S R → Slots → Prop
  objects : Claim S R → Objects.State
  objectsEnd : Claim S R → Objects.State → Prop
  extra : Claim S R → B
  extraEnd : Claim S R → B → Prop

def frames {A D : Type} (base : Step D A) (init : D) (sel : Act X → Option A) :
    Manager S (Wire K X) R (Nat → D) :=
  ⟨fun _ _ => init, FrameLocal.step base sel, fun _ _ => True⟩

theorem frames_iff {A D : Type} (base : Step D A) (init : D) (sel : Act X → Option A)
    (q : Claim S R) (es : List (Wire K X)) :
    (frames base init sel).service q es ↔ FrameLocal.valid base init sel es := by
  rw [← FrameLocal.online_iff]
  simp only [Manager.service, frames, and_true]

abbrev State (K B : Type) := Control K × (Nat → Stack.State) × (Nat → Memory.State) ×
  Scope.State Slots × Objects.State × Scope.State B

variable (b : Boundary S R B) (other : Step B X)

/-- Online interpretation for reference and opcode proofs. In particular the
    saved callers, stack, memory and immutable objects have no rollback log. -/
def manager [DecidableEq K] : Manager S (Wire K X) R (State K B) :=
  let control : Manager S (Wire K X) R (Control K) :=
    ⟨fun _ => {}, ctrl b.limit, fun _ => closed⟩
  let stacks := frames Stack.step Stack.init (stack? (X := X))
  let bytes := frames Memory.step Memory.init (memory? (X := X))
  let slots := (rollback b.slots KV.step b.why b.slotsEnd).project (reversible storage?)
  let blobs := (Lifetime.global b.objects Objects.step b.objectsEnd).project (actions object?)
  let more := (rollback b.extra other b.why b.extraEnd).project (reversible extra?)
  control.both (stacks.both (bytes.both (slots.both (blobs.both more))))

/-- Each backend sees just its own observations. Per-frame checks can be
    implemented by one shared argument over tagged addresses. -/
structure Checks (S R K X : Type) where
  control : List (Wire K X) → Prop
  stack : List Stack.Op → Prop
  memory : List Memory.Op → Prop
  slots : Claim S R → List (Scope.Cmd SlotOp) → Prop
  objects : Claim S R → List Objects.Op → Prop
  extra : Claim S R → List (Scope.Cmd X) → Prop

def check (why : R → Exit) (c : Checks S R K X) : Service S (Wire K X) R :=
  fun q es =>
    c.control es ∧
    (∀ i, c.stack (FrameLocal.project stack? i es)) ∧
    (∀ i, c.memory (FrameLocal.project memory? i es)) ∧
    c.slots q (Lifetime.bracket (es.flatMap (reversible storage?)) (why q.output)) ∧
    c.objects q (es.flatMap (actions object?)) ∧
    c.extra q (Lifetime.bracket (es.flatMap (reversible extra?)) (why q.output))

def logical [DecidableEq K] : Checks S R K X where
  control := validControl b.limit
  stack xs := ∃ t, Run Stack.step Stack.init xs t
  memory xs := ∃ t, Run Memory.step Memory.init xs t
  slots q xs := ∃ t, Scope.accepts KV.step (b.slots q) xs t ∧ b.slotsEnd q t
  objects q xs := ∃ t, Run Objects.step (b.objects q) xs t ∧ b.objectsEnd q t
  extra q xs := ∃ t, Scope.accepts other (b.extra q) xs t ∧ b.extraEnd q t

theorem split [DecidableEq K] (q : Claim S R) (es : List (Wire K X)) :
    (manager b other).service q es ↔ check b.why (logical b other) q es := by
  unfold manager
  simp only [Manager.both_iff, frames_iff, Manager.project_iff, rollback_iff]
  rfl

/-- Equality of each observable history language is a sufficient replacement
    condition. It can be proved independently for each backend. -/
structure Agrees (a c : Checks S R K X) : Prop where
  control : ∀ es, a.control es ↔ c.control es
  stack : ∀ xs, a.stack xs ↔ c.stack xs
  memory : ∀ xs, a.memory xs ↔ c.memory xs
  slots : ∀ q xs, a.slots q xs ↔ c.slots q xs
  objects : ∀ q xs, a.objects q xs ↔ c.objects q xs
  extra : ∀ q xs, a.extra q xs ↔ c.extra q xs

theorem replace [DecidableEq K] {c : Checks S R K X}
    (ok : Agrees (logical b other) c) (q : Claim S R) (es : List (Wire K X)) :
    (manager b other).service q es ↔ check b.why c q es := by
  rw [split]
  exact and_congr (ok.control es) (and_congr (forall_congr' fun _ => ok.stack _)
    (and_congr (forall_congr' fun _ => ok.memory _)
      (and_congr (ok.slots _ _) (and_congr (ok.objects _ _) (ok.extra _ _)))))

variable {a c : Checks S R K X}

/-- Change one argument without restating the other laws. -/
theorem Agrees.newStack (ok : Agrees a c) (next : List Stack.Op → Prop)
    (law : ∀ xs, a.stack xs ↔ next xs) : Agrees a {c with stack := next} :=
  { ok with stack := law }

theorem Agrees.newMemory (ok : Agrees a c) (next : List Memory.Op → Prop)
    (law : ∀ xs, a.memory xs ↔ next xs) : Agrees a {c with memory := next} :=
  { ok with memory := law }

theorem Agrees.newStorage (ok : Agrees a c)
    (next : Claim S R → List (Scope.Cmd SlotOp) → Prop)
    (law : ∀ q xs, a.slots q xs ↔ next q xs) : Agrees a {c with slots := next} :=
  { ok with slots := law }

end ZkEvm.Evm.Machine
