import ZkEvm

set_option autoImplicit false
namespace ZkEvm.Tests
open Context KV Evm

abbrev C := Scope.Cmd (KV.Op Nat Nat)

def runJournal (es : List C) : Option (Nat × Nat × Nat) := do
  let (m,b) ← es.foldlM Journal.honest ((fun _ => 7), {})
  return (m 1, b.undo.length, b.cuts.length)

-- Read replies are part of the transcript, including those of aborted children.
#guard runJournal [.save, .act (.write 1 8), .save, .act (.write 1 9),
    .act (.write 1 10), .release, .act (.read 1 10), .restore,
    .act (.read 1 7)] == some (7, 0, 0)
#guard runJournal [.save, .act (.write 1 8), .save, .act (.write 1 9),
    .restore, .act (.read 1 8), .release] == some (8, 0, 0)
#guard runJournal [.restore] == none
#guard runJournal [.release] == none
#guard runJournal [.save, .act (.write 1 9), .restore, .act (.read 1 9)] == none
#guard runJournal [.save] == some (7, 0, 1)  -- rejected by the final relation
#guard Journal.expand (K := Nat) (V := Nat) ⟨[],[0]⟩ (.act (.write 1 8)) (some 99)
    == some ([.read 1 99, .write 1 8], ⟨[(1,99)],[0]⟩)
example : ¬ KV.step (fun _ : Nat => 7) (.read 1 99) (fun _ => 7) := by simp [KV.step]

abbrev Ev := Context.Event Nat Nat
def control (xs : List Ev) := xs.foldlM (Context.move 2) ({} : Context.Control Nat)

#guard control [.enter 0 1 7, .enter 1 2 8, .leave 2 1 8 .success,
    .leave 1 0 7 .reverted] == some ⟨0,3,[]⟩
#guard control [.enter 0 1 7, .leave 1 0 8 .success] == none
#guard control [.enter 0 1 7, .enter 1 2 8, .leave 1 0 7 .success] == none
#guard control [.enter 0 1 7, .leave 1 0 7 .fault, .enter 0 1 3] == none
#guard control [.enter 0 1 7, .act 0 2] == none
#guard control [.enter 0 1 7, .enter 1 2 8, .enter 2 3 1] == none
#guard bracket ([.enter 0 1 7, .act 1 5, .leave 1 0 7 .fault] : List Ev) .success ==
  [.save, .save, .act 5, .restore, .release]
#guard bracket ([] : List Ev) .reverted == [.save, .restore]

def parent : Env := ⟨1,2,3,4,false⟩
def k : Saved Nat := ⟨parent, 17, 21, 2⟩
#guard child parent .delegateCall 6 9 0 == ⟨1,9,3,4,false⟩
#guard child parent .callCode 6 9 8 == ⟨1,9,1,8,false⟩
#guard child parent .call 6 9 8 == ⟨6,9,1,8,false⟩
#guard storage (child parent .staticCall 6 9 0) (.store .transient 1 42) == none
#guard storage (child parent .delegateCall 6 9 0) (.load .persistent 1 42) ==
  some (.read ⟨.persistent,1,1⟩ 42)
#guard reply k (.reverted 11 [1,2,3]) == ⟨false,11,[1,2,3],21,[1,2]⟩
#guard reply k .fault == ⟨false,0,[],21,[]⟩
#guard Example.pick ⟨31,2,3⟩ == .fault
#guard Example.pick ⟨32,3,3⟩ == .aligned
#guard Example.pick ⟨1,4,3⟩ == .split
#guard Example.combine 1 (2 <<< 248) 1 == 258

-- The caller forwards exactly the conformation of the next visit.
abbrev V := Dispatch.Visit Nat Nat Nat Nat Nat
def trace : List V :=
  [⟨⟨7,[5,6],.go 8⟩,0,11,2⟩, ⟨⟨8,[],.halt 3⟩,2,17,2⟩]
