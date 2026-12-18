import ZkEvm.WordDsl.StackStep

/-! Journal producer/consumer ABI. Every initial declaration and every
append/rollback writer visits namespaces 8/9/10 as one triple at one actual
timestamp. Per-key final promises from a generic provider do not establish
that obligation. The owned head is suspended until rollback completion.
-/
set_option autoImplicit false
namespace ZkEvm.WordDsl.JournalProtocol
open StackStep

/-- Three-word layout for a 160-bit owner. The source using it must check
that high has at most 32 bits; this structure introduces no range premise. -/
structure Owner160 where
  low : Expr
  middle : Expr
  high : Expr

def Owner160.toArray (owner : Owner160) : Array Expr := #[owner.low,owner.middle,owner.high]

/-- Producers constrain owner.high and kind to 32 bits before packing.
StorageContext's high-owner slice and each public allowed kind provide those bounds. -/
def header (owner : Owner160) (kind generation : Expr) : Word256 :=
  ⟨owner.low,owner.middle,owner.high.xor (kind.scale (2 ^ 32)),generation⟩

def kvRecord (kind : Expr) (owner : Owner160) (generation : Expr)
    (key : Word256) (timestamp : Expr) (value : Word256) : Array Expr :=
  #[literal 1,kind] ++ owner.toArray ++ #[generation] ++ key.toArray ++ #[timestamp] ++ value.toArray

/-- Declaration/append/rollback writers supply one timestamp for all three
journal cells. Per-key providers do not replace this explicit ABI. -/
def triple (run index timestamp : Expr) (header key previous : Word256) : Array (Array Expr) :=
  #[memory 8 run index timestamp header,memory 9 run index timestamp key,
    memory 10 run index timestamp previous]

def cursor (run clock top mark frame : Expr) : Array Expr :=
  #[literal 9,run,clock,top,mark,frame]

def completion (run frame clock top : Expr) : Array Expr :=
  #[literal 8,run,frame,clock,top]

/-- The owned logical head is suspended while the rollback cursor runs. -/
def head (run frontier top : Expr) : Array Expr := #[literal 21,run,frontier,top]

end ZkEvm.WordDsl.JournalProtocol
