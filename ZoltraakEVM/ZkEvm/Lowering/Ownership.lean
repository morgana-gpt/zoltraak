import ZkEvm.Lowering.Layout

/-! A program owns data flags and call destinations. Ownership covers
the whole declared message alphabet, including unsuccessful guesses. -/
set_option autoImplicit false
namespace ZkEvm.Lowering

inductive Channel (Flag : Type) (size : Nat) where
  | data (flag : Flag)
  | call (destination : Fin size)

variable {Flag Input Output Private Wire Left Right : Type} {size : Nat}

def Channel.allowed (data : Flag → Prop) (calls : Fin size → Prop) : Channel Flag size → Prop
  | .data flag => data flag
  | .call destination => calls destination

structure Ownership (table : Network Input Output Private) (Flag : Type) (size : Nat) where
  layout : Layout table.count size
  flags : Flag → Prop
  channel : Private → Channel Flag size
  covers : ∀ message, (channel message).allowed flags layout.reserved
  addressed : ∀ visit, table.check visit → ∀ message ∈ (table.ports visit).receive,
    ∀ destination, channel message = .call destination →
      layout.address (table.tag visit) = destination

namespace Ownership
variable {client : Network Input Wire Left} {service : Network Wire Output Right}
  (front : Ownership client Flag size) (back : Ownership service Flag size)

/-- Data wires acquire fresh flags. An exported call port belongs to the
callee, which must reserve every destination the caller can name. -/
structure Connection where
  separate : front.layout.Separate back.layout
  distinct : ∀ flag, front.flags flag → back.flags flag → False
  wire : Wire → Channel Flag size
  fresh : Flag → Prop
  unused : ∀ flag, fresh flag → ¬ front.flags flag ∧ ¬ back.flags flag
  covers : ∀ message, (wire message).allowed fresh back.layout.reserved
  addressed : ∀ visit, service.check visit → ∀ message ∈ (service.ports visit).consume,
    ∀ destination, wire message = .call destination →
      back.layout.address (service.tag visit) = destination


/-- Keep logical tags until final placement, so later links retain all reservations. -/
def link (connection : front.Connection back) : Ownership (client.link service) Flag size where
  layout := front.layout.merge back.layout connection.separate
  flags flag := front.flags flag ∨ connection.fresh flag ∨ back.flags flag
  channel := Sum.elim front.channel (Sum.elim connection.wire back.channel)
  covers := by
    rintro (message | (message | message))
    · have covered := front.covers message
      simp only [Sum.elim_inl, Layout.merge]
      cases h : front.channel message <;> rw [h] at covered <;>
        simp only [Channel.allowed] at * <;> exact .inl covered
    · have covered := connection.covers message
      simp only [Sum.elim_inr, Sum.elim_inl, Layout.merge]
      cases h : connection.wire message <;> rw [h] at covered
      · exact .inr (.inl covered)
      · exact .inr covered
    · have covered := back.covers message
      simp only [Sum.elim_inr, Layout.merge]
      cases h : back.channel message <;> rw [h] at covered
      · exact .inr (.inr covered)
      · exact .inr covered
  addressed := by
    rintro (visit | visit) checked message received destination calls
    · simp only [List.mem_map] at received
      obtain ⟨payload, member, rfl⟩ := received
      simpa [Network.link, Layout.merge] using front.addressed visit checked payload member destination calls
    · simp only [Tagged.tag, List.mem_map, List.mem_append] at received
      obtain ⟨inner, member, rfl⟩ := received
      rcases member with ⟨payload, member, rfl⟩ | ⟨payload, member, rfl⟩
      · simpa [Network.link, Layout.merge] using connection.addressed visit checked payload member destination calls
      · simpa [Network.link, Layout.merge] using back.addressed visit checked payload member destination calls

theorem link_iff (connection : front.Connection back) (inputs : List Input) (outputs : List Output) :
    ((client.link service).place (front.link back connection).layout).accepts inputs outputs ↔
      ∃ messages, client.accepts inputs messages ∧ service.accepts messages outputs :=
  client.linkAt_iff service front.layout back.layout connection.separate inputs outputs

end Ownership
end ZkEvm.Lowering
