# Direct SHA3 replay

`replay.py` builds the published direct word sources in an isolated artifact directory and links the exact frozen BE runtime. It never imports a generated private cursor as an initial hash authority. Every nonempty case starts with actual SHA3 control/stack/code histories, then runs request 32, begin, real RAM reads, the BE permutation, completion 34 and the owned SHA3 resume. Ordinary cases continue through a digest-consuming ISZERO and STOP. The growing case supplies initially zero RAM and a genuine `memory_expand` receipt; rare cases use actual `memory_quote` implementations.

The independent Python reference implements all twenty-four Keccak-f rounds over byte strings and uses Ethereum's 0x01/0x80 padding. Its empty and `abc` known vectors are checked before fixture generation. This is not NIST SHA3-256. The fixtures cover every sponge source body, all four whole-limb alignments, optional histories with MAX-valued inactive advice, 32/64/135/136/137-byte boundaries, repeated source-cell timestamps, multiple full blocks, empty source behavior and all existing memory-quote failure domains. A full aggregate proof and fresh malformed-proof controls are planned; they have not yet run at this source checkpoint.

```
python3 benchmarks/word-chiplets/sha3-replay/replay.py \
  --work-dir /home/codex/work/evm-message-proof-artifacts/word-chiplets/sha3-be-v1 \
  --generate-only
```

Omit `--generate-only` for the full proof/negative-control gate once it is authorized and the native window is free. No benchmark timing is claimed. The script checks the exact runtime SHA256 before use. Initial/final RAM, stack, code and control are explicit statements; authenticated block/transaction admission is outside this replay.
