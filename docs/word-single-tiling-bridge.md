# Single-tiling DSL bridge: first executable boundary

This adapter connects canonical word DSL source frames to the existing mixed native-field/Boolean Rs64 engine. Its first `StockMixedProgram` endpoint is an intermediate correctness prototype: the unchanged engine ringswitches its combined native/Boolean opening. It is not the proposed final endpoint that ringswitches only Boolean-R1CS images. No existing word-chiplet mode, default, security parameter or legacy transport kernel changes.

## Compiler handoff

The independently owned local compiler returns an exact legacy component with initially empty packet ports, a deterministic physical frame projection, exact affine tuple-word projections, and separate native field rows indexed by physical words. The bridge adds resources, calls and public boundary binding. Field multiplication remains a native field quadratic relation. Integer addition and Boolean operations retain their actual Boolean constraints. Unsupported accelerator/mask/narrow/CodeByte lowering rejects explicitly; it is not replaced by a semantic predicate or an unconstrained relation.

Original source variables are not duplicated. Physical words used by Boolean relations occupy a packed prefix; native-only words occupy a suffix. Native word rows are retained separately for the subsequent split-opening endpoint, even when the intermediate legacy component reconstructs prefix words from their bit coordinates.

## Packet domains and exact arity

Every normal packet starts with the nonzero fixed domain word `0x5a4b5354315f5631`.

* Resource: `[domain, 1, payload_length, payload…]`.
* Call: `[domain, 2, payload_length, callable_id, argument_length, result_length, arguments…, results…]`.

The callable directory is derived in sorted name order. Conformations of one callable must agree on argument and result arity. Every call needs a declared local implementation. The call packet includes the explicitly declared logical arguments and results; other physical source inputs are advice rather than implicitly added callable arguments.

This is injective across packet kinds and exact arities even though the legacy fingerprint pads missing high payload coordinates with zero. In particular, `[x]` and `[x,0]` have different length coordinates. Zero-valued resource tuples remain mandatory packets. Resource and callable arities retain the existing DSL limit.

Normal packets never use legacy entry tag zero. Source component IDs retain their positions; the appended wrapper reserves `wrapper_id = source_count`. The first implementation accepts no preexisting local packet ports, so no undeclared legacy call IDs or accelerator producers can enter through the local handoff.

## Public boundary wrapper

One appended component has one marker word. Its mandatory receive port is the actual old entry receipt `[0, wrapper_id, marker]`; the old statement fixes `public_input = [0]`, wrapper count one, and no legacy RAM/read-once cells. The projector supplies marker zero internally. Callers cannot supply an external wrapper frame.

Every public resource send/receive and every public call is a constant packet in this component and therefore in the public program key. Wrapper sends represent the declared public inputs; wrapper receives close the declared public outputs. No private helper, memory cursor or intermediate resource value becomes an external producer. Using program constants avoids forcing every boundary word into one huge entry receipt. It does make preparation specific to the public boundary, as the current word program already is.

The packet argument proves finite multiset matching and local constraints. It does not establish resource laws, call termination, signed transaction admission or Ethereum root authentication on its own.

## Executable API and initial gate

`StockMixedProgram::new` compiles the local constraints and packet bridge, deriving the stock key and statement. `project_frames` preserves the declared source counts and adds only the fixed wrapper. `prove` performs projection, initial packing, the complete old execution proof and PCS opening; `verify` discharges the complete proof against the prepared statement.

The first gate uses a real source with both Add64 and native FieldMul operations, public input/output resources and a callable receipt. Controls must include false addition and field results even when the public output packets are changed to match the false results, exact-arity zero-suffix aliases, call/resource-domain mismatches, altered public call arguments/results and a forged wrapper entry marker. Full proof acceptance/rejection is required before reporting runnable coverage. No comparative timing is planned at this gate.

## Required next endpoint

The requested endpoint keeps independently bound native-word and Boolean-bit contraction/T1 claims. Only the Boolean claim emits 64 slices and crosses the ring-switch boundary; the native claim remains a word claim. Both are batched in the existing PCS against the same original commitment and OOD claim. Source native rows must preserve their word-affine maps before any prefix bit reconstruction. The stock wrapper does not implement or benchmark that endpoint.
