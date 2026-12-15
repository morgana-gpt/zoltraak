import Lean
import ZkEvm.EVM.Scalar.Fusion
set_option autoImplicit false
namespace ZkEvm.EVM.Scalar

structure Cost {A : Type} (code : M A) (budget : Nat) : Prop where
  bound : ∀ {cursor result events}, Script.Local (code cursor) result events → events.length ≤ budget

namespace Cost
variable {A B : Type} {budget : Nat}

theorem weaken {code : M A} {n : Nat} (head : Cost code n) (fits : n ≤ budget) :
    Cost code budget :=
  ⟨fun {_ _ _} run => Nat.le_trans (head.bound run) fits⟩

theorem bind {p : M A} {next : A → M B} {n : Nat} (head : Cost p n) (fits : n ≤ budget)
    (tail : ∀ a, Cost (next a) (budget - n)) : Cost (p >>= next) budget := by
  constructor
  intro cursor result events checked
  have split := (Script.local_bind (p cursor) (fun pair => next pair.1 pair.2) result events).mp checked
  obtain ⟨⟨a, middle⟩, before, after, rfl, first, last⟩ := split
  have := head.bound first
  have := (tail a).bound last
  rw [List.length_append]; omega

theorem pure (value : A) : Cost (Pure.pure value) budget := by
  constructor
  intro cursor result events checked
  change Script.Local (.pure (value, cursor)) result events at checked
  cases checked; exact Nat.zero_le _

theorem rejectCost : Cost (reject (A := A)) budget := by
  constructor
  intro cursor result events checked
  cases checked

theorem getCost : Cost (get : M Cursor) 0 := by
  constructor
  intro cursor result events checked
  change Script.Local (.pure (cursor, cursor)) result events at checked
  cases checked; exact Nat.le_refl _

theorem modifyCost (f : Cursor → Cursor) : Cost (modify f) 0 := by
  constructor
  intro cursor result events checked
  change Script.Local (.pure ((), f cursor)) result events at checked
  cases checked; exact Nat.le_refl _

theorem readCost (cell : Cell) : Cost (read cell) 1 := by
  constructor
  intro cursor result events checked
  change Script.Local (.ask (.read cell) fun v => .pure (v, cursor)) result events at checked
  cases checked with
  | ask rest => cases rest; exact Nat.le_refl _

theorem writeCost (cell : Cell) (value : Value) : Cost (write cell value) 1 := by
  constructor
  intro cursor result events checked
  change Script.Local (.ask (.write cell value) fun v => .pure (v, cursor)) result events at checked
  cases checked with
  | ask rest => cases rest; exact Nat.le_refl _

theorem branch {cond : Prop} [Decidable cond] {p q : M A}
    (yes : Cost p budget) (no : Cost q budget) : Cost (if cond then p else q) budget := by
  split <;> assumption

open Lean Elab Tactic Meta in
elab "use_cost" : tactic => do
  let target ← instantiateMVars (← getMainTarget)
  unless target.isAppOf ``Cost do failure
  let code := target.getAppArgs[1]!.headBeta
  let bound := code.isAppOf ``Bind.bind
  let action := if bound then code.getAppArgs[4]!.headBeta else code
  let some fn := action.getAppFn.constName? | failure
  if fn == ``Pure.pure then
    evalTactic (← `(tactic| exact Cost.pure _))
    return
  if fn == ``reject then
    evalTactic (← `(tactic| exact Cost.rejectCost))
    return
  let proof := mkIdent (``Cost ++ Name.mkSimple (fn.getString! ++ "Cost"))
  unless (← getEnv).contains proof.getId do failure
  if bound then
    evalTactic (← `(tactic| refine Cost.bind ($proof ..) (by decide) ?_))
  else
    evalTactic (← `(tactic| exact Cost.weaken ($proof ..) (by decide)))

