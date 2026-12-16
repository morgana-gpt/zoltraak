import ZkEvm.Circuit.Components

/-! Retained immutable code hash binding. Namespace7/key0 is delegation
properties. A positive byte-size key stores the actual digest under the
fresh code handle, so handle, size and digest share one readonly history.
These are inline port/expression constructors, not service components. -/
set_option autoImplicit false
namespace ZkEvm.Circuit
open Std.Tactic.BVDecide

/-- EVM Word256 limbs, low limb first. Handle0 has size0 and this digest;
it has no manifest declaration. Both absent and present-empty accounts use
this stored hash; EXTCODEHASH masks dead-account results separately. -/
def codeManifestEmptyDigest : Array PortWord :=
  #[constantWord 0x7bfad8045d85a470,constantWord 0xe500b653ca82273b,
    constantWord 0x927e7db2dcc703c0,constantWord 0xc5d2460186f7233c]

/-- Positive size is part of the key, disjoint from delegation property0.
Only the hashed loader declares this history, once under its fresh handle. -/
def codeHashManifest (handle size stamp : PortWord) (digest : Array PortWord) : Array PortWord :=
  memory 7 handle size stamp digest

/-- Inline readers must bind nonzero handle/size and strictly advance one
shared timestamp. This permits repeated account bindings to reuse a handle.
The caller separately owns the exact immutable-record receive/send ports. -/
def codeManifestReadGuards (handle size previous next : BVExpr 64) : List (BVExpr 64) :=
  [zeroExtend (.un .not (anyBit handle)) 63,
   zeroExtend (.un .not (anyBit size)) 63,timestampGuard previous next]

end ZkEvm.Circuit
