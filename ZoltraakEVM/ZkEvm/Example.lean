import ZkEvm.Calls
import ZkEvm.Components

/-! A single MLOAD subproblem after address and full expansion cost have been
    computed. No claim is made about gas computation or the rest of the opcode. -/
set_option autoImplicit false
namespace ZkEvm.Example
open Dispatch Evm

structure Input where
  addr : Nat
  gas : Nat
  required : Nat
  deriving Repr, DecidableEq

inductive Tag where
  | fault | aligned | split
  deriving Repr, DecidableEq

abbrev Request := KV.Op Nat Word
abbrev Load := Edge Input Request (Option Word)

def combine (a b : Word) (off : Nat) : Word :=
  (a <<< (8 * off)) ||| (b >>> (256 - 8 * off))

def fail (e : Load) : Prop := e.events = [] ∧ e.dst = .halt none

def single (e : Load) : Prop := ∃ a, e.events = [.read (e.src.addr / 32) a] ∧
  e.dst = .halt (some a)

def pair (e : Load) : Prop := ∃ a b, e.events =
    [.read (e.src.addr / 32) a, .read (e.src.addr / 32 + 1) b] ∧
    e.dst = .halt (some (combine a b (e.src.addr % 32)))

def legal (e : Load) : Prop :=
  if e.src.gas < e.src.required then fail e
  else if e.src.addr % 32 = 0 then single e else pair e

/-- 0x51 is the MLOAD family. The three tags have different port counts. -/
def variants : Variants Input Request (Option Word) Nat Tag where
  family := fun _ => 0x51
  owner := fun _ => 0x51
  guard := fun w =>
    let e := w.edge
    w.after = w.before + e.events.length ∧
    match w.tag with
    | .fault => e.src.gas < e.src.required ∧ fail e
    | .aligned => ¬ e.src.gas < e.src.required ∧ e.src.addr % 32 = 0 ∧ single e
    | .split => ¬ e.src.gas < e.src.required ∧ e.src.addr % 32 ≠ 0 ∧ pair e

def pick (i : Input) : Tag :=
  if i.gas < i.required then .fault
  else if i.addr % 32 = 0 then .aligned else .split

def planner : Planner Input Request (Option Word) Nat Tag where
  ok := fun _ _ => True
  pick := fun n e => (pick e.src, n + e.events.length)

theorem safe : Safe legal variants := by
  rintro ⟨e, n, tag, m⟩ h
  cases tag <;> simp only [Variants.check, variants] at h
  · simpa [legal, h.2.2.1] using h.2.2.2
  · simpa [legal, h.2.2.1, h.2.2.2.1] using h.2.2.2.2
  · simpa [legal, h.2.2.1, h.2.2.2.1] using h.2.2.2.2

theorem covers : Covers legal variants planner := by
  intro l e _ h
  by_cases gas : e.src.gas < e.src.required
  · simpa [planner, pick, gas, Variants.check, variants, legal] using h
  · by_cases aligned : e.src.addr % 32 = 0 <;>
      simpa [planner, pick, gas, Nat.le_of_not_gt gas, aligned, Variants.check, variants, legal] using h

def width : Tag → Nat
  | .fault => 0
  | .aligned => 1
  | .split => 2

theorem arity (r : Visit Input Request (Option Word) Nat Tag) (h : variants.check r) :
    r.edge.events.length = width r.tag := by
  rcases r with ⟨e, n, tag, m⟩
  cases tag <;> simp only [Variants.check, variants, fail, single, pair] at h
  · simp [h.2.2.2.1, width]
  · obtain ⟨a, eq, _⟩ := h.2.2.2.2
    simp [eq, width]
  · obtain ⟨a, b, eq, _⟩ := h.2.2.2.2
    simp [eq, width]

def program := Abstract.bundle variants 0 width

theorem program_safe : Safe legal program.variants := fun r pass =>
  safe r ((Abstract.bundle_check variants 0 width arity r).mp pass)

theorem program_covers : Covers legal program.variants planner := by
  intro l e ok h
  obtain ⟨pass, next⟩ := covers l e ok h
  exact ⟨(Abstract.bundle_check variants 0 width arity _).mpr pass, next⟩

end ZkEvm.Example