macro "simple_cost" : tactic => `(tactic|
  repeat' first
    | use_cost
    | (intro)
    | dsimp only
    | (split))

theorem readWordCost (cell : Cell) : Cost (readWord cell) 1 := by unfold readWord; simple_cost
theorem readSliceCost (cell : Cell) : Cost (readSlice cell) 1 := by unfold readSlice; simple_cost
theorem contextOfCost (id : Nat) : Cost (contextOf id) 1 := by unfold contextOf; simple_cost
theorem currentCost : Cost current 1 := by unfold current contextOf; simple_cost
theorem parentCost : Cost parent 1 := by unfold parent; simple_cost
theorem infoCost (id : Nat) : Cost (info id) 1 := by unfold info; simple_cost
theorem freshCost : Cost fresh 0 := by unfold fresh; simple_cost
theorem lookupCost (key : Location) : Cost (lookup key) 1 := by unfold lookup; simple_cost
theorem replaceCost (key : Location) (old next : Datum) : Cost (replace key old next) 2 := by
  unfold replace; simple_cost
theorem rewindOneCost : Cost rewindOne 2 := by unfold rewindOne; simple_cost
theorem pushCost (v : Word) : Cost (push v) 1 := by unfold push; simple_cost

theorem popCost : Cost pop 1 := by unfold pop; simple_cost
theorem dupCost (index : Nat) : Cost (dup index) 2 := by unfold dup; simple_cost
theorem swapCost (index : Nat) : Cost (swap index) 4 := by unfold swap; simple_cost
theorem viewCost (source : Source) : Cost (view source) 1 := by unfold view; simple_cost
theorem blockCost (d : Devices) (region : Region) (index : Nat) : Cost (block d region index) 1 := by
  unfold block; simple_cost
theorem windowCost (d : Devices) (source : Slice) (index size : Nat) :
    Cost (window d source index size) 2 := by unfold window; simple_cost
theorem mergeCost (key : Cell) (mask value : Word) : Cost (merge key mask value) 2 := by
  unfold merge; simple_cost
theorem storeWordCost (offset : Nat) (value : Word) (single : Bool) :
    Cost (storeWord offset value single) 4 := by unfold storeWord; simple_cost
theorem copyOneCost (d : Devices) (plan : Copy) : Cost (copyOne d plan) 4 := by
  unfold copyOne; simple_cost
theorem fetchCost (index : Nat) : Cost (fetch index) 1 := by unfold fetch; simple_cost
theorem scanOneCost (d : Devices) (id skip : Nat) (state : Stream) :
    Cost (scanOne d id skip state) 4 := by unfold scanOne; simple_cost
theorem finishImageCost (id : Nat) (state : Stream) :
    Cost (finishImage id state) 2 := by unfold finishImage; simple_cost

theorem assignCost (key : Location) (data : Datum) : Cost (assign key data) 3 := by
  unfold assign; simple_cost
theorem changeCost (target : Address) (update : Header → Header) :
    Cost (change target update) 3 := by unfold change; simple_cost
theorem markCost (key : Location) : Cost (mark key) 3 := by unfold mark; simple_cost
theorem isWarmCost (owner : Address) : Cost (isWarm owner) 1 := by unfold isWarm; simple_cost
theorem inspectCost (owner : Address) (touch : Bool) : Cost (inspect owner touch) 5 := by
  unfold inspect; simple_cost
theorem sloadCost (key : Word) : Cost (sload key) 6 := by unfold sload; simple_cost
theorem occupancyCost (owner : Address) (account : Header) : Cost (occupancy owner account) 1 := by
  unfold occupancy; simple_cost
theorem saveCost (key value : Word) (refund : Int) : Cost (save key value refund) 11 := by
  unfold save; simple_cost
theorem initAccountCost (target : Address) : Cost (initAccount target) 6 := by
  unfold initAccount; simple_cost
theorem transferCost (sender target : Address) (value : Word) :
    Cost (transfer sender target value) 6 := by unfold transfer; simple_cost
theorem destroyCost (target : Address) : Cost (destroy target) 15 := by
  unfold destroy; simple_cost
theorem logCost (topics : List Word) (range : Range) : Cost (log topics range) 11 := by
  unfold log; simple_cost

theorem nextRewindCost (mark : Nat) : Cost (nextRewind mark) 0 := by
  unfold nextRewind; simple_cost
theorem tickCost (d : Devices) (job : Job) : Cost (tick d job) 6 := by
  cases job <;> unfold tick <;> simple_cost
theorem enterCost (d : Devices) (context : Context) (input : Range)
    (registers : Registers) (resume : Resume) : Cost (enter d context input registers resume) 5 := by
  unfold enter; simple_cost
theorem leaveCost (commit : Bool) (output : Source) : Cost (leave commit output) 3 := by
  unfold leave; simple_cost

set_option maxHeartbeats 1000000 in
theorem startCost (d : Devices) (command : Command) : Cost (start d command) 15 := by
  cases command <;> unfold start <;> simple_cost

theorem performCost (d : Devices) (work : Work) : Cost (perform d work) 15 := by
  unfold perform; simple_cost
theorem bootImageCost (msg : Message) (id : Nat) : Cost (bootImage msg id) 3 := by
  unfold bootImage; simple_cost

theorem payCost (msg : Message) (account : Header) : Cost (pay msg account) 2 := by
  unfold pay; simple_cost

theorem creditCost (msg : Message) (account : Header) : Cost (credit msg account) 2 := by
  unfold credit; simple_cost

theorem prepareCost (msg : Message) : Cost (prepare msg) 10 := by
  unfold prepare; simple_cost

theorem bootCost (msg : Message) : Cost (boot msg) 10 := by
  unfold boot; simple_cost
end Cost

theorem transition_bound {d : Devices} {before after ops}
    (checked : localStep d before ops after) : List.length ops ≤ 15 := by
  obtain ⟨events, accepted, rfl⟩ := checked
  rw [List.length_map]
  rcases before with ⟨work | result | msg, cursor⟩
  · simp only [script] at accepted
    split at accepted
    · exact (Cost.performCost d work).bound accepted
    · cases accepted
  · cases accepted
  · exact Nat.le_trans ((Cost.bootCost msg).bound accepted) (by decide)

end ZkEvm.EVM.Scalar
