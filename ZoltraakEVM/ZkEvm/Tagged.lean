import ZkEvm.MemoryBus

/-! A channel checks its own rows and exposes two bags of tokens.
Disjoint tags let independent channels share one exact permutation. -/
set_option autoImplicit false
namespace ZkEvm.Tagged
open MemoryBus

variable {A B K V : Type}

structure Bags (A : Type) where
  send : List A
  receive : List A

def Bags.balanced (p : Bags A) : Prop := p.send.Perm p.receive

def tag (xs : List A) (ys : List B) : List (A ⊕ B) :=
  xs.map Sum.inl ++ ys.map Sum.inr

def merge (p : Bags A) (q : Bags B) : Bags (A ⊕ B) :=
  ⟨tag p.send q.send, tag p.receive q.receive⟩

private theorem left (xs : List A) (ys : List B) :
    (tag xs ys).filterMap Sum.getLeft? = xs := by
  induction xs with
  | nil => induction ys <;> simp_all [tag]
  | cons _ _ ih => simp [tag] at ih ⊢; exact ih

private theorem right (xs : List A) (ys : List B) :
    (tag xs ys).filterMap Sum.getRight? = ys := by
  induction xs with
  | nil => induction ys <;> simp_all [tag]
  | cons _ _ ih => exact ih

theorem merge_iff (p : Bags A) (q : Bags B) :
    (merge p q).balanced ↔ p.balanced ∧ q.balanced := by
  constructor
  · intro h
    change (tag p.send q.send).Perm (tag p.receive q.receive) at h
    exact ⟨by simpa only [Bags.balanced,left] using h.filterMap Sum.getLeft?,
           by simpa only [Bags.balanced,right] using h.filterMap Sum.getRight?⟩
  · rintro ⟨a,b⟩
    exact (a.map Sum.inl).append (b.map Sum.inr)

/-- A channel is indexed by its source history and endpoints before merging.
Its local relation binds the tokens to that history. -/
abbrev Channel (A : Type) := Bags A → Prop

def accepts (c : Channel A) : Prop := ∃ p, c p ∧ p.balanced

def combine (a : Channel A) (b : Channel B) : Channel (A ⊕ B) :=
  fun r => ∃ p q, a p ∧ b q ∧ r = merge p q

theorem combine_iff (a : Channel A) (b : Channel B) :
    accepts (combine a b) ↔ accepts a ∧ accepts b := by
  constructor
  · rintro ⟨_,⟨p,q,h,k,rfl⟩,eq⟩
    exact ⟨⟨p,h,((merge_iff p q).mp eq).1⟩,⟨q,k,((merge_iff p q).mp eq).2⟩⟩
  · rintro ⟨⟨p,h,x⟩,⟨q,k,y⟩⟩
    exact ⟨_,⟨p,q,h,k,rfl⟩,(merge_iff p q).mpr ⟨x,y⟩⟩

variable [DecidableEq K]

/-- Ordinary sparse KV. A RAMlet specializes the initial map to its default
and hides the final map. No order on keys is required. -/
def cellsChannel (start : KV.Map K V) (ops : List (KV.Op K V)) (stop : KV.Map K V) :
    Channel (Token K V) := fun bags =>
  let keys := touched ops
  (∀ k, k ∉ keys → stop k = start k) ∧
  ∃ rs : List (Row K V), ∃ ft : K → Nat,
    rs.map Row.op = ops ∧ ordered 1 rs ∧
    bags = ⟨cells keys (fun _ => 0) start ++ rs.map giveCell,
            rs.map takeCell ++ cells keys ft stop⟩

theorem cells_iff (start : KV.Map K V) (ops : List (KV.Op K V)) (stop : KV.Map K V) :
    accepts (cellsChannel start ops stop) ↔ Run KV.step start ops stop := by
  rw [MemoryBus.sparse]
  constructor
  · rintro ⟨_,⟨same,rs,ft,path,time,rfl⟩,balance⟩
    exact ⟨same,rs,ft,path,time,balance⟩
  · rintro ⟨same,rs,ft,path,time,balance⟩
    exact ⟨_,⟨same,rs,ft,path,time,rfl⟩,balance⟩
end ZkEvm.Tagged