#guard ((Bus.stamp 0 0 trace).map Bus.receipt) == [⟨7,0,11,0,0⟩,⟨8,2,17,1,2⟩]
#guard ((Bus.stamp 0 0 trace).map Bus.following) ==
  [.go ⟨8,2,17,1,2⟩, .halt (3,2,2)]
#guard (Bus.stamp 0 0 trace).flatMap Bus.payload == Bus.canonical [5,6] 3

#print axioms ZkEvm.Bus.exactBus
#print axioms ZkEvm.endToEnd
#print axioms ZkEvm.Context.split
#print axioms ZkEvm.Journal.liftBase
end ZkEvm.Tests
#print axioms ZkEvm.Reference.agreement
#print axioms ZkEvm.replaceManagers
#print axioms ZkEvm.Example.program_safe
#print axioms ZkEvm.Example.program_covers
#print axioms ZkEvm.Journal.correct
#print axioms ZkEvm.Journal.honest_run_iff
#print axioms ZkEvm.Context.indexedCorrect
#print axioms ZkEvm.Evm.worldSplit
#print axioms ZkEvm.MemoryBus.sparse
#print axioms ZkEvm.Offline.substitute
#print axioms ZkEvm.Example.load_iff

namespace ZkEvm.Tests
open Evm Machine

#guard Stack.exec [7,3,9] (.replace [7,3] [3,7]) == some [3,7,9]
#guard Stack.exec [7,3,9] (.replace [7,4] [4,7]) == none
#guard Stack.exec [] (.pop 7) == none
#guard Stack.exec (List.replicate 1024 0) (.push 42) == none
#guard Stack.exec (List.replicate 1023 0) (.push 42) |>.isSome
#guard Stack.exec [3,9] (.peek 1 9) == some [3,9]
#guard Memory.grow 3 (2^256-1) 0 == 3
#guard Memory.grow 0 31 2 == 2
#guard Memory.read Memory.init 37 3 == [0,0,0]
#guard (Memory.exec Memory.init (.write 31 [1,2])).map (fun m => Memory.read m 30 4)
    == some [0,1,2,0]
#guard (Memory.exec Memory.init (.read 31 [0,1])).isNone
#guard (Memory.exec Memory.init (.read 31 [0,0])).map (·.words) == some 2
#guard (Objects.exec Objects.init (.read 17 [])).isNone
#guard ([.publish 17 [], .read 17 [], .read 17 []].foldlM Objects.exec Objects.init).isSome
#guard ([.publish 17 [], .publish 17 []].foldlM Objects.exec Objects.init).isNone

abbrev Event := Wire (Saved Nat) Unit
def caller : Site := ⟨0,parent⟩
def entry := caller.call (X := Unit) 1 .delegateCall 7 8 0 17 21 2
def callee := entry.1
def back := callee.finish (X := Unit) 0 k (.reverted 11 [1,2,3])
#guard callee.frame == 1 && callee.env.owner == 1 && callee.env.code == 8
#guard back.1 == caller && back.2.2.1.returnData == [1,2,3]
#guard back.2.2.2 == [.leave 1 0 k .reverted, caller.memory (.write 21 [1,2])]
#guard (callee.finish (X := Unit) 0 k .fault).2.2.2 == [.leave 1 0 k .fault]
def callTrace : List Event :=
  [caller.stack (.push 41), caller.memory (.write 21 [7,7,7]),
    .act 0 (.storage (.write ⟨.transient,1,3⟩ 8)), entry.2,
    callee.stack (.height 0), callee.memory (.read 21 [0]),
    .act 1 (.storage (.write ⟨.transient,1,3⟩ 9))] ++ back.2.2.2 ++
  [caller.stack (.pop 41), caller.memory (.read 21 [1,2,7]), caller.load .transient 3 8]
