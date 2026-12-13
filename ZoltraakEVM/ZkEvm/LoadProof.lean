import ZkEvm.Example

/-! A word-addressed memory service discharges the read replies of the MLOAD example. -/
set_option autoImplicit false
namespace ZkEvm.Example
open Dispatch Evm

def expected (m : Nat → Word) (i : Input) : Option Word :=
  if i.gas < i.required then none else
    let k := i.addr / 32
    if i.addr % 32 = 0 then some (m k)
    else some (combine (m k) (m (k + 1)) (i.addr % 32))

def policy (m : Nat → Word) : Policy Input Request (Option Word) where
  legal := legal
  service _ es := Run KV.step m es m

theorem one_edge {i : Input} {xs : List Load} {r : Option Word}
    (path : Run (flow legal) (.go i) xs (.halt r)) : xs.length = 1 := by
  cases path with
  | cons first tail =>
    cases tail with
    | nil => rfl
    | cons second _ =>
      obtain ⟨_, ok, rfl⟩ := first
      have next := second.1
      simp [legal, fail, single, pair, next] at ok

private theorem replay (m : Nat → Word) (q : Claim Input (Option Word)) :
    source (policy m) q ↔
      ∃ es, legal ⟨q.input, es, .halt q.output⟩ ∧ Run KV.step m es m := by
  constructor
  · rintro ⟨xs, path, ops⟩
    obtain ⟨⟨i, es, dst⟩, rfl⟩ := List.length_eq_one_iff.mp (one_edge path)
    cases path with
    | cons first tail =>
      cases tail
      obtain ⟨h, ok, e⟩ := first
      change Next.go q.input = Next.go i at h
      change Next.halt q.output = dst at e
      cases h
      subst dst
      exact ⟨es, ok, by simpa [policy] using ops⟩
  · rintro ⟨es, ok, ops⟩
    exact ⟨[⟨q.input, es, .halt q.output⟩], .cons ⟨rfl, ok, rfl⟩ (.nil _),
      by simpa [policy] using ops⟩

private theorem read_cons (m : Nat → Word) (k : Nat) (v : Word) (es : List Request) :
    Run KV.step m (.read k v :: es) m ↔ m k = v ∧ Run KV.step m es m := by
  constructor
  · intro h
    cases h with
    | cons first tail =>
      obtain ⟨eq, rfl⟩ := first
      exact ⟨eq, tail⟩
  · rintro ⟨eq, tail⟩
    exact .cons ⟨eq, rfl⟩ tail

theorem load_iff (m : Nat → Word) (q : Claim Input (Option Word)) :
    source (policy m) q ↔ q.output = expected m q.input := by
  rw [replay]
  have empty : Run KV.step m [] m := .nil _
  by_cases gas : q.input.gas < q.input.required
  · simp [expected, legal, gas, fail, and_assoc, empty]
  · by_cases aligned : q.input.addr % 32 = 0
    · simp [expected, legal, gas, aligned, single]
      constructor
      · rintro ⟨_, ⟨a, rfl, result⟩, reads⟩
        simp [read_cons, empty] at reads
        rw [reads]
        exact result
      · intro result
        exact ⟨_, ⟨_, rfl, result⟩, by simp [read_cons, empty]⟩
    · simp [expected, legal, gas, aligned, pair]
      constructor
      · rintro ⟨_, ⟨a, b, rfl, result⟩, reads⟩
        simp [read_cons, empty] at reads
        rw [reads.1, reads.2]
        exact result
      · intro result
        exact ⟨_, ⟨_, _, rfl, result⟩, by simp [read_cons, empty]⟩

end ZkEvm.Example
