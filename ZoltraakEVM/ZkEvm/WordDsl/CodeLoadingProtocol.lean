import ZkEvm.WordDsl.StackStep

/-! Exact loader, catalogue and hash-job messages. Code owners come from
the global channel-27 frontier. Hash completions bind namespace 5 and the
same owner; an expected account/code hash is a separate caller obligation.
-/
set_option autoImplicit false
namespace ZkEvm.WordDsl.CodeLoadingProtocol
open StackStep

def emptyDigest : Word256 :=
  ⟨literal 0x7bfad8045d85a470, literal 0xe500b653ca82273b,
    literal 0x927e7db2dcc703c0, literal 0xc5d2460186f7233c⟩

def request (run ticket clock size mode sourceOwner sourceAddress : Expr) : Array Expr :=
  #[literal 36, run, ticket, clock, size, mode, sourceOwner, sourceAddress]

def ownerFrontier (nextOwner : Expr) : Array Expr := #[literal 27, nextOwner]

def cursor (run ticket clock handle size index remaining skip mode : Expr) : Array Expr :=
  #[literal 37, run, ticket, clock, handle, size, index, remaining, skip, mode]

def pendingCopy (run ticket handle size copyTicket mode : Expr) : Array Expr :=
  #[literal 39, run, ticket, handle, size, copyTicket, mode]

def pendingHash (run ticket handle size hashTicket : Expr) : Array Expr :=
  #[literal 38, run, ticket, handle, size, hashTicket]

def hashRequest (run ticket clock handle size : Expr) : Array Expr :=
  #[literal 32, run, ticket, clock, literal 5, handle, literal 0, size]

def hashCompletion (run ticket clock handle : Expr) (digest : Word256) : Array Expr :=
  #[literal 34, run, ticket, clock] ++ digest.toArray ++ #[literal 5, handle]

def ready (run ticket clock handle size : Expr) (digest : Word256) : Array Expr :=
  #[literal 40, run, ticket, clock, handle, size] ++ digest.toArray

def scanReady (run ticket clock handle size : Expr) : Array Expr :=
  #[literal 44, run, ticket, clock, handle, size]

def manifest (handle size time : Expr) (digest : Word256) : Array Expr :=
  memory 7 handle size time digest

end ZkEvm.WordDsl.CodeLoadingProtocol
