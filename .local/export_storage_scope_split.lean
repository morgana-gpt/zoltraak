import ZkEvm.WordDsl.StorageReads
import ZkEvm.WordDsl.StorageWrites
import ZkEvm.WordDsl.PersistentStore
import ZkEvm.WordDsl.Control
import ZkEvm.WordDsl.JournalDeclarations

open ZkEvm.WordDsl ZkEvm.WordDsl.StackStep

def admissionFixture : Source := {
  name := "storage_context_admission_fixture"
  inputs := #[named "owner_low" "Owner low64", named "owner_middle" "Owner middle64",
    named "owner_high" "Owner high32", named "static" "Canonical static-call bit",
    named "transaction_scope" "Fresh local proof label below 2^31", named "persistent_epoch" "Full64 account epoch"]
  instructions := #[], receives := #[], sends := #[]
  assertions := StorageContext.admissionAssertions
    ⟨word "owner_low",word "owner_middle",word "owner_high"⟩ (word "static") (word "transaction_scope")
  outputs := (StorageContext.payloadFor ⟨word "owner_low",word "owner_middle",word "owner_high"⟩
    (word "static") (word "transaction_scope") (word "persistent_epoch")).toArray.mapIdx
      (fun i value => ⟨s!"payload_{i}","Admitted cold context word",value⟩) }

def main (arguments : List String) : IO Unit := do
  let journal ← match JournalDeclarations.components with
    | .ok sources => pure sources
    | .error error => throw (IO.userError error)
  let sources := StorageReads.components ++ StorageWrites.components ++ PersistentStore.components ++
    #[Control.halt false] ++ journal
  match arguments with
  | [path,fixturePath] =>
    IO.FS.writeFile path ((Lean.toJson sources).compress ++ "\n")
    IO.FS.writeFile fixturePath ((Lean.toJson #[admissionFixture]).compress ++ "\n")
  | _ => throw (IO.userError "output.json admission-fixture.json")
