# Remaining tx0 frontend families after first RETURN

The smallest additional pure-root set is `integer_mul256_low` (857),
`integer_divrem256_bucket_2` (882) and `integer_divrem256_bucket_1` (881).
EXP is a separate nonlinear-input/owned-job seam. No new circuit is needed.
This is a source/data audit only: no root list, gatherer, driver or core file
was edited, and no generation, build or proof ran.

Trace and sidecar pins are unchanged:
`rsp-host-replay-v2/transaction-00.json` SHA256
`798e2f59f704d97289d2599e1a44f728c64d40d66bcdbdc6e338dfea163c3fdb`,
`rsp-resource-capture-v1/resource-advice-00.json` SHA256
`b4a341df3a5621eaa54aeb575955f0d99e5ff59ad19601e62c626cd077e246c8`,
under `/home/codex/work/evm-message-proof-artifacts/block-path/`.
IDs refer to the unchanged original 897 directory; locate by exact name in
the actual compiled Program and certify that same Program before execution.

## Exact additional arithmetic roots

The inspected [driver root set:1511–1526](https://github.com/morgana-gpt/zoltraak/blob/7c889513eb09dd287b90cab97fb1da0c19f4de90/benchmarks/real-transactions/tx0_entry_prefix.rs#L1511-L1526)
contains only `memory_grow` (136), `memory_grow_one` (137) and DIV bucket 4 (884).
The existing certificate recursively checks exact static calls, arities and
resource-free compiled ports, with canonical distinguished Mul256 (858) accepted
as an exact 8→8 leaf. Its callback executes the certified ID on the same
Program, validates local frames and discards advice-only visits. Actual caller
execution still emits every nested product frame. Do not blanket-certify
opcodes or arbitrary native handlers. See [certificate:160–279](https://github.com/morgana-gpt/zoltraak/blob/361a246c5165dd6e792f86794bd2cc071f74ec04/benchmarks/real-transactions/component_inputs.rs#L160-L279)
and [callback contract:1020–1045](https://github.com/morgana-gpt/zoltraak/blob/361a246c5165dd6e792f86794bd2cc071f74ec04/benchmarks/real-transactions/component_inputs.rs#L1020-L1045).

| Actual work | First sequence | Exact source/callee | Minimal change |
|---|---:|---|---|
| 35 MUL visits | 495 | General opcode 222 → `integer_mul256_low` (857), 8→4 → canonical native 858 | Add only 857 as a root. The general body handles every actual operand, including first 0×1. |
| 6 DIV with highest nonzero divisor limb 2 | 561 | Unsigned bucket 2 opcode 819 → helper 882, 8→8 | Add 882; the opcode checks the divisor interval. |
| 17 DIV with highest nonzero divisor limb 1 | 1111 | Unsigned bucket 1 opcode 818 → helper 881, 8→8 | Add 881, including cases where both operands fit 64 bits. |
| 13 DIV with highest nonzero divisor limb 4 | 78, already reached | Unsigned bucket 4 opcode 821 → helper 884 | Already in the checked root set. |

There is no actual bucket 3 or zero divisor. Roots 856 (narrow MUL), 859 (narrow
DIV) and 883 (bucket 3) are unnecessary if the existing general MUL and wide
bucket DIV bodies are used. The general MUL receipt binds the low 256-bit result;
the optional narrow body uses its different complete 128-bit 2→2 receipt.
See [MUL source:10–40](https://github.com/morgana-gpt/zoltraak/blob/f703c7c4210bb8f560a0836471e319304cdf6f32/ZoltraakEVM/ZkEvm/Circuit/Integers.lean#L10-L40),
[native wrappers:228–242](https://github.com/morgana-gpt/zoltraak/blob/f703c7c4210bb8f560a0836471e319304cdf6f32/src/programs/evm/integers.rs#L228-L242)
and [DIV interval/call binding:85–124](https://github.com/morgana-gpt/zoltraak/blob/f703c7c4210bb8f560a0836471e319304cdf6f32/ZoltraakEVM/ZkEvm/Circuit/DivisionOpcodes.lean#L85-L124).

All three new helpers use existing fixed call/advice classes; the certificate's
advice-kind whitelist need not expand. Record successful structural setup and
the chosen opcode/callee at actual use; the source audit alone is not a passed
new-root generation gate.

## EXP 825 and 3163: two existing routes

Both actual operations are base 256 / exponent 28, cost 60, result 2²²⁴. The existing
direct `opcode_EXP_0x0A_power_two` (843) has **18 raw words**:
8 hot words, 4 ROM words, base-power index, exponent, base timestamp,
exponent timestamp, ROM timestamp and paid extent. The index and exponent
are scalar values 8 and 28 respectively. It has no pure call and emits an
immediate hot successor. The source reconstructs the full base as 1<<index
and exponent as its low 8 bits,
then checks the actual stack receives. See [direct cases:78–144](https://github.com/morgana-gpt/zoltraak/blob/f703c7c4210bb8f560a0836471e319304cdf6f32/ZoltraakEVM/ZkEvm/Circuit/Exponentiation.lean#L78-L144).

Adding a pure root cannot make the current affine-only gatherer invert the
one-hot base into the raw shift index. Its propagation deliberately excludes
nonlinear gates/predicates. A smallest bounded frontend fallback can derive
index 8 from the **genuine received base word** 256, supply the 18 inputs, run the
actual 843 kernel, and require every emitted receive to match the same current
ledger. Treat index as advice checked by the source, never as a host-certified
power-of-two predicate or a solved `zeroOutputs` constraint. No implementation
or gate of that fallback is claimed here. See [affine-only propagation:783–818](https://github.com/morgana-gpt/zoltraak/blob/361a246c5165dd6e792f86794bd2cc071f74ec04/benchmarks/real-transactions/component_inputs.rs#L783-L818).

If retaining a generic EXP frontend instead, existing `begin` (845) is an
actual owned phase handler, not pure advice. It emits:

- Ready 103: `[103,run,frame,ticket,0,exponent4,1,0,0,0,base4,0]` (18 words).
- Saved 104: `[104,run,frame,ticket,code,next_clock,next_pc,charged_gas,next_height,code_size,paid,cached_dispatch]` (12 words).
- Existing `exponentiation::execute` consumes that exact 103, runs ranked 103/105
  transitions and produces 106 = `[106,run,frame,ticket,result4]` (8 words).
- Real resume 846 consumes saved 104 plus 106 and writes the reserved result.
  Its 15 inputs are saved104[1..12] ++ result4. Integer-job transitions do not
  invent frame clocks or RAM authority.

Use actual packets and ordinary kernel steps for replayable plans; merely
importing the CPU result or certifying 103/105 workers as resource-free would
be wrong. See [entry/resume:131–156](https://github.com/morgana-gpt/zoltraak/blob/f703c7c4210bb8f560a0836471e319304cdf6f32/ZoltraakEVM/ZkEvm/Circuit/Exponentiation.lean#L131-L156)
and [existing arithmetic engine:170–227](https://github.com/morgana-gpt/zoltraak/blob/f703c7c4210bb8f560a0836471e319304cdf6f32/src/programs/evm/exponentiation.rs#L170-L227).
For this transaction the direct 843 fallback avoids integrating that extra
owned job. The general route remains useful later, not a prerequisite here.

## Other first-use families, no additional pure roots

| First sequence(s) | Family | Actual frontend requirement |
|---|---|---|
| 410, 502, 776 | GT, OR, NOT | Existing immediate arithmetic bodies 142/47/157; real stack/code gathering only. |
| 452, 588, 629, 659, 671, 751, 1589, 2200, 2319, 2670 | Later DUP/SWAP widths | Existing grouped 197/199; no new helper or protocol. |
| 468, 2193, 2565, 2936, 3080 | Later PUSH widths | Existing grouped 208/209 plus actual ROM/tail histories. |
| 976, 1251, 1295 | CALLDATACOPY, CODECOPY, RETURNDATACOPY | Actual request 17 + saved 7 → copy completion 6 → real `copy_resume`. Existing copy adapter. |
| 983, 1440 | DELEGATECALL, STATICCALL | Existing CALL prepare/resolver/entry phases; use the published 12-site context map. |
| 1077, 2352 | ADDRESS, TIMESTAMP | Existing family 214; generated cold ADDRESS / normalized environment 6. |
| 1431 (4 total) | EXTCODESIZE | All actual targets warm: body 269 uses metadata 16/key 2 and warmth 14. Generic current-history gathering; no warm-body journal 21/triple or new owned handler. |
| 2646 (2 LOG1) | LOG1 | Same 286-family snapshot/copy/count/journal path as reached LOG3. Extra topics are inactive, not host-filled live stack reads. |
| 2716, 4807, 4820 | STOP | Existing 195 emits actual successful empty halt 16 at the **same** incoming hot clock, not clock+1. Child stops use the real success-return join; root stop uses the root terminal/settlement/public/trie path. |

The grouped source parameters are checked by the existing
[DUP/SWAP source:14–75](https://github.com/morgana-gpt/zoltraak/blob/f703c7c4210bb8f560a0836471e319304cdf6f32/ZoltraakEVM/ZkEvm/Circuit/Stack.lean#L14-L75),
[PUSH source:16–60](https://github.com/morgana-gpt/zoltraak/blob/f703c7c4210bb8f560a0836471e319304cdf6f32/ZoltraakEVM/ZkEvm/Circuit/Push.lean#L16-L60)
and [LOG topic/activity source:24–85](https://github.com/morgana-gpt/zoltraak/blob/f703c7c4210bb8f560a0836471e319304cdf6f32/ZoltraakEVM/ZkEvm/Circuit/LogOpcodes.lean#L24-L85).

EXTCODESIZE source deliberately excludes journal ports for the warm conformation:
[warmness/resource gates:31–68](https://github.com/morgana-gpt/zoltraak/blob/f703c7c4210bb8f560a0836471e319304cdf6f32/ZoltraakEVM/ZkEvm/Circuit/AccountOpcodes.lean#L31-L68),
[actual ports:129–154](https://github.com/morgana-gpt/zoltraak/blob/f703c7c4210bb8f560a0836471e319304cdf6f32/ZoltraakEVM/ZkEvm/Circuit/AccountOpcodes.lean#L129-L154).
STOP's source is [Fault:207–218](https://github.com/morgana-gpt/zoltraak/blob/f703c7c4210bb8f560a0836471e319304cdf6f32/ZoltraakEVM/ZkEvm/Circuit/Fault.lean#L207-L218).
These terminal paths must bypass the immediate successor/clock+1 assertion;
do not create a synthetic terminal or expose private phase rows in MessageClaim.

The implementation order after the already assigned LOG/RETURN/CALL seams is
small: certify 857 before MUL 495; certify 882 before DIV 561; select and bind
the actual direct EXP input at 825; certify 881 before DIV 1111; then route
the first STOP at 2716 through the actual halt/return path. Copy and nested
CALL first-use sites reuse their existing owned adapters. This is an ordered
frontend checklist, not a passed full-message generation result.

There are no actual ADDMOD/MULMOD, signed division, EXTCODECOPY, MSTORE8,
CREATE, SELFDESTRUCT, native or reverted-child cases to implement for tx0.
The audit does not certify their completeness or replace the still-open full
actual MessageClaim/proof closure gate.
