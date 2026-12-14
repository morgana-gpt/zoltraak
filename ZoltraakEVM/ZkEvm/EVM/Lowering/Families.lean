import ZkEvm.EVM.Lowering.Profile

set_option autoImplicit false
namespace ZkEvm.EVM.Ports

def arithmeticProfile (opcode : Nat) : Profile :=
  if opcode == 0x15 || opcode == 0x19 || opcode == 0x1e then ⟨[3], [1,2]⟩
  else if opcode == 8 || opcode == 9 then ⟨[5], [1,2,3,4]⟩
  else ⟨[4], [1,2,3]⟩

theorem arithmetic_ports (opcode : Nat) :
    Has (arithmetic opcode) (arithmeticProfile opcode) := by
  unfold arithmeticProfile
  split
  next unary =>
    simp only [arithmetic, unary, ↓reduceIte]
    check_ports
  next other =>
    replace other := Bool.eq_false_iff.mpr other
    split
    next ternary =>
      have normal : (opcode == 0x0a) = false := by simp at ternary; simp; omega
      simp only [arithmetic, other, normal, ternary, ↓reduceIte, Bool.false_eq_true]
      check_ports
    next binary =>
      replace binary := Bool.eq_false_iff.mpr binary
      simp only [arithmetic, other, binary, Bool.false_eq_true, ↓reduceIte]
      check_ports

theorem jump_ports (destination : Nat) : Has (jump destination) ⟨[1], [1]⟩ := by
  unfold jump jumpTo
  check_ports

def memoryProfile (opcode : Nat) : Profile :=
  if opcode == 0x51 then ⟨[4], [0,1,2,3]⟩ else ⟨[4], [0,1,2]⟩

theorem memory_ports (opcode : Nat) :
    Has (memory opcode) (memoryProfile opcode) := by
  unfold memoryProfile
  split
  next yes => simp only [memory, yes, ↓reduceIte]; check_ports
  next no => simp only [memory, Bool.eq_false_iff.mpr no, Bool.false_eq_true, ↓reduceIte]; check_ports

theorem hash_ports : Has hash ⟨[5], [1,2,4]⟩ := by
  unfold hash
  check_ports

theorem external_ports (opcode : Nat) :
    Has (external opcode) ⟨[4], [1,2,3]⟩ := by
  unfold external
  split <;> check_ports


set_option maxHeartbeats 300000

def stackProfile (opcode : Nat) : Profile :=
  if opcode == 0x57 then ⟨[3], [0,1,2,3]⟩
  else if opcode == 0x56 then ⟨[2], [0,1,2]⟩
  else if opcode ≥ 0x80 then ⟨[2], [0,1]⟩
  else if opcode ≥ 0x60 then ⟨[3], [0,2]⟩
  else if opcode == 0x5b then ⟨[1], [0]⟩
  else ⟨[2], [0,1]⟩

theorem stack_ports (opcode : Nat) : Has (stackControl opcode) (stackProfile opcode) := by
  unfold stackProfile
  split
  next yes =>
    simp only [stackControl, yes, Bool.or_true, ↓reduceIte, jump, jumpTo]
    check_ports
  next notJumpI =>
    replace notJumpI := Bool.eq_false_iff.mpr notJumpI
    split
    next yes =>
      simp only [stackControl, yes, notJumpI, Bool.or_false, Bool.false_eq_true, ↓reduceIte, jump, jumpTo]
      check_ports
    next no =>
      replace no := Bool.eq_false_iff.mpr no
      simp only [stackControl, no, notJumpI, Bool.or_false, Bool.false_eq_true, ↓reduceIte]
      split
      · check_ports
      · split
        · check_ports
        · split <;> split <;> simp_all <;> check_ports

def environmentProfile (opcode : Nat) : Profile :=
  if opcode == 0x35 || opcode == 0x40 || opcode == 0x49 then ⟨[4], [0,1,3]⟩
  else if opcode == 0x47 then ⟨[4], [0,3]⟩ else ⟨[3], [0,2]⟩

theorem environment_ports (opcode : Nat) :
    Has (environment opcode) (environmentProfile opcode) := by
  unfold environment context
  apply relax
  · apply seq (second := ⟨(environmentProfile opcode).done, (environmentProfile opcode).failed⟩)
    · apply charge_step
    · intro
      dsimp only
      split
      all_goals try subst opcode
      all_goals try check_ports; done
      simp_all [environmentProfile]
      split <;> simp_all <;> check_ports
  · unfold environmentProfile; split <;> try split
    all_goals decide

def storageProfile (opcode : Nat) : Profile :=
  match opcode with
  | 0x54 => ⟨[4], [1,2,3]⟩
  | 0x55 => ⟨[5,6], [1,2,3,4]⟩
  | 0x5c => ⟨[4], [1,3]⟩
  | _ => ⟨[5], [1,2,3]⟩

theorem storage_ports (opcode : Nat) :
    Has (storage opcode) (storageProfile opcode) := by
  unfold storage
  split <;> simp only [storageProfile, *] <;> check_ports

theorem log_ports (count : Nat) (bounded : count ≤ 4) :
    Has (emitLog count) ⟨[5+count], (List.range (3+count)).map (· + 1)⟩ := by
  have small : count = 0 ∨ count = 1 ∨ count = 2 ∨ count = 3 ∨ count = 4 := by omega
  rcases small with rfl|rfl|rfl|rfl|rfl <;> unfold emitLog <;>
    simp only [List.range_succ, List.range_zero, List.nil_append, List.cons_append,
      List.mapM_nil] <;> check_ports

def copyProfile (opcode : Nat) : Profile :=
  if opcode == 0x3c then ⟨[7], [1,2,3,4,5]⟩
  else if opcode == 0x3e then ⟨[6], [0,1,2,3,4]⟩
  else ⟨[5], [0,1,2,3]⟩

theorem copy_ports (opcode : Nat) (known : opcode = 0x37 ∨ opcode = 0x39 ∨
    opcode = 0x3c ∨ opcode = 0x3e ∨ opcode = 0x5e) :
    Has (copy opcode) (copyProfile opcode) := by
  rcases known with rfl|rfl|rfl|rfl|rfl <;> simp +decide only [copy, ↓reduceIte] <;> check_ports

end ZkEvm.EVM.Ports
