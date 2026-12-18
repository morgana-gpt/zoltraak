import ZkEvm.WordDsl.StackStep

/-! One fixed-profile cold-frame declaration. Demand 113 authorizes exactly
the thirteen public keys below, initially zero, with promised final values
and timestamps bounded by the supplied final clock. It does not authorize
other namespace-4 keys, allocate an owner, or establish owner freshness.
The allocating frame/root/creation source owns that authorization.
-/
set_option autoImplicit false
namespace ZkEvm.WordDsl.ColdFrameDeclarations
open StackStep

/-- Physical cold keys retain their existing addresses. Their public,
pairwise distinct list needs no key lookup or uniqueness witness.
-/
def profile : Array (Nat × String) := #[
  (0x30,"address"),(0x33,"caller"),(0x34,"call_value"),
  (0x36,"calldata_size"),(0x3d,"returndata_size"),
  (0x100,"calldata_descriptor"),(0x101,"returndata_descriptor"),
  (0x102,"storage_context"),(0x103,"refund"),(0x104,"depth"),
  (0x110,"parent_identity"),(0x111,"parent_hot"),(0x112,"parent_copy")]

def demand (run owner finalClock : Expr) : Array Expr :=
  #[literal 113,run,owner,finalClock]

def source : Source := Id.run do
  let mut inputs := #[named "run" "Execution identifier owning this initialization authorization",
    named "owner" "Cold-frame owner named by the actual allocating source",
    named "final_clock" "Upper bound on every promised final cold-field timestamp"]
  let mut instructions := #[]
  let mut sends := #[]
  let mut receives := #[demand (word "run") (word "owner") (word "final_clock")]
  for (key,fieldName) in profile do
    let timeName := s!"{fieldName}_final_time"
    let valuePrefix := s!"{fieldName}_final_value"
    inputs := inputs ++ #[named timeName s!"Final timestamp promised for cold field {fieldName}"] ++
      limbInputs valuePrefix s!"Final payload promised for cold field {fieldName}"
    instructions := instructions.push (instruction s!"{fieldName}_time_bound"
      s!"Final cold-field timestamp {fieldName} is at most the authorized final clock"
      (.sub64 (word "final_clock") (word timeName) (some false)))
    sends := sends.push (memory 4 (word "owner") (literal key) (literal 0) Word256.zero)
    receives := receives.push (memory 4 (word "owner") (literal key) (word timeName)
      (Word256.ofPrefix valuePrefix))
  return {
    name := "declare_cold_frame_profile"
    inputs, instructions, assertions := #[], outputs := #[], receives, sends }

def components : Array Source := #[source]

end ZkEvm.WordDsl.ColdFrameDeclarations
