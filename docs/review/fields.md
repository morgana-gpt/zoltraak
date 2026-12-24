# IR field guide

Build returns BuiltProgram. Its nested data starts below. ExecutionPlan is a lazy cache inside ComponentIr. Groups, Group, Output, Store and Emitter are WGC scratch data. The final three entries describe temporary Build state. Each field links to the exact Rust declaration. Type names and field types follow the checkout, with visibility qualifiers omitted.

The [Expression alias](../../src/dsl/build/mod.rs#L142 "Expression") uses AffineExpr with component sources. The [affine Output alias](../../src/dsl/build/affine.rs#L141 "Output") uses formal input numbers. WG2 also defines an unrelated Output for destination stores. [WitnessLocation and TargetLocation](../../src/dsl/build/layout.rs#L15 "WitnessLocation") are Location with different address spaces.

## BuiltProgram

The complete output of Program::build. The registry links completed components in canonical ID order. [Declaration](../../src/dsl/build/program.rs#L205 "BuiltProgram") · [Build or planning](../../src/dsl/build/program.rs#L226 "BuiltProgram::link_dispatch") · [Use](../../src/dsl/build/wg1.rs#L35 "BuiltProgram::emit_wg1+22")

| Field or variant | Rust type or payload | Meaning |
|---|---|---|
| [root](../../src/dsl/build/program.rs#L207) | `usize` | Dense component index of the default entry. WG1 uses this to choose the starting function and its input and output widths. |
| [dispatch](../../src/dsl/build/program.rs#L209) | `Vec<Vec<(usize, usize)>>` | Sorted inclusive ID ranges for each dense component index. The first lower bound is its canonical ID. |
| [components](../../src/dsl/build/program.rs#L210) | `Vec<BuiltComponent>` | Ordered component bodies. components[i] is shared by every dispatch ID in dispatch[i]. Both generators traverse this array. |
| [symbols](../../src/dsl/build/program.rs#L212) | `Vec<&'static str>` | Canonical Rust names parallel to components. Used for generated component IDs, diagnostics and matrix declarations. |

## BuiltComponent

One component type, shared by all of its runtime instances. [Declaration](../../src/dsl/build/mod.rs#L185 "BuiltComponent") · [Build or planning](../../src/dsl/build/mod.rs#L467 "Builder::finish") · [Use](../../src/dsl/build/wg2.rs#L238 "outputs")

| Field or variant | Rust type or payload | Meaning |
|---|---|---|
| [custom](../../src/dsl/build/mod.rs#L186) | `Option<CustomComponent>` | Optional backend-owned relation. Keccak selects a dedicated frame writer and bypasses ordinary gate output planning. |
| [scopes](../../src/dsl/build/mod.rs#L187) | `Vec<Scope>` | Helper invocation tree in encounter order. Scope IDs label allocation groups for placement and matrix lowering. |
| [metadata](../../src/dsl/build/mod.rs#L188) | `String` | Rust initializer text produced from the component’s metadata. WG1 emits it in the static metadata table. |
| [owner](../../src/dsl/build/mod.rs#L189) | `usize` | Unique builder identity retained to reject handles from other components. This is independent of dispatch ID. |
| [ir](../../src/dsl/build/mod.rs#L190) | `ComponentIr` | Value graph, execution effects and return handles. Both generators use its IDs. |
| [witness](../../src/dsl/build/mod.rs#L191) | `Layout<Witness>` | Physical layout of W, the per-instance witness bits. Maps logical witness allocations to physical parts. |
| [boolean](../../src/dsl/build/mod.rs#L192) | `Family` | Bitwise A, B and C targets and their common layout. Corresponding bits enforce A AND B = C. |
| [field](../../src/dsl/build/mod.rs#L193) | `Family` | Field A, B and C targets. Each element occupies 128 bits. The relation is field multiplication. |
| [permutation](../../src/dsl/build/mod.rs#L194) | `[Side; 2]` | Two ordered tuple streams. Index 0 is Left and 1 is Right. Each has its own layout and tuple boundaries. |

## ComponentIr

The shared value graph. A value ID indexes exprs. Application, product and advice indices belong to their own tables. [Declaration](../../src/dsl/build/mod.rs#L162 "ComponentIr") · [Build or planning](../../src/dsl/build/program.rs#L113 "BuildPass::run") · [Use](../../src/dsl/build/execution.rs#L32 "ExecutionPlan::build")

| Field or variant | Rust type or payload | Meaning |
|---|---|---|
| [execution](../../src/dsl/build/mod.rs#L163) | `std::sync::OnceLock<execution::ExecutionPlan>` | Initially empty. The first execution() request computes an ExecutionPlan once. Subsequent emitters borrow the cached plan. |
| [exprs](../../src/dsl/build/mod.rs#L165) | `Vec<Option<Expression>>` | One entry per execution ID. None means execution only. Some holds the affine formula over witness sources or helper outputs. to_wtns can fill a private entry in place. |
| [witnesses](../../src/dsl/build/mod.rs#L166) | `Vec<WitnessUN>` | Physical witness allocations with their value handles. WG2 uses these as store roots. |
| [defs](../../src/dsl/build/mod.rs#L167) | `Vec<Arc<AffineDefinition>>` | Component-local list of shared affine definitions. A definition describes a reusable operation. Binary extraction fills its output formulas later. |
| [applications](../../src/dsl/build/mod.rs#L168) | `Vec<AffineApplication>` | Calls of definitions on concrete value handles. Repeated calls with identical definition and handles reuse the result IDs. |
| [inputs](../../src/dsl/build/mod.rs#L169) | `Vec<Val>` | Ordered input handles, authenticated arguments first and executor-only arguments second. Execution planning assigns whole-word offsets. |
| [products](../../src/dsl/build/mod.rs#L170) | `Vec<Product>` | Inferred multiplication results that must be computed. Asserting an existing result produces a gate row without adding a product here. |
| [advice](../../src/dsl/build/mod.rs#L171) | `Vec<Site>` | Ordered sites for pure computation, effects, deferred work, persistent reads and direct calls. Stateful results become recorded lanes. |
| [loop_end](../../src/dsl/build/mod.rs#L172) | `Option<Box<sequential::LoopEnd>>` | Optional post-test loop terminator. Its presence selects direct WG1 generation for the program. |
| [outputs](../../src/dsl/build/mod.rs#L173) | `Vec<AffineUN>` | Return handles in publication order. Authenticated results precede executor-only returns. WG1 assigns return word offsets. |

## AffineUN

A reference to one component-local value. The handle contains no runtime value. [Declaration](../../src/dsl/build/mod.rs#L79 "AffineUN") · [Build or planning](../../src/dsl/build/mod.rs#L264 "Builder::private") · [Use](../../src/dsl/build/codegen.rs#L285 "Emitter::require")

| Field or variant | Rust type or payload | Meaning |
|---|---|---|
| [owner](../../src/dsl/build/mod.rs#L80) | `usize` | Identity of the builder that created the handle. Checked when combining or looking up values. |
| [id](../../src/dsl/build/mod.rs#L81) | `usize` | Index in ComponentIr.exprs and in the derived producer and dependency arrays. Generated locals use this number. |
| [bits](../../src/dsl/build/mod.rs#L82) | `usize` | Logical value width. A replay buffer reserves ceil(bits / 64) words for a recorded value. |

## Val

An execution value that can still be private. [Declaration](../../src/dsl/build/mod.rs#L100 "Val") · [Build or planning](../../src/dsl/build/program.rs#L150 "Builder::unconstr_input") · [Use](../../src/dsl/build/mod.rs#L279 "Builder::to_wtns")

| Field or variant | Rust type or payload | Meaning |
|---|---|---|
| [expression](../../src/dsl/build/mod.rs#L101) | `AffineUN` | Underlying handle. Passing it to to_wtns gives a matrix representation if it lacks one. |

## WitnessUN

An allocated witness and its identity expression. [Declaration](../../src/dsl/build/mod.rs#L116 "WitnessUN") · [Build or planning](../../src/dsl/build/mod.rs#L324 "Builder::allocate_source") · [Use](../../src/dsl/build/wg2.rs#L238 "outputs")

| Field or variant | Rust type or payload | Meaning |
|---|---|---|
| [location](../../src/dsl/build/mod.rs#L117) | `WitnessLocation` | WitnessLocation identifies a slot in the witness layout. |
| [expression](../../src/dsl/build/mod.rs#L118) | `AffineUN` | Value that the writer stores there. Its matrix formula can refer to this same slot. |

## TargetUN

A target is a destination paired with the formula that supplies its bits. [Declaration](../../src/dsl/build/mod.rs#L130 "TargetUN") · [Build or planning](../../src/dsl/build/matrix.rs#L13 "Builder::port") · [Use](../../src/dsl/build/wg2.rs#L238 "outputs")

| Field or variant | Rust type or payload | Meaning |
|---|---|---|
| [location](../../src/dsl/build/mod.rs#L131) | `TargetLocation` | TargetLocation identifies the image, width and allocation index. |
| [expression](../../src/dsl/build/mod.rs#L132) | `AffineUN` | Source value for the destination. Its affine representation must be available for matrix lowering. |

## AffineExpr

Expression is AffineExpr<Source>. Extracted helper Output is AffineExpr<usize>. [Declaration](../../src/dsl/build/affine.rs#L67 "AffineExpr") · [Build or planning](../../src/dsl/build/mod.rs#L304 "Builder::constant") · [Use](../../src/dsl/build/codegen.rs#L348 "Emitter::expression")

| Field or variant | Rust type or payload | Meaning |
|---|---|---|
| [bits](../../src/dsl/build/affine.rs#L68) | `usize` | Output width in bits. |
| [constant](../../src/dsl/build/affine.rs#L69) | `Vec<u64>` | Initial little-endian u64 limbs. An empty vector represents zero. Contributions are XORed into this value. |
| [terms](../../src/dsl/build/affine.rs#L70) | `Vec<AffineTerm<S>>` | Ordered contributions. Several terms may contribute to the same destination bit. |

## AffineTerm

One contiguous XOR contribution. Offsets and lengths count bits, starting at bit zero. [Declaration](../../src/dsl/build/affine.rs#L59 "AffineTerm") · [Build or planning](../../src/dsl/build/wiring.rs#L31 "Builder::wire_sum") · [Use](../../src/dsl/build/codegen.rs#L348 "Emitter::expression")

| Field or variant | Rust type or payload | Meaning |
|---|---|---|
| [source](../../src/dsl/build/affine.rs#L60) | `S` | In a component this is a Source. Inside an extracted binary definition it is a flattened formal input index. |
| [src_offset](../../src/dsl/build/affine.rs#L61) | `usize` | First source bit copied from the selected operand. |
| [dst_offset](../../src/dsl/build/affine.rs#L62) | `usize` | First destination bit of the contribution. |
| [length](../../src/dsl/build/affine.rs#L63) | `usize` | Number of consecutive bits, split at either limb boundary during emission. |

## Source

The two possible origins of a component expression term. [Declaration](../../src/dsl/build/mod.rs#L138 "Source") · [Build or planning](../../src/dsl/build/mod.rs#L313 "Builder::source+1") · [Use](../../src/dsl/build/codegen.rs#L348 "Emitter::expression")

| Field or variant | Rust type or payload | Meaning |
|---|---|---|
| [Witness](../../src/dsl/build/mod.rs#L139) | `(WitnessUN)` | Read the indicated witness location. The embedded handle connects to its execution producer. |
| [Application](../../src/dsl/build/mod.rs#L140) | `(usize, usize)` | First index selects applications. Second index selects the output lane of that call. |

## AffineApplication

A use of one definition. The same application can supply several output lanes. [Declaration](../../src/dsl/build/mod.rs#L144 "AffineApplication") · [Build or planning](../../src/dsl/build/mod.rs#L380 "Builder::application") · [Use](../../src/dsl/build/codegen.rs#L249 "Emitter::application")

| Field or variant | Rust type or payload | Meaning |
|---|---|---|
| [definition](../../src/dsl/build/mod.rs#L145) | `usize` | Index into this component’s defs array. WGC maps the shared binary definition to a generated kernel number. |
| [arguments](../../src/dsl/build/mod.rs#L146) | `Vec<AffineUN>` | Ordered handles for the flattened input lanes. Each extracted term substitutes the corresponding argument. |

## AffineDefinition

An operation can be shared across components. [Declaration](../../src/dsl/build/affine.rs#L137 "AffineDefinition") · [Build or planning](../../src/dsl/build/affine.rs#L212 "AffineCache::scale") · [Use](../../src/dsl/build/codegen.rs#L249 "Emitter::application")

| Field or variant | Rust type or payload | Meaning |
|---|---|---|
| [Binary](../../src/dsl/build/affine.rs#L138) | `(BinaryDefinition)` | A native binary affine helper with a signature and extracted output formulas. |
| [FieldScale](../../src/dsl/build/affine.rs#L139) | `(E)` | A fixed field element E. WGC emits one multiplication by this constant instead of probing a binary helper. |

## BinaryDefinition

Build fixes the signature. WGC adds the extracted formulas to the same object. [Declaration](../../src/dsl/build/affine.rs#L143 "BinaryDefinition") · [Build or planning](../../src/dsl/build/affine.rs#L218 "AffineCache::bind") · [Use](../../src/dsl/build/kernels.rs#L21 "BuiltProgram::install_extraction")

| Field or variant | Rust type or payload | Meaning |
|---|---|---|
| [native](../../src/dsl/build/affine.rs#L144) | `NativeFunction` | Original specialized Rust signature used to emit a typed wrapper. |
| [input_bits](../../src/dsl/build/affine.rs#L145) | `Vec<usize>` | Width of each flattened dynamic input lane. Constants occupy no lanes. |
| [output_bits](../../src/dsl/build/affine.rs#L146) | `Vec<usize>` | Width of each result lane. WGC checks extracted outputs against this vector. |
| [extracted](../../src/dsl/build/affine.rs#L147) | `OnceLock<Vec<Output>>` | OnceLock populated with one Output per result after compilation and probing. The matrix emitters read it. |

## NativeFunction

The entire signature is the cache key. [Declaration](../../src/dsl/build/affine.rs#L50 "NativeFunction") · [Build or planning](../../src/dsl/build/affine.rs#L218 "AffineCache::bind") · [Use](../../src/dsl/build/kernels.rs#L37 "BuiltProgram::emit_kernels")

| Field or variant | Rust type or payload | Meaning |
|---|---|---|
| [path](../../src/dsl/build/affine.rs#L51) | `&'static str` | Rust module path of the native helper. |
| [widths](../../src/dsl/build/affine.rs#L52) | `Vec<usize>` | Ordered const-generic arguments for the specialized Rust call. |
| [arguments](../../src/dsl/build/affine.rs#L53) | `Vec<Argument>` | Original argument positions including fixed constants and output buffers. |
| [output](../../src/dsl/build/affine.rs#L54) | `Shape` | Return shape used to flatten the result into ordered word arrays. |

## Shape

Nested input and output shapes flatten recursively in declaration order. [Declaration](../../src/dsl/build/affine.rs#L13 "Shape") · [Build or planning](../../src/dsl/build/affine.rs#L22 "Shape::flatten") · [Use](../../src/dsl/build/kernels.rs#L115 "input")

| Field or variant | Rust type or payload | Meaning |
|---|---|---|
| [UInt](../../src/dsl/build/affine.rs#L14) | `(usize)` | Unsigned integer with the given bit width. |
| [Bytes](../../src/dsl/build/affine.rs#L15) | `(usize)` | Byte array whose total width is given in bits. |
| [Scalar](../../src/dsl/build/affine.rs#L16) | `{ ty: &'static str, bits: usize }` | Rust scalar type name ty and encoded width bits. |
| [Array](../../src/dsl/build/affine.rs#L17) | `(Box<Shape>, usize)` | Element shape followed by the element count. |
| [Tuple](../../src/dsl/build/affine.rs#L18) | `(Vec<Shape>)` | Ordered shapes, one per tuple member. |

## Argument

The wrapper reconstructs these arguments before calling the helper. [Declaration](../../src/dsl/build/affine.rs#L43 "Argument") · [Build or planning](../../src/dsl/build/affine.rs#L218 "AffineCache::bind") · [Use](../../src/dsl/build/kernels.rs#L66 "BuiltProgram::emit_kernels+29")

| Field or variant | Rust type or payload | Meaning |
|---|---|---|
| [Input](../../src/dsl/build/affine.rs#L44) | `(Shape)` | Runtime input with a Shape. Consumes flattened input lanes. |
| [OutputBuffer](../../src/dsl/build/affine.rs#L45) | `(usize)` | Mutable byte buffer of the specified bit width. WGC allocates width / 8 bytes and recovers output words. |
| [Constant](../../src/dsl/build/affine.rs#L46) | `{ ty: &'static str, value: String }` | Rust type ty and literal text value. Fixed at specialization time. |

## Product

A computation needed when the builder allocates a new multiplication result. [Declaration](../../src/dsl/build/mod.rs#L150 "Product") · [Build or planning](../../src/dsl/build/mod.rs#L424 "Builder::product") · [Use](../../src/dsl/build/codegen.rs#L305 "Emitter::define")

| Field or variant | Rust type or payload | Meaning |
|---|---|---|
| [field](../../src/dsl/build/mod.rs#L151) | `bool` | True selects field multiplication. False selects bitwise AND. |
| [operands](../../src/dsl/build/mod.rs#L152) | `[AffineUN; 2]` | Two same-width input handles. These become the producer dependencies. |
| [result](../../src/dsl/build/mod.rs#L153) | `WitnessUN` | New witness allocation and value ID. The gate row refers to this value as C. |

## Site

A specific use of an advice declaration. [Declaration](../../src/dsl/build/advice.rs#L34 "Site") · [Build or planning](../../src/dsl/build/advice.rs#L44 "Builder::advise") · [Use](../../src/dsl/build/codegen.rs#L155 "Emitter::invoke")

| Field or variant | Rust type or payload | Meaning |
|---|---|---|
| [native_args](../../src/dsl/build/advice.rs#L35) | `bool` | Selects the native argument adapter. Single-limb native arguments can be copied into scalar locals. |
| [decl](../../src/dsl/build/advice.rs#L36) | `Advice` | Callback metadata shared by the planning and invocation logic. |
| [args](../../src/dsl/build/advice.rs#L37) | `Vec<AffineUN>` | Ordered input handles. A direct call places the target ID first. |
| [results](../../src/dsl/build/advice.rs#L38) | `Vec<Val>` | Output handles allocated as private values initially. Stateful results receive record lanes. |
| [kind](../../src/dsl/build/advice.rs#L39) | `SiteKind` | Determines the calling and delivery convention. |

## Advice

Static callback declaration. [Declaration](../../src/dsl/build/advice.rs#L18 "Advice") · [Build or planning](../../src/dsl/build/advice.rs#L44 "Builder::advise") · [Use](../../src/dsl/build/codegen.rs#L155 "Emitter::invoke")

| Field or variant | Rust type or payload | Meaning |
|---|---|---|
| [path](../../src/dsl/build/advice.rs#L19) | `&'static str` | Module path used for the generated adapter call. |
| [stateful](../../src/dsl/build/advice.rs#L20) | `bool` | True makes the result a WG1 recording obligation. Pure results can be recomputed. |
| [widths](../../src/dsl/build/advice.rs#L22) | `Vec<usize>` | Concrete const arguments for the invocation adapter. |

## SiteKind

Effect classification is separate from whether the declaration is stateful. [Declaration](../../src/dsl/build/advice.rs#L26 "SiteKind") · [Build or planning](../../src/dsl/build/advice.rs#L64 "Builder::advise+20") · [Use](../../src/dsl/build/wg1.rs#L200 "Groups::build")

| Field or variant | Rust type or payload | Meaning |
|---|---|---|
| [Resolve](../../src/dsl/build/advice.rs#L27) | Unit variant | Read persistent state with a key. WG1 resolves on use and WG2 can borrow from frozen state. |
| [Immediate](../../src/dsl/build/advice.rs#L28) | Unit variant | Return directly into local outputs. This also covers ordinary pure advice. |
| [Deferred](../../src/dsl/build/advice.rs#L29) | Unit variant | Produce results later through destinations. The scheduler tracks these lanes. |
| [Call](../../src/dsl/build/advice.rs#L30) | Unit variant | Execute a child synchronously with a target and arguments. Selects the direct visitor path. |

## LoopEnd

A loop carries its context in input lanes. The component has no direct return values. [Declaration](../../src/dsl/build/sequential.rs#L50 "LoopEnd") · [Build or planning](../../src/dsl/build/sequential.rs#L61 "Builder::finish_loop") · [Use](../../src/dsl/build/sequential.rs#L261 "emit_direct+62")

| Field or variant | Rust type or payload | Meaning |
|---|---|---|
| [again](../../src/dsl/build/sequential.rs#L51) | `AffineUN` | One-bit handle. Set repeats this component. Clear transfers to the exit target. |
| [next](../../src/dsl/build/sequential.rs#L52) | `Vec<AffineUN>` | Replacement context values in input order with matching widths. |
| [exit](../../src/dsl/build/sequential.rs#L53) | `Vec<AffineUN>` | Target ID followed by the exit call arguments. |

## Family

One layout is used by all three channels in the family. [Declaration](../../src/dsl/build/mod.rs#L156 "Family") · [Build or planning](../../src/dsl/build/mod.rs#L424 "Builder::product") · [Use](../../src/dsl/build/wg2.rs#L238 "outputs")

| Field or variant | Rust type or payload | Meaning |
|---|---|---|
| [layout](../../src/dsl/build/mod.rs#L157) | `Layout<Image>` | Shared allocation and physical placement for A, B and C. |
| [rows](../../src/dsl/build/mod.rs#L158) | `Vec<[TargetUN; 3]>` | Each entry is a triple of targets with a shared row position. A single entry may cover many bit rows. |

## Side

One permutation image. The physical bitstream has no gaps between tuples. [Declaration](../../src/dsl/build/matrix.rs#L7 "Side") · [Build or planning](../../src/dsl/build/matrix.rs#L13 "Builder::port") · [Use](../../src/dsl/build/wg2.rs#L20 "BuiltProgram::emit_wg2+12")

| Field or variant | Rust type or payload | Meaning |
|---|---|---|
| [layout](../../src/dsl/build/matrix.rs#L8) | `Layout<Image>` | Concatenated lane locations on this side. |
| [tuples](../../src/dsl/build/matrix.rs#L10) | `Vec<Vec<TargetUN>>` | Outer index selects the tuple. Inner index selects its lane. WG2 sums lane widths for TUPLE_BITS. |

## Image

Selector for a physical target buffer. [Declaration](../../src/dsl/build/matrix.rs#L40 "Image") · [Build or planning](../../src/dsl/build/matrix.rs#L13 "Builder::port") · [Use](../../src/dsl/build/wg2.rs#L238 "outputs")

| Field or variant | Rust type or payload | Meaning |
|---|---|---|
| [Boolean](../../src/dsl/build/matrix.rs#L41) | `(usize)` | Channel index 0, 1 or 2 for bitwise A, B or C. |
| [Field](../../src/dsl/build/matrix.rs#L43) | `(usize)` | Channel index 0, 1 or 2 for field A, B or C. Each element stores c0 then c1. |
| [Left](../../src/dsl/build/matrix.rs#L44) | Unit variant | Permutation side 0. |
| [Right](../../src/dsl/build/matrix.rs#L45) | Unit variant | Permutation side 1. |

## Location

WitnessLocation uses the zero-sized Witness marker. TargetLocation uses Image. [Declaration](../../src/dsl/build/layout.rs#L3 "Location") · [Build or planning](../../src/dsl/build/layout.rs#L157 "Layout::allocate") · [Use](../../src/dsl/build/layout.rs#L195 "Layout::parts")

| Field or variant | Rust type or payload | Meaning |
|---|---|---|
| [image](../../src/dsl/build/layout.rs#L4) | `K` | Type marker for W or concrete channel for an image target. |
| [bits](../../src/dsl/build/layout.rs#L6) | `usize` | Logical width before reserved padding. |
| [index](../../src/dsl/build/layout.rs#L8) | `usize` | Stable allocation ordinal in this layout. It indexes starts and is independent of physical order. |

## Layout

Physical placement for one instance. K distinguishes witness and image locations. [Declaration](../../src/dsl/build/layout.rs#L136 "Layout") · [Build or planning](../../src/dsl/build/layout.rs#L180 "Layout::finish") · [Use](../../src/dsl/build/wg2.rs#L238 "outputs")

| Field or variant | Rust type or payload | Meaning |
|---|---|---|
| [kind](../../src/dsl/build/layout.rs#L137) | `std::marker::PhantomData<K>` | PhantomData carries the location type at compile time. |
| [bags](../../src/dsl/build/layout.rs#L138) | `Vec<Bag>` | Allocation tree in physical order after placement. Scope boundaries survive for matrix lowering. |
| [starts](../../src/dsl/build/layout.rs#L139) | `Vec<usize>` | First part index for each logical allocation. The next start or parts.len() gives its exclusive end. |
| [parts](../../src/dsl/build/layout.rs#L140) | `Vec<Part>` | Logical runs with physical offsets. A single value can have multiple runs. |
| [bits](../../src/dsl/build/layout.rs#L141) | `usize` | Physical span including internal reservations, before rounding up to full words. |
| [stride_words](../../src/dsl/build/layout.rs#L142) | `usize` | Storage per instance in u64 words, rounded up from bits. |

## Part

Mapping for a contiguous interval within a logical value. [Declaration](../../src/dsl/build/layout.rs#L33 "Part") · [Build or planning](../../src/dsl/build/layout.rs#L157 "Layout::allocate") · [Use](../../src/dsl/build/wg2.rs#L187 "Output::assign")

| Field or variant | Rust type or payload | Meaning |
|---|---|---|
| [logical](../../src/dsl/build/layout.rs#L34) | `usize` | First bit within the original value. |
| [offset](../../src/dsl/build/layout.rs#L35) | `usize` | First bit within the physical destination layout. |
| [bits](../../src/dsl/build/layout.rs#L36) | `usize` | Number of meaningful bits. A reservation can be wider. |

## Bag

A unit of placement. A group encloses consecutive children. [Declaration](../../src/dsl/build/layout.rs#L56 "Bag") · [Build or planning](../../src/dsl/build/layout.rs#L96 "group") · [Use](../../src/dsl/build/layout.rs#L180 "Layout::finish")

| Field or variant | Rust type or payload | Meaning |
|---|---|---|
| [Leaf](../../src/dsl/build/layout.rs#L57) | `{ index: usize, part: usize, bits: usize, }` | index is the allocation ordinal, part is its entry in parts and bits is the reserved width. |
| [Group](../../src/dsl/build/layout.rs#L62) | `{ id: usize, bits: usize, children: Box<[Bag]>, }` | id identifies the enclosing scope, bits is the reserved total and children are placed consecutively. |

## Scope

A helper invocation that groups allocations. [Declaration](../../src/dsl/build/layout.rs#L293 "Scope") · [Build or planning](../../src/dsl/build/layout.rs#L328 "Builder::allocation_group_with") · [Use](../../src/dsl/build/vspark/lower.rs#L359 "component")

| Field or variant | Rust type or payload | Meaning |
|---|---|---|
| [id](../../src/dsl/build/layout.rs#L294) | `usize` | One-based scope ID. Zero denotes the component root. |
| [parent](../../src/dsl/build/layout.rs#L295) | `usize` | ID of the enclosing scope. |
| [helper](../../src/dsl/build/layout.rs#L296) | `&'static str` | Static name of the helper that created this scope. |

## CustomComponent

The backend owns the internal relation of a custom component. [Declaration](../../src/dsl/build/custom.rs#L7 "CustomComponent") · [Build or planning](../../src/dsl/build/custom.rs#L21 "CustomComponent::check") · [Use](../../src/dsl/build/wg2.rs#L238 "outputs")

| Field or variant | Rust type or payload | Meaning |
|---|---|---|
| [Keccak](../../src/dsl/build/custom.rs#L9) | Unit variant | Keccak-f[1600]. WG2 writes the 1600-bit output then the 1600-bit input into a dedicated frame. |

## ExecutionPlan

Derived on demand from the finalized ComponentIr. Offsets here are whole u64 words, even for a one-bit input. [Declaration](../../src/dsl/build/execution.rs#L15 "ExecutionPlan") · [Build or planning](../../src/dsl/build/execution.rs#L32 "ExecutionPlan::build") · [Use](../../src/dsl/build/wg1.rs#L200 "Groups::build")

| Field or variant | Rust type or payload | Meaning |
|---|---|---|
| [producers](../../src/dsl/build/execution.rs#L16) | `Vec<Producer>` | Exactly one producer per execution ID. |
| [dependencies](../../src/dsl/build/execution.rs#L17) | `Vec<Vec<AffineUN>>` | Input handles needed for replay. Dependencies precede their user. Inputs and stateful results are leaves. |
| [input_words](../../src/dsl/build/execution.rs#L18) | `usize` | Total words occupied by arguments in a record. |
| [advice_words](../../src/dsl/build/execution.rs#L19) | `usize` | Total words occupied by all recorded results, including immediate results without wake edges. |
| [lanes](../../src/dsl/build/execution.rs#L20) | `Vec<(AffineUN, usize)>` | Ordered pairs of recorded result handle and word offset within advice. Scheduled frames add input_words. |
| [output_offsets](../../src/dsl/build/execution.rs#L21) | `Vec<usize>` | Starting word of each return in the output buffer. |
| [output_words](../../src/dsl/build/execution.rs#L22) | `usize` | Length of the separate return buffer. |

## Producer

How an execution ID is obtained when needed. [Declaration](../../src/dsl/build/execution.rs#L6 "Producer") · [Build or planning](../../src/dsl/build/execution.rs#L32 "ExecutionPlan::build") · [Use](../../src/dsl/build/codegen.rs#L305 "Emitter::define")

| Field or variant | Rust type or payload | Meaning |
|---|---|---|
| [Input](../../src/dsl/build/execution.rs#L7) | `(Val, usize)` | Input handle and word offset within the input slice. |
| [Stateful](../../src/dsl/build/execution.rs#L8) | `(usize)` | Index into lanes. WG2 reads this saved result. |
| [Pure](../../src/dsl/build/execution.rs#L9) | `(usize)` | Index into advice. Recompute the site on demand. |
| [Product](../../src/dsl/build/execution.rs#L10) | `(usize)` | Index into products. Emit field multiplication or bitwise AND. |
| [Affine](../../src/dsl/build/execution.rs#L11) | Unit variant | Follow the expression terms, calling a kernel when required. |

## Groups

Temporary scheduled WG1 representation. The direct visitor route skips it. [Declaration](../../src/dsl/build/wg1.rs#L192 "Groups") · [Build or planning](../../src/dsl/build/wg1.rs#L200 "Groups::build") · [Use](../../src/dsl/build/wg1.rs#L315 "Groups::emit")

| Field or variant | Rust type or payload | Meaning |
|---|---|---|
| [ir](../../src/dsl/build/wg1.rs#L193) | `&'a ComponentIr` | Borrow of this component’s graph. |
| [groups](../../src/dsl/build/wg1.rs#L194) | `BTreeMap<Preimage, Group>` | Sorted map from prerequisite sets to tasklet bodies. A Preimage is a set of deferred lane indices. |
| [slots](../../src/dsl/build/wg1.rs#L195) | `Vec<usize>` | Bit widths indexed by recorded lane. |
| [execution](../../src/dsl/build/wg1.rs#L196) | `&'a ExecutionPlan` | Cached producer and offset information. |

## Group

One tasklet before Rust emission. [Declaration](../../src/dsl/build/wg1.rs#L186 "Group") · [Build or planning](../../src/dsl/build/wg1.rs#L240 "Groups::build+40") · [Use](../../src/dsl/build/wg1.rs#L448 "Groups::emit+133")

| Field or variant | Rust type or payload | Meaning |
|---|---|---|
| [inputs](../../src/dsl/build/wg1.rs#L187) | `Vec<(Val, usize)>` | Input handles and word offsets this tasklet must capture. |
| [loads](../../src/dsl/build/wg1.rs#L188) | `BTreeMap<usize, (AffineUN, usize)>` | Value ID to handle and recorded lane for cross-group reads. |
| [effects](../../src/dsl/build/wg1.rs#L189) | `Vec<usize>` | Stateful site indices in execution order within this group. |
| [outputs](../../src/dsl/build/wg1.rs#L190) | `Vec<(usize, AffineUN)>` | Return ordinal and value handle to publish. |

## Output

One physical destination. This local type is independent of the affine Output alias. [Declaration](../../src/dsl/build/wg2.rs#L172 "Output") · [Build or planning](../../src/dsl/build/wg2.rs#L179 "Output::new") · [Use](../../src/dsl/build/wg2.rs#L310 "emit_writer")

| Field or variant | Rust type or payload | Meaning |
|---|---|---|
| [name](../../src/dsl/build/wg2.rs#L173) | `String` | Generated function parameter, such as w or b0. |
| [path](../../src/dsl/build/wg2.rs#L174) | `String` | Destination field used by the dispatch arm. |
| [bits](../../src/dsl/build/wg2.rs#L175) | `usize` | Physical span checked for complete coverage. |
| [stores](../../src/dsl/build/wg2.rs#L176) | `Vec<Store>` | One store per destination word in physical order. |

## Store

A single word before the writer emits its final write. [Declaration](../../src/dsl/build/wg2.rs#L165 "Store") · [Build or planning](../../src/dsl/build/wg2.rs#L187 "Output::assign") · [Use](../../src/dsl/build/wg2.rs#L328 "emit_writer+18")

| Field or variant | Rust type or payload | Meaning |
|---|---|---|
| [mask](../../src/dsl/build/wg2.rs#L166) | `u64` | Reservation mask including padded positions. Detects overlaps and gaps. |
| [pieces](../../src/dsl/build/wg2.rs#L167) | `Vec<(AffineUN, String)>` | Source handles and Rust expressions for meaningful bits. The maximum ID determines store order. The pieces are joined by OR. |

## Emitter

Per-function scratch state. This object stays in the compiler. [Declaration](../../src/dsl/build/codegen.rs#L11 "Emitter") · [Build or planning](../../src/dsl/build/codegen.rs#L27 "Emitter::new") · [Use](../../src/dsl/build/codegen.rs#L285 "Emitter::require")

| Field or variant | Rust type or payload | Meaning |
|---|---|---|
| [g](../../src/dsl/build/codegen.rs#L12) | `&'a ComponentIr` | Borrowed component IR. |
| [kernels](../../src/dsl/build/codegen.rs#L13) | `&'a [&'a affine::BinaryDefinition]` | Shared binary definitions in generated kernel order. |
| [out](../../src/dsl/build/codegen.rs#L14) | `&'a mut String` | Rust source buffer receiving statements. |
| [defined](../../src/dsl/build/codegen.rs#L15) | `HashSet<usize>` | Value IDs already available in this function. |
| [applications](../../src/dsl/build/codegen.rs#L16) | `HashSet<usize>` | Application IDs already called, shared by sibling outputs. |
| [frame_used](../../src/dsl/build/codegen.rs#L17) | `std::cell::Cell<bool>` | Flags whether this region needs a frame borrow inserted. |
| [frames](../../src/dsl/build/codegen.rs#L18) | `HashMap<usize, usize>` | Value ID to fixed frame word offset. |
| [reads](../../src/dsl/build/codegen.rs#L19) | `HashMap<usize, String>` | Deferred expression text for persistent reads. |
| [state](../../src/dsl/build/codegen.rs#L20) | `&'static str` | Rust expression naming the state parameter. |
| [borrowed](../../src/dsl/build/codegen.rs#L21) | `HashSet<usize>` | IDs bound to references instead of owned arrays. |
| [pending](../../src/dsl/build/codegen.rs#L22) | `Vec<(AffineUN, usize)>` | Traversal stack of value and next dependency index. |
| [plan](../../src/dsl/build/codegen.rs#L23) | `&'a execution::ExecutionPlan` | Borrowed execution plan. |
| [writer](../../src/dsl/build/codegen.rs#L24) | `bool` | True enables WG2 loading of records on demand. WG1 expects prebound leaves. |

## BuildPass

Build-only context shared with one constructor. The shared cache stays in the registry during construction. [Declaration](../../src/dsl/build/program.rs#L79 "BuildPass") · [Build or planning](../../src/dsl/build/program.rs#L113 "BuildPass::run") · [Use](../../src/dsl/build/program.rs#L121 "BuildPass::run+8")

| Field or variant | Rust type or payload | Meaning |
|---|---|---|
| [ids](../../src/dsl/build/program.rs#L80) | `ComponentIds<'a>` | Inclusive dispatch ranges for this constructor. |
| [cache](../../src/dsl/build/program.rs#L81) | `&'a mut AffineCache` | Shared affine definition interner, swapped into the component builder for the body. |

## Builder

Mutable state for one constructor. finish returns data after completing its layouts. [Declaration](../../src/dsl/build/mod.rs#L196 "Builder") · [Build or planning](../../src/dsl/build/mod.rs#L215 "Builder::new") · [Use](../../src/dsl/build/mod.rs#L467 "Builder::finish")

| Field or variant | Rust type or payload | Meaning |
|---|---|---|
| [active_scope](../../src/dsl/build/mod.rs#L197) | `usize` | Current allocation group ID. Entering a helper saves this as its parent. |
| [metadata](../../src/dsl/build/mod.rs#L198) | `C::Metadata` | Mutable program-defined metadata. Its initializer text survives in BuiltComponent. |
| [owner](../../src/dsl/build/mod.rs#L199) | `usize` | Fresh identity copied into handles and the completed component. |
| [config](../../src/dsl/build/mod.rs#L200) | `&'cfg C` | Borrowed application configuration supplied to the constructor. |
| [cache](../../src/dsl/build/mod.rs#L201) | `AffineCache` | Definition cache shared by constructors through BuildPass. |
| [applications](../../src/dsl/build/mod.rs#L202) | `HashMap<(usize, Vec<AffineUN>), Vec<AffineUN>>` | Lookup by definition and argument list. Reuses result handles for identical calls. |
| [ids](../../src/dsl/build/mod.rs#L203) | `Option<ComponentIds<'cfg>>` | Registry assignment consumed once by accept before the body. |
| [incoming](../../src/dsl/build/mod.rs#L205) | `Option<(usize, AffineUN)>` | Authenticated argument count and accepted ID expression used by the body, loop and receipt. |
| [wtns_results](../../src/dsl/build/mod.rs#L206) | `Option<Vec<AffineUN>>` | Pending authenticated returns. Build consumes them to form the right tuple and prepend outputs. |
| [data](../../src/dsl/build/mod.rs#L207) | `BuiltComponent` | The component under construction, including the evolving IR and layouts. |

## AffineCache

Temporary interner. The IR retains shared definitions by Arc after this cache is dropped. [Declaration](../../src/dsl/build/affine.rs#L207 "AffineCache") · [Build or planning](../../src/dsl/build/affine.rs#L207 "AffineCache") · [Use](../../src/dsl/build/affine.rs#L218 "AffineCache::bind")

| Field or variant | Rust type or payload | Meaning |
|---|---|---|
| [scales](../../src/dsl/build/affine.rs#L208) | `HashMap<(u64, u64), Arc<AffineDefinition>>` | Map from a pair of field limbs to one shared FieldScale definition. |
| [definitions](../../src/dsl/build/affine.rs#L209) | `HashMap<NativeFunction, Arc<AffineDefinition>>` | Map from the full native signature to one shared Binary definition. |
