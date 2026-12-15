import ZkEvm.EVM.Backend.Expand

set_option autoImplicit false
namespace ZkEvm.EVM.Backend
open Action


private theorem eval_bind {A B : Type} (store : Store) (action : Action A) (next : A → Action B) :
    eval store (action >>= next) = eval (eval store action).2 (next (eval store action).1) := by
  induction action generalizing store with
  | done => rfl
  | read bank rest smaller => exact smaller (field store bank) store
  | write bank value rest smaller => exact smaller (put store bank value)

private theorem eval_pure {A : Type} (store : Store) (answer : A) :
    eval store (pure answer) = (answer, store) := rfl

private theorem eval_save (store : Store) (bank : Bank) (value : Value bank) :
    eval store (save bank value) = ((), put store bank value) := rfl

private theorem eval_view (store : Store) (source : Source) :
    eval store (view source) = (store.view source, store) := by cases source <;> rfl

private theorem eval_record (store : Store) (entry : Undo) :
    eval store (record entry) = ((), store.record entry) := by
  simp only [record, eval_bind, load, eval, field, Store.record]
  by_cases yes : store.parents.isEmpty = true <;> simp only [yes, ↓reduceIte, Bool.false_eq_true] <;> rfl

private theorem eval_change (store : Store) (target : Address) (change : Account → Account) :
    eval store (changeAccount target change) = ((), store.modify target change) := by
  simp only [changeAccount, eval_bind, load, eval, field, eval_record, eval_save, put, Store.modify]

private theorem eval_transfer (store : Store) (sender target : Address) (amount : Word) :
    eval store (transfer sender target amount) = ((), store.transfer sender target amount) := by
  simp only [transfer, Store.transfer]
  split <;> simp only [eval_bind, eval_change, eval_pure]

private theorem eval_destroy (store : Store) (beneficiary : Address) :
    eval store (destroy beneficiary) = ((), store.destroy beneficiary) := by
  simp only [destroy, Store.destroy, eval_bind, load, eval, eval_transfer, field]
  by_cases created : store.journal.created.contains store.frame.context.owner = true
  · simp only [created, Bool.not_true, Bool.false_eq_true, ↓reduceIte, eval_bind, eval_change, eval, field]
    split <;> simp_all only [Bool.false_eq_true, ↓reduceIte, eval_bind, eval_record, eval_save, put, eval_pure]
  · simp only [Bool.eq_false_iff.mpr created, Bool.not_false, Bool.false_eq_true, ↓reduceIte, eval_pure]

private theorem eval_sload (store : Store) (key : Key) :
    eval store (sload key) = store.sload key := by
  simp only [sload, Store.sload, eval_bind, load, eval, field]
  by_cases warm : store.journal.warmSlots.contains key = true <;>
    simp only [warm, Bool.false_eq_true, ↓reduceIte, eval_bind, eval_record, eval_save, put, eval_pure]

private theorem eval_frame (store : Store) (frame : Frame) :
    eval store (storeFrame frame) = ((), {store with frame}) := rfl

private theorem eval_leave (store : Store) (commit : Bool) (source : Source) :
    eval store (leave commit source) = ((), store.leave commit source) := by
  simp only [leave, Store.leave, eval_bind, eval_view, load, eval, field]
  cases store.parents.back? <;> cases commit <;> simp only [eval_bind, eval, eval_save, eval_frame, field, put] <;> rfl

set_option maxHeartbeats 240000 in
theorem expand_eq (crypto : Primitives) (command : Command) (store : Store) :
    eval store (expand crypto command) = handle crypto command store := by
  cases command <;> simp only [Reply, expand, handle, eval_bind, eval_pure, eval_view, load, eval,
    eval_save, field, put, eval_change, eval_transfer, eval_sload, eval_destroy,
    eval_record, eval_leave]

  case push =>
    unfold pushWord
    by_cases fits : store.frame.stack.size < 1024 <;> simp only [fits, ↓reduceIte] <;> rfl
  case dup index =>
    by_cases inside : index < store.frame.stack.size <;>
      simp only [inside, ↓reduceDIte, pushWord, eval_pure]
    by_cases fits : store.frame.stack.size < 1024 <;> simp only [fits, ↓reduceIte] <;> rfl
  case swap index =>
    by_cases inside : index < store.frame.stack.size <;> simp only [inside, ↓reduceDIte] <;> rfl
  case inspect => rfl
  case touch target =>
    have getInfo : eval store (inspect target) = (store.accountInfo target, store) := rfl
    by_cases warm : (store.accountInfo target).warm = true <;>
      simp only [getInfo, Store.touch, warm, Bool.false_eq_true, ↓reduceIte, eval_bind, eval, eval_record, field, eval_save, put, eval_pure]
  case slot => rfl
  case save key value refund =>
    by_cases zero : (refund == 0) = true <;>
      simp only [Store.save, zero, Bool.false_eq_true, ↓reduceIte, eval_bind, eval, field, eval_record, eval_save, put, eval_pure]
  case native target gas => cases crypto.precompile target store.frame.calldata gas <;> rfl
  case initAccount target =>
    by_cases created : store.journal.created.contains target = true <;>
      simp only [created, Bool.false_eq_true, ↓reduceIte, eval_bind, eval, eval_record, eval_save, field, put, eval_pure]
  case enter context input registers resume => cases resume <;> simp only [enter, Store.enter, eval_bind, eval, load, field, eval_save, put, eval_frame, Store.view] <;> rfl
  case parent => cases store.parents.back? <;> rfl

end ZkEvm.EVM.Backend
