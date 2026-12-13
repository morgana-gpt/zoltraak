import ZkEvm.Route

/-! Small rewrite lemmas for opcode authors. They refer to the logical manager
    and hide its product representation. They never unfold the offline checker. -/
set_option autoImplicit false
namespace ZkEvm.Evm.Machine
open Reference Context Lifetime

variable {K X D A : Type}

private theorem nil_iff (base : Step D A) (s t : D) : Run base s [] t ↔ t = s := by
  constructor
  · intro h; cases h; rfl
  · rintro rfl; exact .nil _

private theorem one_iff (base : Step D A) (s t : D) (a : A) : Run base s [a] t ↔ base s a t := by
  constructor
  · intro h; cases h with | cons f r => cases r; exact f
  · intro h; exact .cons h (.nil _)

private theorem local_act (base : Step D A) (sel : Act X → Option A)
    (f : Nat) (e : Act X) (s t : Nat → D) :
    FrameLocal.step (K := K) base sel s (.act f e) t ↔
      ∃ u, Run base (s f) (sel e).toList u ∧ t = KV.put s f u := by
  constructor
  · intro h
    refine ⟨t f, by simpa [FrameLocal.action] using h f, ?_⟩
    funext i
    by_cases eq : i = f
    · subst i; simp
    · simpa [KV.put, FrameLocal.action, eq, nil_iff] using h i
  · rintro ⟨u, run, rfl⟩ i
    by_cases eq : i = f
    · subst i; simpa [FrameLocal.action] using run
    · simp [FrameLocal.action, KV.put, eq, nil_iff]

private theorem put_self (s : Nat → D) (i : Nat) : KV.put s i (s i) = s := by
  funext j
  by_cases h : j = i <;> simp [KV.put,h]

variable {S R B : Type} [DecidableEq K] (b : Boundary S R B) (other : Step B X)

def withStack (s : State K B) (f : Nat) (xs : Stack.State) : State K B :=
  (s.1, KV.put s.2.1 f xs, s.2.2)

theorem stack_iff (i : Site) (op : Stack.Op) (s t : State K B) :
    (manager b other).step s (i.stack op) t ↔
      i.frame = s.1.active ∧
        ∃ xs, Stack.step (s.2.1 i.frame) op xs ∧ t = withStack s i.frame xs := by
  simp only [manager, Manager.both, frames, Manager.project, Site.stack, ctrl, move,
    Option.ite_none_right_eq_some, local_act, stack?, memory?, actions, reversible, effect,
    projectCmd, storage?, object?, extra?, Option.map_none, Option.toList_none, Option.toList_some,
    nil_iff, one_iff, exists_eq_left, put_self, Option.some.injEq, withStack]
  constructor
  · rintro ⟨⟨ok,c⟩, ⟨xs,h,a⟩, d,e,f,g⟩
    exact ⟨ok, xs,h, Prod.ext c.symm (Prod.ext a (Prod.ext d (Prod.ext e (Prod.ext f g))))⟩
  · rintro ⟨ok,xs,h,rfl⟩
    exact ⟨⟨ok,rfl⟩, ⟨xs,h,rfl⟩, rfl,rfl,rfl,rfl⟩

abbrev current (s : State K B) := s.2.2.2.1.now

theorem load_iff (i : Site) (a : Area) (key val : Word) (s t : State K B) :
    (manager b other).step s (i.load a key val) t ↔
      i.frame = s.1.active ∧ current s ⟨a,i.env.owner,key⟩ = val ∧ t = s := by
  simp only [manager, Manager.both, frames, Manager.project, Site.load, ctrl, move,
    Option.ite_none_right_eq_some, local_act, stack?, memory?, actions, reversible, effect,
    projectCmd, storage?, object?, extra?, Option.map_none, Option.map_some,
    Option.toList_none, Option.toList_some, nil_iff, one_iff, exists_eq_left, put_self, Option.some.injEq,
    rollback, Scope.step, KV.step, current]
  constructor
  · rintro ⟨⟨ok,c⟩, a,d,⟨⟨v,m⟩,r⟩,f,g⟩
    have j : t.2.2.2.1 = s.2.2.2.1 := by
      generalize t.2.2.2.1 = y at m r ⊢
      cases y; simp_all
    exact ⟨ok,v, Prod.ext c.symm (Prod.ext a (Prod.ext d (Prod.ext j (Prod.ext f g))))⟩
  · rintro ⟨ok,v,rfl⟩
    exact ⟨⟨ok,rfl⟩, rfl,rfl,⟨⟨v,rfl⟩,rfl⟩,rfl,rfl⟩

abbrev blobs (s : State K B) := s.2.2.2.2.1

theorem object_read_iff (i : Site) (id : Nat) (data : Bytes) (s t : State K B) :
    (manager b other).step s (.act i.frame (.object (.read id data))) t ↔
      i.frame = s.1.active ∧ blobs s id = some data ∧ t = s := by
  simp only [manager, Manager.both, frames, Manager.project, ctrl, move,
    Option.ite_none_right_eq_some, local_act, stack?, memory?, actions, reversible, effect,
    projectCmd, storage?, object?, extra?, Option.map_none, Option.toList_none, Option.toList_some,
    nil_iff, one_iff, exists_eq_left, put_self, Option.some.injEq, Lifetime.global, Objects.step,
    Objects.exec, blobs]
  constructor
  · rintro ⟨⟨ok,c⟩, a,d,e,⟨hit,f⟩,g⟩
    exact ⟨ok,hit, Prod.ext c.symm (Prod.ext a (Prod.ext d (Prod.ext e (Prod.ext f.symm g))))⟩
  · rintro ⟨ok,hit,rfl⟩
    exact ⟨⟨ok,rfl⟩,rfl,rfl,rfl,⟨hit,rfl⟩,rfl⟩

/-- A write changes the visible map and leaves every pending snapshot intact. -/
def withSlot (s : State K B) (k : Key) (v : Word) : State K B :=
  (s.1, s.2.1, s.2.2.1, ⟨KV.put (current s) k v,s.2.2.2.1.saved⟩, s.2.2.2.2)

theorem write_iff (i : Site) (a : Area) (key val : Word) (s t : State K B) :
    (manager b other).step s (.act i.frame (.storage (.write ⟨a,i.env.owner,key⟩ val))) t ↔
      i.frame = s.1.active ∧ t = withSlot s ⟨a,i.env.owner,key⟩ val := by
  simp only [manager, Manager.both, frames, Manager.project, ctrl, move,
    Option.ite_none_right_eq_some, local_act, stack?, memory?, actions, reversible, effect,
    projectCmd, storage?, object?, extra?, Option.map_none, Option.map_some,
    Option.toList_none, Option.toList_some, nil_iff, one_iff, exists_eq_left, put_self, Option.some.injEq,
    rollback, Scope.step, KV.step]
  constructor
  · rintro ⟨⟨ok,c⟩, st,d,⟨m,r⟩,f,g⟩
    have j : t.2.2.2.1 = ⟨KV.put (current s) ⟨a,i.env.owner,key⟩ val,s.2.2.2.1.saved⟩ := by
      generalize t.2.2.2.1 = y at m r ⊢
      cases y; simp_all [current]
    exact ⟨ok, Prod.ext c.symm (Prod.ext st (Prod.ext d (Prod.ext j (Prod.ext f g))))⟩
  · rintro ⟨ok,rfl⟩
    exact ⟨⟨ok,rfl⟩, rfl,rfl,⟨rfl,rfl⟩,rfl,rfl⟩

end ZkEvm.Evm.Machine
