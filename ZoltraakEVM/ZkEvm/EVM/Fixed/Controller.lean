import ZkEvm.EVM.Fixed.Count

/-! One controller visit certifies at most two scalar declarations. The
account cursor and hash state are private. Public data enter as packets
on the same visit that emits the corresponding declaration. -/
set_option autoImplicit false
namespace ZkEvm.EVM.Fixed
open Scalar Roots Lowering

inductive Mode where
  | idle
  | scan (s : Scan)
  | counting (owner : Address) (s : Counter)

inductive Action where
  | plain (row : Row) (segment : Segment)
  | beginImage (source : Source) (size : Nat)
  | feed (s : Scan) (chunk : Chunk)
  | finishImage (s : Scan)
  | beginCount (owner : Address) (segment : Segment)
  | walk (segment : Segment)
  | endCount (owner : Address) (n : Nat)

def countRow (owner : Address) (n : Nat) : Row :=
  immutable (.cardinality owner) (.state (.count n))

def Action.rows : Action → List Row
  | .plain row _ => [row]
  | .feed s chunk => s.words chunk
  | .finishImage s => s.metadata
  | .endCount owner n => [countRow owner n]
  | _ => []

def Action.segment : Action → Segment
  | .plain _ segment | .beginCount _ segment | .walk segment => segment
  | _ => ⟨[], by decide, by simp⟩

def Action.consume (action : Action) := action.rows.flatMap packets
def Action.produce (action : Action) : List Wire := action.rows.map Sum.inl

theorem Action.inputBound (action : Action) : action.consume.length ≤ 1 := by
  cases action with
  | plain row _ => simp only [consume, rows, List.flatMap_singleton, packets]; split <;> simp
  | feed s _ | finishImage s =>
    cases h : s.source <;> simp [consume, rows, Scan.words, Scan.metadata, h, packets,
      immutable, contextDefault]
  | _ => simp [consume, rows, countRow, packets, immutable, contextDefault]

theorem Action.outputBound (action : Action) : action.produce.length ≤ 2 := by
  cases action with
  | feed s _ | finishImage s =>
    cases h : s.source <;> simp [produce, rows, Scan.words, Scan.metadata, h]
  | _ => simp [produce, rows]

inductive Read (tx : Input) : Step Mode Action
  | plain {row : Row} {segment : Segment} :
      sourceOf row.1 = none → countOf row.1 = none →
      (contextDefault row.1 = none → segment.read (opening tx.initialRoot row.1) = some row.2.1) →
      Read tx .idle (.plain row segment) .idle
  | beginImage {source : Source} {size} : source.allowed tx size →
      Read tx .idle (.beginImage source size) (.scan (Scan.start source size))
  | feed {s : Scan} {chunk} : s.accepts chunk →
      Read tx (.scan s) (.feed s chunk) (.scan (s.next chunk))
  | finishImage {s : Scan} : s.offset = s.size → Keccak.finish s.sponge = s.source.digest tx →
      Read tx (.scan s) (.finishImage s) .idle
  | beginCount {owner} {segment : Segment} {s : Counter} :
      segment.read (Count.start tx.initialRoot owner) = some s.val →
      Read tx .idle (.beginCount owner segment) (.counting owner s)
  | walk {owner} {segment : Segment} {s t : Counter} :
      s.val.pending ≠ [] → segment.read s.val.next = some t.val →
      Read tx (.counting owner s) (.walk segment) (.counting owner t)
  | endCount {owner} {s : Counter} : s.val.pending = [] →
      Read tx (.counting owner s) (.endCount owner s.val.leaves) .idle

def pass (stmt : Statement) (ledger : Ledger) : List Row → Proof Ledger
  | [] => pure ledger
  | row :: rows => do
    let next ← advance stmt.input.initialRoot stmt.claim.result ledger row
    pass stmt next rows

def Apply (stmt : Statement) : Step Ledger Action := fun ledger action next =>
  action.segment.read (pass stmt ledger action.rows) = some next

structure State where
  statement : Statement
  previous : Option Cell
  mode : Mode
  ledger : Ledger

