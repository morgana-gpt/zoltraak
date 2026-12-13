import ZkEvm.TLoad
import ZkEvm.OpcodeId

/-! An opcode-sized fragment. "halt" returns from the fragment, including
    when the enclosing EVM should advance. Version = number of service events. -/
set_option autoImplicit false
namespace ZkEvm.Evm.TLoad
open Dispatch Machine OpcodeId

structure Input where
  site : Site
  gas : Nat

abbrev Row (K X : Type) := Edge Input (Wire K X) Outcome
variable {K X : Type}

def accepts (e : Row K X) : Prop :=
  ∃ r, e.dst = .halt r ∧ legal e.src.site e.src.gas r e.events

private theorem lengths (e : Row K X) (ok : accepts e) :
    e.events.length = 0 ∨ e.events.length = 1 ∨ e.events.length = 3 := by
  obtain ⟨r, _, es, loc, eq⟩ := ok
  rw [← eq, List.length_map]
  unfold body at loc
  split at loc
  · cases loc; exact .inl rfl
  · cases loc with
    | @ask _ _ a _ _ h =>
      change Option Word at a
      cases a with
      | none => cases h; exact .inr (.inl rfl)
      | some k =>
        cases h with
        | ask h => cases h with
          | ask h => cases h; exact .inr (.inr rfl)

def row (n : Nat) : Body Input (Wire K X) Outcome Unit where
  count := n
  relation a := accepts ⟨a.input, List.ofFn a.effects, a.output⟩

def rows : Table Input (Wire K X) Outcome Unit where
  entry op v := if op = 0x5c ∧ (v.val = 0 ∨ v.val = 1 ∨ v.val = 3) then some (row v.val) else none
  reserved := rfl

def fetch (_ : Input) : Byte := 0x5c

def program : Abstract.Program Input (Wire K X) Outcome Unit Tag :=
  OpcodeId.program fetch () rows

theorem each (i : Tag) : (program (K := K) (X := X)).soundAt accepts i := by
  apply OpcodeId.soundAt fetch () rows
  intro op v b hit e l l' _ holds
  simp only [rows] at hit
  split at hit
  · cases hit
    obtain ⟨f,eq,h⟩ := holds
    rcases e with ⟨s,xs,d⟩
    change xs = List.ofFn f at eq
    subst xs
    exact h
  · contradiction

def choose : Planner Input (Wire K X) Outcome Unit Byte where
  ok _ _ := True
  pick _ e := (⟨e.events.length % 256, by omega⟩, ())

def plan : Planner Input (Wire K X) Outcome Unit Tag := OpcodeId.planner fetch choose

theorem cover : Covers (accepts (K := K) (X := X)) program.variants plan := by
  apply OpcodeId.covers fetch () rows
  intro l e _ good
  have sizes := lengths e good
  have small : e.events.length % 256 = e.events.length := Nat.mod_eq_of_lt (by omega)
  refine ⟨⟨row e.events.length, ?_, ?_⟩, trivial⟩
  · simp only [rows, choose, fetch, small, sizes, and_self, ↓reduceIte]
  · let f : Fin e.events.length → Wire K X := fun j => e.events[j.val]
    have same : List.ofFn f = e.events := List.ofFn_getElem
    refine ⟨f,same.symm,?_⟩
    change accepts ⟨e.src,List.ofFn f,e.dst⟩
    rw [same]
    exact good

theorem once {i : Input} {r : Outcome} {xs : List (Row K X)}
    (path : Run (flow accepts) (.go i) xs (.halt r)) : xs.length = 1 := by
  cases path with
  | cons first tail =>
    obtain ⟨_, ⟨_, h, _⟩, rfl⟩ := first
    rw [h] at tail
    cases tail with
    | nil => rfl
    | cons second _ => cases second.1

variable {S R B : Type} [DecidableEq K] (b : Machine.Boundary S R B) (other : Step B X)
    (s t : State K B)

def fragment : Policy Input (Wire K X) Outcome where
  legal := accepts
  service _ xs := Run (manager b other).step s xs t

theorem source_iff (q : Claim Input Outcome) (live : q.input.site.frame = s.1.active)
    (bound : (s.2.1 q.input.site.frame).length ≤ 1024) :
    source (fragment b other s t) q ↔
      (q.output,t) = expected q.input.site s q.input.gas := by
  rw [← result_iff q.input.site b other s t q.input.gas q.output live bound]
  constructor
  · rintro ⟨xs, path, ops⟩
    obtain ⟨⟨i,es,d⟩, rfl⟩ := List.length_eq_one_iff.mp (once path)
    cases path with
    | cons first tail =>
      cases tail
      obtain ⟨h, ⟨r,eq,ok⟩, dst⟩ := first
      change Next.go q.input = Next.go i at h
      change Next.halt q.output = d at dst
      change d = .halt r at eq
      cases h; subst d; cases eq
      exact ⟨es,ok,by simpa [fragment] using ops⟩
  · rintro ⟨es,ok,ops⟩
    exact ⟨[⟨q.input,es,.halt q.output⟩],.cons ⟨rfl,⟨_,rfl,ok⟩,rfl⟩ (.nil _),
      by simpa [fragment] using ops⟩

end ZkEvm.Evm.TLoad
