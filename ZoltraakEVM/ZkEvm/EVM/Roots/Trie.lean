import ZkEvm.EVM.Roots.Proof

/-! Paired Ethereum Patricia traversal. A batch opens a touched prefix
once. Untouched siblings keep their original RLP references. When
deletion leaves a single sibling, its head determines path compression. -/
set_option autoImplicit false
namespace ZkEvm.EVM.Roots

def openRoot (hash : Hash) (digest : Word) : Proof Node := do
  if digest == emptyRoot hash then return .empty
  let bytes ← request digest
  requireSome ((Item.parse bytes).bind Node.parse)

def openChild : Item → Proof Node
  | .data [] => pure .empty
  | .data bytes => do
    check (bytes.length == 32)
    let encoded ← request (decode bytes)
    check (encoded.length ≥ 32)
    requireSome ((Item.parse encoded).bind Node.parse)
  | .group payload => do
    check (payload.length < 31)
    requireSome (Node.parse (.group payload))

def descend : Nat → Node → Path → Proof (Option Bytes)
  | 0, _, _ => .reject
  | _ + 1, .empty, _ => pure none
  | _ + 1, .leaf suffix value, path => do
    check (suffix.length == path.length)
    return if path == suffix then some value else none
  | fuel + 1, .extension common child, path => do
    check (!common.isEmpty && common.length < path.length)
    if !common.isPrefixOf path then return none
    descend fuel (← openChild child) (path.drop common.length)
  | _ + 1, .branch _, [] => .reject
  | fuel + 1, .branch fields, digit :: path => do
    let child ← requireSome fields[digit]?
    descend fuel (← openChild child) path

def lookup (hash : Hash) (root : Word) (path : Path) : Proof (Option Bytes) := do
  descend 65 (← openRoot hash root) path

inductive Child where
  | opaqueRef (ref : Item)
  | built (node : Node)

namespace Child
def isEmpty : Child → Bool
  | .opaqueRef (.data []) | .built .empty => true
  | _ => false

def resolve : Child → Proof Node
  | .opaqueRef ref => openChild ref
  | .built node => pure node

def reference (hash : Hash) : Child → Item
  | .opaqueRef ref => ref
  | .built node => node.reference hash

def prepend (hash : Hash) (digit : Nat) (child : Child) : Proof Node := do
  match ← child.resolve with
  | .empty => return .empty
  | .leaf path value => return .leaf (digit :: path) value
  | .extension path ref => return .extension (digit :: path) ref
  | .branch _ => return .extension [digit] (child.reference hash)
end Child

def combine (hash : Hash) (children : List Child) : Proof Node := do
  let live := children.zipIdx.filter fun (child, _) => !child.isEmpty
  match live with
  | [] => return .empty
  | [(child, digit)] => child.prepend hash digit
  | _ => return .branch (children.map (Child.reference hash))

private def vacant : Child := .built .empty

private def splitNode (depth : Nat) : Node → Proof (Array Child)
  | .empty => pure (Array.replicate 16 vacant)
  | .leaf (digit :: path) value => do
    check (path.length + 1 == depth)
    return (Array.replicate 16 vacant).set! digit (.built (.leaf path value))
  | .extension (digit :: path) ref => do
    check (path.length + 1 < depth)
    let child := if path.isEmpty then Child.opaqueRef ref else .built (.extension path ref)
    return (Array.replicate 16 vacant).set! digit child
  | .branch fields => pure (fields.toArray.map Child.opaqueRef)
  | _ => .reject

structure Edit where
  path : Path
  value : Option Bytes

def terminal (value : Option Bytes) (suffix : Path) : Node :=
  match value with
  | none => .empty
  | some data => .leaf suffix data

private def buckets (edits : List Edit) : Option (Array (List Edit)) := do
  let mut groups : Array (List Edit) := Array.replicate 16 []
  for edit in edits do
    let digit :: path := edit.path | none
    guard (digit < 16)
    groups := groups.modify digit (⟨path, edit.value⟩ :: ·)
  return groups

/-- Unresolved children pass through without a witness. Secure keys
are 64 nibbles. Two edits reaching the same leaf are rejected. -/
def patch (hash : Hash) : Nat → Child → List Edit → Proof Child
  | _, child, [] => pure child
  | 0, _, [⟨[], value⟩] => pure (.built (terminal value []))
  | 0, _, _ => .reject
  | depth + 1, child, edits => do
    if child.isEmpty then
      if let [edit] := edits then
        check (edit.path.length == depth + 1)
        return .built (terminal edit.value edit.path)
    let node ← child.resolve
    -- Replace or delete a leaf without expanding its entire suffix.
    if let .leaf suffix _ := node then
      if let [edit] := edits then
        check (suffix.length == depth + 1)
        if edit.path == suffix then return .built (terminal edit.value suffix)
        if edit.value.isNone then return child
    let old ← splitNode (depth + 1) node
    let groups ← requireSome (buckets edits)
    let updated ← (List.range 16).mapM fun digit => do
      let previous ← requireSome old[digit]?
      let changes ← requireSome groups[digit]?
      if changes.isEmpty then return previous
      patch hash depth previous changes
    return .built (← combine hash updated)

def update (hash : Hash) (root : Word) (edits : List Edit) : Proof Word := do
  if edits.isEmpty then return root
  let previous ← openRoot hash root
  let updated ← patch hash 64 (.built previous) edits
  return (← updated.resolve).root hash

end ZkEvm.EVM.Roots
