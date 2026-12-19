import ZkEvm.Circuit.TrieWork

/-! Close zero-selected-key frontiers that are equal by construction.
The old trie supplies the unchanged subtree. Expected-branch obligations
cannot be discarded by the opaque reference cases. -/
set_option autoImplicit false
namespace ZkEvm.Circuit
open Std.Tactic.BVDecide

/-- Physical context0…10 omits the zero count and both zero suffixes. -/
def trieFrontierContext : Array PortWord :=
  laneInputs 0 11 ++ Array.replicate 9 (constantWord 0)

def trieFrontierEmpty : Except String NamedCircuit := do
  let empty := Array.replicate 8 (constantWord 0)
  return {
    name := "trie_frontier_empty"
    circuit := ← lower (Array.replicate 11 64) (.const (0 : BitVec 0))
    receives := #[trieWorkMessage trieFrontierContext empty empty] }

/-- Digest11…14, old/new root-permission hints15/16. The receive words
retain only bit1; an expected-branch requirement cannot match these ports. -/
def trieFrontierHash : Except String NamedCircuit := do
  let rootWord := fun input => zeroExtend
    (BVExpr.append (.extract 1 1 (scalarInput input)) (.const (0 : BitVec 1)) rfl) 62
  let ⟨_,expression⟩ := packWords [rootWord 15,rootWord 16]
  let cursor := fun requirement => #[constantWord 1,constantWord 0,constantWord 0,
    requirement] ++ laneInputs 11 4
  return {
    name := "trie_frontier_hash"
    circuit := ← lower (Array.replicate 17 64) expression
    receives := #[trieWorkMessage trieFrontierContext
      (cursor (outputWord 0)) (cursor (outputWord 1))] }

/-- Inline size11 and payload12…15. Size/reference canonicality is inherited
from the reference decoder. Both expected-branch words are literally zero. -/
def trieFrontierInline : Except String NamedCircuit := do
  let size : BVExpr 5 := .extract 0 5 (scalarInput 11)
  let ⟨_,expression⟩ := packWords [zeroExtend size 59]
  let cursor := #[constantWord 2,constantWord 0,outputWord 0,constantWord 0] ++
    laneInputs 12 4
  return {
    name := "trie_frontier_inline"
    circuit := ← lower (Array.replicate 16 64) expression
    receives := #[trieWorkMessage trieFrontierContext cursor cursor] }

def trieFrontierBranch : Except String NamedCircuit := do
  let cursor := trieWorkBranchCursor (inputWord 11)
  return {
    name := "trie_frontier_branch"
    circuit := ← lower (Array.replicate 12 64) (.const (0 : BitVec 0))
    receives := #[trieWorkMessage trieFrontierContext cursor cursor] }

/-- Shared leaf view11, remaining path length12 and path13…16. Equal view
and equal virtual path identify the same value without decoding it again. -/
def trieFrontierLeaf : Except String NamedCircuit := do
  let length : BVExpr 7 := .extract 0 7 (scalarInput 12)
  let ⟨_,expression⟩ := packWords [zeroExtend length 57]
  let cursor := #[constantWord 5,inputWord 11,outputWord 0,constantWord 0] ++
    laneInputs 13 4
  return {
    name := "trie_frontier_leaf"
    circuit := ← lower (Array.replicate 17 64) expression
    receives := #[trieWorkMessage trieFrontierContext cursor cursor] }

/-- A zero-selected-key pair of identical authenticated extension cursors
is unchanged, including when its virtual path is exhausted. No assertion
about the opaque child's shape is needed. The actual parent reference cache
is still touched0→1, preserving the parser's closing history. Literal kind4,
requirement0 and one common view/path exclude distinct or branch-required work.
Inputs0…10 are the zero-key context,11 view,12 remaining length,13…16 path,
17 reference kind,18 inline size and19…22 reference payload. -/
def trieFrontierExtensionShared : Except String NamedCircuit := do
  let length : BVExpr 7 := .extract 0 7 (scalarInput 12)
  let ⟨_,expression⟩ := packWords [zeroExtend length 57]
  let cursor := #[constantWord 4,inputWord 11,outputWord 0,constantWord 0] ++
    laneInputs 13 4
  let reference := fun stamp =>
    #[constantWord 78,inputWord 11,constantWord 0,constantWord stamp] ++ laneInputs 17 6
  return {
    name := "trie_frontier_extension_shared"
    circuit := ← lower (Array.replicate 23 64) expression
    receives := #[trieWorkMessage trieFrontierContext cursor cursor,reference 0]
    sends := #[reference 1] }

/-- With no selected keys, an exhausted old extension denotes its cached child.
The new ordinary reference must equal that child. Reading the actual old
reference history preserves authentication without opening the unchanged child.
This rule accepts no expected-branch requirement and no new extension cursor.
Inputs 0–10 are context, 11 old view, then hash payload 12–15 or inline size 12
and payload 13–16. Both the exhausted old path and new requirement are zero. -/
def trieFrontierOldExtension (hashed : Bool) : Except String NamedCircuit := do
  let inlineSize : BVExpr 5 := .extract 0 5 (scalarInput 12)
  let ⟨_,sizeExpression⟩ := packWords [zeroExtend inlineSize 59]
  let referenceKind := constantWord (if hashed then 1 else 2)
  let referenceSize := if hashed then constantWord 0 else outputWord 0
  let payload := laneInputs (if hashed then 12 else 13) 4
  let oldCursor := #[constantWord 4,inputWord 11,constantWord 0,constantWord 0] ++
    Array.replicate 4 (constantWord 0)
  let newCursor := trieWorkReferenceCursor referenceKind referenceSize payload
  let reference := fun stamp =>
    #[constantWord 78,inputWord 11,constantWord 0,constantWord stamp,
      referenceKind,referenceSize] ++ payload
  return {
    name := if hashed then "trie_frontier_old_extension_hash"
      else "trie_frontier_old_extension_inline"
    circuit := ← if hashed then
      lower (Array.replicate 16 64) (.const (0 : BitVec 0))
      else lower (Array.replicate 17 64) sizeExpression
    receives := #[trieWorkMessage trieFrontierContext oldCursor newCursor,reference 0]
    sends := #[reference 1] }

def trieFrontierWorkers : Except String (Array NamedCircuit) := do
  return #[← trieFrontierEmpty,← trieFrontierHash,← trieFrontierInline,
    ← trieFrontierBranch,← trieFrontierLeaf,← trieFrontierExtensionShared,
    ← trieFrontierOldExtension true,← trieFrontierOldExtension false]

end ZkEvm.Circuit
