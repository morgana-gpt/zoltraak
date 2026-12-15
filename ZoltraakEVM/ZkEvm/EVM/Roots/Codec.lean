import ZkEvm.EVM.Memory

/-! Canonical Ethereum RLP at the storage boundary. Only one level of
items is parsed at a time. Inline children keep their original payload. -/
set_option autoImplicit false
namespace ZkEvm.EVM.Roots

abbrev Hash := Bytes → Word
abbrev Path := List Nat

def fixed (value : Word) := encode 32 value.toNat
def significant (value : Word) := (fixed value).dropWhile (· == 0)
def emptyRoot (hash : Hash) := hash [0x80]
def nibbles (bytes : Bytes) : Path :=
  bytes.flatMap fun byte => [byte.toNat / 16, byte.toNat % 16]

def accountPath (hash : Hash) (owner : Address) : Path :=
  nibbles (fixed (hash (encode 20 owner.toNat)))

def slotPath (hash : Hash) (key : Word) : Path :=
  nibbles (fixed (hash (fixed key)))

private def pack : Path → Bytes
  | high :: low :: rest => UInt8.ofNat (high * 16 + low) :: pack rest
  | _ => []

def compact (leaf : Bool) (path : Path) : Bytes :=
  let flag := if leaf then 2 else 0
  if path.length % 2 == 0 then pack (flag :: 0 :: path)
  else pack ((flag + 1) :: path)

def expandPath (bytes : Bytes) : Option (Bool × Path) := do
  let flag :: first :: rest := nibbles bytes | none
  guard (flag < 4)
  if flag % 2 == 0 then
    guard (first == 0)
    return (flag == 2, rest)
  return (flag == 3, first :: rest)

inductive Item where
  | data (bytes : Bytes)
  | group (payload : Bytes)
  deriving BEq, Repr, Inhabited

namespace Item

private def frame (base : Nat) (payload : Bytes) : Bytes :=
  let size := payload.length
  if size < 56 then UInt8.ofNat (base + size) :: payload
  else
    let width := size.log2 / 8 + 1
    UInt8.ofNat (base + 55 + width) :: (encode width size ++ payload)

def bytes : Item → Bytes
  | .data [byte] => if byte.toNat < 128 then [byte] else [0x81, byte]
  | .data value => frame 128 value
  | .group payload => frame 192 payload

def items (children : List Item) : Item := .group (children.flatMap bytes)
def digest (value : Word) : Item := .data (fixed value)

def take (input : Bytes) : Option (Item × Bytes) := do
  let first :: tail := input | none
  let tag := first.toNat
  if tag < 128 then return (.data [first], tail)
  let offset := tag - (if tag < 192 then 128 else 192)
  let (size, rest) ← if offset ≤ 55 then pure (offset, tail) else do
    let width := offset - 55
    guard (width ≤ tail.length)
    let lengthBytes := tail.take width
    guard (lengthBytes.head? != some 0)
    let size := (decode lengthBytes).toNat
    guard (56 ≤ size)
    pure (size, tail.drop width)
  guard (size ≤ rest.length)
  let payload := rest.take size
  let value := if tag < 192 then data payload else group payload
  guard (value.bytes == input.take (input.length - rest.length + size))
  return (value, rest.drop size)

def parse (input : Bytes) : Option Item := do
  let (item, []) ← take input | none
  return item

def children : Nat → Bytes → Option (List Item)
  | 0, [] => some []
  | 0, _ => none
  | _ + 1, [] => some []
  | limit + 1, input => do
    let (first, tail) ← take input
    return first :: (← children limit tail)

def validChild : Item → Bool
  | .data value => value.isEmpty || value.length == 32
  | .group payload => payload.length < 31

end Item

structure Account where
  nonce : Nat
  balance : Word
  storageRoot : Word
  codeHash : Word
  deriving BEq, Repr

def Account.bytes (account : Account) : Bytes :=
  (Item.items [.data (significant (word account.nonce)), .data (significant account.balance),
    .digest account.storageRoot, .digest account.codeHash]).bytes

def accountValue (bytes : Bytes) : Option Account := do
  let .group payload ← Item.parse bytes | none
  let [.data nonce, .data balance, .data root, .data code] ← Item.children 4 payload | none
  guard (nonce.length ≤ 8 && balance.length ≤ 32 && root.length == 32 && code.length == 32)
  let account : Account := ⟨(decode nonce).toNat, decode balance, decode root, decode code⟩
  guard (account.bytes == bytes)
  return account

def storageValue (bytes : Bytes) : Option Word := do
  let .data value ← Item.parse bytes | none
  guard (!value.isEmpty && value.head? != some 0 && value.length ≤ 32)
  return decode value

inductive Node where
  | empty
  | leaf (path : Path) (value : Bytes)
  | extension (path : Path) (child : Item)
  | branch (children : List Item)
  deriving BEq, Repr, Inhabited

namespace Node

def item : Node → Item
  | .empty => .data []
  | .leaf path value => .items [.data (compact true path), .data value]
  | .extension path child => .items [.data (compact false path), child]
  | .branch children => .items (children ++ [.data []])

def root (hash : Hash) (node : Node) := hash node.item.bytes

def reference (hash : Hash) (node : Node) : Item :=
  let raw := node.item
  let bytes := raw.bytes
  if bytes.length < 32 then raw else .digest (hash bytes)

def parse (raw : Item) : Option Node := do
  match raw with
  | .data [] => return .empty
  | .data _ => none
  | .group payload =>
    let fields ← Item.children 17 payload
    match fields with
    | [.data path, second] =>
      let (isLeaf, suffix) ← expandPath path
      if isLeaf then
        let .data value := second | none
        guard (!value.isEmpty)
        return .leaf suffix value
      guard (!suffix.isEmpty && second.validChild && second != .data [])
      return .extension suffix second
    | _ =>
      guard (fields.length == 17 && fields.getLast? == some (.data []))
      let children := fields.take 16
      guard (children.all Item.validChild && (children.filter (· != .data [])).length ≥ 2)
      return .branch children

end Node
end ZkEvm.EVM.Roots
