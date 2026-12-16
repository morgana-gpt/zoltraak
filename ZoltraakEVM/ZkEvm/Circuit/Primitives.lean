import ZkEvm.Circuit.Export
import ZkEvm.EVM.Steps

set_option autoImplicit false
namespace ZkEvm.Circuit
open Lean Std.Tactic.BVDecide

def sub {w} (a b : BVExpr w) : BVExpr w := BVExpr.bin (.bin a .add (.un .not b)) .add (.const 1)

def binary (opcode : Nat) : Option (BVExpr 256) :=
  let a : BVExpr 256 := .var 0
  let b : BVExpr 256 := .var 1
  match opcode with
  | 0x01 => some (.bin a .add b)
  | 0x03 => some (sub a b)
  | 0x16 => some (.bin a .and b)
  | 0x17 => some (.bin a .or b)
  | 0x18 => some (.bin a .xor b)
  | 0x1b => some (.shiftLeft b a)
  | 0x1c => some (.shiftRight b a)
  | 0x1d => some (.arithShiftRight b a)
  | _ => none

theorem sub_value {w} (a b : BVExpr w) (assign : BVExpr.Assignment) :
    (sub a b).eval assign = a.eval assign - b.eval assign := by
  simp only [sub, BVExpr.eval_bin, BVExpr.eval_un, BVExpr.eval_const, BVBinOp.eval_add, BVUnOp.eval_not]
  rw [BitVec.sub_eq_add_neg, BitVec.neg_eq_not_add, BitVec.add_assoc]
  rfl

private theorem shift_left_clamp (a : BitVec 256) (n : Nat) :
    a <<< n = a <<< min 256 n := by
  apply BitVec.eq_of_getLsbD_eq
  intro i hi
  simp only [BitVec.getLsbD_shiftLeft, hi, decide_true, Bool.true_and]
  by_cases h : n ≤ 256
  · rw [Nat.min_eq_right h]
  · have hmin : min 256 n = 256 := Nat.min_eq_left (by omega)
    simp [hmin, show i < n by omega, hi]

private theorem shift_right_clamp (a : BitVec 256) (n : Nat) :
    a >>> n = a >>> min 256 n := by
  by_cases h : n ≤ 256
  · rw [Nat.min_eq_right h]
  · apply BitVec.eq_of_getLsbD_eq
    intro i hi
    simp [Nat.min_eq_left (show 256 ≤ n by omega), BitVec.getLsbD_ushiftRight,
      BitVec.getLsbD_of_ge, show 256 ≤ n + i by omega]

private theorem shift_signed_clamp (a : BitVec 256) (n : Nat) :
    a.sshiftRight n = a.sshiftRight (min 256 n) := by
  by_cases h : n ≤ 256
  · rw [Nat.min_eq_right h]
  · rw [Nat.min_eq_left (show 256 ≤ n by omega)]
    exact BitVec.sshiftRight_eq_sshiftRight_of_le (by omega) (by omega)

theorem binary_value {opcode expr} (found : binary opcode = some expr)
    (assign : BVExpr.Assignment) :
    expr.eval assign = EVM.binary opcode ((BVExpr.var 0 : BVExpr 256).eval assign)
      ((BVExpr.var 1 : BVExpr 256).eval assign) := by
  unfold binary at found
  split at found <;> simp only [Option.some.injEq] at found
  all_goals first | contradiction | subst expr
  all_goals simp only [BVExpr.eval_bin, BVExpr.eval_shiftLeft, BVExpr.eval_shiftRight,
    BVExpr.eval_arithShiftRight, BVBinOp.eval, sub_value, EVM.binary]
  all_goals first
    | exact shift_left_clamp _ _
    | exact shift_right_clamp _ _
    | exact shift_signed_clamp _ _

def window (offset : Fin 32) : BVExpr 256 :=
  if offset.val = 0 then .var 0 else
    .extract (256 - 8 * offset.val) 256 (.append (.var 0 : BVExpr 256) (.var 1 : BVExpr 256) rfl)

theorem window_value (offset : Fin 32) (assign : BVExpr.Assignment) :
    (window offset).eval assign =
      if offset.val = 0 then (BVExpr.var 0 : BVExpr 256).eval assign
      else ((BVExpr.var 0 : BVExpr 256).eval assign <<< (8 * offset.val)) |||
        ((BVExpr.var 1 : BVExpr 256).eval assign >>> (256 - 8 * offset.val)) := by
  unfold window
  split
  · rfl
  · simp only [BVExpr.eval_extract, BVExpr.eval_append]
    apply BitVec.eq_of_getLsbD_eq
    intro i hi
    simp only [BitVec.getLsbD_extractLsb', BitVec.getLsbD_append,
      BitVec.getLsbD_or, BitVec.getLsbD_shiftLeft, BitVec.getLsbD_ushiftRight,
      hi, decide_true, Bool.true_and]
    by_cases small : i < 8 * offset.val
    · have next : 256 - 8 * offset.val + i < 256 := by have := offset.isLt; omega
      simp [small, next]
    · have next : ¬256 - 8 * offset.val + i < 256 := by have := offset.isLt; omega
      have index : 256 - 8 * offset.val + i - 256 = i - 8 * offset.val := by
        have := offset.isLt; omega
      simp [small, next, index]

def maskedWrite : BVExpr 256 :=
  .bin (.var 0) .xor (.bin (.bin (.var 0) .xor (.var 1)) .and (.var 2))

