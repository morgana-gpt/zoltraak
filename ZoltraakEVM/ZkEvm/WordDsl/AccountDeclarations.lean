import ZkEvm.WordDsl.AccountProtocol

/-! Fixed account-resource profiles. One owned admitted fact authorizes an
owner's complete fixed key set, so batches need no key-order cursor. Current
account histories use block scope zero. Warmth and lifecycle histories use
a distinct fresh transaction scope. Facts describe raw execution boundaries,
not RLP account encodings or independently verified world-state roots.
-/
set_option autoImplicit false
namespace ZkEvm.WordDsl.AccountDeclarations
open StackStep
open JournalProtocol (Owner160)

structure RealAccountFields where
  balance : Word256
  codeHash : Word256
  nonce : Expr
  existsFlag : Expr

structure VmBindings where
  codeOwner : Expr
  fullCodeSize : Expr
  persistentEpoch : Expr

structure RawAccountState where
  account : RealAccountFields
  vm : VmBindings

def RawAccountState.fields (state : RawAccountState) : Array Expr :=
  state.account.balance.toArray ++ state.account.codeHash.toArray ++
    #[state.account.nonce, state.vm.codeOwner, state.vm.fullCodeSize,
      state.account.existsFlag, state.vm.persistentEpoch]

def accountFact (run : Expr) (owner : Owner160) (initialClock finalClock : Expr)
    (initial final : RawAccountState) : Array Expr :=
  #[literal 101, literal 4, literal 16, run] ++ owner.toArray ++
    #[initialClock, finalClock] ++ initial.fields ++ final.fields

def warmthFact (run : Expr) (owner : Owner160)
    (transactionScope initialClock finalClock initialWarm : Expr) : Array Expr :=
  #[literal 101, literal 4, literal 14, run] ++ owner.toArray ++
    #[transactionScope, initialClock, finalClock, initialWarm]

def lifecycleAuthority (run : Expr) (owner : Owner160)
    (transactionScope initialClock finalClock : Expr) : Array Expr :=
  #[literal 101, literal 4, literal 22, run] ++ owner.toArray ++
    #[transactionScope, initialClock, finalClock]

private def owner (row : Nat) : Owner160 :=
  ⟨word s!"owner_low_{row}", word s!"owner_middle_{row}", word s!"owner_high_{row}"⟩

private def ownerInputs (row : Nat) : Array NamedWord := #[
  named s!"owner_low_{row}" "Account owner address bits 0 through 63",
  named s!"owner_middle_{row}" "Account owner address bits 64 through 127",
  named s!"owner_high_{row}" "Account owner address bits 128 through 159"]

private def commonInputs (transactionLocal : Bool) : Array NamedWord :=
  #[named "run" "Combined block execution run, independent of transaction scope",
    named "initial_clock" "Authorized initial history timestamp",
    named "final_clock" "Authorized upper bound on final history timestamps"] ++
    (if transactionLocal then #[named "transaction_scope" "Fresh transaction-local label below 2^31"] else #[])

private def state (statePrefix : String) (row : Nat) : RawAccountState := {
  account := {
    balance := Word256.ofPrefix s!"{statePrefix}_balance_{row}"
    codeHash := Word256.ofPrefix s!"{statePrefix}_code_hash_{row}"
    nonce := word s!"{statePrefix}_nonce_{row}"
    existsFlag := word s!"{statePrefix}_exists_{row}" }
  vm := {
    codeOwner := word s!"{statePrefix}_code_owner_{row}"
    fullCodeSize := word s!"{statePrefix}_full_code_size_{row}"
    persistentEpoch := word s!"{statePrefix}_persistent_epoch_{row}" } }

private def stateInputs (statePrefix : String) (row : Nat) : Array NamedWord :=
  limbInputs s!"{statePrefix}_balance_{row}" s!"{statePrefix} raw account balance" ++
  limbInputs s!"{statePrefix}_code_hash_{row}" s!"{statePrefix} raw account code-hash field" ++ #[
    named s!"{statePrefix}_nonce_{row}" s!"{statePrefix} raw account nonce, a full 64-bit word",
    named s!"{statePrefix}_code_owner_{row}" s!"{statePrefix} VM code-owner binding, not an RLP field",
    named s!"{statePrefix}_full_code_size_{row}" s!"{statePrefix} original code-object length before metadata packing",
    named s!"{statePrefix}_exists_{row}" s!"{statePrefix} canonical raw account-existence bit",
    named s!"{statePrefix}_persistent_epoch_{row}" s!"{statePrefix} full 64-bit VM persistent epoch, not an RLP field"]

private def timestampInstructions (name : String) (timestamp : Expr) : Array Instruction := #[
  instruction s!"{name}_after_initial" "Actual final cell timestamp is not before initialization"
    (.sub64 timestamp (word "initial_clock") (some false)),
  instruction s!"{name}_before_final" "Actual final cell timestamp is at most the admitted final clock"
    (.sub64 (word "final_clock") timestamp (some false))]

private def metadata (owner : Owner160) (timestamp : Expr) (state : RawAccountState) : Array Expr :=
  AccountProtocol.metadata owner timestamp state.account.nonce state.vm.codeOwner
    state.vm.fullCodeSize state.account.existsFlag state.vm.persistentEpoch

