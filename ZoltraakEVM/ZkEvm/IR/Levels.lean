import ZkEvm.IR.Journal
import ZkEvm.ResourceChannels

/-! Typed resource programs. A leaf fixes an ordered history. A product
separates namespaces, while 'choose' binds private advice shared by its
subprograms. The index is the token type after all lowerings. -/
set_option autoImplicit false
namespace ZkEvm.IR
open MemoryBus

abbrev StackToken (V : Type) := Token Nat (Option V)
abbrev LogToken (K V : Type) := Token K V ⊕ (StackToken (K × V) ⊕ StackToken Nat)

inductive Code (level : Nat) : Type → Type 1 where
  | kv {K V : Type} [DecidableEq K] (start : KV.Map K V) (ops : List (KV.Op K V))
      (stop : KV.Map K V) : Code level (Token K V)
  | ram {V : Type} (zero : V) (ops : List (KV.Op Nat V)) : Code level (Token Nat V)
  | stack {V : Type} (enabled : 2 ≤ level) (ops : List (Stack.Op V)) : Code level (StackToken V)
  | txn {K V : Type} [DecidableEq K] (enabled : 3 ≤ level)
      (start : KV.Map K V) (ops : List (Log.Cmd K V)) (stop : KV.Map K V) :
      Code level (LogToken K V)
  | both {A B : Type} (a : Code level A) (b : Code level B) : Code level (A ⊕ B)
  | choose {X A : Type} (ok : X → Prop) (body : X → Code level A) : Code level A

abbrev IR3 := Code 3
abbrev IR2 := Code 2
abbrev IR1 := Code 1
abbrev IR0 := Tagged.Channel

variable {n : Nat} {T : Type}

def holds : {T : Type} → Code n T → Prop
  | _, @Code.kv _ K V _inst s xs t => Run KV.step s xs t
  | _, .ram zero xs => ∃ t, Run KV.step (fun _ => zero) xs t
  | _, .stack _ xs => ∃ t, Run Stack.step [] xs t
  | _, @Code.txn _ K V _inst _ s xs t => Scope.accepts KV.step s xs t
  | _, .both a b => holds a ∧ holds b
  | _, .choose ok f => ∃ x, ok x ∧ holds (f x)

def lower32 : {T : Type} → IR3 T → IR2 T
  | _, @Code.kv _ K V _inst s xs t => .kv s xs t
  | _, .ram z xs => .ram z xs
  | _, .stack _ xs => .stack (by decide) xs
  | _, @Code.txn _ K V _inst _ s xs t => .choose (Log.Lower xs) fun x =>
      .both (.kv s x.map t) (.both (.stack (by decide) x.undo)
        (.stack (by decide) (x.cuts ++ [.height 0])))
  | _, .both a b => .both (lower32 a) (lower32 b)
  | _, .choose ok f => .choose ok fun x => lower32 (f x)

def lower21 : {T : Type} → IR2 T → IR1 T
  | _, @Code.kv _ K V _inst s xs t => .kv s xs t
  | _, .ram z xs => .ram z xs
  | _, .stack _ xs => .choose (fun ops => ∃ h, History.Emits Stack.emit 0 xs ops h)
      fun ops => .ram none ops
  | _, @Code.txn _ K V _inst h .. => False.elim (by omega)
  | _, .both a b => .both (lower21 a) (lower21 b)
  | _, .choose ok f => .choose ok fun x => lower21 (f x)

def lower10 : {T : Type} → IR1 T → IR0 T
  | _, @Code.kv _ K V _inst s xs t => Tagged.cellsChannel s xs t
  | _, .ram z xs => Tagged.ramlet z xs
  | _, .stack h .. => False.elim (by omega)
  | _, @Code.txn _ K V _inst h .. => False.elim (by omega)
  | _, .both a b => Tagged.combine (lower10 a) (lower10 b)
  | _, .choose ok f => fun p => ∃ x, ok x ∧ lower10 (f x) p

theorem lower32_iff (p : IR3 T) : holds p ↔ holds (lower32 p) := by
  induction p with
  | kv | ram | stack => rfl
  | txn _ s xs t => exact Log.correct s t xs
  | both a b ia ib => exact and_congr ia ib
  | choose ok f ih => exact exists_congr fun x => and_congr Iff.rfl (ih x)

theorem lower21_iff (p : IR2 T) : holds p ↔ holds (lower21 p) := by
  induction p with
  | kv | ram => rfl
  | txn h => omega
  | stack _ xs =>
    rw [holds,Stack.correct]
    constructor
    · rintro ⟨h,ops,t,emit,run⟩
      exact ⟨ops,⟨h,emit⟩,t,run⟩
    · rintro ⟨ops,⟨h,emit⟩,t,run⟩
      exact ⟨h,ops,t,emit,run⟩
  | both a b ia ib => exact and_congr ia ib
  | choose ok f ih => exact exists_congr fun x => and_congr Iff.rfl (ih x)

theorem lower10_iff (p : IR1 T) : holds p ↔ Tagged.accepts (lower10 p) := by
  induction p with
  | kv s xs t => exact (Tagged.cells_iff s xs t).symm
  | ram z xs => exact (Tagged.ramlet_iff z xs).symm
  | stack h | txn h => omega
  | both a b ia ib => exact (and_congr ia ib).trans (Tagged.combine_iff _ _).symm
  | choose ok f ih =>
    constructor
    · rintro ⟨x,valid,high⟩
      obtain ⟨p,low,eq⟩ := (ih x).mp high
      exact ⟨p,⟨x,valid,low⟩,eq⟩
    · rintro ⟨p,⟨x,valid,low⟩,eq⟩
      exact ⟨x,valid,(ih x).mpr ⟨p,low,eq⟩⟩

def compile (p : IR3 T) : IR0 T := lower10 (lower21 (lower32 p))

theorem compile_iff (p : IR3 T) : holds p ↔ Tagged.accepts (compile p) :=
  (lower32_iff p).trans ((lower21_iff _).trans (lower10_iff _))

end ZkEvm.IR