theorem maskedWrite_value (assign : BVExpr.Assignment) :
    maskedWrite.eval assign =
      ((BVExpr.var 0 : BVExpr 256).eval assign &&& ~~~((BVExpr.var 2 : BVExpr 256).eval assign)) |||
      ((BVExpr.var 1 : BVExpr 256).eval assign &&& (BVExpr.var 2 : BVExpr 256).eval assign) := by
  simp only [maskedWrite, BVExpr.eval_bin, BVBinOp.eval]
  apply BitVec.eq_of_getLsbD_eq
  intro i hi
  simp only [BitVec.getLsbD_xor, BitVec.getLsbD_and, BitVec.getLsbD_not,
    BitVec.getLsbD_or, hi, decide_true, Bool.true_and]
  cases ((BVExpr.var 0 : BVExpr 256).eval assign).getLsbD i <;>
    cases ((BVExpr.var 1 : BVExpr 256).eval assign).getLsbD i <;>
    cases ((BVExpr.var 2 : BVExpr 256).eval assign).getLsbD i <;> decide

/-- Gas is charged immediately. The upper output word contains the
borrow bit. A funded opcode must constrain it to zero. -/
def charge : BVExpr 128 :=
  let wide := sub (.append (.const (0 : BitVec 1)) (.var 0 : BVExpr 64) rfl)
    (.append (.const (0 : BitVec 1)) (.var 1 : BVExpr 64) rfl)
  .append (.append (.const (0 : BitVec 63)) (.extract 64 1 wide) rfl)
    (.extract 0 64 wide) rfl

theorem charge_borrow (gas cost : BitVec 64) :
    (((0#1 ++ gas) - (0#1 ++ cost)).getLsbD 64) = gas.ult cost := by
  change ((0#1 ++ gas) - (0#1 ++ cost)).msb = gas.ult cost
  rw [BitVec.msb_eq_decide]
  simp only [BitVec.toNat_sub, BitVec.toNat_append, BitVec.toNat_ofNat,
    Nat.zero_mod, Nat.zero_shiftLeft, Nat.zero_or, BitVec.ult]
  change decide (18446744073709551616 ≤
    (36893488147419103232 - cost.toNat + gas.toNat) % 36893488147419103232) =
      decide (gas.toNat < cost.toNat)
  congr 1
  have := gas.isLt
  have := cost.isLt
  apply propext
  omega

theorem charge_low (gas cost : BitVec 64) :
    BitVec.extractLsb' 0 64 ((0#1 ++ gas) - (0#1 ++ cost)) = gas - cost := by
  apply BitVec.eq_of_toNat_eq
  simp only [BitVec.extractLsb', BitVec.toNat_sub, BitVec.toNat_append,
    BitVec.toNat_ofNat, Nat.zero_mod, Nat.zero_shiftLeft, Nat.zero_or, Nat.shiftRight_zero]
  have := gas.isLt
  have := cost.isLt
  change ((36893488147419103232 - cost.toNat + gas.toNat) % 36893488147419103232) %
      18446744073709551616 =
    (18446744073709551616 - cost.toNat + gas.toNat) % 18446744073709551616
  omega

/-- No memory allowance or deferred charge is carried. The return is
the post-charge gas, and a funded path has a zero borrow bit. -/
theorem charge_funded (gas cost : BitVec 64) (enough : cost.toNat ≤ gas.toNat) :
    (BitVec.extractLsb' 0 64 ((0#1 ++ gas) - (0#1 ++ cost))).toNat =
      gas.toNat - cost.toNat ∧
    ((0#1 ++ gas) - (0#1 ++ cost)).getLsbD 64 = false := by
  rw [charge_low, charge_borrow]
  constructor
  · rw [BitVec.toNat_sub]
    have := gas.isLt
    omega
  · simp [BitVec.ult, show ¬gas.toNat < cost.toNat by omega]

def named {w} (name : String) (widths : Array Nat) (expr : BVExpr w) : Except String NamedCircuit := do
  return {name, circuit := ← lower widths expr}

def library : Except String (Array NamedCircuit) := do
  let mut result := #[]
  for opcode in [0x01,0x03,0x16,0x17,0x18] do
    let some expr := binary opcode | throw "missing binary operation"
    result := result.push (← named (opcodeHelperName opcode "word_256") #[256,256] expr)
  for kind in [0,1,2] do
    let amount : BVExpr 8 := .extract 0 8 (.var 0 : BVExpr 256)
    let value : BVExpr 256 := .var 1
    let shifted := if kind = 0 then BVExpr.shiftLeft value amount
      else if kind = 1 then .shiftRight value amount else .arithShiftRight value amount
    let component ← named (opcodeHelperName (0x1b + kind) "shift_low_256") #[256,256] shifted
    result := result.push { component with zeroInputs := (Array.range 248).map (· + 8) }
  result := result.push (← named "helper_NOT_0x19_word_256" #[256] (.un .not (.var 0 : BVExpr 256)))
  result := result.push (← named "helper_CLZ_0x1E_word_256" #[256] (.un .clz (.var 0 : BVExpr 256)))
  result := result.push (← named "masked_write256" #[256,256,256] maskedWrite)
  result := result.push (← named "charge64" #[64,64] charge)
  for offset in List.finRange 32 do
    result := result.push (← named s!"copy_word_{offset.val}"
      (if offset.val = 0 then #[256] else #[256,256]) (window offset))
  return result

end ZkEvm.Circuit
