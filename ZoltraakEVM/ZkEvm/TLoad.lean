import ZkEvm.AccessProof
import ZkEvm.Deterministic

/-! TLOAD after opcode fetch. The enclosing interpreter supplies the current
    site and gas. Its next PC and unwind on fault belong to the enclosing loop.
    Transient reads are allowed in static mode. See EIP-1153. -/
set_option autoImplicit false
namespace ZkEvm.Evm.TLoad
open Script Machine

inductive Query where
  | pop
  | get (key : Word)
  | push (value : Word)

def Answer : Query → Type
  | .pop => Option Word
  | .get _ => Word
  | .push _ => Unit

inductive Outcome where
  | fault
  | resume (gasLeft : Nat)
  deriving Repr, DecidableEq

def body (gas : Nat) : Code Answer Outcome :=
  if gas < 100 then .pure .fault
  else .ask .pop fun
    | none => .pure .fault
    | some k => .ask (.get k) fun v => .ask (.push v) fun _ => .pure (.resume (gas - 100))

variable {K X B S R : Type} (i : Site)

def emit : Sigma Answer → Wire K X
  | ⟨.pop, a⟩ => match (a : Option Word) with
    | none => i.stack (.height 0)
    | some k => i.stack (.pop k)
  | ⟨.get k, v⟩ => i.load .transient k v
  | ⟨.push v, _⟩ => i.stack (.push v)

/-- Untrusted response choices affect only the transcript. The service
    authenticates every answer, including the claim of an empty stack. -/
def legal (gas : Nat) (out : Outcome) (xs : List (Wire K X)) : Prop :=
  ports (emit i) (body gas) out xs

private def active : Handler Answer (State K B)
  | .pop, s =>
    match s.2.1 i.frame with
    | [] => some (none, s)
    | k :: rest =>
      if rest.length ≤ 1024 then some (some k, withStack s i.frame rest) else none
  | .get k, s => some (current s ⟨.transient,i.env.owner,k⟩,s)
  | .push v, s =>
    let next := v :: s.2.1 i.frame
    if next.length ≤ 1024 then some ((), withStack s i.frame next) else none

def handler : Handler Answer (State K B) :=
  fun q s => if i.frame = s.1.active then active i q s else none

variable [DecidableEq K] (b : Machine.Boundary S R B) (other : Step B X)

omit [DecidableEq K] in
private theorem put_back (s : State K B) :
    withStack s i.frame (s.2.1 i.frame) = s := by
  have same : KV.put s.2.1 i.frame (s.2.1 i.frame) = s.2.1 := by
    funext j; by_cases h : j = i.frame <;> simp [KV.put, h]
  simp [withStack,same]

theorem request_iff (s : State K B) (e : Sigma Answer) (t : State K B) :
    Script.step (handler i) s e t ↔ (manager b other).step s (emit i e) t := by
  rcases e with ⟨q, a⟩
  cases q with
  | get k =>
    change Word at a
    simp [emit, Machine.load_iff, Script.step, handler, active, eq_comm (a := t), Answer, Prod.mk.injEq]
  | pop =>
    change Option Word at a
    cases a <;> simp only [emit, Machine.stack_iff, Script.step, handler, active]
    · cases hs : s.2.1 i.frame <;>
        simp [Stack.step, Stack.exec, eq_comm (a := t), Answer, Prod.mk.injEq]
      have h := put_back i s
      rw [hs] at h
      simp [h]
    · cases hs : s.2.1 i.frame <;>
        simp [Stack.step, Stack.exec, Stack.Op.pop, and_assoc, and_left_comm, eq_comm (a := t), Answer, Prod.mk.injEq]
  | push v =>
    change Unit at a
    cases a
    simp [emit, Machine.stack_iff, Script.step, handler, active, Stack.step, Stack.Op.push,
      Stack.exec, and_assoc, eq_comm (a := t), Answer, Prod.mk.injEq]

/-- For every entry service state, local acceptance and actual replay are
    equivalent to generating the unique successful transcript of the body. -/
theorem exact_run (s : State K B) (gas : Nat) (out : Outcome) (t : State K B)
    (xs : List (Wire K X)) :
    legal i gas out xs ∧ Run (manager b other).step s xs t ↔
      ∃ es, run (handler i) s (body gas) = some (out,t,es) ∧ es.map (emit i) = xs :=
  ports_iff (emit i) (handler i) _ (request_iff i b other) _ _ _ _ _

/-- Independent result formula. The fault branch hands control to the unwinder
    without changing services. A successful load changes only the top word. -/
def expected (s : State K B) (gas : Nat) : Outcome × State K B :=
  if gas < 100 then (.fault,s) else
  match s.2.1 i.frame with
  | [] => (.fault,s)
  | k :: rest =>
    let v := current s ⟨.transient,i.env.owner,k⟩
    (.resume (gas-100), withStack s i.frame (v :: rest))

omit [DecidableEq K] in
private theorem last_stack (s : State K B) (a b : Stack.State) :
    withStack (withStack s i.frame a) i.frame b = withStack s i.frame b := by
  have last : KV.put (KV.put s.2.1 i.frame a) i.frame b = KV.put s.2.1 i.frame b := by
    funext j; by_cases h : j = i.frame <;> simp [KV.put,h]
  simp [withStack, last]

omit [DecidableEq K] in
theorem generate (s : State K B) (gas : Nat) (live : i.frame = s.1.active)
    (bound : (s.2.1 i.frame).length ≤ 1024) :
    ∃ es, run (handler i) s (body gas) =
      some ((expected i s gas).1,(expected i s gas).2, es) := by
  by_cases h : gas < 100
  · simp [body, expected, h, run]
  cases hs : s.2.1 i.frame with
  | nil => simp [body, expected, h, run, handler, ← live, active, hs]
  | cons k tail =>
    have len : tail.length ≤ 1023 := by rw [hs, List.length_cons] at bound; omega
    have small : tail.length ≤ 1024 := by omega
    have live' : i.frame = (withStack s i.frame tail).1.active := live
    have top : (withStack s i.frame tail).2.1 i.frame = tail := KV.same _ _ _
    have slots : current (withStack s i.frame tail) = current s := rfl
    simp [body, expected, h, run, handler, active, ← live, hs, len, small, ← live', top, slots,
      last_stack]

theorem result_iff (s t : State K B) (gas : Nat) (out : Outcome)
    (live : i.frame = s.1.active) (bound : (s.2.1 i.frame).length ≤ 1024) :
    (∃ xs, legal i gas out xs ∧ Run (manager b other).step s xs t) ↔
      (out,t) = expected i s gas := by
  obtain ⟨es, generated⟩ := generate i s gas live bound
  constructor
  · rintro ⟨xs,ok⟩
    obtain ⟨_, witness, _⟩ := (exact_run i b other _ _ _ _ _).mp ok
    have eq := Option.some.inj (witness.symm.trans generated)
    exact congrArg (fun p => (p.1,p.2.1)) eq
  · intro ok
    refine ⟨es.map (emit i), (exact_run i b other _ _ _ _ _).mpr ⟨es,?_,rfl⟩⟩
    rw [generated, ← ok]

end ZkEvm.Evm.TLoad
