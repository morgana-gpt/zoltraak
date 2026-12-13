import ZkEvm.IR.Journal
import ZkEvm.ResourceChannels

/-! Typed resource programs. A leaf fixes an ordered history. A product
separates namespaces, while 'choose' binds private advice shared by its
subprograms. The index is the token type after all lowerings. -/
set_option autoImplicit false
namespace ZkEvm.IR
open MemoryBus

abbrev StackToken (Value : Type) := Token Nat (Option Value)
abbrev LogToken (Key Value : Type) := Token Key Value ⊕ (StackToken (Key × Value) ⊕ StackToken Nat)

inductive Code (level : Nat) : Type → Type 1 where
  | kv {Key Value : Type} [DecidableEq Key] (start : KV.Map Key Value) (ops : List (KV.Op Key Value))
      (stop : KV.Map Key Value) : Code level (Token Key Value)
  | ram {Value : Type} (zero : Value) (ops : List (KV.Op Nat Value)) : Code level (Token Nat Value)
  | stack {Value : Type} (enabled : 2 ≤ level) (ops : List (Stack.Op Value)) : Code level (StackToken Value)
  | txn {Key Value : Type} [DecidableEq Key] (enabled : 3 ≤ level)
      (start : KV.Map Key Value) (ops : List (Log.Cmd Key Value)) (stop : KV.Map Key Value) :
      Code level (LogToken Key Value)
  | both {LeftToken RightToken : Type} (left : Code level LeftToken) (right : Code level RightToken) : Code level (LeftToken ⊕ RightToken)
  | choose {Advice TokenType : Type} (allowed : Advice → Prop) (body : Advice → Code level TokenType) : Code level TokenType

abbrev IR3 := Code 3
abbrev IR2 := Code 2
abbrev IR1 := Code 1
abbrev IR0 := Tagged.Channel

variable {level : Nat} {TokenType : Type}

def holds : {TokenType : Type} → Code level TokenType → Prop
  | _, @Code.kv _ Key Value _keyEquality initialMap operations finalState => Run KV.step initialMap operations finalState
  | _, .ram zero operations => ∃ finalState, Run KV.step (fun _ => zero) operations finalState
  | _, .stack _ operations => ∃ finalState, Run Stack.step [] operations finalState
  | _, @Code.txn _ Key Value _keyEquality _ initialMap operations finalState => Scope.accepts KV.step initialMap operations finalState
  | _, .both left right => holds left ∧ holds right
  | _, .choose allowed body => ∃ advice, allowed advice ∧ holds (body advice)

def lower32 : {TokenType : Type} → IR3 TokenType → IR2 TokenType
  | _, @Code.kv _ Key Value _keyEquality initialMap operations finalMap => .kv initialMap operations finalMap
  | _, .ram defaultValue operations => .ram defaultValue operations
  | _, .stack _ operations => .stack (by decide) operations
  | _, @Code.txn _ Key Value _keyEquality _ initialMap operations finalMap => .choose (Log.Lower operations) fun batch =>
      .both (.kv initialMap batch.map finalMap) (.both (.stack (by decide) batch.undo)
        (.stack (by decide) (batch.cuts ++ [.height 0])))
  | _, .both left right => .both (lower32 left) (lower32 right)
  | _, .choose allowed body => .choose allowed fun advice => lower32 (body advice)

def lower21 : {TokenType : Type} → IR2 TokenType → IR1 TokenType
  | _, @Code.kv _ Key Value _keyEquality initialMap operations finalMap => .kv initialMap operations finalMap
  | _, .ram defaultValue operations => .ram defaultValue operations
  | _, .stack _ operations => .choose (fun accesses => ∃ finalHeight, History.Emits Stack.emit 0 operations accesses finalHeight)
      fun accesses => .ram none accesses
  | _, @Code.txn _ Key Value _keyEquality enabled .. => False.elim (by omega)
  | _, .both left right => .both (lower21 left) (lower21 right)
  | _, .choose allowed body => .choose allowed fun advice => lower21 (body advice)

def lower10 : {TokenType : Type} → IR1 TokenType → IR0 TokenType
  | _, @Code.kv _ Key Value _keyEquality initialMap operations finalMap => Tagged.cellsChannel initialMap operations finalMap
  | _, .ram defaultValue operations => Tagged.ramlet defaultValue operations
  | _, .stack enabled .. => False.elim (by omega)
  | _, @Code.txn _ Key Value _keyEquality enabled .. => False.elim (by omega)
  | _, .both left right => Tagged.combine (lower10 left) (lower10 right)
  | _, .choose allowed body => fun messages => ∃ advice, allowed advice ∧ lower10 (body advice) messages

theorem lower32_iff (code : IR3 TokenType) : holds code ↔ holds (lower32 code) := by
  induction code with
  | kv | ram | stack => rfl
  | txn _ initialMap operations finalMap => exact Log.correct initialMap finalMap operations
  | both left right leftProof rightProof => exact and_congr leftProof rightProof
  | choose allowed body inductionHypothesis => exact exists_congr fun advice => and_congr Iff.rfl (inductionHypothesis advice)

theorem lower21_iff (code : IR2 TokenType) : holds code ↔ holds (lower21 code) := by
  induction code with
  | kv | ram => rfl
  | txn enabled => omega
  | stack _ operations =>
    rw [holds, Stack.correct]
    constructor
    · rintro ⟨finalHeight, accesses, finalCells, emit, run⟩
      exact ⟨accesses, ⟨finalHeight, emit⟩, finalCells, run⟩
    · rintro ⟨accesses, ⟨finalHeight, emit⟩, finalCells, run⟩
      exact ⟨finalHeight, accesses, finalCells, emit, run⟩
  | both left right leftProof rightProof => exact and_congr leftProof rightProof
  | choose allowed body inductionHypothesis => exact exists_congr fun advice => and_congr Iff.rfl (inductionHypothesis advice)

theorem lower10_iff (code : IR1 TokenType) : holds code ↔ Tagged.accepts (lower10 code) := by
  induction code with
  | kv initialMap operations finalMap => exact (Tagged.cells_iff initialMap operations finalMap).symm
  | ram defaultValue operations => exact (Tagged.ramlet_iff defaultValue operations).symm
  | stack enabled | txn enabled => omega
  | both left right leftProof rightProof => exact (and_congr leftProof rightProof).trans (Tagged.combine_iff _ _).symm
  | choose allowed body inductionHypothesis =>
    constructor
    · rintro ⟨advice, valid, high⟩
      obtain ⟨messages, low, balance⟩ := (inductionHypothesis advice).mp high
      exact ⟨messages, ⟨advice, valid, low⟩, balance⟩
    · rintro ⟨messages, ⟨advice, valid, low⟩, balance⟩
      exact ⟨advice, valid,(inductionHypothesis advice).mpr ⟨messages, low, balance⟩⟩

def compile (code : IR3 TokenType) : IR0 TokenType := lower10 (lower21 (lower32 code))

theorem compile_iff (code : IR3 TokenType) : holds code ↔ Tagged.accepts (compile code) :=
  (lower32_iff code).trans ((lower21_iff _).trans (lower10_iff _))

end ZkEvm.IR
