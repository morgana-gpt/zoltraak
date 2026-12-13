import ZkEvm.Pipeline

/-! Prove opcode correctness one reference boundary at a time.
    Executions are finite. A reference step may be a proved macro-step. -/
set_option autoImplicit false
namespace ZkEvm
open Dispatch

variable {S E R G X : Type}

theorem Run.splitAt {op : Step S E} {a b : S} (xs ys : List E)
    (h : Run op a (xs ++ ys) b) : ∃ c, Run op a xs c ∧ Run op c ys b := by
  induction xs generalizing a with
  | nil => exact ⟨_, .nil _, h⟩
  | cons x xs ih =>
    cases h with
    | cons first tail =>
      obtain ⟨c, left, right⟩ := ih tail
      exact ⟨c, .cons first left, right⟩

namespace Reference

structure Manager (S E R G : Type) where
  start : Claim S R → G
  step : Step G E
  finish : Claim S R → G → Prop

def Manager.service (m : Manager S E R G) : Service S E R :=
  fun q es => ∃ g, Run m.step (m.start q) es g ∧ m.finish q g

/-- There is exactly one root snapshot before the first component.
    A legal terminal transition must consume the last remaining snapshot. -/
def messages {K W : Type} [DecidableEq K] (b : Context.Boundary S R W) (base : Step W E) :
    Manager S (Context.Event K E) R (Context.Control K × Scope.State W) where
  start q := ({}, ⟨b.initial q, [b.initial q]⟩)
  step := Context.coupled b.limit base
  finish q t := Context.closed t.1 ∧ ∃ w,
    Scope.step base t.2 (b.outcome q.output).close ⟨w, []⟩ ∧ b.final q w

theorem messages_split {K W : Type} [DecidableEq K]
    (b : Context.Boundary S R W) (base : Step W E)
    (q : Claim S R) (es : List (Context.Event K E)) :
    (messages b base).service q es ↔ Context.services b base q es := by
  constructor
  · rintro ⟨⟨c, g⟩, run, closed, w, last, final⟩
    obtain ⟨control, ops⟩ := (Context.split _ _ _ _ _ _ _).mp run
    refine ⟨⟨c, control, closed⟩, w, ?_, final⟩
    exact Run.cons (t := ⟨b.initial q, [b.initial q]⟩) (by simp [Scope.step])
      (ops.append (.cons last (.nil _)))
  · rintro ⟨⟨c, control, closed⟩, w, run, final⟩
    unfold Scope.accepts Context.bracket at run
    cases run with
    | cons first tail =>
      simp [Scope.step] at first
      subst_vars
      obtain ⟨g, ops, last⟩ := Run.splitAt (es.map Context.effect)
        [(b.outcome q.output).close] tail
      cases last with
      | cons close done =>
        cases done
        exact ⟨(c, g), (Context.split _ _ _ _ _ _ _).mpr ⟨control, ops⟩,
          closed, w, close, final⟩

variable (m : Manager S E R G) (legal : Edge S E R → Prop)

/-- This is the only component-level relation the reference proof needs. -/
def one : Step (Next S R × G) Unit :=
  fun a _ b => ∃ e, flow legal a.1 e b.1 ∧ Run m.step a.2 e.events b.2

theorem sequence (a b : Next S R × G) :
    (∃ ticks, Run (one m legal) a ticks b) ↔
    (∃ xs, Run (flow legal) a.1 xs b.1 ∧ Run m.step a.2 (xs.flatMap Edge.events) b.2) := by
  constructor
  · rintro ⟨ticks, h⟩
    induction h with
    | nil => exact ⟨[], .nil _, .nil _⟩
    | cons first _ ih =>
      obtain ⟨e, ok, ops⟩ := first
      obtain ⟨xs, path, rest⟩ := ih
      exact ⟨e :: xs, .cons ok path, ops.append rest⟩
  · rcases a with ⟨a, start⟩
    rcases b with ⟨b, stop⟩
    change (∃ xs, Run (flow legal) a xs b ∧ Run m.step start _ stop) → _
    rintro ⟨xs, path, ops⟩
    induction path generalizing start with
    | nil =>
      cases ops
      exact ⟨[], .nil _⟩
    | @cons _ e _ es _ h _ ih =>
      obtain ⟨g, first, rest⟩ := Run.splitAt e.events (es.flatMap Edge.events) ops
      obtain ⟨ts, path⟩ := ih g rest
      exact ⟨() :: ts, Run.cons ⟨e, h, first⟩ path⟩

structure Model (S R X : Type) where
  start : Claim S R → X
  step : Step X Unit
  finish : Claim S R → X → Prop

def Model.accepts (ref : Model S R X) (q : Claim S R) : Prop :=
  ∃ ticks x, Run ref.step (ref.start q) ticks x ∧ ref.finish q x

/-- Factor 'Simulation' by opcode or by semantic block. The representation
    invariant can hide any amount of reference-only state. -/
structure Local (ref : Model S R X) (rel : X → Next S R × G → Prop) : Prop where
  start : ∀ q, rel (ref.start q) (.go q.input, m.start q)
  simulation : Simulation ref.step (one m legal) rel
  observe : ∀ q x b, rel x b →
    (ref.finish q x ↔ b.1 = .halt q.output ∧ m.finish q b.2)

theorem agreement {ref : Model S R X} {rel : X → Next S R × G → Prop}
    (cert : Local m legal ref rel) :
    ReferenceAgreement ref.accepts ⟨legal, m.service⟩ := by
  constructor
  · rintro q ⟨xs, path, g, ops, ok⟩
    obtain ⟨ts, run⟩ := (sequence m legal (.go q.input, m.start q) (.halt q.output, g)).mpr
      ⟨xs, path, ops⟩
    obtain ⟨x, step, r⟩ := cert.simulation.decode (cert.start q) run
    exact ⟨ts, x, step, (cert.observe q _ _ r).mpr ⟨rfl, ok⟩⟩
  · rintro q ⟨ts, x, run, done⟩
    obtain ⟨b, flowRun, r⟩ := cert.simulation.encode (cert.start q) run
    obtain ⟨path, ok, ops⟩ := (sequence m legal _ _).mp ⟨ts, flowRun⟩
    obtain ⟨endpt, final⟩ := (cert.observe q _ _ r).mp done
    rw [endpt] at ok
    exact ⟨path, ok, b.2, ops, final⟩
end Reference
end ZkEvm
