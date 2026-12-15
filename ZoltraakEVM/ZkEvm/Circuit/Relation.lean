import ZkEvm.Circuit.Export

/-! The local relation consists of one Boolean equation per AIG node.
Its witness has exactly one bit per node, including input nodes. -/
set_option autoImplicit false
namespace ZkEvm.Circuit
open Std.Sat Std.Tactic.BVDecide

def read (aig : AIG BVBit) (values : Fin aig.decls.size → Bool) (i : Nat) : Bool :=
  if h : i < aig.decls.size then values ⟨i,h⟩ else false

def nodeValue (aig : AIG BVBit) (atoms : BVBit → Bool)
    (values : Fin aig.decls.size → Bool) (index : Fin aig.decls.size) : Bool :=
  match aig.decls[index.val] with
  | .false => false
  | .atom bit => atoms bit
  | .gate left right =>
    (read aig values left.gate ^^ left.invert) &&
      (read aig values right.gate ^^ right.invert)

def Satisfies (aig : AIG BVBit) (atoms : BVBit → Bool)
    (values : Fin aig.decls.size → Bool) : Prop :=
  ∀ index, values index = nodeValue aig atoms values index

theorem node_agreement (aig : AIG BVBit) (atoms : BVBit → Bool)
    (values : Fin aig.decls.size → Bool) (valid : Satisfies aig atoms values)
    (index : Fin aig.decls.size) :
    values index = AIG.denote atoms ⟨aig, ⟨index.val, false, index.isLt⟩⟩ := by
  have aux : ∀ i (hi : i < aig.decls.size),
      values ⟨i,hi⟩ = AIG.denote atoms ⟨aig, ⟨i,false,hi⟩⟩ := by
    intro i
    induction i using Nat.strongRecOn with
    | ind i smaller =>
      intro hi
      have row := valid ⟨i,hi⟩
      unfold nodeValue at row
      split at row
      · rename_i decl
        rw [row]
        simp [AIG.denote_idx_false decl]
      · rename_i bit decl
        rw [row]
        simp [AIG.denote_idx_atom decl]
      · rename_i left right decl
        have bounds := aig.hdag hi decl
        rw [row, read, read]
        simp only [dite_eq_left (show left.gate < aig.decls.size by omega),
          dite_eq_left (show right.gate < aig.decls.size by omega)]
        rw [smaller left.gate bounds.1, smaller right.gate bounds.2]
        simpa only [AIG.denote, Bool.xor_false] using
          (AIG.denote_idx_gate (assign := atoms) (invert := false) decl).symm
  exact aux index.val index.isLt

theorem node_witness (aig : AIG BVBit) (atoms : BVBit → Bool) :
    Satisfies aig atoms (fun i => AIG.denote atoms ⟨aig, ⟨i.val, false, i.isLt⟩⟩) := by
  intro i
  unfold nodeValue
  split
  · rename_i decl; simp [AIG.denote_idx_false decl]
  · rename_i bit decl; simp [AIG.denote_idx_atom decl]
  · rename_i left right decl
    have bound := aig.hdag i.isLt decl
    simp only [read,
      dite_eq_left (show left.gate < aig.decls.size by have := i.isLt; omega),
      dite_eq_left (show right.gate < aig.decls.size by have := i.isLt; omega),
      AIG.denote, Bool.xor_false]
    simpa only [AIG.denote, Bool.xor_false] using
      (AIG.denote_idx_gate (assign := atoms) (invert := false) decl)

def Implements {w} (expr : BVExpr w) (assign : BVExpr.Assignment) (output : BitVec w) : Prop :=
  let aig := (build expr).aig
  ∃ values : Fin aig.decls.size → Bool,
    Satisfies aig assign.toAIGAssignment values ∧
    ∀ i : Fin w, output.getLsbD i.val =
      (values ⟨((build expr).vec.get i.val i.isLt).gate,
        ((build expr).vec.get i.val i.isLt).hgate⟩ ^^
        ((build expr).vec.get i.val i.isLt).invert)

theorem implements_iff {w} (expr : BVExpr w) (assign : BVExpr.Assignment) (output) :
    Implements expr assign output ↔ output = expr.eval assign := by
  constructor
  · rintro ⟨values, valid, outputs⟩
    apply BitVec.eq_of_getLsbD_eq
    intro i hi
    rw [outputs ⟨i,hi⟩, node_agreement _ _ _ valid]
    simpa only [AIG.denote, Bool.xor_false] using build_correct expr assign ⟨i,hi⟩
  · rintro rfl
    refine ⟨_, node_witness _ _, ?_⟩
    intro i
    simpa only [AIG.denote, Bool.xor_false] using (build_correct expr assign i).symm

end ZkEvm.Circuit
