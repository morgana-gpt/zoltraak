import ZkEvm.EVM.Scalar.Memory
set_option autoImplicit false
namespace ZkEvm.EVM.Scalar

def encodeDatum : Datum → Value
  | .empty => .zero
  | data => .state data

def lookup (key : Location) : M Datum := do
  match ← read (.state key) with
  | .state value => return value
  | .zero => return .empty
  | _ => reject

/-- Each mutation has its own inverse, including mutations in the root frame. -/
def replace (key : Location) (old next : Datum) : M Unit := do
  let index := (← get).trail
  write (.undo index) (.undo key old)
  write (.state key) (encodeDatum next)
  modify fun cursor => {cursor with trail := index + 1}

def assign (key : Location) (next : Datum) : M Unit := do
  replace key (← lookup key) next

def rewindOne : M Unit := do
  let index := (← get).trail - 1
  let .undo key previous ← read (.undo index) | reject
  write (.state key) (encodeDatum previous)
  modify fun cursor => {cursor with trail := index}

def header : Datum → Header
  | .header data => data
  | _ => {}

def amount : Datum → Word
  | .word value => value
  | _ => 0

def count : Datum → Int
  | .count value => value
  | _ => 0

def change (owner : Address) (update : Header → Header) : M Unit := do
  let old ← lookup (.account owner)
  replace (.account owner) old (.header (update (header old)))

def mark (key : Location) : M Bool := do
  let old ← lookup key
  if amount old != 0 then return true
  replace key old (.word 1)
  return false

def inspect (owner : Address) (touch : Bool) : M Metadata := do
  let account := header (← lookup (.account owner))
  let code ← info account.code
  let warm ← if touch then mark (.warm owner)
    else pure (amount (← lookup (.warm owner)) != 0)
  let occupied := account.nonce != 0 || code.size != 0
  return {nonce := account.nonce, balance := account.balance, code := account.code,
          length := code.size, digest := code.digest, delegate := code.delegate,
          dead := !occupied && account.balance == 0,
          occupied := occupied || account.occupiedSlots != 0, warm}

def sload (key : Word) : M (Word × Bool) := do
  let owner := (← current).owner
  let account := header (← lookup (.account owner))
  let data ← lookup (.slot owner account.generation key)
  return (amount data, ← mark (.warmSlot owner key))

def save (key value : Word) (refund : Int) : M Unit := do
  let owner := (← current).owner
  let prior ← lookup (.account owner)
  let account := header prior
  let slot := Location.slot owner account.generation key
  let old ← lookup slot
  let absent := match old with | .empty => true | _ => false
  replace slot old (if value == 0 then .empty else .word value)
  if absent != (value == 0) then
    let occupiedSlots := if value == 0 then account.occupiedSlots - 1 else account.occupiedSlots + 1
    replace (.account owner) prior (.header {account with occupiedSlots})
  if refund != 0 then
    let previous ← lookup .refund
    replace .refund previous (.count (count previous + refund))

def initAccount (target : Address) : M Unit := do
  let generation ← fresh
  change target fun old => {nonce := 1, balance := old.balance, generation}
  let _ ← mark (.created target)
  return ()

def transfer (sender target : Address) (value : Word) : M Unit := do
  if value == 0 || sender == target then return
  change sender fun data => {data with balance := data.balance - value}
  change target fun data => {data with balance := data.balance + value}

def destroy (target : Address) : M Unit := do
  let owner := (← current).owner
  transfer owner target (header (← lookup (.account owner))).balance
  if amount (← lookup (.created owner)) != 0 then
    change owner fun data => {data with balance := 0}
    let _ ← mark (.destroyed owner)
    return ()

def log (topics : List Word) (range : Range) : M Copy := do
  if topics.length > 4 then reject
  let previous ← lookup .logs
  let id := (count previous).toNat
  replace .logs previous (.count (id + 1))
  write (.logOwner id) (.word (word (← current).owner.toNat))
  write (.logSize id) (.logSize topics.length range.size)
  if let some topic := topics[0]? then write (.logTopic id 0) (.word topic)
  if let some topic := topics[1]? then write (.logTopic id 1) (.word topic)
  if let some topic := topics[2]? then write (.logTopic id 2) (.word topic)
  if let some topic := topics[3]? then write (.logTopic id 3) (.word topic)
  return copyPlan (← view (.memory range)) 0 (.log id) 0 range.size

end ZkEvm.EVM.Scalar
