import ZkEvm.WordDsl.StorageContext

/-! Direct LOG metadata and reversible per-transaction count.
Namespace 21 is already the admitted log-metadata scratch namespace.
Its six cells are emitter160; snapshot owner/length/topic count; topics0..3.
The shared run owns metadata; cold102's transaction scope selects the count.
Root admission still owes authentication/freshness of that conditional scope.
-/
set_option autoImplicit false
namespace ZkEvm.WordDsl.LogProtocol
open StackStep

def countOwner : JournalProtocol.Owner160 := ⟨word "run",literal 0,literal 0⟩

def countHistory (timestamp count : Expr) : Array Expr :=
  JournalProtocol.kvRecord (literal 17) countOwner StorageContext.transactionScope
    Word256.zero timestamp ⟨count,literal 0,literal 0,literal 0⟩

def undoHeader : Word256 :=
  JournalProtocol.header countOwner (literal 17) StorageContext.transactionScope

def metadataValue (snapshot length topics : Expr) (topicWords : Array Word256) : Array Word256 :=
  #[⟨word "storage_owner_low",word "storage_owner_middle",word "storage_owner_high",literal 0⟩,
    ⟨snapshot,length,topics,literal 0⟩] ++ topicWords

private def same (left right : Expr) : Bool :=
  left.constant == right.constant && left.terms.size == right.terms.size &&
    (left.terms.zip right.terms).all (fun (a,b) =>
      a.register == b.register && a.coefficient == b.coefficient)

private def literalValue (value : Expr) (constant : Nat) : Bool :=
  value.terms.isEmpty && value.constant == constant

structure MaskedPair where
  instructions : Array Instruction
  receives : Array Expr
  sends : Array Expr

/-- Inactive optional records are entirely zero on both sides. Static tuple
coordinates are affine multiples of the canonical activity bit. Identical
payload coordinates reuse their masked input; this adds no RAM service.
-/
def maskedPair (registerPrefix : String) (active : Expr)
    (before after : Array Expr) : MaskedPair := Id.run do
  if literalValue active 1 then return ⟨#[],before,after⟩
  if literalValue active 0 then
    return ⟨#[],Array.replicate before.size (literal 0),Array.replicate after.size (literal 0)⟩
  let mut instructions := #[]
  let mut receives := #[]
  let mut sends := #[]
  for index in [:before.size] do
    let a := before[index]?.getD (literal 0)
    let b := after[index]?.getD (literal 0)
    let maskedA := if a.terms.isEmpty then active.scale a.constant
      else word s!"{registerPrefix}_before_{index}"
    if !a.terms.isEmpty then
      instructions := instructions.push (instruction s!"{registerPrefix}_before_{index}"
        "Mask every coordinate of an optional actual input record" (.fieldMul active a))
    receives := receives.push maskedA
    if same a b then sends := sends.push maskedA
    else if b.terms.isEmpty then sends := sends.push (active.scale b.constant)
    else
      instructions := instructions.push (instruction s!"{registerPrefix}_after_{index}"
        "Mask every coordinate of an optional actual output record" (.fieldMul active b))
      sends := sends.push (word s!"{registerPrefix}_after_{index}")
  return ⟨instructions,receives,sends⟩

def payload (record : Array Expr) : Word256 :=
  ⟨record[5]?.getD (literal 0),record[6]?.getD (literal 0),
    record[7]?.getD (literal 0),record[8]?.getD (literal 0)⟩

end ZkEvm.WordDsl.LogProtocol
