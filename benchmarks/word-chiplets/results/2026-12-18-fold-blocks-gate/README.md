# Word Rs64 fold block scheduling: exact gate

The fold-only candidate passes exact-output, complete production proof and retained isolated-local proof gates. **No performance result or adoption claim is made here.** The production leaf is `4a3a56f086927f714adf476fcc36ac601c959eda`; the combined compiled source is `91422bb98b90b2a01b6b97ba2683630ef8dac8d7`.

The [production change](https://github.com/morgana-gpt/zoltraak/blob/4a3a56f086927f714adf476fcc36ac601c959eda/src/verifier/prover/rs64.rs#L365-L392) groups consecutive original source rows into disjoint jobs of at most 16,384 output triples. Each job splits at original row boundaries and retains the same `row.word(operand, pack)` zero behavior. It writes only through `&mut [MaybeUninit<[F128; 3]>]` from `Vec::spare_capacity_mut`; no uninitialized triple reference is formed. The joined dispatch initializes the entire output exactly once before the single `set_len`. Panic unwinding occurs before that length update.

Lookup construction and math, old RCS `fold`, RS64 message/interpolation, Cubic, Phi, keys, transcripts, transport and final closing remain unchanged. No new witness columns, challenges or statement fields are introduced.

| Gate | Result |
| --- | ---: |
| Exact source-extracted output cases | 1,154 passed |
| Compared reference implementations | Current row-grain flat and old nested fold |
| Complete repeated proofs / generated false proofs | 28 accepted / 14 rejected |
| Malformed / cross-mode / incompatible-selector / changed-key controls | 100 / 2 / 5 / 4 rejected |
| Retained repeated valid/false streams | 42 byte-identical |
| Retained staged short / large / legacy anchors | 20 / 4 / 2 byte-identical |
| Retained fused / BE / LE and side-17 streams | 63 / 18 / 12 byte-identical |
| Retained native isolated local proofs, N = 256 | 20 byte-identical |
| Retained native isolated local proofs, N = 2²⁰ | 20 byte-identical |

The [oracle cases](https://github.com/morgana-gpt/zoltraak/blob/4a3a56f086927f714adf476fcc36ac601c959eda/benchmarks/word-chiplets/fold_grain.rs#L17-L88) include full rows, one short operand, all operands short or empty, excess per-row input words, zero/odd counts and 16K/32K job boundaries. The nested reference is clipped or zero-extended **per row** before concatenation; it never leaks excess source words into a following row. The three bodies are extracted from exact source, including the current `6e76228` reference.

The isolated helper/driver leaves `b9e5b897`, `05556c7d`, `74f7da4f` were imported unchanged so one native build supplies the same actual local comparison API. Both 20-proof gates match the frozen native `74f7da4f` source, including source/port data hashes; all reader, original-data and false-result/carry controls pass. Six controls per local gate actually emitted rejected false proofs. These are conditional local reductions with known-data endpoint oracles, not committed end-to-end proofs. Timer fields produced during identity checks are deliberately not treated as a benchmark result.

The release build used four Cargo jobs and took 57.56 seconds. All **92 actual libraries**, both executables and actual Cargo native-CPU/pclmulqdq settings are frozen in [runtime-manifest.json](runtime-manifest.json). [validation.json](validation.json) records scope and counts; [controls.json](controls.json), [local-identity.json](local-identity.json) and [math.json](math.json) retain commands/hashes. Canonical local artifacts: `/home/codex/work/evm-message-proof-artifacts/word-chiplets/fold-blocks-v1`. Native controls used four backend/four Rayon workers, System allocation and a 24 GiB address-space cap. Proof bytes and executables remain outside Git.
