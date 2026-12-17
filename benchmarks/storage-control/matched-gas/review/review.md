# Matched-gas repetition review

Result: **approved; no blocking issue found** in local commit
`8d482c38d6a29a400a24d276aa3ca5a0157ec251`. This was source/math/JSON review
only: no build, key setup, repeated-frame generation, execution or proof run.
The reviewed benchmark source is unpublished at review time; the publication
owner should supply the eventual verified source permalink.

The new functions implement the original scaling construction. Let n be copies,
R the original public-row count, a a base adapter's row address, and A the entry
anchor ID. Source components below A repeat byte-identical frames n times.
The sole anchor frame/count remains unchanged. Every other count scales by n.
Public rows concatenate copy-major; the adapter for row a in copy k changes only
its first word, from a to a + kR. The map (k,a) to kR + a is a bijection onto
0 through nR - 1. It therefore matches the backend's enumeration of repeated
read-once rows exactly. No source resource address, clock, run or allocator is
silently renumbered.

The fixed bridge owns the suffix after A, and all suffix/anchor components are
checked equation-free. Their first frame word is the public-row address; their
internal semantic tuple does not depend on it. Thus base source equation/native
relation validation plus exact source cloning suffices for local validity.
`check_repetition` checks those byte/length/offset properties explicitly.
For copies1, the new harness passes the original statement and extended frames
through unchanged.

`integer_balance` uses the same signs as the original scaling harness: left
ports add, right ports subtract, the single external entry receipt adds once,
and each read-once tuple adds with its actual enumerated address. Tuples are
zero-padded before exact integer counting. This checks the whole aggregate
multiset boundary, not only copied local equations. Count multiplication and
adapter address addition are checked; the five bounded fixtures use only
5,828 to 17,920 public addresses.

| Family | Copies | Base execution gas | Summed execution gas | Difference from original |
|---|---:|---:|---:|---:|
| Original | 512 | 14,749 | 7,551,488 | 0 |
| SLOAD, either logical size | 448 | 16,853 | 7,550,144 | -1,344 (-0.01780%) |
| SSTORE, either logical size | 188 | 40,166 | 7,551,208 | -280 (-0.003708%) |

Those gas values were recomputed from each independent claim's admitted minus
unused gas, not only copied from the manifest metadata. Original has R=35 and
addresses 0…17,919. SLOAD has R=31 and addresses 0…13,887; SSTORE has R=31 and
addresses 0…5,827. Both trie sizes use the same R/copy count within their family.

Scope remains important. The copies deliberately reuse run/state/allocator
origins and repeat old/new root claims. Each SSTORE copy starts from original
value5 and writes9; it is not a later transaction observing an earlier copy's
value9. This proves an aggregate repeated closed PermCS workload. It does not
establish one larger EVM message, unique fresh transaction admission or a block.
Summed execution gas per proof time is a descriptive workload proxy, not block
throughput. Different copy counts also scale per-message account/code/setup and
public-boundary work differently; this is not isolated marginal opcode cost.

One nonblocking documentation nit: the file's initial “No witness repetition”
comment is stale for optional copies greater than1. The generated report's
explicit repetition scope is accurate. No source change is requested during
the frozen timing window.

`review.json` records the five exact cases and source/manifest provenance.