def accounts (count : Nat) : Except String Source := do
  if count != 1 && count != 16 then throw "Account profiles have one or sixteen owners"
  let mut inputs := commonInputs false
  let mut instructions := #[]
  let mut assertions := #[]
  let mut receives := #[]
  let mut sends := #[]
  for row in [:count] do
    let before := state "initial" row
    let after := state "final" row
    inputs := inputs ++ ownerInputs row ++ stateInputs "initial" row ++ stateInputs "final" row ++ #[
      named s!"balance_final_time_{row}" "Actual final balance-history timestamp",
      named s!"hash_final_time_{row}" "Actual final code-hash-history timestamp",
      named s!"metadata_final_time_{row}" "Actual final metadata-history timestamp"]
    for statePrefix in #["initial", "final"] do
      let value := state statePrefix row
      let admission := AccountProtocol.admitMetadata s!"{statePrefix}_{row}"
        value.vm.fullCodeSize value.account.existsFlag
      instructions := instructions ++ admission.instructions
      assertions := assertions ++ admission.assertions
    assertions := assertions.push (.range (owner row).high 32)
    for fieldName in #["balance", "hash", "metadata"] do
      instructions := instructions ++ timestampInstructions s!"{fieldName}_{row}"
        (word s!"{fieldName}_final_time_{row}")
    receives := receives ++ #[
      accountFact (word "run") (owner row) (word "initial_clock") (word "final_clock") before after,
      AccountProtocol.balance (owner row) (word s!"balance_final_time_{row}") after.account.balance,
      AccountProtocol.codeHash (owner row) (word s!"hash_final_time_{row}") after.account.codeHash,
      metadata (owner row) (word s!"metadata_final_time_{row}") after]
    sends := sends ++ #[
      AccountProtocol.balance (owner row) (word "initial_clock") before.account.balance,
      AccountProtocol.codeHash (owner row) (word "initial_clock") before.account.codeHash,
      metadata (owner row) (word "initial_clock") before]
  return {
    name := s!"declare_account_fields_{count}"
    inputs, instructions, assertions
    outputs := #[], receives, sends }

def warmth (count : Nat) : Except String Source := do
  if count != 1 && count != 16 then throw "Account-warmth profiles have one or sixteen owners"
  let mut inputs := commonInputs true
  let mut instructions := #[]
  let mut assertions := #[Assertion.range (word "transaction_scope") 31]
  let mut receives := #[]
  let mut sends := #[]
  for row in [:count] do
    inputs := inputs ++ ownerInputs row ++ #[
      named s!"initial_warm_{row}" "Complete admitted initial account-warm-set membership",
      named s!"final_warm_{row}" "Actual final canonical account-warmth bit",
      named s!"warm_final_time_{row}" "Actual final account-warmth timestamp"]
    instructions := instructions ++ timestampInstructions s!"warm_{row}" (word s!"warm_final_time_{row}")
    assertions := assertions ++ #[.range (owner row).high 32,
      .range (word s!"initial_warm_{row}") 1, .range (word s!"final_warm_{row}") 1]
    receives := receives ++ #[
      warmthFact (word "run") (owner row) (word "transaction_scope") (word "initial_clock")
        (word "final_clock") (word s!"initial_warm_{row}"),
      AccountProtocol.warmth (owner row) (word "transaction_scope") (word s!"warm_final_time_{row}")
        (word s!"final_warm_{row}")]
    sends := sends.push (AccountProtocol.warmth (owner row) (word "transaction_scope") (word "initial_clock")
      (word s!"initial_warm_{row}"))
  return {
    name := s!"declare_account_warmth_{count}"
    inputs, instructions, assertions
    outputs := #[], receives, sends }

private def lifecycleName (key : Nat) : String :=
  #["created", "destroyed", "empty_touch", "sticky_ripemd_touch"][key]?.getD "invalid"

def lifecycle (count : Nat) : Except String Source := do
  if count != 1 && count != 16 then throw "Lifecycle profiles have one or sixteen owners"
  let mut inputs := commonInputs true
  let mut instructions := #[]
  let mut assertions := #[Assertion.range (word "transaction_scope") 31]
  let mut receives := #[]
  let mut sends := #[]
  for row in [:count] do
    inputs := inputs ++ ownerInputs row
    assertions := assertions.push (.range (owner row).high 32)
    receives := receives.push (lifecycleAuthority (word "run") (owner row) (word "transaction_scope")
      (word "initial_clock") (word "final_clock"))
    for key in [:4] do
      let name := lifecycleName key
      let finalFlag := word s!"final_{name}_{row}"
      let finalTime := word s!"{name}_final_time_{row}"
      inputs := inputs ++ #[named s!"final_{name}_{row}" s!"Actual final canonical {name} marker",
        named s!"{name}_final_time_{row}" s!"Actual final timestamp of the {name} marker"]
      instructions := instructions ++ timestampInstructions s!"{name}_{row}" finalTime
      assertions := assertions.push (.range finalFlag 1)
      receives := receives.push (AccountProtocol.lifecycle (owner row) (word "transaction_scope") key finalTime finalFlag)
      sends := sends.push (AccountProtocol.lifecycle (owner row) (word "transaction_scope") key (word "initial_clock") (literal 0))
  return {
    name := s!"declare_account_lifecycle_{count}"
    inputs, instructions, assertions
    outputs := #[], receives, sends }

def components : Except String (Array Source) := do
  return #[← accounts 1, ← accounts 16, ← warmth 1, ← warmth 16, ← lifecycle 1, ← lifecycle 16]

end ZkEvm.WordDsl.AccountDeclarations
