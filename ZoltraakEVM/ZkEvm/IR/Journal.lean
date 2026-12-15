import ZkEvm.IR.Stack

/-! A restore is a top-window pop. The marker determines the exact window
length. The popped pairs determine every inverse write in order. -/
set_option autoImplicit false
namespace ZkEvm.IR.Log
open KV
variable {Key Value : Type}

structure Batch (Key Value : Type) where
  map : List (Op Key Value) := []
  undo : List (Stack.Op (Key × Value)) := []
  cuts : List (Stack.Op Nat) := []

abbrev Cmd (Key Value : Type) := Scope.Cmd (Op Key Value)

def inverse (record : Key × Value) : Op Key Value := .write record.1 record.2

/-- Advice is restricted to scalar heights, old values and popped records.
No snapshot or private stack state is an input to this relation. -/
inductive Issue : Cmd Key Value → Batch Key Value → Prop
  | read (key value) : Issue (.act (.read key value)) {map := [.read key value]}
  | bare (key value) : Issue (.act (.write key value)) {map := [.write key value], cuts := [.height 0]}
  | write (key value old outerDepth) : Issue (.act (.write key value))
      ⟨[.exchange key old value],[.replace [] [(key, old)]],[.height (outerDepth+1)]⟩
  | bareExchange (key old value) : Issue (.act (.exchange key old value))
      {map := [.exchange key old value], cuts := [.height 0]}
  | exchange (key old value outerDepth) : Issue (.act (.exchange key old value))
      ⟨[.exchange key old value],[.replace [] [(key, old)]],[.height (outerDepth+1)]⟩
  | save (undoHeight) : Issue .save ⟨[],[.height undoHeight],[.replace [] [undoHeight]]⟩
  | release (mark outerDepth) : Issue .release
      ⟨[], if outerDepth = 0 then [.reset] else [],[.replace [mark] [], .height outerDepth]⟩
  | restore (mark : Nat) (records : List (Key × Value)) : Issue .restore
      ⟨records.map inverse,[.replace records [], .height mark],[.replace [mark] []]⟩

def Replay (before : Journal.Book Key Value) (batch : Batch Key Value) (after : Journal.Book Key Value) : Prop :=
  Run Stack.step before.undo batch.undo after.undo ∧ Run Stack.step before.cuts batch.cuts after.cuts

theorem empty {Payload : Type} {before after : List Payload} : Run Stack.step before [] after ↔ after = before := by
  constructor
  · intro run; cases run; rfl
  · rintro rfl; exact .nil _

theorem head {Payload : Type} {before after : List Payload} {operation operations} :
    Run Stack.step before (operation :: operations) after ↔
      ∃ middle, Stack.step before operation middle ∧ Run Stack.step middle operations after := by
  constructor
  · intro run; cases run with | cons run remainingRun => exact ⟨_, run, remainingRun⟩
  · rintro ⟨_, run, remainingRun⟩; exact .cons run remainingRun

theorem decode {command : Cmd Key Value} {batch : Batch Key Value} {before after}
    (localOk : Issue command batch) (replay : Replay before batch after) : History.undo before command batch.map after := by
  rcases before with ⟨undoRecords, markers⟩
  rcases after with ⟨finalUndo, finalMarkers⟩
  cases localOk with
  | read =>
    simp [Replay, empty] at replay
    obtain ⟨rfl, rfl⟩ := replay
    exact ⟨none, rfl⟩
  | bare | bareExchange =>
    simp [Replay, head, empty, Stack.step] at replay
    obtain ⟨rfl, rfl, rfl⟩ := replay
    exact ⟨none, rfl⟩
  | write key value old depth | exchange key old value depth =>
    simp [Replay, head, empty, Stack.step] at replay
    obtain ⟨rfl, len, rfl⟩ := replay
    cases finalMarkers with
    | nil => contradiction
    | cons => exact ⟨some old, rfl⟩
  | save undoHeight =>
    simp [Replay, head, empty, Stack.step] at replay
    obtain ⟨⟨rfl, rfl⟩, rfl⟩ := replay
    exact ⟨none, rfl⟩
  | release mark depth =>
    cases depth <;> simp [Replay, head, empty, Stack.step] at replay
    all_goals
      obtain ⟨rfl, rfl, len⟩ := replay
      cases finalMarkers <;> simp_all [History.undo, Journal.expand]
  | restore mark records =>
    simp [Replay, head, empty, Stack.step] at replay
    obtain ⟨⟨rfl, rfl⟩, rfl⟩ := replay
    refine ⟨none, ?_⟩
    simp [Journal.expand, inverse]

