import ZkEvm.IR.Cost

/-! IR3 to IR2 with one inverse write per undo visit.
The proofs of the three specifications are in Schedule. -/
set_option autoImplicit false
namespace ZkEvm.IR.Rollback
open Log
variable {Key Value : Type}

/-- A restore has a start, zero or more undo visits and a final height check.
The ordinary cases have statically bounded ports. -/
inductive Visit (Key Value : Type) where
  | read (key : Key) (value : Value)
  | bareExchange (key : Key) (old value : Value)
  | bare (key : Key) (value : Value)
  | write (key : Key) (value old : Value) (outerDepth : Nat)
  | save (height : Nat)
  | releaseLast (marker : Nat)
  | releaseNested (marker remainingParents : Nat)
  | beginRestore (marker : Nat)
  | undo (key : Key) (old : Value)
  | finishRestore (marker : Nat)

def emit : Visit Key Value → Batch Key Value
  | .read key value => {map := [.read key value]}
  | .bareExchange key old value => {map := [.exchange key old value], cuts := [.height 0]}
  | .bare key value => {map := [.write key value], cuts := [.height 0]}
  | .write key value old depth =>
    ⟨[.exchange key old value], [.replace [] [(key, old)]], [.height (depth+1)]⟩
  | .save height => ⟨[], [.height height], [.replace [] [height]]⟩
  | .releaseLast marker => ⟨[], [.reset], [.replace [marker] [], .height 0]⟩
  | .releaseNested marker remainingParents =>
    ⟨[], [], [.replace [marker] [], .height (remainingParents + 1)]⟩
  | .beginRestore marker => {cuts := [.replace [marker] []]}
  | .undo key old => {map := [.write key old], undo := [.replace [(key, old)] []]}
  | .finishRestore marker => {undo := [.height marker]}

/-- The only persistent helper state is the marker. No command can interleave. -/
inductive Schedule : Option Nat → List (Log.Cmd Key Value) → List (Visit Key Value) → Prop
  | done : Schedule none [] []
  | read {key value commands visits} : Schedule none commands visits →
      Schedule none (.act (.read key value) :: commands) (.read key value :: visits)
  | bare {key value commands visits} : Schedule none commands visits →
      Schedule none (.act (.write key value) :: commands) (.bare key value :: visits)
  | write {key value old depth commands visits} : Schedule none commands visits →
      Schedule none (.act (.write key value) :: commands) (.write key value old depth :: visits)
  | bareExchange {key old value commands visits} : Schedule none commands visits →
      Schedule none (.act (.exchange key old value) :: commands) (.bareExchange key old value :: visits)
  | exchange {key old value depth commands visits} : Schedule none commands visits →
      Schedule none (.act (.exchange key old value) :: commands) (.write key value old depth :: visits)
  | save {height commands visits} : Schedule none commands visits →
      Schedule none (.save :: commands) (.save height :: visits)
  | releaseLast {marker commands visits} : Schedule none commands visits →
      Schedule none (.release :: commands) (.releaseLast marker :: visits)
  | releaseNested {marker remainingParents commands visits} : Schedule none commands visits →
      Schedule none (.release :: commands) (.releaseNested marker remainingParents :: visits)
  | beginRestore {marker commands visits} : Schedule (some marker) commands visits →
      Schedule none (.restore :: commands) (.beginRestore marker :: visits)
  | undo {marker key old commands visits} : Schedule (some marker) commands visits →
      Schedule (some marker) commands (.undo key old :: visits)
  | finishRestore {marker commands visits} : Schedule none commands visits →
      Schedule (some marker) commands (.finishRestore marker :: visits)

def batch (visits : List (Visit Key Value)) : Batch Key Value :=
  ⟨visits.flatMap fun visit => (emit visit).map,
   visits.flatMap fun visit => (emit visit).undo,
   visits.flatMap fun visit => (emit visit).cuts⟩

def lower32 : {TokenType : Type} → IR3 TokenType → IR2 TokenType
  | _, @Code.kv _ Key Value _keyEquality initial operations finalMap => .kv initial operations finalMap
  | _, .ram zero operations => .ram zero operations
  | _, .stack _ operations => .stack (by decide) operations
  | _, @Code.txn _ Key Value _keyEquality _ initial commands finalMap =>
    .choose (Schedule none commands) fun visits =>
      let issued := batch visits
      .both (.kv initial issued.map finalMap) (.both (.stack (by decide) issued.undo)
        (.stack (by decide) (issued.cuts ++ [.height 0])))
  | _, .both left right => .both (lower32 left) (lower32 right)
  | _, .choose allowed body => .choose allowed fun advice => lower32 (body advice)

def compile {TokenType : Type} (code : IR3 TokenType) : IR0 TokenType := lower10 (lower21 (lower32 code))

def countUndo : Visit Key Value → Nat
  | .undo .. => 1
  | _ => 0

def countLogged : Visit Key Value → Nat
  | .write .. => 1
  | _ => 0

def countRestore : Log.Cmd Key Value → Nat
  | .restore => 1
  | _ => 0

/-- Replay authenticates heights, so a scheduled but invalid
sequence of guessed pops cannot be used in the accounting argument. -/
def Accounting (Key Value : Type) : Prop :=
  ∀ (commands : List (Log.Cmd Key Value)) visits before after,
    Schedule none commands visits → Replay before (batch visits) after →
    (visits.map countUndo).sum + after.undo.length ≤
      (visits.map countLogged).sum + before.undo.length ∧
    visits.length = commands.length + (commands.map countRestore).sum +
      (visits.map countUndo).sum ∧
    (batch visits).cost + 2 * after.undo.length ≤
      (commands.map price).sum + 2 * before.undo.length

/-- One visit has at most three command ports, at most two data accesses,
and no operation transports a variable-size stack prefix. -/
def VisitBound (Key Value : Type) : Prop :=
  ∀ visit : Visit Key Value,
    let issued := emit visit
    issued.map.length + issued.undo.length + issued.cuts.length ≤ 3 ∧
    issued.cost ≤ 2 ∧
    (∀ operation ∈ issued.undo, Stack.price operation ≤ 1) ∧
    (∀ operation ∈ issued.cuts, Stack.price operation ≤ 1)

def LoweringCorrect : Prop :=
  ∀ {TokenType : Type} (code : IR3 TokenType), holds code ↔ holds (lower32 code)

end ZkEvm.IR.Rollback
