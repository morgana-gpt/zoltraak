import Integration.Lowering
import ZkEvm.EVM.Backend.Uniform

/-! One abstract component program for all claims, parameterized by the
accelerator semantics and, for compact claims, an endpoint scheme. -/
set_option autoImplicit false
namespace ZkEvm.EVM.Backend
open Lowering

theorem rcs_iff (crypto : Primitives) (claim : Statement) :
    RCSModel.AbstractPermCS.Accepts (table crypto).program (Network.statement [claim] []) ↔
      ∃ fuel, run crypto fuel claim.input = some (claim.result, claim.finalState) :=
  (Network.accepts_iff _ _ _).trans (table_iff crypto claim)

variable {crypto : Primitives} (scheme : Endpoints crypto)

theorem authenticated_rcs_iff (claim : Endpoints.Claim) :
    RCSModel.AbstractPermCS.Accepts (authenticated scheme).program
      (Network.statement [claim] []) ↔ scheme.accepts claim :=
  (Network.accepts_iff _ _ _).trans (authenticated_iff scheme claim)

theorem collision_or_determinism {first second : Endpoints.Claim}
    (same : first.initial = second.initial)
    (left : RCSModel.AbstractPermCS.Accepts (authenticated scheme).program
      (Network.statement [first] []))
    (right : RCSModel.AbstractPermCS.Accepts (authenticated scheme).program
      (Network.statement [second] [])) :
    (first.result = second.result ∧ first.finalState = second.finalState) ∨
    ∃ leftProof rightProof firstInput secondInput,
      scheme.opens first.initial leftProof firstInput ∧
      scheme.opens first.initial rightProof secondInput ∧
      ReadAgreement.Collision crypto.keccak (leftProof ++ rightProof) :=
  scheme.collision_or_determinism same ((authenticated_rcs_iff scheme _).mp left)
    ((authenticated_rcs_iff scheme _).mp right)

end ZkEvm.EVM.Backend
