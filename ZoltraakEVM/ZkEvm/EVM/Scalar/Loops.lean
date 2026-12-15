import ZkEvm.EVM.Scalar.Semantics

/-! A rank for helper iterations. Native calls include a separate finalization
transition. Every nonterminal iteration consumes exactly one unit. -/
set_option autoImplicit false
namespace ZkEvm.EVM.Scalar

def remainingWords (state : Stream) : Nat := wordsFor (state.source.size - state.offset)

def rank (cursor : Cursor) : Job → Nat
  | .copy plan _ => plan.remaining
  | .rewind mark => cursor.trail - mark
  | .index _ _ state _ | .hash state => remainingWords state
  | .native _ _ state => remainingWords state + 1

private def Possible {A : Type} (code : M A) (cursor : Cursor) (result : A) (after : Cursor) : Prop :=
  ∃ events, Script.Local (code cursor) (result, after) events

private theorem sequence {A B : Type} {p : M A} {next : A → M B} {cursor result after}
    (ran : Possible (p >>= next) cursor result after) :
    ∃ value middle, Possible p cursor value middle ∧ Possible (next value) middle result after := by
  obtain ⟨_, checked⟩ := ran
  obtain ⟨⟨value, middle⟩, _, _, _, first, last⟩ :=
    (Script.local_bind (p cursor) (fun pair => next pair.1 pair.2) ..).mp checked
  exact ⟨value, middle, ⟨_, first⟩, ⟨_, last⟩⟩

private theorem returned {A : Type} {value : A} {cursor result after}
    (ran : Possible (pure value) cursor result after) : value = result ∧ cursor = after := by
  obtain ⟨_, checked⟩ := ran
  change Script.Local (.pure (value, cursor)) _ _ at checked
  cases checked
  exact ⟨rfl, rfl⟩

private theorem undoHeight {cursor result after} (ran : Possible rewindOne cursor result after) :
    after.trail = cursor.trail - 1 := by
  obtain ⟨_, checked⟩ := ran
  unfold rewindOne at checked
  cases checked with
  | @ask _ _ value _ _ tail =>
    change Value at value
    cases value <;> cases tail
    rename_i done
    cases done; rfl

private theorem get_eq {cursor value after} (ran : Possible get cursor value after) :
    value = cursor ∧ after = cursor := by
  obtain ⟨_, checked⟩ := ran
  change Script.Local (.pure (cursor, cursor)) _ _ at checked
  cases checked; exact ⟨rfl, rfl⟩

private theorem rewindProgress {mark cursor job after}
    (ran : Possible (nextRewind mark) cursor (.more job) after) :
    job = .rewind mark ∧ cursor = after ∧ mark < cursor.trail := by
  unfold nextRewind at ran
  obtain ⟨_, _, first, rest⟩ := sequence ran
  obtain ⟨rfl, rfl⟩ := get_eq first
  split at rest
  · obtain ⟨_, rejected⟩ := rest; cases rejected
  · obtain ⟨_, _, second, tail⟩ := sequence rest
    obtain ⟨rfl, rfl⟩ := get_eq second
    split at tail
    · cases (returned tail).1
    · rename_i ne
      obtain ⟨same, rfl⟩ := returned tail
      cases same
      simp at ne
      exact ⟨rfl, rfl, by omega⟩

private theorem scanProgress {d id skip state result cursor after}
    (ran : Possible (scanOne d id skip state) cursor result after) :
    result.2.source = state.source ∧ result.2.offset = state.offset + 32 := by
  unfold scanOne at ran
  obtain ⟨value, _, _, ran⟩ := sequence ran
  dsimp only at ran
  obtain ⟨_, _, _, ran⟩ := sequence ran
  obtain ⟨_, _, _, ran⟩ := sequence ran
  obtain ⟨rfl, _⟩ := returned ran
  exact ⟨rfl, rfl⟩

theorem decreases {d : Devices} {job next : Job} {before after : Resource}
    (performed : action (tick d job) before (.more next) after) :
    rank after.1 next + 1 = rank before.1 job := by
  obtain ⟨events, execution⟩ := performed
  have ran : Possible (tick d job) before.1 (.more next) after.1 :=
    ⟨events, ((Script.coupled ..).mp execution).1⟩
  cases job with
  | copy plan result =>
    simp only [tick] at ran
    obtain ⟨_, _, _, ran⟩ := sequence ran
    have eq := (returned ran).1
    unfold nextCopy at eq
    split at eq <;> cases eq
    have ne : ¬(plan.remaining - 1 == 0) = true := by assumption
    simp at ne
    simp [rank]; omega
  | rewind mark =>
    simp only [tick] at ran
    obtain ⟨_, _, first, last⟩ := sequence ran
    have height := undoHeight first
    obtain ⟨rfl, rfl, positive⟩ := rewindProgress last
    simp only [rank]; omega
  | index id skip state result =>
    simp only [tick] at ran
    obtain ⟨⟨remaining, stream⟩, _, first, last⟩ := sequence ran
    obtain ⟨source, offset⟩ := scanProgress first
    dsimp only at source offset last
    split at last
    · cases (returned last).1
      rename_i inside
      rw [source, offset] at inside
      simp only [rank, remainingWords, wordsFor, source, offset]; omega
    · obtain ⟨_, _, _, done⟩ := sequence last
      cases (returned done).1
  | hash state =>
    simp only [tick] at ran
    split at ran
    · cases (returned ran).1
    · obtain ⟨_, _, _, last⟩ := sequence ran
      split at last <;> cases (returned last).1
      simp only [rank, remainingWords, wordsFor, absorb]; omega
  | native target gas state =>
    simp only [tick] at ran
    split at ran
    · obtain ⟨_, _, _, last⟩ := sequence ran
      cases (returned last).1
      simp only [rank, remainingWords, wordsFor, nativeAbsorb]; omega
    · split at ran
      · obtain ⟨_, _, _, last⟩ := sequence ran
        obtain ⟨_, _, _, done⟩ := sequence last
        cases (returned done).1
      · cases (returned ran).1

end ZkEvm.EVM.Scalar