#guard (callTrace.foldlM (Context.move 2) {}).map Context.Control.active == some 0
#guard (FrameLocal.project stack? 0 callTrace).foldlM Stack.exec Stack.init == some []
#guard (FrameLocal.project stack? 1 callTrace) == [.height 0]
#guard ((FrameLocal.project memory? 0 callTrace).foldlM Memory.exec Memory.init).isSome
#guard ((FrameLocal.project memory? 1 callTrace).foldlM Memory.exec Memory.init).isSome
def storeTrace := Lifetime.bracket (callTrace.flatMap (Lifetime.reversible storage?)) .success
#guard (storeTrace.foldlM Journal.honest ((fun _ => 0), {})).map
    (fun s => (s.1 ⟨.transient,1,3⟩, s.2.cuts)) == some (8,[])
#guard (callTrace ++ [callee.stack (.push 1)]).foldlM (Context.move 2) {} |>.isNone
#guard (callTrace ++ [entry.2]).foldlM (Context.move 2) {} |>.isNone

def liveState (stack : Stack.State) : State Nat Unit :=
  ({}, fun _ => stack, fun _ => Memory.init,
   ⟨fun key => if key == ⟨.transient,1,3⟩ then 42 else 0,[]⟩, Objects.init, ⟨(),[]⟩)

def load (site : Site) (gas : Nat) (stack : Stack.State) := do
  let (r,t,es) ← Script.run (TLoad.handler site) (liveState stack) (TLoad.body gas)
  let xs := es.map (TLoad.emit (K := Nat) (X := Unit) site)
  let (tag,_) := TLoad.plan.pick () ⟨⟨site,gas⟩, xs, .halt r⟩
  return (r,t.2.1 0, xs.length, (OpcodeId.physical tag).val)
#guard load caller 99 [3] == some (.fault,[3],0,0x005c)
#guard load caller 100 [] == some (.fault,[],1,0x015c)
#guard load caller 100 [3,7] == some (.resume 0,[42,7],3,0x035c)
#guard load {caller with env := {parent with isStatic := true}} 103 [3] ==
    some (.resume 3,[42],3,0x035c)
#guard load caller 103 [2] == some (.resume 3,[0],3,0x035c)
#guard load callee 103 [3] == none
#guard (TLoad.rows (K := Nat) (X := Unit) |>.entry 0x5c 2).isNone
#guard (TLoad.rows (K := Nat) (X := Unit) |>.entry 0x51 3).isNone
#guard (OpcodeId.physical (OpcodeId.pack 0 1 (by decide))).val == 256
#guard (OpcodeId.physical (OpcodeId.pack 255 255 (by decide))).val == 65535
end ZkEvm.Tests

#print axioms ZkEvm.Script.coupled
#print axioms ZkEvm.Script.ports_iff
#print axioms ZkEvm.FrameLocal.fresh
#print axioms ZkEvm.FrameLocal.resume
#print axioms ZkEvm.FrameLocal.retired
#print axioms ZkEvm.Evm.Machine.split
#print axioms ZkEvm.Evm.Machine.substitute
#print axioms ZkEvm.Evm.Memory.run_iff
#print axioms ZkEvm.Evm.Objects.stable
#print axioms ZkEvm.Evm.TLoad.result_iff
#print axioms ZkEvm.Evm.TLoad.cover
#print axioms ZkEvm.OpcodeId.low_byte
#print axioms ZkEvm.Segments.oneOr_exact
#print axioms ZkEvm.Cost.capacity

#guard ZkEvm.Evm.Fetch.byte [0x60, 0x5c] 1 == 0x5c
#guard ZkEvm.Evm.Fetch.byte [0x60, 0x5c] 2 == 0
#print axioms ZkEvm.Evm.Fetch.dispatch

namespace ZkEvm.Tests
open Evm
#guard StackRam.pops 4 [9,7] == [.read 3 9,.read 2 7]
#guard StackRam.pushes 2 [7,9] == [.write 2 9,.write 3 7]
#guard StackRam.pushes 100 [] == []
#guard StackRam.pops 0 [] == []
#print axioms StackRam.correct
end ZkEvm.Tests
