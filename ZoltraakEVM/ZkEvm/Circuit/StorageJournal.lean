import ZkEvm.Circuit.Integers

/-! The three undo cells at one trail index are declared and visited
together. Their common timestamp is an invariant of the owned append
and rollback writers. Initial values are zero; rollback clears popped
triples without resetting their timestamps. Thus appends consume literal
zero values at the owned logical head and retain genuine prior timestamps.
No ordinary journal read/write service is added. -/
set_option autoImplicit false
namespace ZkEvm.Circuit
open Std.Tactic.BVDecide

/-- The frontier is the earliest clock of the next head observation.
Every observing component binds its incoming frontier and advances it even
when the head is unchanged. Rollback restores its completion clock. -/
def storageJournalHead (frontier top : PortWord) : Array PortWord :=
  #[constantWord 21,inputWord 0,frontier,top]

/-- A head event at the authenticated current clock may follow skipped
nonjournal events, and must not precede the previous head frontier. -/
def journalFrontierGuard (previousFrontier currentClock : BVExpr 64) : BVExpr 64 :=
  borrow currentClock previousFrontier

def storageJournalDeclaration (cursor : PortWord) : Array PortWord :=
  #[constantWord 23,inputWord 0,cursor,inputWord 2,inputWord 3]

/-- Variables 0–3 are run, preceding key plus one, limit and final clock.
Each row adds key, common last timestamp and three final 256-bit cells. -/
def declareJournalWords (count : Fin 9) : Except String NamedCircuit := do
  let mut widths := Array.replicate 4 64
  for _ in [:count.val] do widths := widths ++ #[64,64,256,256,256]
  let key := fun row => scalarInput (4 + 5 * row)
  let stamp := fun row => scalarInput (5 + 5 * row)
  let last := if count.val = 0 then scalarInput 1 else
    add64 (key (count.val - 1)) (scalarConstant 1)
  let mut guards := []
  for row in [:count.val] do
    let before := if row = 0 then scalarInput 1 else
      add64 (key (row - 1)) (scalarConstant 1)
    guards := guards ++ [borrow (key row) before,
      zeroExtend (.un .not (scalarLess (key row) (scalarInput 2))) 63,
      borrow (scalarInput 3) (stamp row)]
  let ⟨_, expr⟩ := packWords (last :: guards)
  let mut sends := #[storageJournalDeclaration (outputWord 0)]
  let mut receives := #[storageJournalDeclaration (inputWord 1)]
  for row in [:count.val] do
    let first := 4 + 14 * row
    for cell in [:3] do
      sends := sends.push (memory (8 + cell) (inputWord 0) (inputWord first)
        (constantWord 0) #[constantWord 0,constantWord 0,constantWord 0,constantWord 0])
      receives := receives.push (memory (8 + cell) (inputWord 0) (inputWord first)
        (inputWord (first + 1)) (laneInputs (first + 2 + 4 * cell) 4))
  return {
    name := s!"declare_journal_{count.val}"
    circuit := ← lower widths expr
    zeroOutputs := (Array.range (64 * guards.length)).map (· + 64)
    sends
    receives }

def declareJournalAnchor : Except String NamedCircuit := do
  return {
    name := "declare_journal_anchor"
    circuit := ← lower (Array.replicate 4 64) (scalarInput 1)
    sends := #[storageJournalDeclaration (constantWord 0)]
    receives := #[#[constantWord 24,inputWord 0,inputWord 2,inputWord 3],
      storageJournalDeclaration (inputWord 1)] }

def storageJournalWorkers : Except String (Array NamedCircuit) := do
  let mut result := #[← declareJournalAnchor]
  for count in List.finRange 9 do
    if count.val > 0 then result := result.push (← declareJournalWords count)
  return result

end ZkEvm.Circuit
