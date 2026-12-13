import ZkEvm.AccessProof
import ZkEvm.OpcodeId

/-! A fetch produces the byte that the next receiver checks. The application
    binds the code handle and PC to the running site. Reading an entire object
    is a logical specification. A byte lookup may replace it by refinement. -/
set_option autoImplicit false
namespace ZkEvm.Evm.Fetch
open Machine OpcodeId Dispatch

def byte (code : Bytes) (pc : Nat) : Byte := (code[pc]?.getD 0).toFin

variable {S R K B X P L T : Type}

/-- The fetcher supplies a complete read reply with the claimed opcode. -/
def request (i : Site) (id pc : Nat) (op : Byte) (e : Wire K X) : Prop :=
  ∃ code, e = .act i.frame (.object (.read id code)) ∧ op = byte code pc

variable [DecidableEq K] (b : Machine.Boundary S R B) (other : Step B X)

theorem fetch_iff (s t : State K B) (i : Site) (id pc : Nat) (op : Byte) (code : Bytes)
    (known : blobs s id = some code) :
    (∃ e, request i id pc op e ∧ (manager b other).step s e t) ↔
      i.frame = s.1.active ∧ op = byte code pc ∧ t = s := by
  constructor
  · rintro ⟨e,⟨data,rfl,eq⟩,run⟩
    obtain ⟨live, hit, last⟩ := (object_read_iff b other i _ _ _ _).mp run
    cases Option.some.inj (known.symm.trans hit)
    exact ⟨live,eq,last⟩
  · rintro ⟨live,eq,last⟩
    exact ⟨_,⟨code,rfl,eq⟩,(object_read_iff b other i _ _ _ _).mpr ⟨live,known,last⟩⟩

/-- Shared control state connects a checked fetch to any installed receiver. -/
theorem dispatch (s t : State K B) (i : Site) (id pc : Nat) (code : Bytes)
    (known : blobs s id = some code) (readOp : P → Byte) (layout : L)
    (table : Table P (Wire K X) T L) (w : Visit P (Wire K X) T L Tag)
    (read : ∃ e, request i id pc (readOp w.edge.src) e ∧ (manager b other).step s e t)
    (ok : (program readOp layout table).variants.check w) :
    (physical w.tag).val % 256 = (byte code pc).val := by
  have op := ((fetch_iff b other s t i id pc _ code known).mp read).2.1
  rw [low_byte readOp layout table w ok, op]

end ZkEvm.Evm.Fetch
