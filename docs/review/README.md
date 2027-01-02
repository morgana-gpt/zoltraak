# Execution lifecycle

Start with [DSL, Build, IR and WGC](pipeline.md). The [field guide](fields.md) lists the Rust types and fields. The [addition example](lowering.md) follows one component from source to both generators.

Follow the objects across four reviews. Time runs down each sequence diagram. The numbered rows below it link to the Rust definitions and call sites. A participant identifies a role. The lifetime notes describe when a value can be released or reused.

| Review | Input | Handoff |
|---|---|---|
| [DSL compilation](compiler.md) | Component constructors and configuration | Generated affine kernels, WG1 and WG2 crates |
| [V-SPARK and key construction](matrices.md) | Extracted program and profile | Reusable verifier key, plus a separate path for testing static declarations |
| [Witness generation](witness.md) | State and root inputs | Records, then a witness containing ranges and images |
| [Proving and verification](proof.md) | Key, public statement and packed execution | Proof bytes, then a decision using the key, statement and header |

Key setup and witness generation can proceed independently. They meet at proving. For the generated-image path, [packing](../../src/protocol/prover/pack.rs#L76 "Protocol::pack_wg2") creates a header and a new vector. [Proving](../../src/protocol/prover/mod.rs#L102 "Protocol::prove_wg2") takes that vector and borrows images. [Verification](../../src/protocol/mod.rs#L138 "Protocol::verify") needs the header alongside the proof and statement. A separate verifier can construct a matching key.

## Clickable edition

From the repository root, run

```sh
cargo xtask review-docs
```

Open `../outputs/zoltraak-review.html` in a browser or VS Code Live Preview.
The standalone page embeds the diagrams as SVG. Click any node or arrow to
open its Rust source on GitHub at the checkout’s current commit. GitHub links
work once that commit is pushed.

For local navigation, open `../outputs/zoltraak-diagrams/review.md` in VS Code
and use **Open Preview**. Its source tables link directly to the checkout.
When generated witness crates or an `add_word.ir.txt` dump are available,
the gallery also links to those files. Generating the guide requires only
the Rust checkout and Cargo dependencies.

## Maintaining the guide

The [Rust generator](../../xtask/src/review/mod.rs) refreshes line numbers in
the review Markdown and rebuilds the field tables from Rust declarations.
Edit the descriptions in [fields.md](fields.md). The generator reports
missing or obsolete descriptions when a documented type changes.

The title in a link such as `[Build](../../src/dsl/build/program.rs#L115 "BuildPass::run")`
identifies the Rust symbol. A suffix such as `+2` selects a line inside it.
Check those offsets after editing a function body. Rerun the command after
committing to pin the HTML links to the new revision.

[figures.json](figures.json) describes the graphical versions of the text
blocks in page order. Flow edges use two digits for a node’s row and column,
both starting at zero. Mermaid sequence diagrams use the first link in each
numbered source row. [gallery.json](gallery.json) lists optional generated
files and the text to find in them.