theorem encode {command : Cmd Key Value} {mapOps before after} (expansion : History.undo before command mapOps after) :
    ∃ batch, Issue command batch ∧ Replay before batch after ∧ batch.map = mapOps := by
  obtain ⟨hint, expansion⟩ := expansion
  rcases before with ⟨undoRecords, markers⟩
  cases command with
  | act op =>
    cases op with
    | read key value =>
      cases expansion
      exact ⟨_, .read key value, ⟨.nil _, .nil _⟩, rfl⟩
    | exchange key old value =>
      cases markers with
      | nil =>
        cases expansion
        exact ⟨_, .bareExchange key old value, ⟨.nil _, .cons ⟨rfl, rfl⟩ (.nil _)⟩, rfl⟩
      | cons marker remainingMarkers =>
        cases expansion
        exact ⟨_, .exchange key old value remainingMarkers.length,
          ⟨.cons ⟨undoRecords, rfl, rfl⟩ (.nil _), .cons ⟨rfl, rfl⟩ (.nil _)⟩, rfl⟩
    | write key value =>
      cases markers with
      | nil =>
        cases expansion
        exact ⟨_, .bare key value, ⟨.nil _, .cons ⟨rfl, rfl⟩ (.nil _)⟩, rfl⟩
      | cons marker remainingMarkers =>
        cases hint with
        | none => contradiction
        | some old =>
          cases expansion
          exact ⟨_, .write key value old remainingMarkers.length,
            ⟨.cons ⟨undoRecords, rfl, rfl⟩ (.nil _), .cons ⟨rfl, rfl⟩ (.nil _)⟩, rfl⟩
  | save =>
    cases expansion
    exact ⟨_, .save undoRecords.length, ⟨.cons ⟨rfl, rfl⟩ (.nil _), .cons ⟨markers, rfl, rfl⟩ (.nil _)⟩, rfl⟩
  | release =>
    cases markers with
    | nil => contradiction
    | cons mark rest =>
      cases expansion
      refine ⟨_, .release mark rest.length, ⟨?_, .cons ⟨rest, rfl, rfl⟩
        (.cons ⟨rfl, rfl⟩ (.nil _))⟩, rfl⟩
      cases rest
      · exact .cons rfl (.nil _)
      · exact .nil _
  | restore =>
    cases markers with
    | nil => contradiction
    | cons mark rest =>
      simp only [Journal.expand] at expansion
      by_cases bad : mark > undoRecords.length
      · simp [bad] at expansion
      simp [bad] at expansion
      obtain ⟨rfl, rfl⟩ := expansion
      refine ⟨_, .restore mark (undoRecords.take (undoRecords.length-mark)), ⟨.cons
        ⟨undoRecords.drop (undoRecords.length-mark),(List.take_append_drop _ _).symm, rfl⟩
        (.cons ⟨?_, rfl⟩ (.nil _)), .cons ⟨rest, rfl, rfl⟩ (.nil _)⟩, by simp; rfl⟩
      simp; omega

/-- Concatenate the three projections of the very same issued batches. -/
inductive Lower : List (Cmd Key Value) → Batch Key Value → Prop
  | nil : Lower [] {}
  | cons {command commands batch remainingBatch} : Issue command batch → Lower commands remainingBatch →
      Lower (command :: commands) ⟨batch.map ++ remainingBatch.map, batch.undo ++ remainingBatch.undo, batch.cuts ++ remainingBatch.cuts⟩

theorem history {commands : List (Cmd Key Value)} {before after mapOps} :
    History.Emits History.undo before commands mapOps after ↔
      ∃ batch, Lower commands batch ∧ Replay before batch after ∧ batch.map = mapOps := by
  constructor
  · intro run
    induction run with
    | nil => exact ⟨_, .nil, ⟨.nil _, .nil _⟩, rfl⟩
    | cons first _ inductionHypothesis =>
      obtain ⟨batch, issue, ⟨undoStep, markerStep⟩, rfl⟩ := encode first
      obtain ⟨remainingBatch, tail, ⟨undoTail, markerTail⟩, rfl⟩ := inductionHypothesis
      exact ⟨_, .cons issue tail, ⟨undoStep.append undoTail, markerStep.append markerTail⟩, rfl⟩
  · rintro ⟨batch, low, replay, rfl⟩
    induction low generalizing before with
    | nil =>
      rcases before with ⟨undoRecords, markers⟩
      rcases after with ⟨finalUndo, finalMarkers⟩
      simp [Replay, empty] at replay
      obtain ⟨rfl, rfl⟩ := replay
      exact .nil _
    | @cons command commands batch remainingBatch first _ inductionHypothesis =>
      obtain ⟨undoRecords, undoStep, undoTail⟩ := Run.splitAt batch.undo remainingBatch.undo replay.1
      obtain ⟨markers, markerStep, markerTail⟩ := Run.splitAt batch.cuts remainingBatch.cuts replay.2
      exact .cons (decode (after := ⟨undoRecords, markers⟩) first ⟨undoStep, markerStep⟩) (inductionHypothesis ⟨undoTail, markerTail⟩)

/-- Empty marker stack at exit is authenticated by a final height request. -/
theorem correct [DecidableEq Key] (start stop : Map Key Value) (commands : List (Cmd Key Value)) :
    Scope.accepts KV.step start commands stop ↔
    ∃ batch, Lower commands batch ∧ Run KV.step start batch.map stop ∧
      (∃ undoRecords, Run Stack.step [] batch.undo undoRecords) ∧
      (∃ markers, Run Stack.step [] (batch.cuts ++ [.height 0]) markers) := by
  have law := History.journal_correct (K := Key) (V := Value) (check := Run KV.step)
    (fun _ _ _ => Iff.rfl) start commands (fun finalMap => finalMap = stop)
  simp only [exists_eq_right] at law
  rw [law]
  constructor
  · rintro ⟨before, mapOps, _, run, closed, valid, rfl⟩
    obtain ⟨batch, low, ⟨undoRun, markerRun⟩, rfl⟩ := history.mp run
    exact ⟨batch, low, valid, ⟨_, undoRun⟩, ⟨_, markerRun.append (.cons ⟨by simp [closed], rfl⟩ (.nil _))⟩⟩
  · rintro ⟨batch, low, valid, ⟨undoRecords, undoRun⟩, ⟨markers, markerRun⟩⟩
    obtain ⟨remainingMarkers, pre, last⟩ := Run.splitAt batch.cuts [.height 0] markerRun
    have zero : remainingMarkers = [] := by simpa [head, empty, Stack.step] using
      (show ∃ finalMarkers, Run Stack.step remainingMarkers [.height 0] finalMarkers from ⟨_, last⟩)
    exact ⟨⟨undoRecords, remainingMarkers⟩, _, _, history.mpr ⟨batch, low, ⟨undoRun, pre⟩, rfl⟩, zero, valid, rfl⟩

end ZkEvm.IR.Log
