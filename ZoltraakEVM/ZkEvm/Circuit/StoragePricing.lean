import ZkEvm.Circuit.StorageJournal

/-! The original/current/new schedule already used by EVM.storagePrice,
with the EIP-2929 cold surcharge and EIP-3529 clear refund. All predicates
are finite word equalities; refund arithmetic uses signed sixteen bits. -/
set_option autoImplicit false
namespace ZkEvm.Circuit
open Std.Tactic.BVDecide

/-- Variable 11 is cold-frame field0x102: owner160, generation64,
static bit1, then31 zero bits. -/
def storageContextOwner : BVExpr 160 := .extract 0 160 (.var 11 : BVExpr 256)
def storageContextGeneration : BVExpr 64 := .extract 160 64 (.var 11 : BVExpr 256)
def storageContextStatic : BVExpr 1 := .extract 224 1 (.var 11 : BVExpr 256)

def storageSelect {width : Nat} (condition : BVExpr 1) (yes no : BVExpr width) : BVExpr width :=
  .bin no .xor (.bin (.bin yes .xor no) .and (.replicate width condition (by omega)))

def storageEqual (left right : BVExpr 256) : BVExpr 1 :=
  .un .not (anyBit (.bin left .xor right))

/-- Return the complete charge and the signed refund delta encoded in
two's complement. The refund lies between -4800 and19900. -/
def storagePricing (original current next : BVExpr 256) (warm : BVExpr 1) :
    BVExpr 64 × BVExpr 64 :=
  let same := storageEqual current next
  let clean := storageEqual original current
  let originalZero := .un .not (anyBit original)
  let currentZero := .un .not (anyBit current)
  let nextZero := .un .not (anyBit next)
  let reset := storageEqual original next
  let warmCharge : BVExpr 15 := storageSelect same (.const 100)
    (storageSelect clean (storageSelect originalZero (.const 20000) (.const 2900)) (.const 100))
  let coldCharge : BVExpr 15 := storageSelect warm (.const 0) (.const 2100)
  let charge : BVExpr 15 := (rippleAdd warmCharge coldCharge).1
  let removeClear := BVExpr.bin (.un .not originalZero) .and currentZero
  let addClear := BVExpr.bin (.un .not originalZero) .and nextZero
  let undoRefund : BVExpr 16 := storageSelect removeClear (.const (.ofNat 16 (2^16 - 4800))) (.const 0)
  let clearRefund : BVExpr 16 := storageSelect addClear (.const 4800) (.const 0)
  let resetRefund : BVExpr 16 := storageSelect reset
    (storageSelect originalZero (.const 19900) (.const 2800)) (.const 0)
  let dirtyRefund := (rippleAdd (rippleAdd undoRefund clearRefund).1 resetRefund).1
  let refund : BVExpr 16 := storageSelect same (.const 0)
    (storageSelect clean (storageSelect (.bin (.un .not originalZero) .and nextZero)
      (.const 4800) (.const 0)) dirtyRefund)
  let signedRefund : BVExpr 64 := .append
    (.replicate 48 (.extract 15 1 refund) rfl) refund rfl
  (zeroExtend charge 49,signedRefund)

def storagePricingCircuit : Except String NamedCircuit := do
  let quote := storagePricing (.var 0) (.var 1) (.var 2) (.extract 0 1 (scalarInput 3))
  let ⟨_, expr⟩ := packWords [quote.1,quote.2]
  return {
    name := "helper_SSTORE_0x55_pricing"
    circuit := ← lower #[256,256,256,64] expr
    zeroInputs := (Array.range 63).map (· + 12 * 64 + 1) }

end ZkEvm.Circuit
