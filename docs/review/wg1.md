# WG1 · from value dependencies to runnable Rust

WG1 computes the requested returns and runs stateful effects. WG2 later replays the saved inputs and stateful results. A product used only by a gate can disappear from WG1 entirely. [Emitter selection](../../src/dsl/build/wg1.rs#L69 "BuiltProgram::emit_wg1+56") happens once for the entire program. Any synchronous call or loop selects direct visitors. Otherwise WG1 builds tasklets.

## Pass 1 · assign the record layout

[ExecutionPlan::build](../../src/dsl/build/execution.rs#L32 "ExecutionPlan::build") indexes producers by value ID. Each input and stateful result takes its own whole number of 64-bit words. Advice offsets start at zero in the advice slice. Scheduled frame offsets add the input word count. Outputs have independent offsets.

Trace the [two deferred results test](../../src/dsl/build/wg1.rs#L611 "tests+59"). It has no inputs. Each [advice site](../../src/dsl/build/wg1.rs#L555 "tests+3") produces one 64-bit private value, so site, value, lane and advice offset happen to have the same number here.

```text
  ComponentIr.advice       ExecutionPlan.lanes     deferred prerequisites
  site 0  defer() → v0     (v0,0)                  {0}
  site 1  defer() → v1     (v1,1)                  {1}
  site 2  now(v0) → v2     (v2,2)                  {0}
  site 3  now(v1) → v3     (v3,3)                  {1}
  site 4  now(v2,v3) → v4  (v4,4)                  {0,1}
  return v4                output_offsets = [0]    {0,1}
```

[Replay dependencies](../../src/dsl/build/execution.rs#L65 "ExecutionPlan::build+33") are empty for all five recorded values. WG1 needs a second graph to generate the records in the first place.

## Pass 2 · turn prerequisites into tasklets

The [forward walk](../../src/dsl/build/wg1.rs#L202 "Groups::build+8") computes a set of deferred lanes for every value. A deferred result contributes its own lane. Immediate results inherit the union of their arguments' sets. Pure expressions propagate the sets of their dependencies.

[Group formation](../../src/dsl/build/wg1.rs#L234 "Groups::build+40") puts an effect under the set required by its **arguments**. This lets sites 0 and 1 run immediately. A [reverse walk](../../src/dsl/build/wg1.rs#L265 "Groups::build+71") propagates each group's uses backward through pure nodes, captures inputs and adds loads for results from other groups. Same-group immediate results stay local.

```text
  BTreeMap<Preimage, Group>                 entry = 17 in this test
  key       effects   loads   returns       tasklet    waits for lanes
  {}        0,1       —       —             17         —
  {0}       2         v0      —             18         0
  {0,1}     4         v2,v3   output 0      19         0,1,2,3
  {1}       3         v1      —             20         1
```

Tasklet IDs follow sorted set order. Tasklet 19 can execute after tasklet 20 even though its ID is smaller.

## Pass 3 · invert dependencies into a publication plan

[Build reverse edges](../../src/dsl/build/wg1.rs#L343 "Groups::emit+34") by taking the union of each key and its loaded lanes. The join needs the two immediate results in addition to the two original replies. Allocate a counter only for a group with multiple prerequisites.

```text
  Plan { input_words=0, advice_words=5, groups=4, entry=17, joins=[4] }

  lane    frame word    Wake targets
   0          0         18 directly, 19 via counter 0
   1          1         20 directly, 19 via counter 0
   2          2         19 via counter 0
   3          3         19 via counter 0
   4          4         no publication slot
```

[Compact tracked lanes](../../src/dsl/build/wg1.rs#L378 "Groups::emit+69") retain deferred destinations and cross-group producers. All five words survive for WG2. Lane 4 uses [store_advice](../../src/dsl/build/wg1.rs#L503 "Groups::emit+194") and its local value feeds the return. The [test assertions](../../src/dsl/build/wg1.rs#L630 "tests+78") check four join edges in the plan and two in immediate publication calls.

## Pass 4 · emit the reachable operations

Each [tasklet](../../src/dsl/build/wg1.rs#L441 "Groups::emit+132") gets a fresh Emitter. [require](../../src/dsl/build/codegen.rs#L285 "Emitter::require") uses a stack of value and next-argument pairs to emit prerequisites first. Sets of defined IDs and [emitted applications](../../src/dsl/build/codegen.rs#L249 "Emitter::application") suppress repeated work within that tasklet. A pure computation shared across tasklets can be emitted twice.

WG1 [hoists](../../src/dsl/build/wg1.rs#L461 "Groups::emit+152") small affine advice arguments whose direct dependencies are all inputs. [finish_reads](../../src/dsl/build/codegen.rs#L73 "Emitter::finish_reads") inserts a frame borrow only where needed. Callbacks can grow storage, so each borrow ends before the callback.

The generated [RAM component](../../examples/ram/program/src/lib.rs#L26 "ram") illustrates the resulting constant offsets. Its four inputs occupy words 0–3. Two immediate results have no waiting consumers. Selected emitted lines follow.

```text
  let frame = unsafe { state.dispatcher.frame_static::<6>(id) };
  let arg_0: u64 = (frame.words::<0,1>())[0];
  … access callback produces v6 and v7 …
  state.dispatcher.store_advice::<4,1>(id,&v6);
  state.dispatcher.store_advice::<5,1>(id,&v7);
```

A [pure entry](../../src/dsl/build/wg1.rs#L94 "BuiltProgram::emit_wg1+81") bypasses scheduling, normalizes partial input words when needed and returns one record.

## Direct path · lower calls and loops to visitors

[Direct generation](../../src/dsl/build/sequential.rs#L110 "BuiltProgram::direct_wg1") replaces grouping and wakes with a dispatcher and one visitor per component. The emitter walks stateful sites in order and requires their arguments on demand. [Call lowering](../../src/dsl/build/sequential.rs#L169 "emit_call") packs fixed slices, dispatches by component ID with width checks, then binds the result slices.

The generated [XMSS chain_0](../../examples/xmss/program/src/lib.rs#L158 "chain") shows three unrolled calls. Its visitor has six input words and two output words.

```text
  first call     pp[128] + addr[64] + payload[448] → args[0..10]
                 short_hash → result[0..2] → v16
  second call    payload built from v16 and ordinal → v20
  third call     payload built from v20 and ordinal → v24

  outputs        [ v24 ]
  advice         [ v16 | v20 | v24 ]       2 words each
  RecordSink     records.record(0, &inputs, &advice)
```

[Visitor emission](../../src/dsl/build/sequential.rs#L225 "emit_direct+26") records the parent after its synchronous children. An explicit [loop terminator](../../src/dsl/build/sequential.rs#L257 "emit_direct+58") instead emits a record per iteration, overwrites input slices and continues, or calls the exit component. The [XMSS path](../../examples/xmss/program/src/lib.rs#L176 "path") uses this form.