def first (stmt : Statement) : State :=
  ⟨stmt, none, .idle, ⟨stmt.input.initialRoot, none⟩⟩

def step : Step State Action := fun before action after =>
  before.statement = after.statement ∧ Next before.previous action.rows after.previous ∧
  Read before.statement.input before.mode action after.mode ∧
  Apply before.statement before.ledger action after.ledger

def endpoints (stmt : Statement) (cursor : Cursor) : Compact × Compact :=
  (⟨Scalar.root stmt.input.message, trivial⟩, ⟨Scalar.terminal stmt.claim.result cursor, trivial⟩)

def settled (stmt : Statement) (last : Ledger) (segment : Segment) : Prop :=
  segment.read (settle stmt.input.initialRoot stmt.claim.result last) =
    some stmt.claim.finalRoot

def controller : Chain Statement Fact Wire State Action where
  boundary stmt initial last endpoint :=
    initial = first stmt ∧ last.mode = .idle ∧ (∃ segment, settled stmt last.ledger segment) ∧
    ∃ cursor, endpoint = .inr (endpoints stmt cursor)
  step := step
  consume := Action.consume
  produce := Action.produce
  inputBound := Action.inputBound
  outputBound := Action.outputBound

abbrev compiled (pre : Precompiles) := Network.link controller.table (client pre)

def allRows (events : List Action) := events.flatMap Action.rows

theorem project {start events last} (ran : Run step start events last) :
    start.statement = last.statement ∧ Next start.previous (allRows events) last.previous ∧
    Run (Read start.statement.input) start.mode events last.mode ∧
    Run (Apply start.statement) start.ledger events last.ledger := by
  induction ran with
  | nil start => exact ⟨rfl, by simp [Next, Sorted, allRows], .nil _, .nil _⟩
  | cons head _ smaller =>
    obtain ⟨eq, sorted, read, applied⟩ := head
    obtain ⟨eq', rest, reads, commits⟩ := smaller
    rw [← eq] at reads commits
    exact ⟨eq.trans eq', sorted.join rest, .cons read reads, .cons applied commits⟩

/-- Zip independent opening and update runs. Strict global ordering of
the declarations supplies every local predecessor check. -/
theorem schedule {stmt : Statement} {start events finish ledger last}
    (reads : Run (Read stmt.input) start events finish)
    (updates : Run (Apply stmt) ledger events last)
    (sorted : Sorted (allRows events)) {cursor : Option Cell}
    (earlier : ∀ key ∈ cursor, ∀ row ∈ allRows events, order key < order row.1) :
    ∃ finalKey, Run step ⟨stmt, cursor, start, ledger⟩ events ⟨stmt, finalKey, finish, last⟩ := by
  induction reads generalizing ledger cursor with
  | nil => cases updates; exact ⟨cursor, .nil _⟩
  | @cons start action next rest finish read _ shorter =>
    cases updates with
    | @cons _ _ middle _ _ update tail =>
      change Sorted (action.rows ++ allRows rest) at sorted
      obtain ⟨front, remaining, ordered⟩ := List.pairwise_append.mp sorted
      let current := (action.rows.getLast?.map Prod.fst).or cursor
      have before : Next cursor action.rows current :=
        ⟨front, fun key member row mem => earlier key member row (List.mem_append_left _ mem), rfl⟩
      have after : ∀ key ∈ current, ∀ row ∈ allRows rest, order key < order row.1 := by
        intro key member row mem
        unfold current at member
        cases eq : action.rows.getLast? with
        | none =>
          rw [eq] at member
          exact earlier key member row (List.mem_append_right _ mem)
        | some previous =>
          rw [eq] at member
          have same : previous.1 = key := Option.some.inj member
          rw [← same]
          exact ordered previous (List.mem_of_getLast? eq) row mem
      obtain ⟨finalKey, ran⟩ := shorter tail remaining after
      exact ⟨finalKey, .cons (t := ⟨stmt, current, next, middle⟩) ⟨rfl, before, read, update⟩ ran⟩

end ZkEvm.EVM.Fixed
