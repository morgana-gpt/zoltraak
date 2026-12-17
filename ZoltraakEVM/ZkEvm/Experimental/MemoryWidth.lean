import Std

/-! Exact arithmetic bounds for choosing a memory-expansion chiplet width.
The budget hypothesis is explicit; unaffordable candidate extents must not be
narrowed using a property known only after successful gas charging. -/
set_option autoImplicit false
namespace ZkEvm.Experimental.MemoryWidth

def cost (words : Nat) : Nat := 3 * words + words * words / 512

theorem cost_monotone {first second : Nat} (ordered : first ≤ second) :
    cost first ≤ cost second :=
  Nat.add_le_add (Nat.mul_le_mul_left 3 ordered)
    (Nat.div_le_div_right (Nat.mul_le_mul ordered ordered))

/-- The largest memory extent affordable under the agreed strict gas ceiling. -/
theorem affordable_extent {words gas : Nat} (gas_bound : gas < 2 ^ 32)
    (affordable : cost words ≤ gas) : words ≤ 1482142 := by
  by_cases bounded : words ≤ 1482142
  · exact bounded
  · have lower : 1482143 ≤ words := by omega
    have price := cost_monotone lower
    have next_price : cost 1482143 = 4294969617 := by decide
    rw [next_price] at price
    omega

theorem affordable_square {words gas : Nat} (gas_bound : gas < 2 ^ 32)
    (affordable : cost words ≤ gas) : words * words < 2 ^ 41 := by
  have bounded := affordable_extent gas_bound affordable
  have square := Nat.mul_le_mul bounded bounded
  have maximum : 1482142 * 1482142 < 2 ^ 41 := by decide
  exact Nat.lt_of_le_of_lt square maximum

/-- A precheck candidate only known to fit 21 bits still needs up to 42 result
bits. The stronger 41-bit bound requires the affordability hypothesis above. -/
theorem candidate_square {words : Nat} (bounded : words < 2 ^ 21) :
    words * words < 2 ^ 42 := by
  have limited : words ≤ 2097151 := by omega
  have square := Nat.mul_le_mul limited limited
  have maximum : 2097151 * 2097151 < 2 ^ 42 := by decide
  exact Nat.lt_of_le_of_lt square maximum

/-- The midpoint fits 21 bits even when one extent is an unaffordable candidate.
There is no affordability or order hypothesis in this narrowing rule. -/
theorem midpoint_bound {old new : Nat} (old_bound : old < 2 ^ 21)
    (new_bound : new < 2 ^ 21) : (new + old) / 2 < 2 ^ 21 := by omega

/-- Replace a 22-bit second factor by its 21-bit high part and one parity bit.
The parity product can be implemented as a canonical-bit word select. -/
theorem product_through_midpoint (delta sum : Nat) :
    delta * sum = 2 * (delta * (sum / 2)) + delta * (sum % 2) := by
  have decomposition := congrArg (fun value => delta * value) (Nat.mod_add_div sum 2)
  rw [Nat.mul_add] at decomposition
  calc
    delta * sum = delta * (sum % 2) + delta * (2 * (sum / 2)) := decomposition.symm
    _ = delta * (sum % 2) + 2 * (delta * (sum / 2)) := by
      rw [Nat.mul_left_comm delta 2 (sum / 2)]
    _ = 2 * (delta * (sum / 2)) + delta * (sum % 2) := Nat.add_comm _ _

end ZkEvm.Experimental.MemoryWidth
