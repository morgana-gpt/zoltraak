import ZkEvm.Calls
import ZkEvm.Reference

/-! Logical EVM resources. A request records its answer. Local operations have
    no frame selector. The call manager supplies the active lifetime. -/
set_option autoImplicit false
namespace ZkEvm.Evm

namespace Stack

abbrev State := List Word
def init : State := []

/-- The head is the top. A single window operation can express a swap or a
    whole opcode. Failed accesses belong in the opcode's exceptional branch. -/
inductive Op where
  | replace (taken put : List Word)
  | peek (depth : Nat) (reply : Word)
  | height (reply : Nat)
  deriving DecidableEq, Repr

def Op.pop (w : Word) : Op := .replace [w] []
def Op.push (w : Word) : Op := .replace [] [w]

def exec (s : State) : Op → Option State
  | .replace xs ys =>
    let t := ys ++ s.drop xs.length
    if s.take xs.length = xs ∧ t.length ≤ 1024 then some t else none
  | .peek i v => if s[i]? = some v then some s else none
  | .height n => if s.length = n then some s else none

def step : Step State Op := fun s op t => exec s op = some t

theorem replace_iff (s t : State) (xs ys : List Word) :
    step s (.replace xs ys) t ↔ ∃ rest, s = xs ++ rest ∧ t = ys ++ rest ∧ t.length ≤ 1024 := by
  simp only [step, exec]
  constructor
  · split
    · rename_i h
      rintro ⟨⟩
      have decomp := (List.take_append_drop xs.length s).symm
      rw [h.1] at decomp
      exact ⟨s.drop xs.length, decomp, rfl, h.2⟩
    · simp
  · rintro ⟨rest, rfl, rfl, bound⟩
    simp at bound ⊢; exact bound

theorem bounded {s t : State} {ops : List Op} (h : Run step s ops t) (hs : s.length ≤ 1024) :
    t.length ≤ 1024 := by
  induction h with
  | nil => exact hs
  | cons first _ ih =>
    apply ih
    unfold step at first
    cases ‹Op› <;> simp only [exec] at first <;> split at first <;> cases first <;> simp_all

end Stack

private theorem runHead {S E : Type} {base : Step S E} {s t : S} {e : E} {es : List E} :
    Run base s (e :: es) t ↔ ∃ m, base s e m ∧ Run base m es t := by
  constructor
  · intro h; cases h with | cons h r => exact ⟨_, h, r⟩
  · rintro ⟨_, h, r⟩; exact .cons h r

private theorem runEmpty {S E : Type} {base : Step S E} {s t : S} :
    Run base s [] t ↔ s = t := by
  constructor
  · intro h; cases h; rfl
  · rintro rfl; exact .nil _

namespace Memory

abbrev Cells := KV.Map Nat UInt8
structure State where
  bytes : Cells
  words : Nat

def init : State := ⟨fun _ => 0, 0⟩

inductive Op where
  | read (atAddr : Nat) (data : Bytes)
  | write (atAddr : Nat) (data : Bytes)
  | expand (atAddr size : Nat)
  | size (reply : Nat)
  deriving DecidableEq, Repr

/-- Addresses are mathematical naturals. A zero-length access never expands
    memory. The opcode checks gas before issuing an expanding operation. -/
def grow (words a n : Nat) : Nat :=
  if n = 0 then words else max words ((a + n + 31) / 32)

def fetch (m : Cells) (a : Nat) : Nat → Bytes
  | 0 => []
  | n+1 => m a :: fetch m (a+1) n

def read (s : State) (a n : Nat) : Bytes := fetch s.bytes a n

def overwrite (m : Cells) (a : Nat) : Bytes → Cells
  | [] => m
  | b :: bs => overwrite (KV.put m a b) (a+1) bs

theorem overwrite_outside (m : Cells) (a i : Nat) (bs : Bytes)
    (outside : i < a ∨ a + bs.length ≤ i) : overwrite m a bs i = m i := by
  induction bs generalizing a m with
  | nil => rfl
  | cons b bs ih =>
    simp only [List.length_cons] at outside
    rw [overwrite, ih _ _ (by omega), KV.other _ _ _ _ (by omega)]

theorem fetch_overwrite (m : Cells) (a : Nat) (bs : Bytes) :
    fetch (overwrite m a bs) a bs.length = bs := by
  induction bs generalizing a m with
  | nil => rfl
  | cons b bs ih =>
    rw [overwrite, List.length_cons, fetch, ih, overwrite_outside _ _ _ _ (by omega), KV.same]

theorem read_init (a n : Nat) : read init a n = List.replicate n 0 := by
  unfold read
  induction n generalizing a with
  | zero => rfl
  | succ n ih => rw [fetch, ih, List.replicate_succ]; rfl

def exec (s : State) : Op → Option State
  | .read a bs =>
    if fetch s.bytes a bs.length = bs then some ⟨s.bytes, grow s.words a bs.length⟩ else none
  | .write a bs => some ⟨overwrite s.bytes a bs, grow s.words a bs.length⟩
  | .expand a n => some ⟨s.bytes, grow s.words a n⟩
  | .size n => if s.words = n then some s else none

def step : Step State Op := fun s op t => exec s op = some t

