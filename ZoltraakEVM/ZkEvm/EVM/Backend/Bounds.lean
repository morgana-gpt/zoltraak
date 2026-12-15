import ZkEvm.EVM.Backend.Trace
set_option autoImplicit false
namespace ZkEvm.EVM.Backend
open Action Ports

private def Fits {A : Type} (action : Action A) (count : Nat) : Prop :=
  match action with
  | .done _ => True
  | .read _ next => 0 < count ∧ ∀ value, Fits (next value) (count - 1)
  | .write _ _ next => 0 < count ∧ Fits next (count - 1)

private theorem larger {A : Type} {action : Action A} {m n : Nat} (fits : Fits action m) (le : m ≤ n) : Fits action n := by
  induction action generalizing m n with
  | done => exact True.intro
  | read bank rest smaller =>
    rw [Fits] at fits ⊢
    exact ⟨by omega, fun v => smaller v (fits.2 v) (by omega)⟩
  | write bank value rest smaller =>
    rw [Fits] at fits ⊢
    exact ⟨by omega, smaller fits.2 (by omega)⟩

private theorem sequencing {A B : Type} {action : Action A} {next : A → Action B}
    {left count : Nat} (head : Fits action left) (enough : left ≤ count)
    (tail : ∀ value, Fits (next value) (count - left)) :
    Fits (action >>= next) count := by
  induction action generalizing left count with
  | done value =>
    exact larger (tail value) (by omega : count - left ≤ count)
  | read bank rest smaller =>
    rw [Fits] at head
    change Fits (.read bank (fun v => Action.bind (rest v) next)) _
    rw [Fits]
    refine ⟨by omega, fun v => smaller v (head.2 v) (by omega) ?_⟩
    rwa [show count - 1 - (left - 1) = count - left by omega]
  | write bank value rest smaller =>
    rw [Fits] at head
    change Fits (.write bank value (Action.bind rest next)) _
    rw [Fits]
    refine ⟨by omega, smaller head.2 (by omega) ?_⟩
    rwa [show count - 1 - (left - 1) = count - left by omega]

private theorem fits_view (source : Source) : Fits (view source) 1 := by
  cases source <;> simp [view, load, Bind.bind, Pure.pure, Action.bind, Fits]

private theorem fits_record (undo : Undo) : Fits (record undo) 3 := by
  simp [record, load, save, Bind.bind, Pure.pure, Action.bind, Fits]
  intro parents
  split <;> simp [Fits]

private theorem fits_change (target : Address) (change : Account → Account) :
    Fits (changeAccount target change) 5 := by
  simp only [changeAccount, load, Bind.bind, Action.bind, Fits]
  refine ⟨by decide, fun _ => sequencing (fits_record _) (by decide) ?_⟩
  simp [save, Fits]

private theorem fits_transfer (sender target : Address) (amount : Word) :
    Fits (transfer sender target amount) 10 := by
  unfold transfer
  split
  · exact True.intro
  · exact sequencing (fits_change ..) (by decide) fun _ => fits_change ..

private theorem fits_destroy (target : Address) : Fits (destroy target) 22 := by
  simp only [destroy, load, Bind.bind, Action.bind, Fits]
  refine ⟨by decide, fun _ => ⟨by decide, fun _ =>
    sequencing (fits_transfer ..) (by decide) ?_⟩⟩
  intro
  split
  · refine sequencing (fits_change ..) (by decide) ?_
    intro
    simp only [Fits]
    refine ⟨by decide, fun _ => ?_⟩
    split
    · exact True.intro
    · refine sequencing (fits_record _) (by decide) ?_
      simp [save, Fits]
  · exact True.intro

private theorem fits_sload (key : Key) : Fits (sload key) 5 := by
  simp only [sload, load, Bind.bind, Action.bind, Fits]
  refine ⟨by decide, fun _ => ?_⟩
  split
  · exact True.intro
  · refine sequencing (fits_record _) (by decide) ?_
    simp [save, Fits, Pure.pure, Action.bind]

private theorem fits_inspect (target : Address) : Fits (inspect target) 2 := by
  simp [inspect, load, Bind.bind, Pure.pure, Action.bind, Fits]

private theorem fitsIf {A : Type} {c : Prop} [Decidable c] {yes no : Action A} {n : Nat}
    (left : Fits yes n) (right : Fits no n) : Fits (if c then yes else no) n := by
  split <;> assumption

private theorem fitsDep {A : Type} {c : Prop} [Decidable c] {yes : c → Action A}
    {no : ¬c → Action A} {n : Nat} (left : ∀ h, Fits (yes h) n)
    (right : ∀ h, Fits (no h) n) : Fits (if h : c then yes h else no h) n := by
  split <;> simp_all

set_option maxHeartbeats 3000000 in
private theorem fits_expand (crypto : Primitives) (command : Command) : Fits (expand crypto command) 22 := by
  cases command <;>
    simp only [expand, pushWord, enter, leave, storeFrame, load, save, Bind.bind, Pure.pure,
      Action.bind, Fits] <;>
    repeat' first
    | exact True.intro
    | exact larger (fits_change ..) (by decide)
    | exact larger (fits_transfer ..) (by decide)
    | exact larger (fits_sload ..) (by decide)
    | exact larger (fits_inspect ..) (by decide)
    | exact fits_destroy _
    | refine sequencing (fits_record _) (by decide) ?_
    | refine sequencing (fits_change ..) (by decide) ?_
    | refine sequencing (fits_inspect ..) (by decide) ?_
    | refine sequencing (fits_sload ..) (by decide) ?_
    | refine sequencing (fits_view _) (by decide) ?_
    | refine And.intro (by decide) ?_
    | (intro)
    | rw [Fits]
    | refine fitsIf ?_ ?_
    | refine fitsDep ?_ ?_
    | dsimp only
    | (split)

set_option maxHeartbeats 4000000 in
private theorem byteWidths : ∀ byte : Fin 256,
    ((opcodeProfile byte.val).widths.all (· ≤ 19)) = true := by decide +kernel

theorem width (dispatch : Dispatch) : ((profile dispatch).widths.all (· ≤ 19)) = true := by
  cases dispatch with
  | entry => rfl
  | native target => rfl
  | opcode byte => exact byteWidths ⟨byte.toNat, byte.toNat_lt⟩

private theorem limit {A : Type} {action : Action A} {answer ops count}
    (emitted : Emits action answer ops) (budget : Fits action count) : ops.length ≤ count := by
  induction emitted generalizing count with
  | done => exact Nat.zero_le _
  | read _ smaller =>
    rw [Fits] at budget
    have := smaller (budget.2 _)
    simp; omega
  | write _ smaller =>
    rw [Fits] at budget
    have := smaller budget.2
    simp; omega

theorem expansion_length {crypto : Primitives} {events ops} (expansion : Expand crypto events ops) :
    ops.length ≤ 22 * events.length := by
  induction expansion with
  | nil => simp
  | cons emitted _ smaller =>
    have := limit emitted (fits_expand ..)
    simp; omega

def internalLimit := 22 * 19

theorem block_length {crypto : Primitives} {dispatch registers result events ops}
    (invoked : Fault.invoke crypto dispatch registers result events)
    (expanded : Expand crypto events ops) : ops.length ≤ internalLimit := by
  have bounds := width dispatch
  simp only [List.all_eq_true, decide_eq_true_eq] at bounds
  exact Nat.le_trans (expansion_length expanded)
    (Nat.mul_le_mul_left _ (bounds _ (unit_width (dispatch_ports crypto dispatch)
      ((Fault.invoke_iff ..).mp invoked))))

end ZkEvm.EVM.Backend
