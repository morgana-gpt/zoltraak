import ZkEvm.Lowering.Network

/-! Logical component tags and physical IDs. Reservations include unused
destinations of computed jumps and survive composition. -/
set_option autoImplicit false
namespace ZkEvm.Lowering
variable {size count other : Nat}

structure Layout (count size : Nat) where
  address : Fin count → Fin size
  unique : Function.Injective address
  reserved : Fin size → Prop
  owns : ∀ tag, reserved (address tag)

namespace Layout
variable (front : Layout count size) (back : Layout other size)

def Separate : Prop := ∀ id, front.reserved id → back.reserved id → False

def merge (separate : front.Separate back) : Layout (count + other) size where
  address := Fin.addCases front.address back.address
  reserved id := front.reserved id ∨ back.reserved id
  owns := by
    intro tag
    cases tag using Fin.addCases with
    | left tag => rw [Fin.addCases_left]; exact .inl (front.owns tag)
    | right tag => rw [Fin.addCases_right]; exact .inr (back.owns tag)
  unique := by
    intro first second equal
    cases first using Fin.addCases <;> cases second using Fin.addCases <;>
      simp only [Fin.addCases_left, Fin.addCases_right] at equal
    · exact congrArg _ (front.unique equal)
    · exact (separate _ (front.owns _) (equal.symm ▸ back.owns _)).elim
    · exact (separate _ (front.owns _) (equal ▸ back.owns _)).elim
    · exact congrArg _ (back.unique equal)

/-- Resolve widths at table construction time. No visit is assigned to a hole. -/
def lookup (id : Fin size) :=
  (List.finRange count).find? fun tag => front.address tag == id

theorem lookup_address (tag : Fin count) : front.lookup (front.address tag) = some tag := by
  unfold lookup
  cases found : (List.finRange count).find? (fun candidate => front.address candidate == front.address tag) with
  | none => exact ((List.find?_eq_none.mp found) tag (List.mem_finRange _) (by simp)).elim
  | some candidate =>
    have matched := List.find?_some found
    exact congrArg some (front.unique (eq_of_beq matched))

theorem hole (separate : front.Separate back) {id : Fin size} (owned : front.reserved id)
    (unused : ∀ tag, front.address tag ≠ id) :
    ∀ tag, (front.merge back separate).address tag ≠ id := by
  intro tag
  cases tag using Fin.addCases with
  | left tag => simpa [merge] using unused tag
  | right tag =>
    simp only [merge, Fin.addCases_right]
    intro equal
    exact separate id owned (equal ▸ back.owns tag)
end Layout

namespace Network
variable {Input Output Private Wire Left Right : Type} (table : Network Input Output Private)
  (layout : Layout table.count size)

abbrev place : Network Input Output Private where
  count := size
  Visit := table.Visit
  tag visit := layout.address (table.tag visit)
  sends id := (layout.lookup id).elim 0 table.sends
  receives id := (layout.lookup id).elim 0 table.receives
  ports := table.ports
  check := table.check

theorem place_realizes (inputs : List Input) (outputs : List Output) (visits : List table.Visit) :
    (table.place layout).realizes inputs outputs visits ↔ table.realizes inputs outputs visits := by
  simp only [realizes, valid, place, Layout.lookup_address, Option.elim]

theorem place_iff (inputs : List Input) (outputs : List Output) :
    (table.place layout).accepts inputs outputs ↔ table.accepts inputs outputs :=
  exists_congr (table.place_realizes layout inputs outputs)

variable (client : Network Input Wire Left) (service : Network Wire Output Right)
  (front : Layout client.count size) (back : Layout service.count size)
  (separate : front.Separate back)

abbrev linkAt (separate : front.Separate back) :=
  (client.link service).place (front.merge back separate)

theorem linkAt_iff (inputs : List Input) (outputs : List Output) :
    (client.linkAt service front back separate).accepts inputs outputs ↔
      ∃ messages, client.accepts inputs messages ∧ service.accepts messages outputs := by
  rw [linkAt, place_iff, link_iff]

end Network
end ZkEvm.Lowering
