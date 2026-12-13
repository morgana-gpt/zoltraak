import ZkEvm.Machine
import ZkEvm.StackRam
import ZkEvm.Components

/-! One backend instance. No logical opcode or routing lemma imports this file. -/
set_option autoImplicit false
namespace ZkEvm.Evm.Machine
variable {S R K X B : Type} (b : Boundary S R B) (other : Step B X)

/-- Reference implementation. The fork extension retains its
    native relation. Stack, byte RAM and objects use ordinary sparse certificates.
    Only storage goes through the undo journal. -/
def offline [DecidableEq K] : Checks S R K X :=
  { logical (K := K) b other with
    control := History.callers Offline.check b.limit
    stack := StackRam.check
    memory := fun xs => ∃ t : Memory.State,
      Run Memory.metaStep Memory.init.words xs t.words ∧
      Offline.check Memory.init.bytes (xs.flatMap Memory.lower) t.bytes
    slots := fun q xs => History.journal Offline.check (b.slots q) xs (b.slotsEnd q)
    objects := fun q xs => ∃ t,
      Offline.check (b.objects q) (xs.flatMap Objects.lower) t ∧ b.objectsEnd q t }

theorem offline_agrees [DecidableEq K] :
    Agrees (logical b other) (offline (K := K) b other) where
  control := History.callers_correct Offline.faithful b.limit
  stack := StackRam.correct
  memory xs := exists_congr fun t => (Memory.run_iff _ xs t).trans
    (and_congr Iff.rfl (Offline.faithful _ _ _))
  slots _q xs := History.journal_correct Offline.faithful _ xs _
  objects _q xs := exists_congr fun t =>
    and_congr ((Objects.run_iff _ xs t).trans (Offline.faithful _ _ _)) Iff.rfl
  extra _ _ := Iff.rfl

theorem substitute {L T : Type} [DecidableEq K] (p : Abstract.Program S (Wire K X) R L T) :
    Exact (p.accepts (manager b other).service) (p.accepts (check b.why (offline b other))) :=
  swapService _ _ (replace b other (offline_agrees b other))

end ZkEvm.Evm.Machine