/-- Only the word count is carried alongside plain byte RAM. -/
def metaStep : Step Nat Op
  | w, .read a bs, v | w, .write a bs, v => grow w a bs.length = v
  | w, .expand a n, v => grow w a n = v
  | w, .size n, v => w = n ∧ w = v

abbrev ByteOp := KV.Op Nat UInt8

def rangeOps (f : Nat → UInt8 → ByteOp) (a : Nat) : Bytes → List ByteOp
  | [] => []
  | b :: bs => f a b :: rangeOps f (a+1) bs

def lower : Op → List ByteOp
  | .read a bs => rangeOps .read a bs
  | .write a bs => rangeOps .write a bs
  | .expand .. | .size .. => []

private theorem reads (m t : Cells) (a : Nat) (bs : Bytes) :
    Run KV.step m (rangeOps .read a bs) t ↔ fetch m a bs.length = bs ∧ m = t := by
  induction bs generalizing a with
  | nil => simp [rangeOps, runEmpty, fetch]
  | cons b bs ih => simp [rangeOps, runHead, KV.step, ih, fetch, and_assoc]

private theorem writes (m t : Cells) (a : Nat) (bs : Bytes) :
    Run KV.step m (rangeOps .write a bs) t ↔ overwrite m a bs = t := by
  induction bs generalizing a m with
  | nil => simp [rangeOps, runEmpty, overwrite]
  | cons b bs ih => simp [rangeOps, runHead, KV.step, ih, overwrite]

theorem step_iff (s : State) (op : Op) (t : State) :
    step s op t ↔ metaStep s.words op t.words ∧ Run KV.step s.bytes (lower op) t.bytes := by
  cases s; cases t; cases op <;>
    simp [step, exec, metaStep, lower, reads, writes, runEmpty, and_comm, and_left_comm,
      and_assoc]

theorem run_iff (s : State) (es : List Op) (t : State) :
    Run step s es t ↔ Run metaStep s.words es t.words ∧ Run KV.step s.bytes (es.flatMap lower) t.bytes := by
  induction es generalizing s with
  | nil => cases s; cases t; simp [runEmpty, and_comm]
  | cons op es ih =>
    constructor
    · intro h
      obtain ⟨m, one, rest⟩ := runHead.mp h
      obtain ⟨height, access⟩ := (step_iff _ _ _).mp one
      obtain ⟨sizes, bytes⟩ := (ih _).mp rest
      exact ⟨.cons height sizes, access.append bytes⟩
    · rintro ⟨h, r⟩
      obtain ⟨w, height, sizes⟩ := runHead.mp h
      obtain ⟨m, access, bytes⟩ := Run.splitAt (lower op) (es.flatMap lower) r
      exact Run.cons (t := ⟨m, w⟩) ((step_iff _ _ _).mpr ⟨height, access⟩)
        ((ih _).mpr ⟨sizes, bytes⟩)

end Memory

namespace Objects

/-- A fresh publication seals the complete byte string. A program can seed
    an initial map with authenticated code or external input. -/
abbrev State := KV.Map Nat (Option Bytes)
def init : State := fun _ => none

inductive Op where
  | publish (id : Nat) (data : Bytes)
  | read (id : Nat) (data : Bytes)
  deriving DecidableEq, Repr

def exec (s : State) : Op → Option State
  | .publish i bs => if s i = none then some (KV.put s i (some bs)) else none
  | .read i bs => if s i = some bs then some s else none

def step : Step State Op := fun s op t => exec s op = some t

theorem stable {s t : State} {ops : List Op} {i : Nat} {bs : Bytes}
    (h : Run step s ops t) (known : s i = some bs) : t i = some bs := by
  induction h with
  | nil => exact known
  | cons first _ ih =>
    apply ih
    unfold step at first
    cases ‹Op› with
    | publish j data =>
      simp only [exec] at first
      split at first
      · rename_i fresh
        cases first
        have ne : i ≠ j := by rintro rfl; simp [fresh] at known
        exact (KV.other _ _ _ _ ne).trans known
      · contradiction
    | read =>
      simp only [exec] at first
      split at first <;> cases first
      exact known

def lower : Op → List (KV.Op Nat (Option Bytes))
  | .publish i bs => [.read i none, .write i (some bs)]
  | .read i bs => [.read i (some bs)]

theorem step_iff (s : State) (op : Op) (t : State) :
    step s op t ↔ Run KV.step s (lower op) t := by
  cases op <;> simp [step, exec, lower, runHead, runEmpty, KV.step, and_assoc, eq_comm]

theorem run_iff (s : State) (es : List Op) (t : State) :
    Run step s es t ↔ Run KV.step s (es.flatMap lower) t := by
  induction es generalizing s with
  | nil => simp [runEmpty]
  | cons op es ih =>
    constructor
    · intro h
      obtain ⟨_, one, rest⟩ := runHead.mp h
      exact ((step_iff _ _ _).mp one).append ((ih _).mp rest)
    · intro h
      obtain ⟨_, one, rest⟩ := Run.splitAt (lower op) (es.flatMap lower) h
      exact .cons ((step_iff _ _ _).mpr one) ((ih _).mpr rest)

end Objects
end ZkEvm.Evm
