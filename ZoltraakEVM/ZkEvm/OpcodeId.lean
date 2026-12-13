import ZkEvm.Components

/-! Two-byte dispatch for the numbered PermCS adapter. The caller supplies
    the authenticated opcode. Only the high byte is advice. -/
set_option autoImplicit false
namespace ZkEvm.OpcodeId
open Abstract Dispatch

abbrev Byte := Fin 256
abbrev Tag := Fin 65535

/-- The adapter reserves physical ID zero for boot. -/
def physical (i : Tag) : Fin 65536 := i.succ
def opcode (i : Tag) : Byte := ⟨(physical i).val % 256, by omega⟩
def version (i : Tag) : Byte := ⟨(physical i).val / 256, by omega⟩

def pack (op v : Byte) (_h : op ≠ 0 ∨ v ≠ 0) : Tag :=
  ⟨op.val + 256 * v.val - 1, by omega⟩

theorem physical_pack (op v : Byte) (h : op ≠ 0 ∨ v ≠ 0) :
    (physical (pack op v h)).val = op.val + 256 * v.val := by
  change op.val + 256 * v.val - 1 + 1 = _
  simp only [ne_eq, Fin.ext_iff, Fin.val_zero] at h
  omega

theorem decode_pack (op v : Byte) (h : op ≠ 0 ∨ v ≠ 0) :
    opcode (pack op v h) = op ∧ version (pack op v h) = v := by
  constructor <;> apply Fin.ext <;> simp only [opcode, version, physical_pack] <;> omega

theorem pack_decode (i : Tag) :
    ∃ h, pack (opcode i) (version i) h = i := by
  have nz : opcode i ≠ 0 ∨ version i ≠ 0 := by
    simp only [opcode, version, physical, ne_eq, Fin.ext_iff, Fin.val_succ, Fin.val_zero]
    omega
  refine ⟨nz, Fin.ext ?_⟩
  simp only [pack, opcode, version, physical, Fin.val_succ]
  omega

structure Body (S E R L : Type) where
  count : Nat
  relation : Ports S E R L count → Prop

structure Table (S E R L : Type) where
  entry : Byte → Byte → Option (Body S E R L)
  reserved : entry 0 0 = none

variable {S E R L : Type}

def Body.component (b : Body S E R L) (op : Byte) : Component S E R L :=
  ⟨op.val, b.count, b.relation⟩

variable (fetch : S → Byte) (layout : L) (rows : Table S E R L)

def program : Program S E R L Tag where
  family s := (fetch s).val
  layout := layout
  component i :=
    match rows.entry (opcode i) (version i) with
    | none => ⟨(opcode i).val, 0, fun _ => False⟩
    | some b => b.component (opcode i)

theorem check_iff (w : Visit S E R L Tag) :
    (program fetch layout rows).variants.check w ↔
    opcode w.tag = fetch w.edge.src ∧ ∃ b,
      rows.entry (opcode w.tag) (version w.tag) = some b ∧
      (b.component (opcode w.tag)).holds w.edge w.before w.after := by
  simp only [Variants.check, Program.variants, program]
  cases rows.entry (opcode w.tag) (version w.tag) <;>
    simp [Body.component, Component.holds, Fin.ext_iff]

theorem low_byte (w : Visit S E R L Tag) (h : (program fetch layout rows).variants.check w) :
    (physical w.tag).val % 256 = (fetch w.edge.src).val :=
  congrArg Fin.val ((check_iff fetch layout rows w).mp h).1

/-- The only local proof obligations belong to installed bodies. -/
theorem soundAt (legal : Edge S E R → Prop)
    (each : ∀ op v b, rows.entry op v = some b →
      ∀ e l l', op = fetch e.src → (b.component op).holds e l l' → legal e)
    (i : Tag) : (program fetch layout rows).soundAt legal i := by
  intro a owner rel
  let w : Visit S E R L Tag :=
    ⟨⟨a.input, List.ofFn a.effects, a.output⟩, a.before, i, a.after⟩
  have ok : (program fetch layout rows).variants.check w := ⟨owner, a.effects, rfl, rel⟩
  obtain ⟨lo, b, hit, body⟩ := (check_iff _ _ _ _).mp ok
  exact each _ _ b hit w.edge w.before w.after lo body

/-- Every installed body has a physical ID. In particular, STOP must
    use a nonzero version. The fixed effect count comes from this body. -/
theorem installed {op v : Byte} {b : Body S E R L}
    (entry : rows.entry op v = some b) :
    ∃ h, (program fetch layout rows).component (pack op v h) = b.component op := by
  have nz : op ≠ 0 ∨ v ≠ 0 := by
    by_cases ho : op = 0
    · right; intro hv; rw [ho, hv, rows.reserved] at entry; contradiction
    · exact .inl ho
  obtain ⟨lo, hi⟩ := decode_pack op v nz
  exact ⟨nz, by simp [program, lo, hi, entry]⟩

/-- The planner proposes just a version. Its total extension at the
    reserved pair is unreachable under the coverage premise. -/
def planner (p : Planner S E R L Byte) : Planner S E R L Tag where
  ok := p.ok
  pick l e :=
    let (v, after) := p.pick l e
    let op := fetch e.src
    (if h : op ≠ 0 ∨ v ≠ 0 then pack op v h else 0, after)

theorem covers (legal : Edge S E R → Prop) (p : Planner S E R L Byte)
    (choose : ∀ l e, p.ok l (.go e.src) → legal e →
      (∃ b, rows.entry (fetch e.src) (p.pick l e).1 = some b ∧
        (b.component (fetch e.src)).holds e l (p.pick l e).2) ∧ p.ok (p.pick l e).2 e.dst) :
    Covers legal (program fetch layout rows).variants (planner fetch p) := by
  intro l e ok good
  obtain ⟨⟨b, hit, body⟩, next⟩ := choose l e ok good
  obtain ⟨nz, _⟩ := installed fetch layout rows hit
  obtain ⟨lo, hi⟩ := decode_pack _ _ nz
  refine ⟨(check_iff _ _ _ _).mpr ?_, next⟩
  simp only [planner, dite_eq_left nz, lo, hi]
  exact ⟨trivial, b, hit, body⟩

end ZkEvm.OpcodeId
