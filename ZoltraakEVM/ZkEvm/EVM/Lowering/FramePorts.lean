import ZkEvm.EVM.Lowering.Profile

set_option autoImplicit false
namespace ZkEvm.EVM.Ports
set_option maxHeartbeats 600000

theorem forward_ports (gas : Nat) : Has (forward gas) ⟨[0], [0]⟩ := by
  unfold forward
  check_ports

theorem depth_ports (amount : Word) : Has (cannotEnter amount) ⟨[1,3], []⟩ := by
  unfold cannotEnter context
  check_ports

macro_rules
  | `(tactic| frame_ports) => `(tactic| with_reducible first | apply forward_ports | apply depth_ports)

theorem invoke_ports (call : Call) (code : CodeId) (native : Bool) :
    Has (invoke call code native) ⟨[3,4,5,6,7], [0,2,4]⟩ := by
  unfold invoke context
  check_ports

macro_rules
  | `(tactic| frame_ports) => `(tactic| with_reducible apply invoke_ports)

theorem resolve_ports (call : Call) :
    Has (resolve call) ⟨[4,5,6,7,8,9], [1,2,3,4,5,6]⟩ := by
  unfold resolve
  apply relax
  · apply seq (second := ⟨[3,4,5,6,7,8], [0,1,2,3,4,5]⟩)
    · apply account
    · intro accountInfo
      cases delegated : accountInfo.delegate <;> check_ports
  · decide

macro_rules
  | `(tactic| frame_ports) => `(tactic| with_reducible apply resolve_ports)

def callProfile : Profile := ⟨[11,12,13,14,15,16,17,18], [1,2,3,4,5,6,7,8,9,10,11,12,13,14,15]⟩

theorem call_ports (opcode : Nat) : Has (prepareCall opcode) callProfile := by
  unfold prepareCall
  check_ports

theorem launch_ports (creation : Creation) (target : Address) :
    Has (launch creation target) ⟨[3,6], [0,2]⟩ := by
  unfold launch context
  check_ports

macro_rules
  | `(tactic| frame_ports) => `(tactic| with_reducible apply launch_ports)

theorem create_ports (crypto : Primitives) (creation : Creation) :
    Has (create crypto creation) ⟨[5,7,8,10,11], [4,5,6,7]⟩ := by
  unfold create context
  cases creation.salt <;> check_ports

macro_rules
  | `(tactic| frame_ports) => `(tactic| with_reducible apply create_ports)

def creationProfile : Profile :=
  ⟨[10,11,12,13,14,15,16,17], [1,2,3,4,5,9,10,11,12,13]⟩

theorem creation_ports (crypto : Primitives) (salted : Bool) :
    Has (prepareCreate crypto salted) creationProfile := by
  unfold prepareCreate
  check_ports

theorem resume_ports (parent : Caller) (result : Result) (output : Source) :
    Has (resume parent result output) ⟨[1,3,4], [2,3]⟩ := by
  unfold resume
  rcases parent with _ | ⟨saved, kind⟩
  · check_ports
  · cases kind <;> check_ports

macro_rules
  | `(tactic| frame_ports) => `(tactic| with_reducible apply resume_ports)

def finishProfile : Profile := ⟨[2,3,4,5,6,7,8], [3,4,5,6,7]⟩

theorem finish_ports (status : Status) (output : Source) (size : Nat) :
    Has (finish status output size) finishProfile := by
  unfold finish
  apply relax
  · apply seq (second := ⟨[1,2,3,4,5,6,7], [2,3,4,5,6]⟩)
    · apply request
    · intro parent
      cases parent <;> check_ports
  · decide

macro_rules
  | `(tactic| frame_ports) => `(tactic| with_reducible apply finish_ports)

def nativeProfile : Profile := ⟨[3,4,5,6,7,8,9], [1,4,5,6,7,8]⟩

theorem native_ports (target : Address) : Has (runNative target) nativeProfile := by
  unfold runNative
  apply relax
  · apply seq
    · exact current
    · intro registers
      apply seq (second := ⟨[2,3,4,5,6,7,8], [0,3,4,5,6,7]⟩)
      · apply request
      · intro answer
        rcases answer with _ | ⟨cost, size⟩ <;> check_ports
  · decide

private theorem empty_resume (parent : Caller) (status : Status) (gas : Nat) (output : Source) :
    Has (resume parent ⟨status, gas, 0⟩ output) ⟨[1,3], [2]⟩ := by
  rcases parent with _ | ⟨saved, kind⟩
  · unfold resume; check_ports
  · cases kind <;> simp [resume] <;>
      check_ports

macro_rules
  | `(tactic| frame_ports) => `(tactic| with_reducible apply empty_resume)

def stopProfile : Profile := ⟨[2,4,6], [3,5]⟩

theorem stop_ports : Has (finish .success) stopProfile := by
  unfold finish
  apply relax
  · apply seq (second := ⟨[1,3,5], [2,4]⟩)
    · apply request
    · intro parent
      cases parent <;> simp +decide only [↓reduceIte] <;> check_ports
  · decide

macro_rules
  | `(tactic| frame_ports) => `(tactic| with_reducible exact stop_ports)

def destroyProfile : Profile := ⟨[8,10,12], [1,2,5,9,11]⟩

theorem destroy_ports : Has destroy destroyProfile := by
  unfold destroy context
  check_ports

def returnProfile : Profile := ⟨[4,5,6,7,8,9,10], [1,2,5,6,7,8,9]⟩

theorem return_ports (opcode : Nat) : Has (do
    let offset := (← pop).toNat
    let size := (← pop).toNat
    expand offset size
    finish (if opcode == 0xf3 then .success else .revert) (.memory ⟨offset, size⟩) size)
    returnProfile := by
  check_ports

theorem revert_finish (output : Source) (size : Nat) :
    Has (finish .revert output size) ⟨[2,4,5], [3,4]⟩ := by
  simp +decide only [finish, ↓reduceIte]
  check_ports

macro_rules
  | `(tactic| frame_ports) => `(tactic| with_reducible apply revert_finish)

def revertProfile : Profile := ⟨[4,6,7], [1,2,5,6]⟩

theorem revert_ports : Has (do
    let offset := (← pop).toNat
    let size := (← pop).toNat
    expand offset size
    finish .revert (.memory ⟨offset, size⟩) size) revertProfile := by
  check_ports

end ZkEvm.EVM.Ports
