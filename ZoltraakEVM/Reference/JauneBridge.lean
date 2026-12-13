import Jaune.FrameRun.Adequacy
import Jaune.Transaction.Parts
import ZkEvm.ReadAgreement

/-! Optional reference boundary. Nothing in the ZkEvm library imports Jaune.
The substantive integration obligations are explicit parameters. -/
set_option autoImplicit false
namespace ZkEvm.JauneBridge
open Jaune ReadAgreement

inductive Query where
  | account (address : Address)
  | slot (owner : Address) (key : U256)

/-- Preserve account absence separately from a present empty account. -/
def Answer : Query → Type
  | .account _ => Option (UInt64 × U256 × ByteArray)
  | .slot .. => U256

def lookup (w : Jaune.State) : (q : Query) → Answer q
  | .account a => w[a]?.map fun ac => (ac.nonce, ac.balance, ac.code)
  | .slot a k => (Jaune.State.get w a).storage.get k

abbrev Outcome := Except Fault Frame.Exit
abbrev Opens := Hash32 → List Bytes → (q : Query) → Answer q → Prop

/-- For fixed non-state inputs, relate a completed Jaune frame to one
adaptive computation. The observable must omit untouched private state. -/
def Refines {R : Type} (start : Jaune.State → Frame.Running) (observe : Outcome → R)
    (code : Script.Code Answer R) : Prop :=
  ∀ w out, Jaune.State.Canonical w → Nonempty (Frame.Run (start w) (.exit out)) →
    ∃ xs, Script.Local code (observe out) xs ∧
      ∀ q a, ⟨q,a⟩ ∈ xs → lookup w q = a

/-- A disagreement must concern a request actually made in both runs.
Only preimages used by those two openings count. -/
def Conflict {R : Type} (code : Script.Code Answer R)
    (evidence : Jaune.State → Query → List Bytes) (w v : Jaune.State) (a b : R) : Prop :=
  ∃ xs ys, Script.Local code a xs ∧ Script.Local code b ys ∧
    (∀ q x, ⟨q,x⟩ ∈ xs → lookup w q = x) ∧ (∀ q y, ⟨q,y⟩ ∈ ys → lookup v q = y) ∧
    ∃ q, ⟨q,lookup w q⟩ ∈ xs ∧ ⟨q,lookup v q⟩ ∈ ys ∧ lookup w q ≠ lookup v q ∧
      Collision Bytes.keccak (evidence w q ++ evidence v q)

/-- Two concrete frame results. The same non-state inputs determine start
and code. Local writes and call checkpoints belong inside the replay. -/
theorem frame_collision_or_determinism {R : Type}
    {start : Jaune.State → Frame.Running} {observe : Outcome → R}
    {code : Script.Code Answer R} (refinement : Refines start observe code)
    {opens : Opens} (binding : Binding Bytes.keccak opens)
    (evidence : Jaune.State → Query → List Bytes)
    (proofs : ∀ w, Jaune.State.Canonical w → ∀ q, opens w.root (evidence w q) q (lookup w q))
    {w v : Jaune.State} (hw : w.Canonical) (hv : v.Canonical) (same : w.root = v.root) :
    Conflict code evidence w v (observe (Frame.run (start w))) (observe (Frame.run (start v))) ∨
      observe (Frame.run (start w)) = observe (Frame.run (start v)) := by
  obtain ⟨xs,x,hx⟩ := refinement w _ hw ((Frame.run_iff _ _).mpr rfl)
  obtain ⟨ys,y,hy⟩ := refinement v _ hv ((Frame.run_iff _ _).mpr rfl)
  by_cases agree : Agree xs ys
  · exact .inr (given_reads x y agree).1
  unfold Agree at agree
  push Not at agree
  obtain ⟨q,a,b,ha,hb,ne⟩ := agree
  have ea := hx q a ha
  have eb := hy q b hb
  subst a b
  have right := proofs v hv q
  rw [← same] at right
  exact .inl ⟨xs,ys,x,y,hx,hy,q,ha,hb,ne,
    (binding _ _ _ _ _ _ (proofs w hw q) right).resolve_left ne⟩

/-- The first step of root comparison. Equal preimages still need an
encoding and trie argument before any particular lookup can be equated. -/
def rootInput (w : Jaune.State) : Bytes :=
  (collapse (Std.TreeMap.ofList (w.toList.map accountToKeyValue) _)).toBytes

theorem root_split {w v : Jaune.State} (same : w.root = v.root) :
    Collision Bytes.keccak [rootInput w,rootInput v] ∨ rootInput w = rootInput v := by
  by_cases eq : rootInput w = rootInput v
  · exact .inr eq
  exact .inl ⟨_, .head _, _, .tail _ (.head _), eq, same⟩

end ZkEvm.JauneBridge

#print axioms ZkEvm.JauneBridge.root_split
#print axioms ZkEvm.JauneBridge.frame_collision_or_determinism
