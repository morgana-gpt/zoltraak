import ZkEvm.MemoryBus
import ZkEvm.History

/-! An instance of the abstract service contract. The two uses of the same
    checker can share a permutation after disjoint namespace tagging. -/
set_option autoImplicit false
namespace ZkEvm.Offline
open KV Context

variable {K V C S R L T : Type} [DecidableEq K]

def check : History.Memory K V :=
  fun m ops t => MemoryBus.certificate (MemoryBus.touched ops) m ops t

theorem faithful : History.faithful (check (K := K) (V := V)) :=
  MemoryBus.sparse

abbrev Request (C K V : Type) := Event C (Op K V)

def services (b : Boundary S R (Map K V)) : Service S (Request C K V) R :=
  History.services b check check

variable [DecidableEq C]

theorem correct (b : Boundary S R (Map K V)) (q : Claim S R) (es : List (Request C K V)) :
    Context.services b KV.step q es ↔ services b q es :=
  History.services_correct b faithful faithful q es

/-- No hypotheses about a journal, table layout or compiler are left here. -/
theorem substitute (p : Abstract.Program S (Request C K V) R L T)
    (b : Boundary S R (Map K V)) :
    Exact (p.accepts (Context.services b KV.step)) (p.accepts (services b)) :=
  swapService _ _ (correct b)

/-- Include the implicit root snapshot of the reference machine. -/
theorem reference (b : Boundary S R (Map K V)) (q : Claim S R)
    (es : List (Request C K V)) :
    (Reference.messages b KV.step).service q es ↔ services b q es :=
  (Reference.messages_split b KV.step q es).trans (correct b q es)

end ZkEvm.Offline
