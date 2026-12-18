# Direct SHA3 replay

`replay.py` builds the published direct word sources in an isolated artifact directory and links the exact frozen BE runtime. It never imports a generated private cursor as an initial hash authority. Every nonempty case starts with actual SHA3 control/stack/code histories, then runs request 32, begin, real RAM reads, the BE permutation, completion 34 and the owned SHA3 resume. Ordinary cases continue through a digest-consuming ISZERO and STOP. The growing case supplies initially zero RAM and a genuine `memory_expand` receipt; rare cases use actual `memory_quote` implementations.

The independent Python reference implements all twenty-four Keccak-f rounds over byte strings and uses Ethereum's 0x01/0x80 padding. Its empty and `abc` known vectors are checked before fixture generation. This is not NIST SHA3-256. The fixtures cover every sponge source body, all four whole-limb alignments, optional histories with MAX-valued inactive advice, 32/64/135/136/137-byte boundaries, repeated source-cell timestamps, multiple full blocks, empty source behavior and all existing memory-quote failure domains. The checked gate passes one aggregate 157,840-byte proof over 34 connected cases and ten fresh false-proof controls. It visits all 24 new bodies, applies 36 BE permutations and links ten actual memory helper calls. Four source admission guards also reject.

```
python3 benchmarks/word-chiplets/sha3-replay/replay.py \
  --work-dir /home/codex/work/evm-message-proof-artifacts/word-chiplets/sha3-be-v1 \
  --generate-only
```

Omit `--generate-only` to replay the complete proof and negative controls. Serialize this native run with other project benchmarks. No benchmark timing is claimed. The script checks the exact runtime SHA256 before use. Initial/final RAM, stack, code and control are explicit statements; authenticated block/transaction admission is outside this replay.

The loader composition is a separate gate. It reuses the published ordinary/self/A → B → C one-hop fixtures, replaces their external namespace-5 hash pair with actual BE begin/tail/permutation visits, and checks their exact original 23-byte digests. It passes three complete proofs and eighteen false-proof controls. All checked SHA3 source records and resource ABIs remain unchanged.

```
python3 benchmarks/word-chiplets/sha3-replay/replay-loader.py \
  --work-dir /home/codex/work/evm-message-proof-artifacts/word-chiplets/loader-sponge-call-v1 \
  --prepare-from-git
```

The preparation flag regenerates and hash-checks both prior source catalogues/fixtures from their published Git pins; it does not need a private generated fixture as input. The same frozen BE runtime is required. Account/code-root and initial request/allocator admission remain external boundaries.
