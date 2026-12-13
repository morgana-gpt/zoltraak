import ZkEvm.MemoryBus

/-! A channel checks its own rows and exposes two bags of tokens.
Disjoint tags let independent channels share one exact permutation. -/
set_option autoImplicit false
namespace ZkEvm.Tagged
open MemoryBus

variable {TokenType LeftToken RightToken Key Value : Type}

structure Bags (TokenType : Type) where
  send : List TokenType
  receive : List TokenType

def Bags.balanced (bags : Bags TokenType) : Prop := bags.send.Perm bags.receive

def tag (leftTokens : List LeftToken) (rightTokens : List RightToken) : List (LeftToken ⊕ RightToken) :=
  leftTokens.map Sum.inl ++ rightTokens.map Sum.inr

def merge (leftBags : Bags LeftToken) (rightBags : Bags RightToken) : Bags (LeftToken ⊕ RightToken) :=
  ⟨tag leftBags.send rightBags.send, tag leftBags.receive rightBags.receive⟩

private theorem left (leftTokens : List LeftToken) (rightTokens : List RightToken) :
    (tag leftTokens rightTokens).filterMap Sum.getLeft? = leftTokens := by
  induction leftTokens with
  | nil => induction rightTokens <;> simp_all [tag]
  | cons _ _ ih => simp [tag] at ih ⊢; exact ih

private theorem right (leftTokens : List LeftToken) (rightTokens : List RightToken) :
    (tag leftTokens rightTokens).filterMap Sum.getRight? = rightTokens := by
  induction leftTokens with
  | nil => induction rightTokens <;> simp_all [tag]
  | cons _ _ ih => exact ih

theorem merge_iff (leftBags : Bags LeftToken) (rightBags : Bags RightToken) :
    (merge leftBags rightBags).balanced ↔ leftBags.balanced ∧ rightBags.balanced := by
  constructor
  · intro balance
    change (tag leftBags.send rightBags.send).Perm (tag leftBags.receive rightBags.receive) at balance
    exact ⟨by simpa only [Bags.balanced,left] using balance.filterMap Sum.getLeft?,
           by simpa only [Bags.balanced,right] using balance.filterMap Sum.getRight?⟩
  · rintro ⟨leftBalance,rightBalance⟩
    exact (leftBalance.map Sum.inl).append (rightBalance.map Sum.inr)

/-- A channel is indexed by its source history and endpoints before merging.
Its local relation binds the tokens to that history. -/
abbrev Channel (TokenType : Type) := Bags TokenType → Prop

def accepts (channel : Channel TokenType) : Prop := ∃ bags, channel bags ∧ bags.balanced

def combine (leftChannel : Channel LeftToken) (rightChannel : Channel RightToken) : Channel (LeftToken ⊕ RightToken) :=
  fun combined => ∃ leftBags rightBags, leftChannel leftBags ∧ rightChannel rightBags ∧ combined = merge leftBags rightBags

theorem combine_iff (leftChannel : Channel LeftToken) (rightChannel : Channel RightToken) :
    accepts (combine leftChannel rightChannel) ↔ accepts leftChannel ∧ accepts rightChannel := by
  constructor
  · rintro ⟨_,⟨leftBags,rightBags,leftValid,rightValid,rfl⟩,balance⟩
    exact ⟨⟨leftBags,leftValid,((merge_iff leftBags rightBags).mp balance).1⟩,⟨rightBags,rightValid,((merge_iff leftBags rightBags).mp balance).2⟩⟩
  · rintro ⟨⟨leftBags,leftValid,leftBalance⟩,⟨rightBags,rightValid,rightBalance⟩⟩
    exact ⟨_,⟨leftBags,rightBags,leftValid,rightValid,rfl⟩,(merge_iff leftBags rightBags).mpr ⟨leftBalance,rightBalance⟩⟩

variable [DecidableEq Key]

/-- Ordinary sparse KV. A RAMlet specializes the initial map to its default
and hides the final map. No order on keys is required. -/
def cellsChannel (start : KV.Map Key Value) (operations : List (KV.Op Key Value)) (stop : KV.Map Key Value) :
    Channel (Token Key Value) := fun bags =>
  let keys := touched operations
  (∀ key, key ∉ keys → stop key = start key) ∧
  ∃ rows : List (Row Key Value), ∃ finalTime : Key → Nat,
    rows.map Row.op = operations ∧ ordered 1 rows ∧
    bags = ⟨cells keys (fun _ => 0) start ++ rows.map giveCell,
            rows.map takeCell ++ cells keys finalTime stop⟩

theorem cells_iff (start : KV.Map Key Value) (operations : List (KV.Op Key Value)) (stop : KV.Map Key Value) :
    accepts (cellsChannel start operations stop) ↔ Run KV.step start operations stop := by
  rw [MemoryBus.sparse]
  constructor
  · rintro ⟨_,⟨same,rows,finalTime,path,time,rfl⟩,balance⟩
    exact ⟨same,rows,finalTime,path,time,balance⟩
  · rintro ⟨same,rows,finalTime,path,time,balance⟩
    exact ⟨_,⟨same,rows,finalTime,path,time,rfl⟩,balance⟩
end ZkEvm.Tagged
