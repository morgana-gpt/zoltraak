import ZkEvm.EVM

/-! A compositional port count for EVM bodies. Track successful and
exceptional exits separately so failure skips the rest of a bind. -/
set_option autoImplicit false
namespace ZkEvm.EVM.Ports

structure Profile where
  done : List Nat
  failed : List Nat
  deriving Repr

def sums (first second : List Nat) :=
  first.flatMap fun count => second.map (count + ·)

def Profile.seq (first second : Profile) : Profile :=
  ⟨sums first.done second.done, first.failed ++ sums first.done second.failed⟩

def Profile.union (first second : Profile) : Profile :=
  ⟨first.done ++ second.done, first.failed ++ second.failed⟩

def Profile.fits (source target : Profile) : Bool :=
  source.done.all target.done.contains && source.failed.all target.failed.contains

variable {A B : Type} {body : Body A} {first second : Profile}

def Has (action : Body A) (profile : Profile) : Prop :=
  ∀ registers answer events, Script.Local ((action.run registers).run) answer events →
    events.length ∈ (match answer with
      | .ok _ => profile.done
      | .error _ => profile.failed)

theorem relax {target : Profile} (proof : Has body first) (fits : first.fits target) :
    Has body target := by
  intro registers answer events run
  have member := proof _ _ _ run
  simp [Profile.fits, List.all_eq_true] at fits
  cases answer with
  | ok _ => exact fits.1 _ member
  | error _ => exact fits.2 _ member

theorem branch {condition : Prop} [Decidable condition] {yes no : Body A}
    (left : Has yes first) (right : Has no second) :
    Has (if condition then yes else no) (first.union second) := by
  intro registers answer events run
  split at run
  · have member := left _ _ _ run
    cases answer <;> exact List.mem_append_left _ member
  · have member := right _ _ _ run
    cases answer <;> exact List.mem_append_right _ member

private theorem sum_mem {left right : List Nat} {a b : Nat}
    (one : a ∈ left) (two : b ∈ right) : a + b ∈ sums left right :=
  List.mem_flatMap.mpr ⟨a, one, List.mem_map.mpr ⟨b, two, rfl⟩⟩

theorem seq {next : A → Body B} (start : Has body first) (rest : ∀ value, Has (next value) second) :
    Has (body >>= next) (first.seq second) := by
  intro registers answer events run
  change Script.Local (((body.run registers).run) >>= ExceptT.bindCont
    (fun pair : A × Registers => (next pair.1).run pair.2)) answer events at run
  obtain ⟨middle, left, right, rfl, ran, continued⟩ := (Script.local_bind ..).mp run
  have one := start _ _ _ ran
  cases middle with
  | error error =>
    cases continued
    exact List.mem_append_left _ (by simpa using one)
  | ok pair =>
    have two := rest pair.1 pair.2 _ _ continued
    rw [List.length_append]
    cases answer with
    | ok _ => exact sum_mem one two
    | error _ => exact List.mem_append_right _ (sum_mem one two)

theorem pure_step (value : A) : Has (pure value) ⟨[0], []⟩ := by
  intro registers answer events run
  cases run; exact .head _

theorem failure (error : Unit) : Has (throw error : Body A) ⟨[], [0]⟩ := by
  intro registers answer events run
  cases run; exact .head _

theorem current : Has (get : Body Registers) ⟨[0], []⟩ := by
  intro registers answer events run
  cases run; exact .head _

theorem replace (registers : Registers) : Has (set registers : Body Unit) ⟨[0], []⟩ := by
  intro initial answer events run
  cases run; exact .head _

theorem update (change : Registers → Registers) : Has (modify change : Body Unit) ⟨[0], []⟩ := by
  intro registers answer events run
  cases run; exact .head _

theorem request (command : Command) : Has (issue command) ⟨[1], []⟩ := by
  intro registers answer events run
  cases run with
  | ask rest => cases rest; exact .head _

theorem write (command : Command) (unit : Reply command = Unit) :
    Has (perform command unit) ⟨[1], []⟩ := by
  intro registers answer events run
  cases run with
  | ask rest => cases rest; exact .head _

theorem pop_step : Has pop ⟨[1], [1]⟩ := by
  intro registers answer events run
  cases run with
  | @ask _ _ value _ _ rest => cases value <;> cases rest <;> exact .head _

theorem push_step (value : Word) : Has (push value) ⟨[1], [1]⟩ := by
  intro registers answer events run
  cases run with
  | @ask _ _ ok _ _ rest => cases ok <;> cases rest <;> exact .head _

theorem fetch_step : Has fetch ⟨[1], []⟩ := by
  intro registers answer events run
  cases run with
  | ask rest => cases rest; exact .head _


macro "infer_ports" : tactic =>
  `(tactic| repeat' first
    | exact pop_step
    | exact fetch_step
    | exact current
    | apply push_step
    | apply request
    | apply write
    | apply replace
    | apply update
    | apply pure_step
    | apply failure
    | apply branch
    | apply seq
    | intro)

theorem charge_step (cost : Nat) : Has (charge cost) ⟨[0], [0]⟩ := by
  unfold charge
  apply relax
  · infer_ports
  · decide


theorem writable_step : Has writable ⟨[1], [1]⟩ := by
  unfold writable context
  apply relax
  · infer_ports
  · decide

theorem expansion (offset size : Nat) : Has (expand offset size) ⟨[0], [0]⟩ := by
  unfold expand
  apply relax
  · repeat' first | apply charge_step | infer_ports; done
  · decide

theorem account (target : Address) : Has (touch target) ⟨[1], [1]⟩ := by
  unfold touch
  apply relax
  · repeat' first | apply charge_step | infer_ports; done
  · decide

theorem discard_pop : Has (discard pop : Body Unit) ⟨[1], [1]⟩ := by
  intro registers answer events ran
  cases ran with
  | @ask _ _ value _ _ rest => cases value <;> cases rest <;> exact .head _

syntax "frame_ports" : tactic

macro "count_ports" : tactic =>
  `(tactic| repeat' first
    | with_reducible apply seq
    | with_reducible apply branch
    | exact discard_pop
    | frame_ports
    | exact pop_step
    | exact fetch_step
    | exact current
    | exact writable_step
    | apply charge_step
    | apply expansion
    | apply account
    | apply push_step
    | apply request
    | apply write
    | apply replace
    | apply update
    | apply pure_step
    | apply failure
    | apply branch
    | apply seq
    | with_reducible intro)

macro "check_ports" : tactic =>
  `(tactic| (apply relax; · count_ports
             · decide))

end ZkEvm.EVM.Ports
