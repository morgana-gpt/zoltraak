# Actual transaction-data byte counts

This source connects three existing interfaces: canonical type-2 field views, immutable-input byte counting, and nonce/fee/gas arithmetic. It retains the original signed envelope and explicitly binds the data range before pricing it. It is independent of the backend transport choice.

The combined source compiles and exports twenty-four bodies, preserving all sixteen prior RLP/provider source records exactly. One complete 116,896-byte proof binds the real data view, actual byte counts and fee/gas receipt. Seven freshly generated false proofs reject, including a count forgery with all local equations and public fee outputs recomputed. No transaction-validity or throughput claim is made.

## Definition: selected byte view

A selected byte view is an immutable-input owner, original byte start and complete length. The type-2 header sequence proves that the data view occupies the original ordered data field. Its owner and envelope length are logical arguments; its returned data start/length are slots 15/16, and slot zero is the first available clock after parsing.

The combined caller takes those exact returned words. It does not take a separate caller-selected copy of the data position or byte length. The parser's returned creation flag also becomes the arithmetic creation flag. Other scalar integers and access-list counts remain explicit unbound inputs until their own byte-decoding/traversal producers exist.

## Definition: count request and completion

Channel 119 carries `[119, run, count_ticket, clock, input_owner, source_start, total_length]`. The caller owns this request. A nonempty request initializes a private channel-120 cursor containing the actual physical cell index, byte offset, remaining length and accumulated nonzero count. Only the count loop propagates that cursor. An empty request completes without any source read.

Each active step reads one actual namespace-2 cell with a strictly earlier previous timestamp. It preserves that cell's value and advances its timestamp to the current read clock. It consumes the selected suffix of a full cell, or the exact remaining prefix of the final cell. End arithmetic cannot wrap, the complete length is below 2²⁴, and the accumulation cannot exceed that length.

Channel 121 carries `[121, run, count_ticket, clock, input_owner, source_start, total_length, zero_bytes, nonzero_bytes]`. The exact owner, original span and job identity are retained. Zero bytes equal complete length minus the actual accumulated nonzero count. Neither private cursor nor completion is supplied as an external proof boundary in the combined pipeline.

## Definition: prefix-count helper

The pure helper `input_nonzero_prefix(data[4], prefix_bytes) → nonzero_bytes` accepts complete prefix lengths zero through 32. The existing checked prefix-mask fragment zeros excluded bytes. Within each 64-bit word, eight independent byte lanes mark whether their value is nonzero; bounded integer folds sum those marks. No addition carries across byte lanes in marker construction.

A cell step invokes this helper twice on the identical authenticated four-limb cell: once at the starting byte and once at the selected end byte. Their difference is the actual nonzero count in that range. These explicit receipts bind both the cell value and byte positions. A host-generated numerical count has no authority on its own.

## Definition: counted arithmetic bridge

`transaction_header_counted_data` consumes the actual channel-121 completion and an explicit `transaction_header_fee_gas` receipt. Its logical arguments exclude Z/N; those counts are bound by the completion. It checks that the helper's returned calldata length equals the original requested length.

`type2_header_counted_data` calls the actual type-2 parser, emits channel 119 using its exact returned data view/clock, and calls the counted arithmetic bridge for that same run, job, owner and span. Its logical interface exposes scalar/context inputs and final arithmetic outputs. It does not expose independently selected parser positions or count values.

## Original real input

For the unchanged RSP mainnet transaction zero of block 18,884,864, the data view is [52,111), length 59, in the original 964-byte envelope. At parser base clock 100, the actual type/header reads end at clock 113; the request is issued at 114. The counter reads cells one, two and three at 115, 116 and 117 and completes at 118. The first selected byte is offset 20 inside cell one; the final cell contributes fifteen bytes.

The complete proof derives Z = 2 and N = 57 from those actual reads, then links the existing fee/gas helper to intrinsic gas 71,920, floor 23,300 and execution budget 126,817. These are Osaka-policy arithmetic results on the real parsed-field inputs, not a claim that the original Shanghai block is Osaka-valid.

The strongest rejection control changes the bridge to Z = 3 and N = 56 and recomputes every local arithmetic result and public claim accordingly. Every local relation passes, but the actual channel-121 completion remains Z = 2 and N = 57. The complete proof rejects that unmatched count statement. The other controls reject altered RLP data length, a forged prefix result, a missing final cell read, a foreign job ticket, an altered raw-word fact and a changed public intrinsic charge.

The aggregate proof also covers 132 pure prefix calls: every prefix length zero through 32 for four byte patterns, including zero, maximal, high-bit-only and mixed byte values. These are real callable instances constrained by the helper, compared with independent scalar byte counts. The actual original message uses six additional prefix calls, two per input-cell read.

Full scalar decoding from the RLP views, access-list children/counts, chain equality, signing hash/signature recovery, account/state eligibility, affordability/prepayment, root launch and settlement remain separate. The actual admitted immutable byte facts are explicit public input, with no raw-transaction SHA3 step required for this bounded gate.

## Published source and reproduction

The [combined caller](https://github.com/morgana-gpt/zoltraak/blob/57c2beec6b788817396c89e3840044099052b08c/ZoltraakEVM/ZkEvm/WordDsl/Type2CountedData.lean#L21-L62) excludes actual parser views and byte counts from its logical arguments. Its explicit receipts bind those words to the real parser/count/arithmetic implementations. The [byte-lane marker and integer folds](https://github.com/morgana-gpt/zoltraak/blob/57c2beec6b788817396c89e3840044099052b08c/ZoltraakEVM/ZkEvm/WordDsl/InputByteCount.lean#L12-L42) implement the count; they are not a host predicate. The [complete proof and rejecting controls](https://github.com/morgana-gpt/zoltraak/blob/57c2beec6b788817396c89e3840044099052b08c/benchmarks/word-chiplets/rlp-header-replay/counted-replay.rs#L124-L142) include the recomputed-count forgery.

The published replay wrapper rebuilt all eleven Lean dependencies from Git. The source export, fixtures, actual rows, public boundary, complete proof and report are byte-identical to the first accepted run. The twenty-four-body source export SHA256 is `67d8c632876ab5c8cd1246123490fb2b6e0c8a5c4a1c05b88b53510f49b4f6d9`; the exact original signed-byte image SHA256 remains `dc81355e857270fbf6ab2dc85ac1f895b0ee5d7457c550f59242b800960cbd51`. Generated proof binaries remain outside Git. No witness/prover timing or gas-per-second conclusion is attached to this correctness gate.
