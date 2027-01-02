# Affine kernels · one helper, two representations

Follow the first split in the generated left_shift fixture. Its input is a 64-bit mask. The witness writer needs executable Rust for both halves. Matrix construction needs the exact input bits contributing to each half. Both come from the same compiled helper.

```text
 NativeFunction ── flatten shapes, intern signature ──▶ Arc<AffineDefinition>
                                                            │ Binary
                                                 unique definition list
                                                            │ specialize
                                              split::apply_u64_…(&[u64;1]) → pair
                                                   │                 │
                               compiled probe ◀────┘                 │
                                     │                               │
                         constants + contiguous XOR runs             │
                                     │                               │
                         terms.json → definition.outputs()     direct Rust call
                                     │                               │
                              matrix lowering                  witness writer
```

## 1 · Specialize the signature

[AffineCache::bind](../../src/dsl/build/affine.rs#L218 "AffineCache::bind") interns the [NativeFunction](../../src/dsl/build/affine.rs#L50 "NativeFunction") by path, widths, arguments and output shape. [Flattening](../../src/dsl/build/affine.rs#L22 "Shape::flatten") walks tuples and arrays in declaration order. Constants affect specialization but occupy no input lane. [binary_definitions](../../src/dsl/build/kernels.rs#L8 "BuiltProgram::binary_definitions") walks components in order, keeping the first occurrence of each shared binary definition by pointer identity. Field scales use [separate generated arithmetic](../../src/dsl/build/codegen.rs#L206 "Emitter::application+5").

```text
 helper                 input_bits    output_bits    fixed arguments
 split 64 → 32 + 32     [64]          [32,32]        widths 64,32,32
 broadcast bit 5        [64]          [32]           widths 64,32 and 5usize

 BinaryDefinition       native + input_bits + output_bits + empty OnceLock
                                      ↓ ceil(bits / 64) per lane
 split::apply_u64_…               &[u64;1] → ([u64;1], [u64;1])
 broadcast::apply_u64_c5_…               &[u64;1] → ([u64;1],)
```

The [wrapper emitter](../../src/dsl/build/kernels.rs#L57 "BuiltProgram::emit_kernel_crates+16") reconstructs [typed inputs](../../src/dsl/build/kernels.rs#L150 "input"), inserts constants at their original positions and flattens [return values](../../src/dsl/build/kernels.rs#L186 "result"). Two 32-bit outputs occupy separate arrays here. Packing them together is a later writer decision.

## 2 · Compile the wrapper and recover its columns

The [candidate crate](../../xtask/src/codegen.rs#L104 "codegen+24") depends on one crate per helper and contains an [extract function](../../src/dsl/build/kernels.rs#L132 "BuiltProgram::emit_kernel_crates+91") that adapts dynamic vectors to their fixed array signatures. Cargo runs the [wgc binary](../../xtask/src/codegen.rs#L30 "WGC") with extraction enabled. The original BuiltProgram stays in the driver process.

```text
 split::native::<64,32,32>(U::<64>::from_words(*v0))
 probe input         low output      high output      effect on terms
 0                   0               0                save constants
 1 << 0              1               0                begin low run
 1 << 1              2               0                extend low run
 …                   …               …                …
 1 << 31             1 << 31         0                low length = 32
 1 << 32             0               1                begin high run
 …                   …               …                …
 1 << 63             0               1 << 31          high length = 32

 terms.json[0]       bits   constant   (source, src_offset, dst_offset, length)
 output 0            32     [0]        (0,  0, 0, 32)
 output 1            32     [0]        (0, 32, 0, 32)
```

[Probe](../../src/dsl/build/affine.rs#L242 "probe") evaluates zero once, then one basis vector per input bit. XOR with the constant removes the affine offset. For every set destination bit, the [diagonal table](../../src/dsl/build/affine.rs#L269 "probe+27") indexes the latest run by input_width − 1 − src + dst. Consecutive source positions on the same diagonal extend a run. This avoids materializing a dense bit matrix.

The [split](../../src/dsl/build/primitives.rs#L25 "split") compresses 64 contributions to two runs. [Broadcast](../../src/dsl/build/helpers/mod.rs#L158 "broadcast") maps source bit 5 to all 32 destinations, each on a different diagonal. Its extracted output keeps 32 one-bit terms. These counts and IDs come from the local left_shift kernel source and WG1 terms.json, and can change with definition order.

## 3 · Validate, install and consume

[Validation](../../src/dsl/build/affine.rs#L304 "probe+62") compares native results with [run evaluation](../../src/dsl/build/affine.rs#L166 "Output::evaluate") on all ones and 32 pseudorandom inputs, masking unused high bits. Each 64-bit example therefore makes 98 native calls per extraction. This is a sampled check. A mismatch reports the input, output index and both results.

[Installation](../../src/dsl/build/kernels.rs#L21 "BuiltProgram::install_extraction") decodes Vec<Vec<Output>> in definition order, checks the count and lane widths and fills each definition's OnceLock. [Matrix lowering](../../src/dsl/build/vspark/lower.rs#L255 "count_reads+18") follows the extracted runs through the application's arguments. The [witness emitter](../../src/dsl/build/codegen.rs#L201 "Emitter::application") instead emits each required application once per emitter context. In the generated writer the single call below serves both consumers.

```text
 let (a0_0,a0_1,) = kernel_rcs__dsl__build__primitives__split::apply_u64_4e8eb2a3f05351d1(&v11);
      │    └─ high half → v13 ────────────────▶ b1[1] bits 32…63
      └────── low half  → v12 → NOT → v16 ───▶ b1[1] bits  0…31
```

The [WG1 build script](../../xtask/src/codegen.rs#L61 "CHECK_MATRICES") reruns extraction and compares the serialized bytes against the saved terms before accepting the generated matrices.
